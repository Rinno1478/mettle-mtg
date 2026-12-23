//! Triggered mana abilities (CR 605.1b): an ability that triggers when a
//! permanent is tapped for mana (CR 106.12a) and adds mana (L9). It doesn't
//! wait to go on the stack: it resolves right after the mana ability that
//! triggered it (CR 605.4a), in a payment too, and the mana it adds stays
//! in the pool.

use crate::engine::Task;
use crate::game::Game;
use crate::procs::effect::{EffectCtx, EffectTask};
use crate::state::PendingTrigger;

impl Game {
    /// CR 605.4a, L9 (the old engine's `triggers.rs` 299-321): the
    /// triggered mana ability `t` resolves at once, with what it saw. Its
    /// effect task goes on top of the task stack, so it runs before what
    /// was pushed earlier, and of several, the last found runs first.
    pub(super) fn resolve_mana_trigger(&mut self, t: &PendingTrigger) {
        let ctx = EffectCtx::triggered(t.source, t.controller, t.ability, t.info);
        self.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
    }
}

#[cfg(test)]
mod tests {
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::decision::DecisionKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{ManaPool, PlayerState, Step, ZoneId};
    use crate::testing::{
        FOREST, PLAINS, cast, choose, def_e4b, e4b, e4b_with, main_phase_in, put, ready, zone_names,
    };

    const P1: PlayerId = PlayerId(0);

    /// P1's first main phase in a 2-player E4b game of decks of Plains,
    /// with a Test Bonder of P1's on the battlefield.
    fn game() -> (Game, ObjectId) {
        let mut g = main_phase_in(e4b(), 2, vec![PLAINS; 20]);
        let bonder = put(&mut g, def_e4b("Test Bonder"), P1, ZoneId::Battlefield);
        (g, bonder)
    }

    /// The invariants hold, and asking the pending decision again changes
    /// nothing.
    fn checked(g: &Game) {
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    }

    /// `name` of P1's on the battlefield, not summoning sick (CR 302.6).
    fn ready_permanent(g: &mut Game, name: &str) -> ObjectId {
        let id = put(g, def_e4b(name), P1, ZoneId::Battlefield);
        ready(g, id);
        g.ask_again();
        id
    }

    fn pool(g: &Game) -> [u32; 6] {
        g.state().player(P1).map_or([0; 6], |s| s.mana_pool().0)
    }

    fn bonder_ability() -> AbilityRef {
        AbilityRef {
            card: def_e4b("Test Bonder"),
            face: 0,
            slot: AbilitySlot::Printed(0),
        }
    }

    fn triggered(bonder: ObjectId) -> Event {
        Event::Triggered {
            source: bonder,
            ability: bonder_ability(),
            controller: P1,
        }
    }

    fn tapped(source: ObjectId, produced: [u32; 6]) -> Event {
        Event::TappedForMana {
            player: P1,
            source,
            produced: ManaPool(produced),
        }
    }

    fn added(mana: [u8; 6]) -> Event {
        Event::ManaAdded { player: P1, mana }
    }

    /// The events logged since `from`.
    fn since(g: &Game, from: usize) -> Vec<Event> {
        g.events()[from..].to_vec()
    }

    #[test] // CR 605.1b, CR 605.4a, CR 106.12a, L9
    fn bonder_adds_a_mana_when_an_elf_taps_for_mana() {
        let (mut g, bonder) = game();
        let elf = ready_permanent(&mut g, "Test Elf");
        let from = g.events().len();
        checked(&g);
        choose(&mut g, "Tap Test Elf for {G}");
        assert_eq!(pool(&g), [0, 0, 0, 0, 2, 0]);
        let green = [0, 0, 0, 0, 1, 0];
        // The Elf's mana, then the trigger (logged before the event that
        // triggered it, L2), then the Bonder's mana.
        assert_eq!(
            since(&g, from),
            [
                Event::Tapped { object: elf },
                added(green),
                triggered(bonder),
                tapped(elf, [0, 0, 0, 0, 1, 0]),
                added(green),
            ]
        );
        // CR 605.4a: it never went on the stack, nor waits to.
        assert!(g.state().stack().is_empty());
        assert!(g.state().pending_triggers().is_empty());
        assert_eq!(
            g.pending().map(|d| (d.player, d.kind.tag())),
            Some((P1, "Priority"))
        );
        checked(&g);
    }

