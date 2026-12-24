//! Resolving the top item of the stack (CR 608): its targets are checked
//! again (G5); a permanent spell enters the battlefield (CR 608.3a); an
//! instant or sorcery runs its effect as an effect task and then goes to its
//! owner's graveyard (H1, decided 5).

use smallvec::SmallVec;

use crate::card::AbilityRef;
use crate::card::filter::TargetSpec;
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::ObjectId;
use crate::procs::MoveRequest;
use crate::procs::effect::{EffectCtx, EffectTask};
use crate::state::{GameObject, StackItem, StackItemKind, Target, ZoneId};

impl Game {
    /// G5, H1: the top item of the stack resolves (CR 608).
    pub(crate) fn resolve_top(&mut self) {
        // CR 117.3b: the active player receives priority after it resolves.
        self.state_mut().turn_mut().set_priority(None);
        let Some(item) = self.state().stack_top().cloned() else {
            return;
        };
        if let StackItemKind::Ability { ability } | StackItemKind::Triggered { ability } =
            item.kind()
        {
            return self.resolve_ability(&item, ability);
        }
        let spell = item.object();
        let you = item.controller();
        // An item goes with its object (Q50), so the object is there. If a
        // part of the game broke that, drop the item: nothing resolves.
        let Some((card, owner)) = self.state().object(spell).map(|o| (o.card(), o.owner())) else {
            self.state_mut().forget_stack_item(spell);
            return;
        };
        // CR 608.2b: each target is checked again by the one judge; the
        // effect gets the legal ones, with their slots.
        let chosen = item.cast().targets().iter().zip(item.cast().slots());
        let (permanent, ability, legal, aura) = {
            let c = self.chars(spell);
            let def = c.and_then(|c| c.spell());
            // CR 303.4a: an Aura spell's target is what it will enchant.
            let specs = c.map(|c| c.spell_targets());
            let legal: SmallVec<[(u8, Target); 2]> = chosen
                .filter(|&(&t, &slot)| {
                    specs
                        .as_ref()
                        .and_then(|s| s.get(usize::from(slot)))
                        .is_some_and(|spec| self.target_ok(spec, t, you, card))
                })
                .map(|(&t, &slot)| (slot, t))
                .collect();
            let ability = c.and_then(|c| def.map(|d| c.ability(d.slot)));
            let aura = c.is_some_and(|c| c.enchant().is_some());
            (c.is_some_and(|c| c.is_permanent()), ability, legal, aura)
        };
        if !item.cast().targets().is_empty() && legal.is_empty() {
            // CR 608.2b, CR 608.3b: every target is illegal; it doesn't
            // resolve (an Aura spell doesn't enter) and goes to its owner's
            // graveyard.
            self.log(Event::DidNotResolve {
                object: spell,
                card,
            });
            self.move_object(MoveRequest::new(spell, ZoneId::Graveyard(owner)));
            return;
        }
        self.log(Event::Resolved {
            object: spell,
            card,
        });
        if permanent {
            // CR 608.3a: it enters the battlefield under its controller's
            // control, with the X it was cast with (CR 107.3m). If its own
            // "instead" replaces that, it stays on the stack with its item
            // while the replacement's effect runs (M3).
            let x = item.cast().x();
            let mut enter = MoveRequest::new(spell, ZoneId::Battlefield)
                .controller(you)
                .x(x);
            // CR 303.4f, CR 608.3b: an Aura spell enters attached to what it
            // targeted, which is still legal.
            if aura && let Some(&(_, Target::Object(host))) = legal.first() {
                enter = enter.host(host);
            }
            self.move_object(enter);
            return;
        }
        // Decided 5: the spell goes to the graveyard last, after its effect,
        // which goes on top.
        self.push_task(Task::FinishSpell { spell });
        if let Some(ability) = ability {
            let mut ctx = EffectCtx::new(spell, you, ability);
            ctx.targets = legal;
            // CR 107.3a: X is the value announced as it was cast.
            ctx.x = item.cast().x();
            // CR 700.2a: the modes chosen as it was cast (H1).
            ctx.modes = item.cast().modes().iter().copied().collect();
            self.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
        }
    }

