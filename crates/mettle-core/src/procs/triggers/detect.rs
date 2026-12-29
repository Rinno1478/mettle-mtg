//! Detecting triggered abilities (CR 603.2) as an event is logged, in the
//! old engine's order (decided 6, L2, L3). An event of a kind no card of
//! the game triggers on is skipped at once (decided 5). Otherwise these
//! are looked at, in this order:
//!
//! 1. the permanents on the battlefield, in battlefield order, each one's
//!    triggered abilities of the event's kind in slot order;
//! 2. for a permanent that died, the dies abilities that look back
//!    (CR 603.10a): the object that died, then the others of its group
//!    (`Game::begin_leaving`) that have already gone, in the group's order;
//! 3. the delayed triggers, in the order they were made (L8,
//!    `procs/triggers/delayed.rs`).
//!
//! An ability that matches and whose intervening "if" holds (CR 603.4)
//! triggers: `Triggered` is logged and it waits, after those found before
//! it, to be put on the stack (CR 603.3); a triggered mana ability resolves
//! at once instead (CR 605.4a, `procs/triggers/mana.rs`).

use smallvec::SmallVec;

use crate::card::{StepName, TriggerKinds, TriggerWhen};
use crate::chars::Chars;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, Known};
use crate::state::{PendingTrigger, Step, Target, TriggerInfo, ZoneId};

/// The kind of trigger `e` can set off (decided 5, the events of L2's
/// table), if any.
fn kind_of(e: &Event) -> Option<TriggerKinds> {
    match e {
        // CR 603.6a
        Event::ZoneChange {
            to: ZoneId::Battlefield,
            ..
        }
        | Event::TokenCreated { .. } => Some(TriggerKinds::ENTERS),
        // CR 700.4: "dies" means is put into a graveyard from the battlefield.
        Event::ZoneChange {
            from: ZoneId::Battlefield,
            to: ZoneId::Graveyard(_),
            ..
        } => Some(TriggerKinds::DIES),
        Event::SpellCast { .. } => Some(TriggerKinds::CAST),
        Event::Drew { .. } => Some(TriggerKinds::DRAWS),
        Event::LifeGained { .. } => Some(TriggerKinds::GAINS_LIFE),
        Event::LifeLost { .. } => Some(TriggerKinds::LOSES_LIFE),
        Event::StepBegan { .. } => Some(TriggerKinds::BEGINNING_OF),
        // CR 106.12a
        Event::TappedForMana { .. } => Some(TriggerKinds::TAPS_FOR_MANA),
        // CR 115.1, CR 702.21a
        Event::BecameTarget { .. } => Some(TriggerKinds::BECOMES_TARGET),
        // CR 603.2e: logged only as an untapped permanent taps (decided 9
        // of plan E4g), never as one enters tapped (CR 110.5b).
        Event::Tapped { .. } => Some(TriggerKinds::BECOMES_TAPPED),
        // CR 508.3a: a declaration, never a creature put onto the
        // battlefield attacking (`EnteredAttacking`, CR 508.4).
        Event::AttackerDeclared { .. } => Some(TriggerKinds::ATTACKS),
        // CR 510.3a: combat damage dealt to a player.
        Event::Damage {
            target: Target::Player(_),
            combat: true,
            ..
        } => Some(TriggerKinds::COMBAT_DAMAGE_TO_PLAYER),
        _ => None,
    }
}

/// CR 603.2b: whether the step a "beginning of" trigger names is `now`;
/// `Main` is either main phase (the old `step_is`).
fn step_is(named: StepName, now: Step) -> bool {
    matches!(
        (named, now),
        (StepName::Upkeep, Step::Upkeep)
            | (StepName::Draw, Step::Draw)
            | (StepName::PrecombatMain, Step::PrecombatMain)
            | (StepName::PostcombatMain, Step::PostcombatMain)
            | (StepName::Main, Step::PrecombatMain | Step::PostcombatMain)
            | (StepName::BeginningOfCombat, Step::BeginCombat)
            | (StepName::End, Step::End)
    )
}

impl Game {
    /// CR 603.2: finds every triggered ability `e` triggers, logs each and
    /// queues it (see the module's order). `left` is what a permanent
    /// leaving the battlefield last was there (CR 603.10a), or what a
    /// permanent its mana ability's cost sacrificed last was (CR 113.7a).
    pub(crate) fn detect_triggers(&mut self, e: &Event, left: Option<Known>) {
        let Some(kind) = kind_of(e) else {
            return;
        };
        if !self.runtime().cards().trigger_kinds().has(kind) {
            return;
        }
        let Some(info) = self.seen(e, left) else {
            return;
        };
        let mut found: SmallVec<[PendingTrigger; 2]> = SmallVec::new();
        for &source in self.state().zone(ZoneId::Battlefield) {
            if let (Some(o), Some(c)) = (self.state().object(source), self.chars(source)) {
                self.triggered_by(&mut found, c, source, o.controller(), kind, e, info);
            }
        }
        // CR 603.10a, L3: the dies abilities of the object that died, then
        // of those of its group already gone, judged on what each last was
        // (its last abilities and types, its last controller).
        if let (Event::ZoneChange { old, .. }, Some(left)) = (e, left)
            && kind == TriggerKinds::DIES
        {
            let died = (*old, left);
            let gone = self
                .runtime()
                .leaving()
                .iter()
                .filter(|(id, _)| id != old && self.state().object(*id).is_none());
            for &(source, k) in std::iter::once(&died).chain(gone) {
                let c = Chars::looked_back(self.pool(), &k);
                self.triggered_by(&mut found, c, source, k.controller, kind, e, info);
            }
        }
        self.delayed_triggered_by(&mut found, kind, e, info);
        for t in found {
            self.log(Event::Triggered {
                source: t.source,
                ability: t.ability,
                controller: t.controller,
            });
            // CR 605.1b, L9: one that triggers on tapping for mana is a
            // mana ability; it doesn't wait (CR 605.4a).
            if t.delayed.is_none() && kind == TriggerKinds::TAPS_FOR_MANA {
                self.resolve_mana_trigger(&t);
            } else {
                self.state_mut().push_pending_trigger(t);
            }
        }
    }