    #[test] // CR 605.4a, CR 601.2g, CR 601.2h, CR 106.4, L9
    fn bonder_triggers_during_a_payment_plan() {
        let (mut g, bonder) = game();
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
        ready_permanent(&mut g, "Test Elf");
        put(&mut g, def_e4b("Test Bear"), P1, ZoneId::Hand(P1));
        let from = g.events().len();
        // {1}{G}: the plan taps the Forest and the Elf.
        cast(&mut g, "Test Bear", &[]);
        checked(&g);
        let events = since(&g, from);
        assert_eq!(
            events.iter().filter(|e| **e == triggered(bonder)).count(),
            1,
            "{events:?}"
        );
        // The payment is done, with the Bonder's {G} left over in the pool.
        assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Bear"]);
        assert_eq!(g.state().stack().len(), 1);
        assert!(g.state().pending_triggers().is_empty());
        assert_eq!(pool(&g), [0, 0, 0, 0, 1, 0]);
        // It stays while the Bear resolves, and empties as the step ends
        // (CR 106.4).
        while !g.state().stack().is_empty() {
            checked(&g);
            choose(&mut g, "Pass");
        }
        assert_eq!(g.state().turn().step(), Step::PrecombatMain);
        assert_eq!(pool(&g), [0, 0, 0, 0, 1, 0]);
        while g.state().turn().step() == Step::PrecombatMain {
            checked(&g);
            choose(&mut g, "Pass");
        }
        assert_eq!(pool(&g), [0; 6]);
        checked(&g);
    }

