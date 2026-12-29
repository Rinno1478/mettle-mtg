//! Putting the pending triggered abilities on the stack (CR 603.3b): each
//! time a player would receive priority, after state-based actions
//! (CR 117.5), the active player puts all of theirs on the stack in the
//! order they choose, then each other player in turn order (CR 101.4).
//! A player is asked the order while two or more of theirs wait; the last
//! one goes on without asking (L4). An ability with a target slot that
//! has no legal target is removed instead (CR 603.3d, L5), and a modal one
//! with too few modes that can be chosen (CR 700.2b, decided 10 of plan
//! E4h); the others choose their modes and targets through the casting
//! procedure's mode and target stages.
//! Once a round has started, state-based actions are performed again and
//! another round looks for what triggered meanwhile (decided 8).

use smallvec::SmallVec;

use crate::card::effect::Eff;
use crate::cr;
use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::{CastStage, CastTask, PutTriggersTask, SbaTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::ids::PlayerId;
use crate::state::{StackItem, ZoneId};

impl Game {
    /// One step of a round (L4): the next player's triggered abilities, in
    /// APNAP order. A round that has not started and finds nothing waiting
    /// ends at once, pushing nothing.
    pub(crate) fn put_triggers_step(&mut self, mut t: PutTriggersTask) {
        if !t.started {
            // CR 800.4d: an ability whose controller left the game isn't put
            // on the stack (L4). Leaving dropped them already (CR 800.4a,
            // invariant 12), so this finds none; it keeps a round from
            // waiting on a player who is not in it.
            let gone: SmallVec<[PlayerId; 8]> =
                self.state().seats().filter(|p| !self.in_game(*p)).collect();
            for p in gone {
                self.state_mut().forget_abilities_of(p);
            }
            if self.state().pending_triggers().is_empty() {
                return;
            }
            // CR 101.4: the active player first, then the others in turn
            // order.
            t.started = true;
            t.order = self.turn_order_from(self.state().turn().active());
            t.next = 0;
        }
        while let Some(&p) = t.order.get(t.next) {
            // Found again at each step: a concession may have dropped some.
            let mine = self.pending_of(p);
            match mine.as_slice() {
                [] => t.next += 1,
                // The only one goes on without a decision (L4).
                &[only] => {
                    self.push_task(Task::PutTriggers(t));
                    return self.put_trigger(only);
                }
                _ => {
                    let triggers = mine
                        .iter()
                        .map(|&i| {
                            let w = &self.state().pending_triggers()[i];
                            (w.source, w.ability)
                        })
                        .collect();
                    return self.decide(
                        p,
                        DecisionKind::OrderTriggers { triggers },
                        cr::ORDER_TRIGGERS,
                        Task::PutTriggers(t),
                    );
                }
            }
        }
        // CR 603.3b, CR 117.5: the round is over. State-based actions are
        // performed again, then another round puts what triggered since
        // (decided 8); after a concession during the round, too.
        self.push_task(Task::PutTriggers(PutTriggersTask::default()));
        self.push_task(Task::Sba(SbaTask::default()));
    }

    /// The player's choice of the ability that goes on the stack next: the
    /// first chosen ends up lowest (CR 603.3b).
    pub(crate) fn put_triggers_answer(
        &mut self,
        t: PutTriggersTask,
        decision: &PendingDecision,
        option: usize,
    ) {
        let p = t.order.get(t.next).copied();
        let mine = p.map_or_else(Vec::new, |p| self.pending_of(p));
        debug_assert!(
            matches!(&decision.kind, DecisionKind::OrderTriggers { triggers } if triggers.len() == mine.len()),
            "the order is asked of the player whose triggers go on"
        );
        self.push_task(Task::PutTriggers(t));
        if let Some(&i) = mine.get(option) {
            self.put_trigger(i);
        }
    }

    /// The indices of the pending triggered abilities `p` controls, in the
    /// order they triggered.
    fn pending_of(&self, p: PlayerId) -> Vec<usize> {
        self.state()
            .pending_triggers()
            .iter()
            .enumerate()
            .filter(|(_, w)| w.controller == p)
            .map(|(i, _)| i)
            .collect()
    }

    /// L5: the `i`-th pending triggered ability leaves the queue. A delayed
    /// one goes on top of the stack as it is (L8). If one of the others'
    /// target slots can't be satisfied, it is removed (CR 603.3d); a modal
    /// one is removed if fewer of its modes can be chosen than it needs,
    /// and at least one (CR 700.2b, decided 10 of plan E4h). Otherwise it
    /// goes on top of the stack, and its modes (CR 700.2b) and targets are
    /// chosen (CR 603.3d, CR 601.2c), with no cost to pay.
    fn put_trigger(&mut self, i: usize) {
        let Some(w) = self.state_mut().take_pending_trigger(i) else {
            return;
        };
        // Where the source was as its ability went on: a dies trigger's
        // source is gone (CR 603.10a), so the battlefield it left.
        let from = self
            .state()
            .zone_of(w.source)
            .unwrap_or(ZoneId::Battlefield);
        // L5, L14 (15): a delayed triggered ability has no target or mode
        // to choose; it goes on the stack as it is, with no event.
        if let Some(d) = w.delayed {
            let mut item = StackItem::new_delayed(from, w.info, d);
            if let Some(k) = w.source_lki {
                item.set_source_lki(*k);
            }
            return self.state_mut().push_ability_item(item);
        }
        let Some(def) = self.triggered_def(w.ability) else {
            debug_assert!(false, "a pending trigger names a triggered ability");
            return;
        };
        // CR 700.2b: a modal one needs as many modes whose target slots can
        // be satisfied as it chooses at least, and one; the slots of the
        // modes not chosen need nothing (the old engine's `put_trigger`).
        let modal_min = match def.effect {
            Eff::Modal { min, .. } => Some(min),
            _ => None,
        };
        let satisfiable = match modal_min {
            Some(min) => {
                let usable = self.usable_modes(
                    &def.targets,
                    &def.mode_masks,
                    w.controller,
                    None,
                    w.ability.card,
                );
                usable.len() >= usize::from(min.max(1))
            }
            None => def
                .targets
                .iter()
                .all(|spec| self.slot_ok(spec, w.controller, None, w.ability.card)),
        };
        if !satisfiable {
            return self.log(Event::TriggerRemoved {
                source: w.source,
                ability: w.ability,
            });
        }
        let mut item = StackItem::new_triggered(w.source, w.controller, w.ability, from, w.info);
        if let Some(k) = w.source_lki {
            item.set_source_lki(*k);
        }
        self.state_mut().push_ability_item(item);
        let stage = if modal_min.is_some() {
            CastStage::Modes
        } else {
            CastStage::Targets { slot: 0 }
        };
        self.push_task(Task::Cast(CastTask {
            spell: w.source,
            caster: w.controller,
            stage,
        }));
    }
}

#[cfg(test)]
mod tests {
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::decision::DecisionKind;
    use crate::engine::{PutTriggersTask, Task};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{PlayerState, StackItem, StackItemKind, Step, Target, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, PLAINS, RENEWAL, cast, choose, def_e4b, e4b, main_phase_in, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);
    const P4: PlayerId = PlayerId(3);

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

    /// Passes until the stack is empty, checking every decision.
    fn resolve_all(g: &mut Game) {
        pass_checked(g, |g| g.state().stack().is_empty());
    }

    /// The pending decision's player and tag.
    fn asked(g: &Game) -> Option<(PlayerId, &'static str)> {
        g.pending().map(|d| (d.player, d.kind.tag()))
    }

    /// The permanent named `name` of `owner`'s, on the battlefield, put there
    /// without entering (no event).
    fn permanent(g: &mut Game, name: &str, owner: PlayerId) -> ObjectId {
        put(g, def_e4b(name), owner, ZoneId::Battlefield)
    }

    /// `name` enters the battlefield from `p`'s hand under `p`'s control
    /// (CR 603.6a), then the pending decision is asked again.
    fn enter(g: &mut Game, name: &str, p: PlayerId) -> ObjectId {
        let card = put(g, def_e4b(name), p, ZoneId::Hand(p));
        let id = g
            .move_object(MoveRequest::new(card, ZoneId::Battlefield).controller(p))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.ask_again();
        id
    }

    /// Destroys `id` (CR 701.8a): it dies (CR 700.4); then the pending
    /// decision is asked again.
    fn kill(g: &mut Game, id: ObjectId) {
        g.destroy(id);
        g.ask_again();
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

    fn life(g: &Game, p: PlayerId) -> i64 {
        g.state().player(p).map_or(0, PlayerState::life)
    }

    fn hand(g: &Game, p: PlayerId) -> usize {
        g.state().zone(ZoneId::Hand(p)).len()
    }

    #[test] // CR 603.3b, CR 603.3d, CR 601.2c, L4, L5
    fn a_single_trigger_goes_on_the_stack_without_an_order_decision() {
        let mut g = game(2);
        let herald = enter(&mut g, "Test Herald", P1);
        // One trigger: no order to choose; its only target is still asked.
        assert_eq!(asked(&g), Some((P1, "ChooseTarget")));
        assert_eq!(g.option_labels(), ["Target P2"]);
        checked(&g);
        choose(&mut g, "Target P2");
        assert_eq!(stack(&g), [(herald, P1, triggered("Test Herald"))]);
        assert_eq!(g.state().stack()[0].cast().targets(), [Target::Player(P2)]);
        assert_eq!(asked(&g), Some((P1, "Priority")));
        // Neither cast nor activated (L5).
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::SpellCast { .. } | Event::AbilityActivated { .. }))
        );
        // The view shows the triggered ability by its source.
        let shown = g.view(P2).snapshot().stack;
        assert_eq!(
            shown
                .iter()
                .map(|s| (s.name.as_str(), s.kind))
                .collect::<Vec<_>>(),
            [("Test Herald", triggered("Test Herald"))]
        );
        resolve_all(&mut g);
        assert_eq!((life(&g, P1), life(&g, P2)), (20, 18));
    }

    #[test] // CR 603.3b
    fn two_triggers_of_one_player_ask_the_order() {
        let mut g = game(2);
        let first = permanent(&mut g, "Test Mourner", P1);
        let second = permanent(&mut g, "Test Mourner", P1);
        let bear = permanent(&mut g, "Test Bear", P1);
        kill(&mut g, bear);
        assert_eq!(asked(&g), Some((P1, "OrderTriggers")));
        assert_eq!(
            g.option_labels(),
            ["Put Test Mourner ability 1 on the stack"; 2]
        );
        let mourner = ability("Test Mourner", 0);
        assert_eq!(
            g.pending().map(|d| d.kind.clone()),
            Some(DecisionKind::OrderTriggers {
                triggers: vec![(first, mourner), (second, mourner)]
            })
        );
        checked(&g);
        // The second goes on first, so it is lowest; the last is not asked.
        g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            stack(&g),
            [
                (second, P1, triggered("Test Mourner")),
                (first, P1, triggered("Test Mourner"))
            ]
        );
        assert_eq!(asked(&g), Some((P1, "Priority")));
        resolve_all(&mut g);
        assert_eq!(life(&g, P1), 22);
    }

    #[test] // CR 603.3b, CR 101.4
    fn triggers_go_on_in_apnap_order() {
        let mut g = game(2);
        pass_checked(&mut g, |g| {
            g.state().turn().number() == 2
                && g.state().turn().step() == Step::PrecombatMain
                && asked(g) == Some((P2, "Priority"))
        });
        // Found in battlefield order: P1's first (decided 6).
        let mine = permanent(&mut g, "Test Mourner", P1);
        let theirs = permanent(&mut g, "Test Mourner", P2);
        let bear = permanent(&mut g, "Test Bear", P1);
        kill(&mut g, bear);
        // P2 is active: theirs goes on first, mine on top.
        assert_eq!(
            stack(&g),
            [
                (theirs, P2, triggered("Test Mourner")),
                (mine, P1, triggered("Test Mourner"))
            ]
        );
        assert_eq!(asked(&g), Some((P2, "Priority")));
        checked(&g);
    }

    #[test] // CR 603.3d, L5
    fn a_trigger_with_no_legal_target_is_removed() {
        let mut g = game(2);
        let from = g.events().len();
        let breaker = enter(&mut g, "Test Breaker", P1);
        assert_eq!(asked(&g), Some((P1, "Priority")));
        assert!(g.state().stack().is_empty());
        assert!(g.events()[from..].contains(&Event::TriggerRemoved {
            source: breaker,
            ability: ability("Test Breaker", 0),
        }));
        checked(&g);
    }

    #[test] // CR 608.2b
    fn a_trigger_whose_target_left_does_not_resolve() {
        let mut g = game(2);
        for _ in 0..2 {
            put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        }
        put(&mut g, def_e4b("Test Treasure Maker"), P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Treasure Maker", &[]);
        resolve_all(&mut g);
        let treasures = g.state().zone(ZoneId::Battlefield)[2..].to_vec();
        assert_eq!(
            zone_names(&g, ZoneId::Battlefield)[2..],
            ["Treasure", "Treasure"]
        );
        let breaker = enter(&mut g, "Test Breaker", P1);
        assert_eq!(
            g.option_labels(),
            ["Target Treasure (P1)", "Target Treasure (P1)"]
        );
        checked(&g);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            g.state().stack()[0].cast().targets(),
            [Target::Object(treasures[0])]
        );
        // The targeted Treasure pays for its own ability (CR 111.10a).
        choose(&mut g, "Activate Treasure for mana");
        choose(&mut g, "Add {R}");
        assert!(g.state().object(treasures[0]).is_none());
        let from = g.events().len();
        resolve_all(&mut g);
        assert!(g.events()[from..].contains(&Event::DidNotResolve {
            object: breaker,
            card: def_e4b("Test Breaker"),
        }));
        assert_eq!(g.state().zone_of(treasures[1]), Some(ZoneId::Battlefield));
    }

    #[test] // CR 603.4, decided 9
    fn tactician_checks_its_condition_again() {
        let mut g = game(2);
        let tactician = permanent(&mut g, "Test Tactician", P1);
        let bear = permanent(&mut g, "Test Bear", P1);
        permanent(&mut g, "Test Bear", P1);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        // P1's next upkeep: two creatures, so it triggers and goes on the
        // stack before P1 has priority.
        pass_checked(&mut g, |g| {
            g.state().turn().number() == 3 && asked(g) == Some((P1, "Priority"))
        });
        assert_eq!(g.state().turn().step(), Step::Upkeep);
        assert_eq!(stack(&g), [(tactician, P1, triggered("Test Tactician"))]);
        // In response, a Bear dies: one creature is left as it resolves.
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Bolt", &["Target Test Bear (P1)"]);
        assert_eq!(
            g.state().stack()[1].cast().targets(),
            [Target::Object(bear)]
        );
        let cards = hand(&g, P1);
        let from = g.events().len();
        resolve_all(&mut g);
        assert_eq!(g.state().turn().step(), Step::Upkeep);
        // The Bolt is put into the graveyard as it finishes resolving
        // (CR 608.2n), the Bear by state-based actions after (CR 704.5g).
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Bolt", "Test Bear"]
        );
        // Removed, it does nothing (CR 603.4): no card drawn.
        assert_eq!(hand(&g, P1), cards);
        let events = &g.events()[from..];
        assert!(events.contains(&Event::TriggerRemoved {
            source: tactician,
            ability: ability("Test Tactician", 0),
        }));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::Resolved { object, .. } if *object == tactician))
        );
    }

    #[test] // CR 113.7a, CR 603.10a
    fn martyr_draws_after_it_dies() {
        let mut g = game(2);
        let martyr = permanent(&mut g, "Test Martyr", P1);
        kill(&mut g, martyr);
        assert_eq!(stack(&g), [(martyr, P1, triggered("Test Martyr"))]);
        assert!(g.state().object(martyr).is_none());
        let cards = hand(&g, P1);
        resolve_all(&mut g);
        assert_eq!(hand(&g, P1), cards + 1);
        assert!(g.events().contains(&Event::Resolved {
            object: martyr,
            card: def_e4b("Test Martyr"),
        }));
    }

    #[test] // CR 119.3, CR 603.3d, CR 601.2c
    fn bond_targets_an_opponent_and_drains_the_amount() {
        let mut g = game(3);
        let bond = permanent(&mut g, "Test Bond", P1);
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        put(&mut g, RENEWAL, P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Renewal", &[]);
        pass_checked(&mut g, |g| asked(g) == Some((P1, "ChooseTarget")));
        assert_eq!(g.option_labels(), ["Target P2", "Target P3"]);
        choose(&mut g, "Target P3");
        assert_eq!(stack(&g), [(bond, P1, triggered("Test Bond"))]);
        resolve_all(&mut g);
        assert_eq!((life(&g, P1), life(&g, P2), life(&g, P3)), (24, 20, 16));
    }

    #[test] // CR 603.3b, CR 117.5, decided 8
    fn sba_runs_again_after_triggers_are_put() {
        let mut g = game(2);
        let bear = permanent(&mut g, "Test Bear", P1);
        enter(&mut g, "Test Herald", P1);
        assert_eq!(asked(&g), Some((P1, "ChooseTarget")));
        // Under the target choice: the round of putting, then priority.
        let tasks = g.state_mut().procedure_mut().tasks().to_vec();
        let [
            ..,
            Task::Priority { checked: true },
            Task::PutTriggers(round),
            Task::Cast(_),
        ] = tasks.as_slice()
        else {
            panic!("{tasks:?}");
        };
        assert_eq!(
            *round,
            PutTriggersTask {
                started: true,
                order: [P1, P2].into_iter().collect(),
                next: 0,
            }
        );
        // The Bear gets lethal damage while the trigger is being put: it
        // dies before P1 has priority, so state-based actions ran after.
        g.state_mut().add_damage(bear, 2);
        choose(&mut g, "Target P2");
        assert_eq!(asked(&g), Some((P1, "Priority")));
        assert_eq!(g.state().zone_of(bear), None);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Bear"]);
        checked(&g);
    }

    #[test] // CR 800.4a, CR 603.3b, CR 117.5
    fn a_concession_during_ordering_drops_only_that_players_triggers() {
        let mut g = game(4);
        let theirs = [
            permanent(&mut g, "Test Mourner", P2),
            permanent(&mut g, "Test Mourner", P2),
        ];
        let others = [
            permanent(&mut g, "Test Mourner", P3),
            permanent(&mut g, "Test Mourner", P3),
        ];
        let bear = permanent(&mut g, "Test Bear", P1);
        kill(&mut g, bear);
        assert_eq!(asked(&g), Some((P2, "OrderTriggers")));
        assert_eq!(
            g.pending().map(|d| d.kind.clone()),
            Some(DecisionKind::OrderTriggers {
                triggers: theirs
                    .iter()
                    .map(|&s| (s, ability("Test Mourner", 0)))
                    .collect()
            })
        );
        checked(&g);
        // P4 has lost all their life, which only state-based actions see.
        g.state_mut().player_mut(P4).add_life(-20);
        assert!(g.concede(P2));
        assert_eq!(asked(&g), Some((P3, "OrderTriggers")));
        assert_eq!(
            g.pending().map(|d| d.kind.clone()),
            Some(DecisionKind::OrderTriggers {
                triggers: others
                    .iter()
                    .map(|&s| (s, ability("Test Mourner", 0)))
                    .collect()
            })
        );
        checked(&g);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            stack(&g),
            [
                (others[0], P3, triggered("Test Mourner")),
                (others[1], P3, triggered("Test Mourner"))
            ]
        );
        // State-based actions ran before priority: P4 lost (CR 704.5a).
        assert_eq!(asked(&g), Some((P1, "Priority")));
        assert!(!g.state().player(P4).is_some_and(PlayerState::in_game));
        checked(&g);
    }

    #[test] // CR 800.4a
    fn a_concession_while_choosing_a_triggers_target_removes_it() {
        let mut g = game(3);
        enter(&mut g, "Test Herald", P2);
        assert_eq!(asked(&g), Some((P2, "ChooseTarget")));
        assert_eq!(g.option_labels(), ["Target P1", "Target P3"]);
        assert_eq!(g.state().stack().len(), 1);
        checked(&g);
        assert!(g.concede(P2));
        assert!(g.state().stack().is_empty());
        assert_eq!(asked(&g), Some((P1, "Priority")));
        checked(&g);
        resolve_all(&mut g);
        assert_eq!((life(&g, P1), life(&g, P3)), (20, 20));
    }

    /// The rewind of a trigger whose target slot lost its last candidate
    /// (`rewind_cast`'s triggered arm): another player concedes, taking the
    /// only artifact with them, while the controller chooses the target.
    #[test] // CR 603.3d, CR 800.4a, CR 601.2c
    fn a_trigger_whose_only_candidate_leaves_with_another_player_is_removed() {
        let mut g = game(3);
        let rock = permanent(&mut g, "Test Rock", P2);
        let breaker = enter(&mut g, "Test Breaker", P1);
        assert_eq!(asked(&g), Some((P1, "ChooseTarget")));
        assert_eq!(g.option_labels(), ["Target Test Rock (P2)"]);
        assert_eq!(stack(&g), [(breaker, P1, triggered("Test Breaker"))]);
        checked(&g);
        let from = g.events().len();
        assert!(g.concede(P2));
        assert!(g.state().object(rock).is_none());
        // The slot has no candidate left: the ability is removed (CR 603.3d),
        // not left on the stack with no target (the old engine, KD-10), and
        // no cast is rewound.
        assert!(g.state().stack().is_empty());
        let events = &g.events()[from..];
        assert!(events.contains(&Event::TriggerRemoved {
            source: breaker,
            ability: ability("Test Breaker", 0),
        }));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::CastRewound { .. } | Event::BecameTarget { .. }))
        );
        assert_eq!(asked(&g), Some((P1, "Priority")));
        checked(&g);
        // P3 stays, untouched.
        assert_eq!(life(&g, P3), 20);
    }

    #[test] // CR 800.4d
    fn a_trigger_of_a_player_who_left_is_not_put() {
        use crate::state::{PendingTrigger, TriggerInfo};
        let mut g = game(3);
        let martyr = permanent(&mut g, "Test Martyr", P2);
        assert!(g.concede(P2));
        // Leaving drops what they control (CR 800.4a); one pushed by hand
        // after that is not put on the stack either.
        g.state_mut().push_pending_trigger(PendingTrigger {
            source: martyr,
            ability: ability("Test Martyr", 0),
            controller: P2,
            info: TriggerInfo::default(),
            delayed: None,
            source_lki: None,
        });
        g.ask_again();
        assert!(g.state().pending_triggers().is_empty());
        assert!(g.state().stack().is_empty());
        assert_eq!(asked(&g), Some((P1, "Priority")));
        checked(&g);
    }

    #[test] // Q48: asking again changes nothing
    fn every_trigger_decision_can_be_asked_again() {
        let mut g = game(2);
        for _ in 0..2 {
            permanent(&mut g, "Test Mourner", P1);
        }
        let bear = permanent(&mut g, "Test Bear", P1);
        kill(&mut g, bear);
        assert_eq!(asked(&g), Some((P1, "OrderTriggers")));
        g.check_rerun()
            .unwrap_or_else(|e| panic!("OrderTriggers: {e}"));
        let mut g = game(2);
        enter(&mut g, "Test Herald", P1);
        assert_eq!(asked(&g), Some((P1, "ChooseTarget")));
        g.check_rerun()
            .unwrap_or_else(|e| panic!("ChooseTarget: {e}"));
        let item = g.state().stack().first().map(StackItem::kind);
        assert_eq!(item, Some(triggered("Test Herald")));
        assert!(g.state().stack().iter().all(|i| !i.is_spell()));
    }
}