    /// What an ability triggered by `e` sees (L2's table): `None` for an
    /// event that triggers nothing after all (an object that entered and
    /// is already gone, a death with no last information).
    fn seen(&self, e: &Event, left: Option<Known>) -> Option<TriggerInfo> {
        let info = match *e {
            Event::ZoneChange {
                to: ZoneId::Battlefield,
                new: object,
                ..
            }
            | Event::TokenCreated { object, .. } => TriggerInfo {
                object: Some(object),
                player: Some(self.state().object(object)?.controller()),
                ..TriggerInfo::default()
            },
            Event::ZoneChange {
                from: ZoneId::Battlefield,
                old,
                ..
            } => {
                let left = left?;
                TriggerInfo {
                    object: Some(old),
                    player: Some(left.controller),
                    lki: Some((old, left)),
                    ..TriggerInfo::default()
                }
            }
            Event::SpellCast { player, object, .. } | Event::Drew { player, object, .. } => {
                TriggerInfo {
                    object: Some(object),
                    player: Some(player),
                    ..TriggerInfo::default()
                }
            }
            Event::LifeGained { player, amount } | Event::LifeLost { player, amount } => {
                TriggerInfo {
                    player: Some(player),
                    amount,
                    ..TriggerInfo::default()
                }
            }
            Event::StepBegan { .. } => TriggerInfo {
                player: Some(self.state().turn().active()),
                ..TriggerInfo::default()
            },
            // The permanent tapped for mana, its player and the mana; if its
            // cost took it away, what it last was (CR 113.7a, CR 608.2h).
            Event::TappedForMana {
                player,
                source,
                produced,
            } => TriggerInfo {
                object: Some(source),
                player: Some(player),
                mana: Some(produced),
                lki: left.map(|k| (source, k)),
                ..TriggerInfo::default()
            },
            // The spell or the ability's source, its controller and, for
            // an ability, which one ("that spell or ability", L10).
            Event::BecameTarget {
                source,
                ability,
                controller,
                ..
            } => TriggerInfo {
                object: Some(source),
                player: Some(controller),
                ability,
                ..TriggerInfo::default()
            },
            // The permanent that became tapped, and no player (the old
            // engine's `seen(Some(object), None)`).
            Event::Tapped { object } => TriggerInfo {
                object: Some(object),
                ..TriggerInfo::default()
            },
            // The attacker and the player it attacks, with no last known
            // information (decided 3 of plan E4h, S1).
            Event::AttackerDeclared { object, defending } => TriggerInfo {
                object: Some(object),
                player: Some(defending),
                ..TriggerInfo::default()
            },
            // The source and the player it dealt combat damage to, with no
            // amount (decided 6 of plan E4h, S4: the old engine's
            // `seen(Some(by), Some(p))`).
            Event::Damage {
                source,
                target: Target::Player(p),
                combat: true,
                ..
            } => TriggerInfo {
                object: Some(source),
                player: Some(p),
                ..TriggerInfo::default()
            },
            _ => return None,
        };
        Some(info)
    }