    /// CR 106.12a, CR 113.7a, CR 608.2h: a permanent whose mana ability's
    /// cost sacrifices it was a nonland permanent as it was tapped for mana;
    /// once the cost has taken it away, the trigger judges it on its last
    /// known information (the old engine judges the card it became).
    #[test] // found by the E4c parity gate
    fn bonder_triggers_on_a_petal_sacrificed_for_mana() {
        let (mut g, bonder) = game();
        let petal = put(&mut g, def_e4b("Test Petal"), P1, ZoneId::Battlefield);
        g.ask_again();
        checked(&g);
        choose(&mut g, "Activate Test Petal for mana");
        checked(&g);
        choose(&mut g, "Add {U}");
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::TappedForMana { source, .. } if *source == petal))
        );
        assert!(g.events().contains(&triggered(bonder)), "{:?}", g.events());
        assert_eq!(pool(&g), [0, 2, 0, 0, 0, 0]);
        checked(&g);
    }

    /// The look-back (CR 113.7a) judges the sacrificed source by what it
    /// last was, so Bonder's filter ("nonland") still applies to it: a land
    /// sacrificed for mana does not trigger Bonder, where a Petal does
    /// (CR 106.12a, 608.2h).
    #[test]
    fn bonder_ignores_a_land_sacrificed_for_mana() {
        let cards = e4b_with(
            r#"
- name: Test Sacrifice Land
  types: Land
  abilities:
    - activated: { cost: [tap, { sacrifice: { one: this } }], effect: { add_mana: { mana: { any_color: 1 } } } }
"#,
        );
        let sac_land = cards
            .by_name("Test Sacrifice Land")
            .unwrap_or_else(|| panic!("the test's own land"));
        let mut g = main_phase_in(cards, 2, vec![PLAINS; 20]);
        let bonder = put(&mut g, def_e4b("Test Bonder"), P1, ZoneId::Battlefield);
        let land = put(&mut g, sac_land, P1, ZoneId::Battlefield);
        ready(&mut g, land);
        g.ask_again();
        checked(&g);
        choose(&mut g, "Activate Test Sacrifice Land for mana");
        checked(&g);
        choose(&mut g, "Add {U}");
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::TappedForMana { source, .. } if *source == land))
        );
        assert!(!g.events().contains(&triggered(bonder)), "{:?}", g.events());
        assert_eq!(pool(&g), [0, 1, 0, 0, 0, 0]);
        checked(&g);
    }

    #[test] // CR 106.12a, CR 111.7 (found by the E4c parity gate)
    fn bonder_triggers_on_a_treasure_sacrificed_for_mana() {
        // Decks of Test Treasure Maker, so that Treasure is a card of the game.
        let mut g = main_phase_in(e4b(), 2, vec![def_e4b("Test Treasure Maker"); 20]);
        let bonder = put(&mut g, def_e4b("Test Bonder"), P1, ZoneId::Battlefield);
        let treasure = g.create_tokens(def_e4b("Treasure"), P1, 1)[0];
        g.ask_again();
        checked(&g);
        choose(&mut g, "Activate Treasure for mana");
        checked(&g);
        choose(&mut g, "Add {G}");
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::TappedForMana { source, .. } if *source == treasure))
        );
        assert!(g.events().contains(&triggered(bonder)), "{:?}", g.events());
        assert_eq!(pool(&g), [0, 0, 0, 0, 2, 0]);
        checked(&g);
    }

    #[test] // L9: "whenever a nonland permanent you control is tapped for mana"
    fn bonder_ignores_lands() {
        let (mut g, _) = game();
        let forest = put(&mut g, FOREST, P1, ZoneId::Battlefield);
        let from = g.events().len();
        choose(&mut g, "Tap Test Forest for {G}");
        assert_eq!(pool(&g), [0, 0, 0, 0, 1, 0]);
        // Tapped for mana, but nothing triggers.
        assert_eq!(
            since(&g, from),
            [
                Event::Tapped { object: forest },
                added([0, 0, 0, 0, 1, 0]),
                tapped(forest, [0, 0, 0, 0, 1, 0]),
            ]
        );
        checked(&g);
    }

    #[test] // L9: one mana of a type the permanent produced
    fn bonder_adds_the_type_a_rock_produced() {
        let (mut g, bonder) = game();
        let rock = put(&mut g, def_e4b("Test Rock"), P1, ZoneId::Battlefield);
        choose(&mut g, "Tap Test Rock for {C}{C}");
        assert!(g.events().contains(&tapped(rock, [0, 0, 0, 0, 0, 2])));
        assert!(g.events().contains(&triggered(bonder)));
        // {C}{C}, then one {C}: no choice, as only one type was produced.
        assert_eq!(pool(&g), [0, 0, 0, 0, 0, 3]);
        assert_eq!(
            g.pending().map(|d| (d.player, d.kind.tag())),
            Some((P1, "Priority"))
        );
        checked(&g);
    }

    #[test] // CR 106.4, L9: with two types produced, its controller chooses
    fn bonder_asks_which_type_a_signet_produced() {
        let (mut g, bonder) = game();
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        let signet = put(&mut g, def_e4b("Test Signet"), P1, ZoneId::Battlefield);
        choose(&mut g, "Activate Test Signet for {W}{U}");
        // The Signet's {1} is paid with the Plains, which triggers nothing.
        choose(&mut g, "Pay with Test Plains");
        assert!(g.events().contains(&tapped(signet, [1, 1, 0, 0, 0, 0])));
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "106.4".to_owned()));
        let DecisionKind::ChooseMana { source, .. } = d.kind else {
            panic!("{d:?}");
        };
        assert_eq!(source, bonder);
        assert_eq!(g.option_labels(), ["Add {W}", "Add {U}"]);
        checked(&g);
        choose(&mut g, "Add {U}");
        assert_eq!(pool(&g), [1, 2, 0, 0, 0, 0]);
        assert!(g.state().stack().is_empty());
        assert!(
            g.state()
                .player(P1)
                .is_some_and(|p| p.mana_pool() == ManaPool([1, 2, 0, 0, 0, 0]))
        );
        assert!(g.state().player(P1).is_some_and(PlayerState::in_game));
        checked(&g);
    }
}
