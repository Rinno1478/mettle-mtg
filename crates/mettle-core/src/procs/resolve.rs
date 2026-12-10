//! Resolving the top item of the stack (CR 608) and E2's four spell effects
//! (G5, G6), read from the effect tree. Task 3 replaces them with the
//! effect task.

use smallvec::SmallVec;

use crate::card::effect::{Eff, ObjRef, ObjSet, PlayerSel, Qty, Recipient};
use crate::events::Event;
use crate::game::Game;
use crate::procs::MoveRequest;
use crate::state::{Target, ZoneId};

impl Game {
    /// G5: the top item of the stack resolves (CR 608).
    pub(crate) fn resolve_top(&mut self) {
        // CR 117.3b: the active player receives priority after it resolves.
        self.state_mut().turn_mut().set_priority(None);
        let Some(item) = self.state().stack_top().cloned() else {
            return;
        };
        let spell = item.object();
        let you = item.controller();
        // An item goes with its object (Q50), so the object is there. If a
        // part of the game broke that, drop the item: nothing resolves.
        let Some((card, owner)) = self.state().object(spell).map(|o| (o.card(), o.owner())) else {
            self.state_mut().forget_stack_item(spell);
            return;
        };
        let (permanent, def) = match self.chars(spell) {
            Some(c) => (c.is_permanent(), c.spell().cloned()),
            None => (false, None),
        };
        // CR 608.2b: each target is checked again by the one judge.
        let legal = |g: &Game, target: Target, slot: u8| {
            def.as_ref()
                .and_then(|d| d.targets.get(usize::from(slot)))
                .is_some_and(|spec| g.target_ok(spec, target, you))
        };
        let chosen = item.cast().targets().iter().zip(item.cast().slots());
        let still_legal: SmallVec<[(Target, u8); 1]> = chosen
            .filter(|&(&t, &slot)| legal(self, t, slot))
            .map(|(&t, &slot)| (t, slot))
            .collect();
        if !item.cast().targets().is_empty() && still_legal.is_empty() {
            // CR 608.2b: every target is illegal; it doesn't resolve and goes
            // to its owner's graveyard.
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
            // CR 608.3a: it enters the battlefield under its controller's control.
            self.move_object(MoveRequest::new(spell, ZoneId::Battlefield).controller(you));
            return;
        }
        // CR 608.2b: an illegal target is not affected; target 0 is the only slot in E2.
        let target0 = still_legal
            .iter()
            .filter(|(_, slot)| *slot == 0)
            .map(|(t, _)| *t);
        // CR 107.1b: an amount below 0 is 0.
        let amount = |n: i64| u32::try_from(n.max(0)).unwrap_or(u32::MAX);
        // Until Task 3, E2's four shapes; any other effect does nothing.
        match def.map(|d| d.effect) {
            Some(Eff::DealDamage {
                to: Recipient::Target(0),
                amount: Qty::Fixed(n),
            }) => {
                // The source is the spell on the stack (CR 120.2).
                for t in target0 {
                    self.deal_damage(spell, t, amount(n));
                }
            }
            Some(Eff::Destroy(ObjSet::One(ObjRef::Target(0)))) => {
                for t in target0 {
                    if let Target::Object(id) = t {
                        self.destroy(id);
                    }
                }
            }
            Some(Eff::Draw {
                who: PlayerSel::You,
                amount: Qty::Fixed(n),
            }) => {
                // CR 121.2: one card at a time.
                for _ in 0..amount(n) {
                    self.draw(you);
                }
            }
            Some(Eff::GainLife {
                who: PlayerSel::You,
                amount: Qty::Fixed(n),
            }) => self.gain_life(you, amount(n)),
            _ => {}
        }
        // CR 608.2n: last, an instant or sorcery goes to its owner's graveyard.
        // (Plan E3 makes effects tasks; this then goes under them.)
        if self.state().zone_of(spell) == Some(ZoneId::Stack) {
            self.move_object(MoveRequest::new(spell, ZoneId::Graveyard(owner)));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::Task;
    use crate::events::Event;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{CastInfo, GameObject, LossReason, PlayerState, StackItem, ZoneId};
    use crate::testing::{
        BLAST, BOLT, ISLAND, MOUNTAIN, MURDER, PLAINS, RENEWAL, STUDY, SWAMP, WALL, cast, choose,
        main_phase, pass_until, pass_until_resolved, put, zone_names,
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
        g.sba();
        let at = |f: &dyn Fn(&Event) -> bool| g.events().iter().position(f);
        let died = at(
            &|e| matches!(e, Event::ZoneChange { old, to: ZoneId::Graveyard(_), .. } if *old == wall),
        );
        let lost = at(&|e| matches!(e, Event::PlayerLost { player: P2, .. }));
        assert!(died.is_some() && died < lost, "{:?}", g.events());
    }
}