    /// Adds to `found` the triggered abilities of kind `kind` among `c`'s
    /// that `e` triggers, in slot order, the granted ones last (CR 707.9a):
    /// `source`'s, controlled by `you`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the battlefield and the look-back each give the source, its abilities and its controller their own way"
    )]
    fn triggered_by(
        &self,
        found: &mut SmallVec<[PendingTrigger; 2]>,
        c: Chars<'_>,
        source: ObjectId,
        you: PlayerId,
        kind: TriggerKinds,
        e: &Event,
        info: TriggerInfo,
    ) {
        let own = c.triggered().iter().map(|t| (c.ability(t.slot), t));
        // A granted ability is the granter's, not the copied definition's.
        let granted = c
            .granted()
            .iter()
            .filter_map(|&r| Some((r, self.pool().triggered_ability(r)?)));
        for (ability, t) in own.chain(granted).filter(|(_, t)| t.when.kind() == kind) {
            let ctx = EffectCtx::triggered(source, you, ability, info);
            // CR 603.4: an intervening "if" must hold as it triggers.
            if self.hits(&t.when, &ctx, e)
                && t.cond.as_ref().is_none_or(|c| self.condition(&ctx, c))
            {
                found.push(PendingTrigger {
                    source,
                    ability,
                    controller: you,
                    info,
                    delayed: None,
                    source_lki: None,
                });
            }
        }
    }

    /// Whether `e` meets `when` for the ability of `ctx` (L2's table). A
    /// filter is judged by the one judge, `Game::matches`, with the
    /// ability's source ("this", "other") and, for a death, the object as
    /// it last was.
    pub(super) fn hits(&self, when: &TriggerWhen, ctx: &EffectCtx, e: &Event) -> bool {
        let you = ctx.controller;
        match (when, e) {
            (
                TriggerWhen::Enters(f),
                Event::ZoneChange {
                    to: ZoneId::Battlefield,
                    new: id,
                    ..
                }
                | Event::TokenCreated { object: id, .. },
            ) => self.entering_triggers(*id) && self.matches(f, *id, you, Some(ctx)),
            (
                TriggerWhen::Dies(f),
                Event::ZoneChange {
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(_),
                    old,
                    ..
                },
            ) => self.matches(f, *old, you, Some(ctx)),
            (
                TriggerWhen::Cast {
                    by,
                    spell,
                    first_each_turn,
                },
                Event::SpellCast { player, object, .. },
            ) => {
                by.holds(you, *player)
                    && self.matches(spell, *object, you, Some(ctx))
                    // CR 603.2, decided 9: "their first [spell] each turn" is
                    // the only one of this turn's spells of that player that
                    // matches by its printed characteristics.
                    && (!*first_each_turn
                        || self
                            .state()
                            .turn()
                            .casts()
                            .iter()
                            .filter(|&&(p, card)| {
                                p == *player
                                    && Chars::printed(self.pool(), card).fits(spell, p, you)
                            })
                            .count()
                            == 1)
            }
            // CR 121.2, decided 13 of plan E4h (S11): "their second card
            // each turn" is the `Drew` that makes the drawing player's count
            // for the turn two, counted before it was logged.
            (
                TriggerWhen::Draws {
                    by,
                    except_first_in_draw_step,
                    second_each_turn,
                },
                Event::Drew {
                    player,
                    first_in_draw_step,
                    ..
                },
            ) => {
                by.holds(you, *player)
                    && !(*except_first_in_draw_step && *first_in_draw_step)
                    && (!*second_each_turn || self.state().turn().drawn(*player) == 2)
            }
            (TriggerWhen::GainsLife(by), Event::LifeGained { player, .. })
            | (TriggerWhen::LosesLife(by), Event::LifeLost { player, .. }) => {
                by.holds(you, *player)
            }
            (TriggerWhen::BeginningOf { step, whose }, Event::StepBegan { step: now }) => {
                step_is(*step, *now) && whose.holds(you, self.state().turn().active())
            }
            (
                TriggerWhen::TapsForMana { by, what },
                Event::TappedForMana { player, source, .. },
            ) => by.holds(you, *player) && self.matches(what, *source, you, Some(ctx)),
            (
                TriggerWhen::BecomesTarget { by, what },
                Event::BecameTarget {
                    target, controller, ..
                },
            ) => by.holds(you, *controller) && self.matches(what, *target, you, Some(ctx)),
            // CR 603.2e
            (TriggerWhen::BecomesTapped(f), Event::Tapped { object })
            // CR 508.3a, CR 603.2c: once for each attacker it matches.
            | (TriggerWhen::Attacks(f), Event::AttackerDeclared { object, .. })
            // CR 510.3a, CR 603.2c: once for each damage event, in each
            // combat damage step.
            | (
                TriggerWhen::DealsCombatDamageToPlayer(f),
                Event::Damage {
                    source: object,
                    target: Target::Player(_),
                    combat: true,
                    ..
                },
            ) => self.matches(f, *object, you, Some(ctx)),
            _ => false,
        }
    }

    /// Test only: the triggered abilities waiting to be put on the stack.
    #[cfg(test)]
    pub(crate) fn pending_triggers(&self) -> &[crate::state::PendingTrigger] {
        self.state().pending_triggers()
    }
}

