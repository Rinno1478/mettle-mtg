//! Delayed triggered abilities (CR 603.7, L8), as the old engine does them.
//! An effect makes one with its own context (its source, controller and
//! ability, CR 603.7d, 603.7e; its targets, X and what it knew of the
//! objects it moved). The delayed triggers are looked at last, in the order
//! they were made (decided 6); one triggers the first time its event
//! happens and is gone (CR 603.7b), with no intervening "if". It goes on
//! the stack with no target and no mode (L14 (15)) and runs its effect in
//! its creator's context, with what it saw as it triggered (L7).

use smallvec::{SmallVec, smallvec};

use crate::card::TriggerKinds;
use crate::card::TriggerWhen;
use crate::card::effect::Path;
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::procs::effect::{EffectCtx, EffectTask, Frame};
use crate::state::{DelayedTrigger, PendingTrigger, StackItem, TriggerInfo};

impl Game {
    /// CR 603.7a: an effect of `ctx`'s ability makes a delayed triggered
    /// ability that triggers on `when` and runs the effect at `path`; it is
    /// looked at after those made before it.
    pub(crate) fn make_delayed(&mut self, ctx: &EffectCtx, when: &TriggerWhen, path: Path) {
        self.state_mut().push_delayed_trigger(DelayedTrigger {
            when: when.clone(),
            ctx: ctx.clone(),
            path,
        });
    }

    /// CR 603.7b, L8: adds to `found` the delayed triggered abilities `e`
    /// (of kind `kind`, seen as `info`) triggers, in the order they were
    /// made. Each one that triggers leaves the list: it triggers only once.
    pub(super) fn delayed_triggered_by(
        &mut self,
        found: &mut SmallVec<[PendingTrigger; 2]>,
        kind: TriggerKinds,
        e: &Event,
        info: TriggerInfo,
    ) {
        let mut i = 0;
        while let Some(d) = self.state().delayed_triggers().get(i) {
            // Judged for its source and controller (the old `trigger_hit`).
            let ctx = EffectCtx::triggered(d.ctx.source, d.ctx.controller, d.ctx.ability, info);
            if d.when.kind() != kind || !self.hits(&d.when, &ctx, e) {
                i += 1;
                continue;
            }
            let Some(d) = self.state_mut().take_delayed_trigger(i) else {
                break;
            };
            // CR 603.7d, CR 603.7e: its creator's source and controller.
            found.push(PendingTrigger {
                source: d.ctx.source,
                ability: d.ctx.ability,
                controller: d.ctx.controller,
                info,
                delayed: Some(Box::new(d)),
                source_lki: None,
            });
        }
    }

    /// L7, CR 603.7: the delayed triggered ability `item` resolves. It has
    /// no target to check again and no intervening "if". Its effect runs in
    /// the context of the ability that made it, with what it saw as it
    /// triggered (the creator's triggering ability and last-known dies
    /// information stay); then it ceases to exist (CR 608.2n).
    pub(crate) fn resolve_delayed(&mut self, item: &StackItem, d: DelayedTrigger) {
        let (source, ability) = (item.object(), d.ctx.ability);
        self.log(Event::Resolved {
            object: source,
            card: ability.card,
        });
        self.push_task(Task::FinishAbility { source, ability });
        let mut ctx = d.ctx;
        // CR 608.2h: its source left the battlefield while it waited.
        if let Some(&k) = item.source_lki() {
            ctx.lki.push((source, k));
        }
        if let Some(seen) = item.trigger() {
            let made = ctx.trigger.take().map_or_else(TriggerInfo::default, |t| *t);
            ctx.trigger = Some(Box::new(TriggerInfo {
                object: seen.object,
                player: seen.player,
                amount: seen.amount,
                mana: seen.mana,
                ..made
            }));
        }
        self.push_task(Task::Effect(Box::new(EffectTask {
            ctx,
            frames: smallvec![Frame::Run(d.path)],
        })));
    }
}

#[cfg(test)]
mod tests {
    use crate::card::{AbilityRef, AbilitySlot, TriggerKinds};
    use crate::decision::DecisionKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{
        GameResult, LossReason, PlayerState, StackItemKind, Step, TriggerInfo, ZoneId,
    };
    use crate::testing::{INSIGHT, ISLAND, PLAINS, cast, choose, def_e4b, e4b, main_phase_in, put};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// P1's first main phase in an E4b game of `players` decks of Plains.
    fn game(players: usize) -> Game {
        main_phase_in(e4b(), players, vec![PLAINS; 20])
    }

    /// The invariants hold, and asking the pending decision again changes
    /// nothing.
    fn checked(g: &Game) {
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    }