    /// J11, CR 608.2: an activated or triggered ability resolves, whether or
    /// not its source is still there (CR 113.7a). Its targets are checked
    /// again against the ability's own slots (CR 608.2b): with every one
    /// illegal it does not resolve and is removed at once, unless it
    /// "still resolves". Then a triggered ability's intervening "if" is
    /// checked again (CR 603.4, decided 9): if false, the ability is removed
    /// and does nothing. Otherwise its effect runs, with what the triggered
    /// ability saw as it triggered (L7), and the ability ceases to exist last
    /// (CR 608.2n). A delayed triggered ability resolves its own way
    /// (`Game::resolve_delayed`).
    fn resolve_ability(&mut self, item: &StackItem, ability: AbilityRef) {
        if let Some(d) = item.delayed() {
            return self.resolve_delayed(item, d.clone());
        }
        let (source, you) = (item.object(), item.controller());
        let (legal, resolves_anyway) = {
            let (specs, resolves_anyway): (&[TargetSpec], bool) = match item.kind() {
                StackItemKind::Triggered { .. } => self
                    .triggered_def(ability)
                    .map_or((&[], false), |d| (&d.targets, d.resolves_anyway)),
                _ => self
                    .activated_def(ability)
                    .map_or((&[], false), |d| (&d.targets, false)),
            };
            let legal: SmallVec<[(u8, Target); 2]> = item
                .cast()
                .targets()
                .iter()
                .zip(item.cast().slots())
                .filter(|&(&t, &slot)| {
                    specs
                        .get(usize::from(slot))
                        .is_some_and(|spec| self.target_ok(spec, t, you, ability.card))
                })
                .map(|(&t, &slot)| (slot, t))
                .collect();
            (legal, resolves_anyway)
        };
        if !resolves_anyway && !item.cast().targets().is_empty() && legal.is_empty() {
            // CR 608.2b
            self.log(Event::DidNotResolve {
                object: source,
                card: ability.card,
            });
            self.finish_ability(source, ability);
            return;
        }
        let mut ctx = match item.trigger() {
            Some(info) => EffectCtx::triggered(source, you, ability, *info),
            None => EffectCtx::new(source, you, ability),
        };
        ctx.targets = legal;
        // CR 107.3a, CR 700.2a: what was announced as it was activated.
        ctx.x = item.cast().x();
        ctx.modes = item.cast().modes().iter().copied().collect();
        // CR 608.2h, CR 113.7a: a source that left is read as it last was.
        if let Some(&k) = item.source_lki() {
            ctx.lki.push((source, k));
        }
        // CR 603.4: the intervening "if" must still hold.
        let holds = item.trigger().is_none()
            || self
                .triggered_def(ability)
                .and_then(|d| d.cond.as_ref())
                .is_none_or(|c| self.condition(&ctx, c));
        if !holds {
            self.log(Event::TriggerRemoved { source, ability });
            self.finish_ability(source, ability);
            return;
        }
        self.log(Event::Resolved {
            object: source,
            card: ability.card,
        });
        self.push_task(Task::FinishAbility { source, ability });
        self.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
    }

    /// CR 608.2n: an ability leaves the stack and ceases to exist: the
    /// topmost item of the source for this ability.
    pub(crate) fn finish_ability(&mut self, source: ObjectId, ability: AbilityRef) {
        self.state_mut().remove_ability_item(source, ability);
        self.prune_links();
    }

    /// CR 608.2n: the last part of an instant or sorcery's resolution: it
    /// goes to its owner's graveyard, if it is still on the stack.
    pub(crate) fn finish_spell(&mut self, spell: ObjectId) {
        if self.state().zone_of(spell) != Some(ZoneId::Stack) {
            return;
        }
        if let Some(owner) = self.state().object(spell).map(GameObject::owner) {
            self.move_object(MoveRequest::new(spell, ZoneId::Graveyard(owner)));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::engine::Task;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{
        CastInfo, GameObject, LossReason, PendingTrigger, PlayerState, StackItem, Step,
        TriggerInfo, ZoneId,
    };
    use crate::testing::{
        BLAST, BOLT, ISLAND, MOUNTAIN, MURDER, PLAINS, RENEWAL, STUDY, SWAMP, WALL, cast, choose,
        def_e4d, def_e4e, e4e, main_phase, main_phase_in, pass_until, pass_until_resolved, put,
        zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // Q50: an item goes with its object, so one without is dropped
    fn an_item_without_its_object_is_dropped() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let ghost = ObjectId {
            index: 9999,
            generation: 0,
        };
        let item = StackItem::new(ghost, P1, CastInfo::new(ZoneId::Hand(P1), 0));
        g.state_mut().stack_part_mut().push(item);
        let logged = g.events().len();
        g.state_mut().procedure_mut().take_pending();
        g.push_task(Task::Resolve);
        g.run();
        assert!(g.state().stack().is_empty());
        assert_eq!(g.events().len(), logged);
    }

    #[test] // CR 608.2n, CR 120.3a, CR 117.3b
    fn bolt_resolves_and_goes_to_the_graveyard() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target P2"]);
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(17));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Bolt"]);
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
    }