#[cfg(test)]
mod tests {
    use crate::card::effect::CopyExcept;
    use crate::card::{AbilitySlot, CardDef, TriggerKinds, type_bit};
    use crate::chars::Chars;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::procs::effect::Known;
    use crate::state::{LossReason, PendingTrigger, Step, TriggerInfo, ZoneId};
    use crate::testing::{
        BOLT, INSIGHT, ISLAND, MOUNTAIN, MURDER, PLAINS, RENEWAL, WALL, WASTES, cast, choose,
        def_e4b, def_e4d, def_e4e, def_e4g, e4a, e4b, e4d, e4e, e4g, main_phase, main_phase_in,
        mixed, pass_until, pass_until_resolved, priority_in, put, run_pushed, setup,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// P1's first main phase in an E4b game of `players` decks of Plains.
    fn game(players: usize) -> Game {
        main_phase_in(e4b(), players, vec![PLAINS; 20])
    }

    /// The pending decision is asked again for the game as it now is, and
    /// asking again and the invariants hold there.
    fn settle(g: &mut Game) {
        g.ask_again();
        checked(g);
    }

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

    /// The permanent named `name` of `owner`'s, on the battlefield.
    fn permanent(g: &mut Game, name: &str, owner: PlayerId) -> ObjectId {
        put(g, def_e4b(name), owner, ZoneId::Battlefield)
    }

    /// Destroys `id` (CR 701.8a): it dies (CR 700.4). What it triggers
    /// waits until the game is settled (CR 603.3).
    fn kill(g: &mut Game, id: ObjectId) {
        g.destroy(id);
    }

    /// The triggered abilities on the stack, bottom first: source,
    /// controller and what each saw as it triggered (L7).
    fn on_stack(g: &Game) -> Vec<(ObjectId, PlayerId, TriggerInfo)> {
        g.state()
            .stack()
            .iter()
            .filter_map(|i| i.trigger().map(|t| (i.object(), i.controller(), *t)))
            .collect()
    }

    fn named(g: &Game, t: &PendingTrigger) -> String {
        g.pool().card_name(t.ability.card).to_owned()
    }

    fn sources(g: &Game) -> Vec<(String, PlayerId)> {
        g.pending_triggers()
            .iter()
            .map(|t| (named(g, t), t.controller))
            .collect()
    }

    /// What a Test Bear of `p`'s with no counters is (CR 608.2h).
    fn bear_known(p: PlayerId) -> Known {
        let bear = def_e4b("Test Bear");
        let pool = e4b();
        let printed = Chars::printed(&pool, bear);
        Known {
            power: 2,
            toughness: 2,
            controller: p,
            owner: p,
            card: bear,
            mana_value: 2,
            copiable: bear,
            types: printed.types(),
            supertypes: printed.supertypes(),
            colors: printed.colors(),
            abilities: true,
            keywords: printed.keywords(),
            tapped: false,
        }
    }

    #[test] // CR 603.6a, CR 603.2, decided 6
    fn an_entering_herald_triggers_once() {
        let mut g = game(2);
        let herald = put(&mut g, def_e4b("Test Herald"), P1, ZoneId::Hand(P1));
        let from = g.events().len();
        let entered = g
            .move_object(MoveRequest::new(herald, ZoneId::Battlefield).controller(P1))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let [t] = g.pending_triggers() else {
            panic!("{:?}", g.pending_triggers());
        };
        assert_eq!(
            (t.source, t.ability.card, t.ability.slot, t.controller),
            (entered, def_e4b("Test Herald"), AbilitySlot::Printed(0), P1)
        );
        assert_eq!((t.info.object, t.info.player), (Some(entered), Some(P1)));
        // `Triggered` is logged before the zone change that triggered it (L2).
        let events = &g.events()[from..];
        let at = |f: &dyn Fn(&Event) -> bool| events.iter().position(f);
        let triggered = at(&|e| {
            *e == Event::Triggered {
                source: entered,
                ability: t.ability,
                controller: P1,
            }
        });
        let moved = at(&|e| matches!(e, Event::ZoneChange { new, .. } if *new == entered));
        assert!(
            triggered.is_some() && triggered < moved,
            "{triggered:?} {moved:?}: {events:?}"
        );
        let count = events
            .iter()
            .filter(|e| matches!(e, Event::Triggered { .. }))
            .count();
        assert_eq!(count, 1);
        // Settled, it goes on the stack and waits no more (CR 603.3).
        settle(&mut g);
        assert!(g.pending_triggers().is_empty());
        assert_eq!(on_stack(&g).len(), 1);
    }

    #[test] // CR 700.4, CR 603.10a: "another creature"
    fn mourner_sees_another_creature_die_but_not_itself() {
        let mut g = game(2);
        let mourner = permanent(&mut g, "Test Mourner", P1);
        let bear = permanent(&mut g, "Test Bear", P1);
        kill(&mut g, bear);
        let [t] = g.pending_triggers() else {
            panic!("{:?}", g.pending_triggers());
        };
        assert_eq!(
            (t.source, named(&g, t), t.controller),
            (mourner, "Test Mourner".to_owned(), P1)
        );
        assert_eq!((t.info.object, t.info.player), (Some(bear), Some(P1)));
        assert_eq!(t.info.lki, Some((bear, bear_known(P1))));
        // Only the Mourner dies: it is no other creature.
        let mut g = game(2);
        let mourner = permanent(&mut g, "Test Mourner", P1);
        let bear = permanent(&mut g, "Test Bear", P1);
        kill(&mut g, mourner);
        assert!(g.pending_triggers().is_empty());
        // The Bear dying alone later: the Mourner is gone and saw nothing.
        kill(&mut g, bear);
        assert!(g.pending_triggers().is_empty());
        settle(&mut g);
    }

    #[test] // CR 603.10a, CR 704.3: they leave together, so it looks back
    fn mourner_dying_with_a_bear_still_triggers() {
        for mourner_first in [true, false] {
            let mut g = game(2);
            let (mourner, bear) = if mourner_first {
                let m = permanent(&mut g, "Test Mourner", P1);
                (m, permanent(&mut g, "Test Bear", P1))
            } else {
                let b = permanent(&mut g, "Test Bear", P1);
                (permanent(&mut g, "Test Mourner", P1), b)
            };
            // Lethal damage on both (CR 704.5g): one check moves them in
            // battlefield order. Then the trigger goes on the stack with
            // what it saw.
            g.state_mut().add_damage(mourner, 5);
            g.state_mut().add_damage(bear, 5);
            settle(&mut g);
            assert!(g.state().zone(ZoneId::Battlefield).is_empty());
            let [(source, controller, info)] = on_stack(&g)[..] else {
                panic!("{mourner_first}: {:?}", on_stack(&g));
            };
            assert_eq!(
                (source, controller, info.object),
                (mourner, P1, Some(bear)),
                "{mourner_first}"
            );
            assert_eq!(info.lki, Some((bear, bear_known(P1))), "{mourner_first}");
        }
    }

    #[test] // CR 603.3a: its controller as it triggered, from what it last was
    fn martyr_triggers_for_its_controller_on_another_turn() {
        let mut g = game(2);
        let martyr = permanent(&mut g, "Test Martyr", P2);
        assert_eq!(g.state().turn().active(), P1);
        kill(&mut g, martyr);
        let [t] = g.pending_triggers() else {
            panic!("{:?}", g.pending_triggers());
        };
        assert_eq!(
            (t.source, named(&g, t), t.controller),
            (martyr, "Test Martyr".to_owned(), P2)
        );
        assert_eq!(
            t.info.lki.map(|(id, k)| (id, k.controller)),
            Some((martyr, P2))
        );
    }

    #[test] // decided 6: battlefield order, not seat order
    fn triggers_queue_in_battlefield_order() {
        let mut g = game(2);
        let theirs = permanent(&mut g, "Test Mourner", P2);
        let mine = permanent(&mut g, "Test Mourner", P1);
        let bear = permanent(&mut g, "Test Bear", P1);
        kill(&mut g, bear);
        let found: Vec<(ObjectId, PlayerId)> = g
            .pending_triggers()
            .iter()
            .map(|t| (t.source, t.controller))
            .collect();
        assert_eq!(found, [(theirs, P2), (mine, P1)]);
    }

    #[test] // CR 603.4: the intervening "if" is checked as it triggers
    fn tactician_needs_two_creatures_when_it_triggers() {
        let mut g = game(2);
        let tactician = permanent(&mut g, "Test Tactician", P1);
        permanent(&mut g, "Test Bear", P1);
        // P2's upkeep is not P1's: nothing; P1's upkeep with one creature: nothing.
        pass_checked(&mut g, priority_in(3, Step::Upkeep, P1));
        assert!(g.pending_triggers().is_empty());
        assert!(g.state().stack().is_empty());
        permanent(&mut g, "Test Bear", P1);
        // With two, it triggers and is on the stack as P1 gets priority.
        pass_checked(&mut g, priority_in(5, Step::Upkeep, P1));
        let [(source, controller, info)] = on_stack(&g)[..] else {
            panic!("{:?}", on_stack(&g));
        };
        assert_eq!((source, controller), (tactician, P1));
        assert_eq!((info.object, info.player), (None, Some(P1)));
    }

    #[test] // CR 601.2i: "whenever an opponent casts a spell"
    fn watcher_and_leech_see_an_opponents_spell() {
        let mut g = game(2);
        permanent(&mut g, "Test Watcher", P1);
        permanent(&mut g, "Test Leech", P1);
        for p in [P1, P2] {
            put(&mut g, MOUNTAIN, p, ZoneId::Battlefield);
            put(&mut g, BOLT, p, ZoneId::Hand(p));
        }
        // P1's own spell: nothing.
        cast(&mut g, "Test Bolt", &["Target P2"]);
        assert!(g.pending_triggers().is_empty());
        checked(&g);
        // P1 passes; P2 casts in response.
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(g.pending().map(|d| d.player), Some(P2));
        cast(&mut g, "Test Bolt", &["Target P1"]);
        checked(&g);
        let spell = *g
            .state()
            .zone(ZoneId::Stack)
            .last()
            .unwrap_or_else(|| panic!("no spell"));
        assert_eq!(
            sources(&g),
            [
                ("Test Watcher".to_owned(), P1),
                ("Test Leech".to_owned(), P1)
            ]
        );
        let leech = &g.pending_triggers()[1];
        assert_eq!(
            (leech.info.player, leech.info.object),
            (Some(P2), Some(spell))
        );
    }

    #[test] // CR 504.1, L2: "except the first one they draw in each of their draw steps"
    fn archer_lord_skips_the_first_draw_in_the_draw_step() {
        let mut g = game(2);
        permanent(&mut g, "Test Archer Lord", P1);
        for _ in 0..2 {
            put(&mut g, ISLAND, P2, ZoneId::Battlefield);
        }
        put(&mut g, INSIGHT, P2, ZoneId::Hand(P2));
        let from = g.events().len();
        pass_checked(&mut g, priority_in(2, Step::Draw, P2));
        // P2 drew the turn's card: it was the first in the draw step.
        let drew: Vec<bool> = g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::Drew {
                    player: P2,
                    first_in_draw_step,
                    ..
                } => Some(*first_in_draw_step),
                _ => None,
            })
            .collect();
        assert_eq!(drew, [true]);
        assert!(g.pending_triggers().is_empty());
        // Two more in the same step: each triggers.
        cast(&mut g, "Test Insight", &[]);
        pass_until_resolved(&mut g);
        checked(&g);
        assert_eq!(
            sources(&g),
            [
                ("Test Archer Lord".to_owned(), P1),
                ("Test Archer Lord".to_owned(), P1)
            ]
        );
        assert!(
            g.pending_triggers()
                .iter()
                .all(|t| t.info.player == Some(P2) && t.info.object.is_some())
        );
    }

    #[test] // CR 119.3, CR 119.9: "that much"
    fn bond_and_blood_see_the_amounts() {
        let mut g = game(2);
        let bond = permanent(&mut g, "Test Bond", P1);
        let blood = permanent(&mut g, "Test Blood", P1);
        for (land, spell) in [(PLAINS, RENEWAL), (MOUNTAIN, BOLT)] {
            put(&mut g, land, P1, ZoneId::Battlefield);
            put(&mut g, spell, P1, ZoneId::Hand(P1));
        }
        cast(&mut g, "Test Renewal", &[]);
        // The Renewal resolves; Bond's trigger asks its target.
        pass_until_resolved(&mut g);
        checked(&g);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        // In response, a Bolt: P2's loss triggers Blood, put above Bond's.
        cast(&mut g, "Test Bolt", &["Target P2"]);
        pass_checked(&mut g, |g| on_stack(g).len() == 2);
        let seen: Vec<(ObjectId, Option<PlayerId>, u32)> = on_stack(&g)
            .iter()
            .map(|(source, _, info)| (*source, info.player, info.amount))
            .collect();
        assert_eq!(seen, [(bond, Some(P1), 4), (blood, Some(P2), 3)]);
    }

    /// A small seeded generator (xorshift64): the same choices every run.
    struct Choices(u64);

    impl Choices {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % u64::try_from(n).unwrap_or(1)).unwrap_or(0)
        }
    }

    #[test] // decided 5: no card of the game triggers, so nothing waits
    fn nothing_triggers_without_triggered_cards() {
        let pool = e4a();
        let mut deck: Vec<DefId> = mixed(40);
        deck.extend(pool.nameable().filter(|d| {
            pool.find(*d)
                .is_some_and(|c: &CardDef| !c.front().is_land())
        }));
        let mut s = setup(vec![deck.clone(), deck], Some(P1));
        s.options.limits.max_turns = Some(16);
        let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
        let mut choices = Choices(0x2545_f491_4f6c_dd1d);
        while let Some(d) = g.pending().cloned() {
            assert!(g.pending_triggers().is_empty(), "{}", d.kind.tag());
            checked(&g);
            let option = choices.below(d.option_count());
            g.apply_option(u32::try_from(option).unwrap_or(0))
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(g.pending_triggers().is_empty());
        assert!(
            g.events()
                .iter()
                .all(|e| !matches!(e, Event::Triggered { .. }))
        );
    }

    #[test] // CR 800.4a
    fn a_departed_players_triggers_are_dropped() {
        let mut g = game(3);
        let theirs = permanent(&mut g, "Test Martyr", P2);
        let other = permanent(&mut g, "Test Martyr", P3);
        kill(&mut g, theirs);
        kill(&mut g, other);
        assert_eq!(
            sources(&g),
            [
                ("Test Martyr".to_owned(), P2),
                ("Test Martyr".to_owned(), P3)
            ]
        );
        g.players_lose(&[(P2, LossReason::Conceded)]);
        assert_eq!(sources(&g), [("Test Martyr".to_owned(), P3)]);
        // Settled, only P3's goes on the stack.
        settle(&mut g);
        assert_eq!(
            on_stack(&g)
                .iter()
                .map(|(source, controller, _)| (*source, *controller))
                .collect::<Vec<_>>(),
            [(other, P3)]
        );
    }

    #[test] // CR 603.2, CR 603.6a, decided 5: a simulation logs nothing
    fn triggers_are_found_with_logging_off() {
        let mut g = game(2).fork();
        assert!(g.events().is_empty() && !g.runtime().options().log_events);
        let herald = put(&mut g, def_e4b("Test Herald"), P1, ZoneId::Hand(P1));
        let entered = g
            .move_object(MoveRequest::new(herald, ZoneId::Battlefield).controller(P1))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let [t] = g.pending_triggers() else {
            panic!("{:?}", g.pending_triggers());
        };
        assert_eq!((t.source, t.controller), (entered, P1));
        settle(&mut g);
        assert!(g.pending_triggers().is_empty());
        let [(source, controller, _)] = on_stack(&g)[..] else {
            panic!("{:?}", on_stack(&g));
        };
        assert_eq!((source, controller), (entered, P1));
        assert!(g.events().is_empty());
        checked(&g);
    }

    /// P1's first main phase in an E4d game of two decks of Plains.
    fn game_d() -> Game {
        main_phase_in(e4d(), 2, vec![PLAINS; 20])
    }

    fn permanent_d(g: &mut Game, name: &str, owner: PlayerId) -> ObjectId {
        put(g, def_e4d(name), owner, ZoneId::Battlefield)
    }

    #[test] // CR 603.10a, CR 613.1f: what it last was has no abilities
    fn a_humbled_martyr_dying_draws_nothing() {
        let mut g = game_d();
        permanent_d(&mut g, "Test Humbler", P1);
        let martyr = permanent_d(&mut g, "Test Martyr", P1);
        kill(&mut g, martyr);
        assert!(
            g.pending_triggers().is_empty(),
            "{:?}",
            g.pending_triggers()
        );
        settle(&mut g);
        assert!(on_stack(&g).is_empty());
    }

    #[test] // CR 603.10a, CR 700.4: what it last was is a creature
    fn an_animated_enchantment_dying_triggers_the_mourner() {
        let mut g = game_d();
        permanent_d(&mut g, "Test Opal", P1);
        let mourner = permanent_d(&mut g, "Test Mourner", P1);
        let anthem = permanent_d(&mut g, "Test Anthem", P1);
        kill(&mut g, anthem);
        let [t] = g.pending_triggers() else {
            panic!("{:?}", g.pending_triggers());
        };
        assert_eq!((t.source, t.controller), (mourner, P1));
        assert_eq!(t.info.object, Some(anthem));
    }

    #[test] // CR 603.10a, CR 707.2: a copy has the abilities it copies
    fn a_token_copy_of_the_martyr_dying_draws() {
        let mut g = game_d();
        let martyr = permanent_d(&mut g, "Test Martyr", P1);
        let token = g
            .create_token_copy(martyr, P1, &CopyExcept::default(), DefId(0), 0)
            .unwrap_or_else(|| panic!("no token copy"));
        kill(&mut g, token);
        let [t] = g.pending_triggers() else {
            panic!("{:?}", g.pending_triggers());
        };
        assert_eq!((t.source, t.controller), (token, P1));
        assert_eq!(named(&g, t), "Test Martyr");
    }

    #[test] // CR 603.10a: the last known information holds what it was
    fn known_holds_what_it_was() {
        let creature = type_bit(mettle_types::CardType::Creature);
        let enchantment = type_bit(mettle_types::CardType::Enchantment);
        // A Martyr under the Humbler: a creature without abilities.
        let mut g = game_d();
        let humbler = permanent_d(&mut g, "Test Humbler", P1);
        let martyr = permanent_d(&mut g, "Test Martyr", P1);
        let k = g.known_of(martyr).unwrap_or_else(|| panic!("no known"));
        assert_eq!((k.types, k.abilities), (creature, false));
        assert_eq!(k.copiable, def_e4d("Test Martyr"));
        // The same once the Humbler is gone: it has them again.
        kill(&mut g, humbler);
        let k = g.known_of(martyr).unwrap_or_else(|| panic!("no known"));
        assert_eq!((k.types, k.abilities), (creature, true));
        // An Anthem under the Opal: an enchantment creature.
        let mut g = game_d();
        permanent_d(&mut g, "Test Opal", P1);
        let anthem = permanent_d(&mut g, "Test Anthem", P1);
        let k = g.known_of(anthem).unwrap_or_else(|| panic!("no known"));
        assert_eq!((k.types, k.abilities), (creature | enchantment, true));
        let back = Chars::looked_back(g.pool(), &k);
        assert_eq!(back.types(), creature | enchantment);
        // Mana value 3, and the Anthem pumps itself.
        assert_eq!(back.power(), Some(4));
        assert!(back.has_abilities());
    }

    /// Moves P1's Test Sentinel card `card` onto the battlefield.
    fn arrive(g: &mut Game, card: ObjectId) -> Option<ObjectId> {
        g.move_object(MoveRequest::new(card, ZoneId::Battlefield).controller(P1))
            .moved()
    }

    /// An E4e game of two in P2's first main phase, with Mountains and
    /// Plains for P2 and P1's Test Sentinel on the battlefield if `there`
    /// (else still in hand: one of the game's cards, so casts are recorded).
    fn sentinel_game(there: bool) -> (Game, Option<ObjectId>) {
        let mut g = main_phase_in(e4e(), 2, vec![PLAINS; 20]);
        let card = put(&mut g, def_e4e("Test Sentinel"), P1, ZoneId::Hand(P1));
        let id = if there {
            arrive(&mut g, card)
        } else {
            Some(card)
        };
        pass_checked(&mut g, priority_in(2, Step::PrecombatMain, P2));
        for land in [MOUNTAIN, MOUNTAIN, PLAINS, PLAINS, PLAINS] {
            put(&mut g, land, P2, ZoneId::Battlefield);
        }
        for _ in 0..2 {
            put(&mut g, BOLT, P2, ZoneId::Hand(P2));
        }
        settle(&mut g);
        (g, id)
    }

    /// Option 0 (pass, don't pay) until the stack is empty.
    fn resolve_stack(g: &mut Game) {
        pass_checked(g, |g| {
            g.state().stack().is_empty() && g.pending().is_some_and(|d| d.kind.tag() == "Priority")
        });
    }

    fn triggered_from(g: &Game, id: Option<ObjectId>) -> usize {
        g.events()
            .iter()
            .filter(|e| matches!(e, Event::Triggered { source, .. } if Some(*source) == id))
            .count()
    }

    #[test] // CR 603.2
    fn the_sentinel_triggers_on_each_opponents_first_noncreature_spell() {
        // The first one triggers, the second doesn't.
        let (mut g, id) = sentinel_game(true);
        cast(&mut g, "Test Bolt", &["Target P1"]);
        assert_eq!(triggered_from(&g, id), 1);
        resolve_stack(&mut g);
        cast(&mut g, "Test Bolt", &["Target P1"]);
        assert_eq!(triggered_from(&g, id), 1);
        // A creature spell doesn't count: the Bolt after it is the first.
        let (mut g, id) = sentinel_game(true);
        put(&mut g, WALL, P2, ZoneId::Hand(P2));
        settle(&mut g);
        cast(&mut g, "Test Wall", &[]);
        assert_eq!(triggered_from(&g, id), 0);
        resolve_stack(&mut g);
        cast(&mut g, "Test Bolt", &["Target P1"]);
        assert_eq!(triggered_from(&g, id), 1);
        // A spell cast before the Sentinel was there counts too.
        let (mut g, card) = sentinel_game(false);
        cast(&mut g, "Test Bolt", &["Target P1"]);
        resolve_stack(&mut g);
        let card = card.unwrap_or_else(|| panic!("no card"));
        let id = arrive(&mut g, card);
        settle(&mut g);
        cast(&mut g, "Test Bolt", &["Target P1"]);
        assert_eq!(triggered_from(&g, id), 0);
        // Its controller's own spell doesn't trigger it.
        let mut g = main_phase_in(e4e(), 2, vec![PLAINS; 20]);
        let id = Some(put(
            &mut g,
            def_e4e("Test Sentinel"),
            P1,
            ZoneId::Battlefield,
        ));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        settle(&mut g);
        cast(&mut g, "Test Bolt", &["Target P2"]);
        assert_eq!(triggered_from(&g, id), 0);
    }

    #[test] // decided 9: nothing is recorded in a game that can't trigger
    fn cast_records_need_triggered_abilities() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        assert_eq!(g.runtime().cards().trigger_kinds(), TriggerKinds::default());
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Bolt", &["Target P2"]);
        assert!(g.state().turn().casts().is_empty());
    }

    #[test] // decided 9: a delayed trigger alone records nothing
    fn cast_records_need_a_printed_triggered_ability() {
        // Test Pact makes a delayed triggered ability and prints none.
        let mut g = main_phase_in(e4b(), 2, vec![PLAINS; 20]);
        put(&mut g, def_e4b("Test Pact"), P1, ZoneId::Hand(P1));
        settle(&mut g);
        assert_ne!(g.runtime().cards().trigger_kinds(), TriggerKinds::default());
        choose(&mut g, "Cast Test Pact");
        // Its {0} is still paid (CR 601.2h).
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(g.state().stack().len(), 1);
        assert!(g.state().turn().casts().is_empty());
    }

    #[test] // CR 707.10, CR 707.12
    fn a_copy_cast_is_recorded_and_a_spell_copy_is_not() {
        // The Scepter casts a copy of its imprinted Bolt: a cast.
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, def_e4e("Test Scepter"), P1, ZoneId::Hand(P1));
        for _ in 0..4 {
            put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        }
        settle(&mut g);
        cast(&mut g, "Test Scepter", &[]);
        pass_until_resolved(&mut g);
        choose(&mut g, "Yes");
        let label = g
            .option_labels()
            .into_iter()
            .find(|l| l.starts_with("Activate Test Scepter"))
            .unwrap_or_else(|| panic!("{:?}", g.option_labels()));
        choose(&mut g, &label);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        choose(&mut g, "Yes");
        choose(&mut g, "Yes");
        choose(&mut g, "Target P2");
        assert_eq!(
            g.state().turn().casts(),
            [(P1, def_e4e("Test Scepter")), (P1, BOLT)]
        );
        // Echo Mage copies a Bolt: the copy isn't cast.
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, def_e4d("Test Echo Mage"), P1, ZoneId::Hand(P1));
        for _ in 0..4 {
            put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        }
        settle(&mut g);
        cast(&mut g, "Test Bolt", &["Target P2"]);
        cast(&mut g, "Test Echo Mage", &[]);
        pass_until(&mut g, |g| {
            g.pending().is_some_and(|d| d.kind.tag() == "ChooseTarget")
        });
        choose(&mut g, "Target Test Bolt");
        pass_until(&mut g, |g| {
            g.pending().is_some_and(|d| d.kind.tag() == "ChangeTarget")
        });
        choose(&mut g, "Keep target P2");
        assert_eq!(g.state().stack().len(), 2);
        assert_eq!(
            g.state().turn().casts(),
            [(P1, BOLT), (P1, def_e4d("Test Echo Mage"))]
        );
    }

    #[test] // CR 603.2e, decided 9 of plan E4g: "this" alone
    fn becomes_tapped_triggers_only_for_its_source() {
        let mut g = main_phase_in(e4g(), 2, vec![PLAINS; 20]);
        let brass = put(&mut g, def_e4g("Test Brass"), P1, ZoneId::Battlefield);
        let other = put(&mut g, def_e4g("Test Brass"), P1, ZoneId::Battlefield);
        let wastes = put(&mut g, WASTES, P1, ZoneId::Battlefield);
        // Taps `id` for `bag` with its first mana ability (CR 605.3b).
        let tap = |g: &mut Game, id: ObjectId, bag: [u8; 6]| {
            let c = g.chars(id).unwrap_or_else(|| panic!("no {id}"));
            let slot = c
                .mana_abilities()
                .next()
                .map(|m| m.slot)
                .unwrap_or_else(|| panic!("no mana ability"));
            let ability = c.ability(slot);
            g.activate_mana(id, ability, Some(bag));
            run_pushed(g);
        };
        // A permanent without the trigger becomes tapped: nothing.
        tap(&mut g, wastes, [0, 0, 0, 0, 0, 1]);
        assert!(g.pending_triggers().is_empty());
        // The second Brass: its own trigger only, which sees it and no
        // player (the old engine's `seen(Some(object), None)`).
        tap(&mut g, other, [0, 0, 0, 1, 0, 0]);
        let [t] = g.pending_triggers() else {
            panic!("{:?}", g.pending_triggers());
        };
        assert_eq!(
            (t.source, t.ability.slot, t.controller),
            (other, AbilitySlot::Printed(0), P1)
        );
        assert_eq!((t.info.object, t.info.player), (Some(other), None));
        assert!(g.state().object(brass).is_some_and(|o| !o.tapped()));
        settle(&mut g);
        assert_eq!(on_stack(&g).len(), 1);
    }
}