    /// Option 0 until `stop` holds, checking every decision on the way.
    fn pass_checked(g: &mut Game, stop: impl Fn(&Game) -> bool) {
        while g.pending().is_some() && !stop(g) {
            checked(g);
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        checked(g);
    }

    /// The pending decision's player and tag.
    fn asked(g: &Game) -> Option<(PlayerId, &'static str)> {
        g.pending().map(|d| (d.player, d.kind.tag()))
    }

    /// `p`'s priority in `step` of turn `turn`.
    fn priority_in(turn: u32, step: Step, p: PlayerId) -> impl Fn(&Game) -> bool {
        move |g| {
            g.state().turn().number() == turn
                && g.state().turn().step() == step
                && asked(g) == Some((p, "Priority"))
        }
    }

    /// The printed ability `i` of `name`.
    fn ability(name: &str, i: u16) -> AbilityRef {
        AbilityRef {
            card: def_e4b(name),
            face: 0,
            slot: AbilitySlot::Printed(i),
        }
    }

    /// The stack, bottom first: each item's object, controller and kind.
    fn stack(g: &Game) -> Vec<(ObjectId, PlayerId, StackItemKind)> {
        g.state()
            .stack()
            .iter()
            .map(|i| (i.object(), i.controller(), i.kind()))
            .collect()
    }

    fn triggered(name: &str) -> StackItemKind {
        StackItemKind::Triggered {
            ability: ability(name, 0),
        }
    }

    /// `p`'s mana pool by `ManaType` index.
    fn mana(g: &Game, p: PlayerId) -> [u32; 6] {
        g.state().player(p).map_or([0; 6], |s| s.mana_pool().0)
    }

    fn in_game(g: &Game, p: PlayerId) -> bool {
        g.state().player(p).is_some_and(PlayerState::in_game)
    }

    /// The permanent named `name` of `owner`'s, on the battlefield.
    fn permanent(g: &mut Game, name: &str, owner: PlayerId) -> ObjectId {
        put(g, def_e4b(name), owner, ZoneId::Battlefield)
    }

    /// `p` casts the Test Pact in their hand (it costs {0}, so there is no
    /// payment): its spell is the top of the stack zone.
    fn cast_pact(g: &mut Game) -> ObjectId {
        choose(g, "Cast Test Pact");
        checked(g);
        *g.state()
            .zone(ZoneId::Stack)
            .last()
            .unwrap_or_else(|| panic!("no spell"))
    }

    /// P1 casts a Test Pact and it resolves: it makes a delayed triggered
    /// ability for P1's next upkeep (CR 603.7a). Returns the Pact's spell,
    /// the source of the delayed triggered ability (CR 603.7d).
    fn pact_resolved(g: &mut Game) -> ObjectId {
        put(g, def_e4b("Test Pact"), P1, ZoneId::Hand(P1));
        let pact = cast_pact(g);
        pass_checked(g, |g| g.state().stack().is_empty());
        assert_eq!(
            g.state()
                .delayed_triggers()
                .iter()
                .map(|d| (d.ctx.source, d.ctx.controller))
                .collect::<Vec<_>>(),
            [(pact, P1)]
        );
        pact
    }

    #[test] // CR 603.7a, CR 603.7d, CR 118.12a, CR 104.3e, L5, L8
    fn pact_asks_for_its_upkeep_payment() {
        for pays in [false, true] {
            let mut g = game(2);
            put(&mut g, PLAINS, P1, ZoneId::Battlefield);
            let pact = pact_resolved(&mut g);
            // P2's upkeep is not P1's: it waits for turn 3's.
            pass_checked(&mut g, priority_in(3, Step::Upkeep, P1));
            let pact_ability = ability("Test Pact", 0);
            assert_eq!(stack(&g), [(pact, P1, triggered("Test Pact"))]);
            let item = &g.state().stack()[0];
            // No target and no mode (L5); it saw the upkeep of P1 (L2).
            assert!(item.cast().targets().is_empty() && item.cast().modes().is_empty());
            assert_eq!(
                item.trigger(),
                Some(&TriggerInfo {
                    player: Some(P1),
                    ..TriggerInfo::default()
                })
            );
            assert!(g.events().contains(&Event::Triggered {
                source: pact,
                ability: pact_ability,
                controller: P1,
            }));
            assert!(g.state().delayed_triggers().is_empty());
            // It resolves: P1 can pay {1}, so P1 is asked (CR 118.12a).
            pass_checked(&mut g, |g| asked(g) == Some((P1, "Optional")));
            assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
            assert!(g.events().contains(&Event::Resolved {
                object: pact,
                card: def_e4b("Test Pact"),
            }));
            if pays {
                choose(&mut g, "Pay");
                assert_eq!(asked(&g), Some((P1, "PayMana")));
                checked(&g);
                g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
                assert!(in_game(&g, P1));
                assert!(g.state().stack().is_empty());
                assert_eq!(asked(&g), Some((P1, "Priority")));
                checked(&g);
            } else {
                choose(&mut g, "Don't pay");
                assert!(g.events().contains(&Event::PlayerLost {
                    player: P1,
                    reason: LossReason::Effect,
                }));
                assert_eq!(
                    g.result(),
                    Some(&GameResult::Win {
                        winner: P2,
                        turn: 3
                    })
                );
            }
        }
    }

    #[test] // CR 118.12a, CR 104.3e
    fn pact_loses_when_its_controller_cannot_pay() {
        let mut g = game(2);
        pact_resolved(&mut g);
        // No mana at all: P1 is not asked, and loses.
        let mut tags = Vec::new();
        while let Some(d) = g.pending() {
            tags.push(d.kind.tag());
            checked(&g);
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(!tags.contains(&"Optional"), "{tags:?}");
        assert!(g.events().contains(&Event::PlayerLost {
            player: P1,
            reason: LossReason::Effect,
        }));
        assert_eq!(
            g.result(),
            Some(&GameResult::Win {
                winner: P2,
                turn: 3
            })
        );
    }

    #[test] // CR 603.7b
    fn a_delayed_trigger_fires_once() {
        let mut g = game(2);
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        pact_resolved(&mut g);
        pass_checked(&mut g, |g| asked(g) == Some((P1, "Optional")));
        choose(&mut g, "Pay");
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert!(g.state().delayed_triggers().is_empty());
        let from = g.events().len();
        // P1's next upkeep: nothing triggers.
        pass_checked(&mut g, priority_in(5, Step::Upkeep, P1));
        assert!(g.state().stack().is_empty());
        assert!(
            !g.events()[from..]
                .iter()
                .any(|e| matches!(e, Event::Triggered { .. }))
        );
        assert!(in_game(&g, P1));
    }

    /// P1 counters `spell` (P2's, on the stack) with a Test Drain paid with
    /// an Island; it resolves in P1's first main phase.
    fn drain(g: &mut Game, spell: &str) {
        put(g, ISLAND, P1, ZoneId::Battlefield);
        put(g, def_e4b("Test Drain"), P1, ZoneId::Hand(P1));
        cast(g, "Test Drain", &[&format!("Target {spell}")]);
        pass_checked(g, |g| g.state().stack().is_empty());
        assert_eq!(g.state().turn().step(), Step::PrecombatMain);
        assert_eq!(g.state().delayed_triggers().len(), 1);
    }

    /// From P1's first main phase: the delayed trigger of a Test Drain goes
    /// on the stack at the beginning of P1's next main phase (the second
    /// one), and resolves; P1's mana pool then.
    fn drained_mana(g: &mut Game) -> [u32; 6] {
        pass_checked(g, priority_in(1, Step::PostcombatMain, P1));
        assert_eq!(stack(g).len(), 1);
        assert_eq!(stack(g)[0].2, triggered("Test Drain"));
        assert_eq!(mana(g, P1), [0; 6]);
        pass_checked(g, |g| g.state().stack().is_empty());
        assert_eq!(g.state().turn().step(), Step::PostcombatMain);
        mana(g, P1)
    }

    #[test] // CR 608.2h, CR 603.7c
    fn drain_adds_the_countered_spells_mana_value() {
        let mut g = game(2);
        let insight = put(&mut g, INSIGHT, P2, ZoneId::Stack);
        drain(&mut g, "Test Insight");
        assert!(g.state().object(insight).is_none());
        assert!(g.events().contains(&Event::Countered { object: insight }));
        assert_eq!(drained_mana(&mut g), [0, 0, 0, 0, 0, 2]);
    }

    #[test] // CR 202.3e, CR 608.2h, decided 19 (KD-9)
    fn drain_counts_the_x_of_a_countered_spell() {
        let mut g = game(2);
        let fireball = def_e4b("Test Fireball");
        // Off the stack, X is 0: {X}{R} is 1.
        let in_hand = put(&mut g, fireball, P2, ZoneId::Hand(P2));
        assert_eq!(g.known_of(in_hand).map(|k| k.mana_value), Some(1));
        // On the stack with X = 3, it is 4.
        let spell = put(&mut g, fireball, P2, ZoneId::Stack);
        g.state_mut()
            .stack_item_mut(spell)
            .unwrap_or_else(|| panic!("no item"))
            .cast_mut()
            .set_x(3);
        assert_eq!(g.known_of(spell).map(|k| k.mana_value), Some(4));
        drain(&mut g, "Test Fireball");
        assert!(g.state().object(spell).is_none());
        assert_eq!(drained_mana(&mut g), [0, 0, 0, 0, 0, 4]);
    }

    #[test] // decided 6, L2: the delayed triggers are looked at last
    fn delayed_triggers_queue_after_the_others() {
        let mut g = game(2);
        let tactician = permanent(&mut g, "Test Tactician", P1);
        for _ in 0..2 {
            permanent(&mut g, "Test Bear", P1);
        }
        let pact = pact_resolved(&mut g);
        pass_checked(&mut g, |g| asked(g) == Some((P1, "OrderTriggers")));
        assert_eq!(g.state().turn().step(), Step::Upkeep);
        assert_eq!(
            g.option_labels(),
            [
                "Put Test Tactician ability 1 on the stack",
                "Put Test Pact ability 1 on the stack"
            ]
        );
        assert_eq!(
            g.pending().map(|d| d.kind.clone()),
            Some(DecisionKind::OrderTriggers {
                triggers: vec![
                    (tactician, ability("Test Tactician", 0)),
                    (pact, ability("Test Pact", 0))
                ]
            })
        );
        checked(&g);
        // The Pact's goes on first, so it is lowest.
        choose(&mut g, "Put Test Pact ability 1 on the stack");
        assert_eq!(
            stack(&g),
            [
                (pact, P1, triggered("Test Pact")),
                (tactician, P1, triggered("Test Tactician"))
            ]
        );
        assert_eq!(asked(&g), Some((P1, "Priority")));
        checked(&g);
    }

    #[test] // CR 800.4a, L8
    fn a_departed_players_delayed_triggers_are_dropped() {
        let mut g = game(3);
        for p in [P2, P3] {
            put(&mut g, def_e4b("Test Pact"), p, ZoneId::Hand(p));
        }
        // In P1's main phase, P2 and then P3 cast a Pact.
        choose(&mut g, "Pass");
        assert_eq!(asked(&g), Some((P2, "Priority")));
        let theirs = cast_pact(&mut g);
        choose(&mut g, "Pass");
        assert_eq!(asked(&g), Some((P3, "Priority")));
        let others = cast_pact(&mut g);
        pass_checked(&mut g, |g| g.state().stack().is_empty());
        let controllers = |g: &Game| -> Vec<(ObjectId, PlayerId)> {
            g.state()
                .delayed_triggers()
                .iter()
                .map(|d| (d.ctx.source, d.ctx.controller))
                .collect()
        };
        // P3's resolved first, so it was made first.
        assert_eq!(controllers(&g), [(others, P3), (theirs, P2)]);
        assert!(g.concede(P2));
        assert_eq!(controllers(&g), [(others, P3)]);
        checked(&g);
    }

    #[test] // decided 17, L9: "if you haven't added mana with this ability this turn"
    fn bloom_adds_mana_once_per_turn() {
        for take in [true, false] {
            let mut g = game(2);
            let bloom = permanent(&mut g, "Parity Bloom", P1);
            pass_checked(&mut g, priority_in(3, Step::PrecombatMain, P1));
            assert_eq!(stack(&g), [(bloom, P1, triggered("Parity Bloom"))]);
            pass_checked(&mut g, |g| asked(g) == Some((P1, "Optional")));
            assert_eq!(g.option_labels(), ["No", "Yes"]);
            choose(&mut g, if take { "Yes" } else { "No" });
            let green = if take { 1 } else { 0 };
            assert_eq!(mana(&g, P1), [0, 0, 0, 0, green, 0], "{take}");
            // The second main phase: it triggers only if it added none.
            pass_checked(&mut g, priority_in(3, Step::PostcombatMain, P1));
            if take {
                assert!(g.state().stack().is_empty());
            } else {
                assert_eq!(stack(&g), [(bloom, P1, triggered("Parity Bloom"))]);
                pass_checked(&mut g, |g| asked(g) == Some((P1, "Optional")));
                choose(&mut g, "Yes");
                assert_eq!(mana(&g, P1), [0, 0, 0, 0, 1, 0]);
            }
            // P1's next turn: it triggers again (the record is the turn's).
            pass_checked(&mut g, priority_in(5, Step::PrecombatMain, P1));
            assert_eq!(stack(&g), [(bloom, P1, triggered("Parity Bloom"))]);
        }
    }

    #[test] // decided 5, decided 12
    fn delayed_triggers_count_in_trigger_kinds() {
        let pact = def_e4b("Test Pact");
        let pool = e4b();
        assert_eq!(pool.get(pact).trigger_kinds(), TriggerKinds::default());
        // Only Pacts: no card of the game has a triggered ability.
        let mut g = main_phase_in(pool, 2, vec![pact; 20]);
        assert_eq!(
            g.runtime().cards().trigger_kinds(),
            TriggerKinds::BEGINNING_OF
        );
        let spell = cast_pact(&mut g);
        pass_checked(&mut g, priority_in(3, Step::Upkeep, P1));
        assert_eq!(stack(&g), [(spell, P1, triggered("Test Pact"))]);
    }
}