    #[test] // CR 120.3e, CR 704.5g, CR 701.8a
    fn blast_destroys_a_wall_through_state_based_actions() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BLAST, P1, ZoneId::Hand(P1));
        for card in [MOUNTAIN, PLAINS, PLAINS] {
            put(&mut g, card, P1, ZoneId::Battlefield);
        }
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        cast(&mut g, "Test Blast", &["Target Test Wall (P2)"]);
        pass_until_resolved(&mut g);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Wall"]);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::Destroyed { object } if *object == wall))
        );
    }

    #[test] // CR 704.5g
    fn two_bolts_in_one_turn_kill_a_wall() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        for _ in 0..2 {
            put(&mut g, BOLT, P1, ZoneId::Hand(P1));
            put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        }
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target Test Wall (P2)"]);
        pass_until_resolved(&mut g);
        assert_eq!(g.state().object(wall).map(GameObject::damage), Some(3));
        cast(&mut g, "Test Bolt", &["Target Test Wall (P2)"]);
        pass_until_resolved(&mut g);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Wall"]);
    }

    #[test] // CR 514.2
    fn damage_wears_off_in_the_cleanup_step() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let wall = put(&mut g, WALL, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target Test Wall (P1)"]);
        pass_until_resolved(&mut g);
        assert_eq!(g.state().object(wall).map(GameObject::damage), Some(3));
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(g.state().object(wall).map(GameObject::damage), Some(0));
    }

    #[test] // CR 608.2b
    fn a_spell_whose_only_target_left_does_not_resolve() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        for _ in 0..6 {
            put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        }
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        // P1 keeps priority after casting (CR 117.3c) and casts the second Murder on top.
        cast(&mut g, "Test Murder", &["Target Test Wall (P2)"]);
        cast(&mut g, "Test Murder", &["Target Test Wall (P2)"]);
        pass_until_resolved(&mut g);
        assert_eq!(
            g.events()
                .iter()
                .filter(|e| matches!(e, Event::Destroyed { object } if *object == wall))
                .count(),
            1
        );
        assert_eq!(
            g.events()
                .iter()
                .filter(|e| matches!(e, Event::DidNotResolve { card: MURDER, .. }))
                .count(),
            1
        );
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Murder", "Test Murder"]
        );
    }

    #[test] // CR 608.2b, CR 800.4a
    fn a_bolt_at_a_player_who_conceded_does_not_resolve() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target P3"]);
        assert!(g.concede(P3));
        pass_until_resolved(&mut g);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::DidNotResolve { card: BOLT, .. }))
        );
        assert!(!g.events().iter().any(|e| matches!(e, Event::Damage { .. })));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Bolt"]);
    }

    #[test] // CR 405.5, CR 117.3b
    fn the_last_spell_cast_resolves_first() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        g.state_mut().player_mut(P2).add_life(-17);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, RENEWAL, P2, ZoneId::Hand(P2));
        put(&mut g, PLAINS, P2, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target P2"]);
        choose(&mut g, "Pass");
        cast(&mut g, "Test Renewal", &[]);
        pass_until_resolved(&mut g);
        let at = |f: &dyn Fn(&Event) -> bool| g.events().iter().position(f);
        let gained = at(&|e| {
            matches!(
                e,
                Event::LifeGained {
                    player: P2,
                    amount: 4
                }
            )
        });
        let lost = at(&|e| {
            matches!(
                e,
                Event::LifeLost {
                    player: P2,
                    amount: 3
                }
            )
        });
        assert!(gained.is_some() && gained < lost, "{:?}", g.events());
        assert_eq!(
            g.state().player(P2).map(|p| (p.life(), p.in_game())),
            Some((4, true))
        );
    }

    #[test] // CR 800.4a
    fn conceding_with_a_spell_on_the_stack_takes_it_off() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, RENEWAL, P2, ZoneId::Stack);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target P3"]);
        assert!(g.concede(P2));
        assert_eq!(
            g.state()
                .stack()
                .iter()
                .map(StackItem::controller)
                .collect::<Vec<_>>(),
            vec![P1]
        );
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P3).map(PlayerState::life), Some(17));
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::LifeGained { .. }))
        );
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
    }

    #[test] // CR 121.2, CR 121.4, CR 704.5b, CR 103.8a
    fn study_draws_past_an_empty_library_and_loses_at_the_next_check() {
        // Eight-card decks: seven in hand, one left in P1's library (in a
        // two-player game P1 skips the first draw, CR 103.8a).
        let mut g = main_phase(2, vec![MURDER; 8]);
        put(&mut g, STUDY, P1, ZoneId::Hand(P1));
        for card in [ISLAND, PLAINS, PLAINS] {
            put(&mut g, card, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Study", &[]);
        pass_until_resolved(&mut g);
        // The opening hand's draws are events too: count the draws after Study resolved.
        let resolved = g
            .events()
            .iter()
            .position(|e| matches!(e, Event::Resolved { card: STUDY, .. }))
            .unwrap_or_else(|| panic!("Study did not resolve: {:?}", g.events()));
        assert_eq!(
            g.events()[resolved..]
                .iter()
                .filter(|e| matches!(e, Event::Drew { player: P1, .. }))
                .count(),
            1
        );
        assert!(g.events().iter().any(|e| matches!(
            e,
            Event::PlayerLost {
                player: P1,
                reason: LossReason::DrewFromEmptyLibrary
            }
        )));
    }

    #[test] // CR 119.3, CR 608.3a
    fn renewal_gains_life_and_a_wall_becomes_a_permanent_of_its_caster() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, RENEWAL, P1, ZoneId::Hand(P1));
        put(&mut g, WALL, P1, ZoneId::Hand(P1));
        for _ in 0..3 {
            put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Renewal", &[]);
        pass_until_resolved(&mut g);
        cast(&mut g, "Test Wall", &[]);
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P1).map(PlayerState::life), Some(24));
        let wall = *g
            .state()
            .zone(ZoneId::Battlefield)
            .last()
            .unwrap_or_else(|| panic!("empty"));
        let o = g.state().object(wall).unwrap_or_else(|| panic!("gone"));
        assert_eq!(
            (o.card(), o.controller(), o.tapped(), o.damage()),
            (WALL, P1, false, 0)
        );
    }

    #[test] // CR 704.5g, CR 704.3, G7: dying creatures move before players lose
    fn state_based_actions_move_dying_creatures_before_players_lose() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        g.state_mut().add_damage(wall, 4);
        g.state_mut().player_mut(P2).add_life(-20);
        g.sba(crate::engine::SbaTask::default());
        let at = |f: &dyn Fn(&Event) -> bool| g.events().iter().position(f);
        let died = at(
            &|e| matches!(e, Event::ZoneChange { old, to: ZoneId::Graveyard(_), .. } if *old == wall),
        );
        let lost = at(&|e| matches!(e, Event::PlayerLost { player: P2, .. }));
        assert!(died.is_some() && died < lost, "{:?}", g.events());
    }

    /// P2's first main phase with a Test Sentinel of P1's (with a Test
    /// Blessing if `blessed`), P2's Bolt just cast at P1 with `mountains`
    /// Mountains, so the Sentinel's trigger is on the stack.
    fn sentinel_triggered(mountains: usize, blessed: bool) -> (Game, ObjectId) {
        let mut g = main_phase_in(e4e(), 2, vec![PLAINS; 20]);
        let sentinel = put(&mut g, def_e4e("Test Sentinel"), P1, ZoneId::Battlefield);
        if blessed {
            let card = put(&mut g, def_e4d("Test Blessing"), P1, ZoneId::Hand(P1));
            let aura = MoveRequest::new(card, ZoneId::Battlefield)
                .controller(P1)
                .host(sentinel);
            assert!(g.move_object(aura).moved().is_some());
        }
        pass_until(&mut g, |g| {
            g.state().turn().number() == 2
                && g.state().turn().step() == Step::PrecombatMain
                && g.pending().is_some_and(|d| d.player == P2)
        });
        for _ in 0..mountains {
            put(&mut g, MOUNTAIN, P2, ZoneId::Battlefield);
        }
        put(&mut g, BOLT, P2, ZoneId::Hand(P2));
        g.ask_again();
        cast(&mut g, "Test Bolt", &["Target P1"]);
        assert_eq!(g.state().stack().len(), 2);
        (g, sentinel)
    }

    fn hand(g: &Game, p: PlayerId) -> usize {
        g.state().zone(ZoneId::Hand(p)).len()
    }

    /// Passes until the trigger has left the stack or asks its payer.
    fn resolve_trigger(g: &mut Game) {
        pass_until(g, |g| {
            g.state().stack().len() < 2 || g.pending().is_some_and(|d| d.kind.tag() != "Priority")
        });
    }

    fn untapped_mountains(g: &Game) -> usize {
        g.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|&id| g.state().object(id))
            .filter(|o| o.card() == MOUNTAIN && !o.tapped())
            .count()
    }

    /// The trigger asks P2 to pay; `pay` pays `n` more Mountains, else P1
    /// draws.
    fn asked_to_pay(mut g: Game, pay: bool, n: usize) {
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.player, d.kind.tag(), d.cr.to_string()),
            (P2, "Optional", "608.2d".to_owned())
        );
        assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let (cards, untapped) = (hand(&g, P1), untapped_mountains(&g));
        choose(&mut g, if pay { "Pay" } else { "Don't pay" });
        if pay {
            assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
            pass_until(&mut g, |g| {
                g.pending().is_some_and(|d| d.kind.tag() == "Priority")
            });
            assert_eq!(untapped - untapped_mountains(&g), n);
        }
        assert_eq!(hand(&g, P1), cards + usize::from(!pay));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 118.12, CR 608.2d
    fn the_sentinel_charges_its_power() {
        for pay in [true, false] {
            let (mut g, _) = sentinel_triggered(3, false);
            resolve_trigger(&mut g);
            asked_to_pay(g, pay, 2);
        }
        // Only {1} left: not asked, P1 draws.
        let (mut g, _) = sentinel_triggered(2, false);
        let cards = hand(&g, P1);
        resolve_trigger(&mut g);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(hand(&g, P1), cards + 1);
    }

    #[test] // CR 608.2h, CR 113.7a: the 3/3 it last was
    fn a_dead_sentinel_charges_its_last_known_power() {
        let dead = |mountains| {
            let (mut g, sentinel) = sentinel_triggered(mountains, true);
            g.destroy(sentinel);
            g.ask_again();
            assert_eq!(g.state().zone_of(sentinel), None);
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
            resolve_trigger(&mut g);
            g
        };
        asked_to_pay(dead(4), true, 3);
        // {2} left is not enough for 3.
        let cards = hand(&sentinel_triggered(3, true).0, P1);
        let g = dead(3);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(untapped_mountains(&g), 2);
        assert_eq!(hand(&g, P1), cards + 1);
    }

    #[test] // CR 608.2h: one that leaves while its ability still waits
    fn a_waiting_trigger_takes_its_departed_sources_last_known_information() {
        let mut g = main_phase_in(e4e(), 2, vec![PLAINS; 20]);
        let sentinel = put(&mut g, def_e4e("Test Sentinel"), P1, ZoneId::Battlefield);
        g.state_mut().push_pending_trigger(PendingTrigger {
            source: sentinel,
            ability: AbilityRef {
                card: def_e4e("Test Sentinel"),
                face: 0,
                slot: AbilitySlot::Printed(0),
            },
            controller: P1,
            info: TriggerInfo::default(),
            delayed: None,
            source_lki: None,
        });
        g.destroy(sentinel);
        let waiting = g.state().pending_triggers()[0].source_lki.as_deref();
        assert_eq!(waiting.map(|k| k.power), Some(2));
        g.ask_again();
        let item = g.state().stack_item(sentinel);
        assert_eq!(
            item.and_then(StackItem::source_lki).map(|k| k.power),
            Some(2)
        );
    }
}
