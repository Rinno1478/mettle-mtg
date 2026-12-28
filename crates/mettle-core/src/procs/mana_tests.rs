//! Mana that varies with the game on set-up boards (plan E4g, Task 1): the
//! colors an opponent's land could produce (CR 106.7), mana times a count,
//! an imprinted card's colors (CR 607.2a), colors among permanents, a
//! condition that picks the mana, and a count of a player's objects. Every
//! decision asked is checked to be asked the same again (Q55).

use mettle_cards::ir::{self, Ability};
use mettle_types::{Color, Colors};

use crate::card::ManaBag;
use crate::cost::{CostReq, enumerate_plans};
use crate::counters::CounterKind;
use crate::decision::{DecisionKind, ManaStep, OptionalKind, Purpose};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{Step, ZoneId};
use crate::testing::{
    FOREST, ISLAND, MOUNTAIN, SWAMP, WASTES, answer, asked, def_e4g, e4g, e4g_with, luck_land,
    main_phase_in, mana_pool, offered, pass_until, pass_until_resolved, put, run_pushed,
    synthetic_mana, tapped,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);
const BF: ZoneId = ZoneId::Battlefield;

const W: ManaBag = [1, 0, 0, 0, 0, 0];
const U: ManaBag = [0, 1, 0, 0, 0, 0];
const B: ManaBag = [0, 0, 1, 0, 0, 0];
const R: ManaBag = [0, 0, 0, 1, 0, 0];
const G: ManaBag = [0, 0, 0, 0, 1, 0];

/// `players` players with 20 Test Wastes each (a hand of lands only), at
/// P1's first priority in turn 1's precombat main phase.
fn game(players: usize) -> Game {
    main_phase_in(e4g(), players, vec![WASTES; 20])
}

/// [`game`] for two players over the E4g pool with Test Luck Land after
/// it, and a Test Luck Land of `controller`'s on the battlefield.
fn luck_game(controller: PlayerId) -> (Game, ObjectId) {
    let pool = e4g_with(vec![luck_land("Test Luck Land")]);
    let luck = pool
        .by_name("Test Luck Land")
        .unwrap_or_else(|| panic!("no Test Luck Land"));
    let mut g = main_phase_in(pool, 2, vec![WASTES; 20]);
    let land = put(&mut g, luck, controller, BF);
    (g, land)
}

/// Puts one luck counter on `id` and asks the pending decision again.
fn luck_counter(g: &mut Game, id: ObjectId) {
    g.put_counters(id, CounterKind::of_ir(ir::CounterKind::Luck), 1);
    g.ask_again();
}

/// The mana abilities' outcomes of `id` as a payment source of P1, if it
/// is one.
fn source_bags(g: &Game, id: ObjectId) -> Option<Vec<ManaBag>> {
    g.mana_sources(P1)
        .iter()
        .find(|s| s.object == id)
        .map(|s| s.abilities.iter().flat_map(|(_, b)| b.to_vec()).collect())
}

/// P1 casts the {0} artifact `name` from hand and everyone passes until
/// it and what it triggers have resolved or something is asked.
fn cast_and_resolve(g: &mut Game, name: &str) {
    answer(g, &format!("Cast {name}"));
    while g.pending().is_some_and(|d| d.kind.tag() == "PayMana") {
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
    pass_until_resolved(g);
}

/// The one object of card `name` in zone `z`.
fn one_in(g: &Game, name: &str, z: ZoneId) -> ObjectId {
    let card = def_e4g(name);
    let found: Vec<ObjectId> = g
        .state()
        .zone(z)
        .iter()
        .copied()
        .filter(|id| g.state().object(*id).is_some_and(|o| o.card() == card))
        .collect();
    let [id] = found.as_slice() else {
        panic!("{} {name} in {z:?}", found.len());
    };
    *id
}

#[test] // CR 106.7, CR 106.4, decided 6: colors only, in W U B R G order
fn orchard_adds_a_color_an_opponents_land_could_produce() {
    let mut g = game(2);
    for land in [ISLAND, MOUNTAIN, WASTES] {
        put(&mut g, land, P2, BF);
    }
    let orchard = put(&mut g, def_e4g("Test Orchard"), P1, BF);
    // A payment source with both, sorted as the old engine's: {R} before {U}.
    assert_eq!(source_bags(&g, orchard), Some(vec![R, U]));
    assert_eq!(
        g.opponent_land_colors(P1),
        Colors::single(Color::Blue).union(Colors::single(Color::Red))
    );
    answer(&mut g, "Tap Test Orchard for mana");
    assert_eq!(asked(&g), ("ChooseMana", P1, "106.4".to_owned()));
    assert_eq!(g.option_labels(), ["Add {U}", "Add {R}"]);
    answer(&mut g, "Add {R}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 1, 0, 0]);
    assert_eq!(asked(&g).0, "Priority");
}

#[test] // CR 106.7, S5: one outcome is added unasked
fn orchard_with_one_color_adds_it_without_asking() {
    let mut g = game(2);
    put(&mut g, FOREST, P2, BF);
    let orchard = put(&mut g, def_e4g("Test Orchard"), P1, BF);
    assert_eq!(source_bags(&g, orchard), Some(vec![G]));
    answer(&mut g, "Tap Test Orchard for {G}");
    assert!(tapped(&g, orchard));
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 0, 1, 0]);
    assert_eq!(asked(&g).0, "Priority");
}

#[test] // CR 106.7, decided 6: an opponent's, and not "could produce" again
fn orchard_ignores_its_controllers_lands_and_other_orchards() {
    let mut g = game(2);
    let island = put(&mut g, ISLAND, P1, BF);
    put(&mut g, def_e4g("Test Orchard"), P2, BF);
    let orchard = put(&mut g, def_e4g("Test Orchard"), P1, BF);
    // Nothing now: offered, but no payment source (S5 4).
    assert_eq!(source_bags(&g, orchard), None);
    assert_eq!(source_bags(&g, island), Some(vec![U]));
    assert!(g.opponent_land_colors(P1).is_empty());
    // P2's Orchard sees P1's Island, and not P1's Orchard.
    assert_eq!(g.opponent_land_colors(P2), Colors::single(Color::Blue));
    let before = g.events().len();
    answer(&mut g, "Tap Test Orchard for mana");
    assert_eq!(g.events()[before..], [Event::Tapped { object: orchard }]);
    assert_eq!(mana_pool(&g, P1), [0; 6]);
    assert_eq!(asked(&g).0, "Priority");
}

#[test] // Review Focus, CR 106.7, decided 6 (decided 13: a KD candidate)
fn orchard_reads_a_conditional_land_as_it_would_resolve_now() {
    // With no luck counter, the land could produce only {C}: no color.
    let (mut g, land) = luck_game(P2);
    let orchard = put(&mut g, def_e4g("Test Orchard"), P1, BF);
    assert!(g.opponent_land_colors(P1).is_empty());
    assert_eq!(source_bags(&g, orchard), None);
    let before = g.events().len();
    answer(&mut g, "Tap Test Orchard for mana");
    assert_eq!(g.events()[before..], [Event::Tapped { object: orchard }]);
    assert_eq!(mana_pool(&g, P1), [0; 6]);

    // With one, any color: what the old engine reads either way (S6 3).
    luck_counter(&mut g, land);
    g.state_mut().set_tapped(orchard, false);
    g.ask_again();
    assert_eq!(g.opponent_land_colors(P1), Colors::ALL);
    assert_eq!(source_bags(&g, orchard), Some(vec![G, R, B, U, W]));
    answer(&mut g, "Tap Test Orchard for mana");
    assert_eq!(asked(&g), ("ChooseMana", P1, "106.4".to_owned()));
    assert_eq!(
        g.option_labels(),
        ["Add {W}", "Add {U}", "Add {B}", "Add {R}", "Add {G}"]
    );
}

#[test] // CR 106.7, CR 702.26b: tapped lands count, phased-out ones don't
fn orchard_counts_tapped_lands_but_not_phased_out_ones() {
    let mut g = game(3);
    let island = put(&mut g, ISLAND, P2, BF);
    let mountain = put(&mut g, MOUNTAIN, P2, BF);
    put(&mut g, SWAMP, P3, BF);
    g.state_mut().set_tapped(island, true);
    g.phase_out_all(&[mountain]);
    g.ask_again();
    put(&mut g, def_e4g("Test Orchard"), P1, BF);
    // Every opponent's lands: P2's and P3's.
    answer(&mut g, "Tap Test Orchard for mana");
    assert_eq!(g.option_labels(), ["Add {U}", "Add {B}"]);
    answer(&mut g, "Add {B}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 1, 0, 0, 0]);
}

#[test] // S5, decided 6: {G} times the creatures P1 controls
fn cradle_adds_green_for_each_creature() {
    let bear = def_e4g("Test Bear");
    let mut g = game(2);
    let cradle = put(&mut g, def_e4g("Test Cradle"), P1, BF);
    put(&mut g, bear, P1, BF);
    put(&mut g, bear, P1, BF);
    put(&mut g, bear, P2, BF);
    assert_eq!(source_bags(&g, cradle), Some(vec![[0, 0, 0, 0, 2, 0]]));
    let before = g.events().len();
    answer(&mut g, "Tap Test Cradle for {G}{G}");
    let green = Event::ManaAdded {
        player: P1,
        mana: G,
    };
    assert_eq!(
        g.events()[before..],
        [Event::Tapped { object: cradle }, green.clone(), green]
    );
    assert_eq!(asked(&g).0, "Priority");

    // No creature: nothing, and no payment source.
    let mut g = game(2);
    let cradle = put(&mut g, def_e4g("Test Cradle"), P1, BF);
    assert_eq!(source_bags(&g, cradle), None);
    answer(&mut g, "Tap Test Cradle for mana");
    assert_eq!(mana_pool(&g, P1), [0; 6]);
    assert_eq!(asked(&g).0, "Priority");

    // CR 702.26b: a phased-out Bear is not counted.
    let mut g = game(2);
    put(&mut g, def_e4g("Test Cradle"), P1, BF);
    put(&mut g, bear, P1, BF);
    let out = put(&mut g, bear, P1, BF);
    g.phase_out_all(&[out]);
    g.ask_again();
    answer(&mut g, "Tap Test Cradle for {G}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 0, 1, 0]);
}

#[test] // CR 607.2a, CR 608.2d, S11: one candidate is exiled unasked
fn chrome_imprints_one_card_without_asking() {
    let mut g = game(2);
    put(&mut g, def_e4g("Test Ogre"), P1, ZoneId::Hand(P1));
    put(&mut g, def_e4g("Test Chrome"), P1, ZoneId::Hand(P1));
    cast_and_resolve(&mut g, "Test Chrome");
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    assert!(matches!(
        g.pending().map(|d| &d.kind),
        Some(DecisionKind::Optional {
            kind: OptionalKind::May,
            ..
        })
    ));
    assert_eq!(g.option_labels(), ["No", "Yes"]);
    answer(&mut g, "Yes");
    one_in(&g, "Test Ogre", ZoneId::Exile);
    assert_eq!(asked(&g).0, "Priority");
    let chrome = one_in(&g, "Test Chrome", BF);
    assert_eq!(source_bags(&g, chrome), Some(vec![R]));
    answer(&mut g, "Tap Test Chrome for {R}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 1, 0, 0]);
    assert_eq!(asked(&g).0, "Priority");
}

#[test] // S11: two candidates are chosen from, with no "Stop"
fn chrome_with_two_candidates_asks_without_stop() {
    let mut g = game(2);
    put(&mut g, def_e4g("Test Ogre"), P1, ZoneId::Hand(P1));
    put(&mut g, def_e4g("Test Bear"), P1, ZoneId::Hand(P1));
    put(&mut g, def_e4g("Test Chrome"), P1, ZoneId::Hand(P1));
    cast_and_resolve(&mut g, "Test Chrome");
    answer(&mut g, "Yes");
    assert!(matches!(
        g.pending().map(|d| &d.kind),
        Some(DecisionKind::ChooseCard {
            purpose: Purpose::Exile,
            ..
        })
    ));
    let labels = g.option_labels();
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert!(labels.iter().all(|l| l.starts_with("Exile ")), "{labels:?}");
    let bear = labels
        .iter()
        .find(|l| l.contains("Test Bear"))
        .unwrap_or_else(|| panic!("{labels:?}"))
        .clone();
    answer(&mut g, &bear);
    one_in(&g, "Test Bear", ZoneId::Exile);
    assert!(offered(&g, "Tap Test Chrome for {G}"));
}

#[test] // CR 608.2d, CR 607.2a, CR 400.7, S11
fn chrome_without_a_card_adds_nothing() {
    // No candidate: "you may" is still asked.
    let mut g = game(2);
    put(&mut g, def_e4g("Test Chrome"), P1, ZoneId::Hand(P1));
    cast_and_resolve(&mut g, "Test Chrome");
    assert_eq!(asked(&g).0, "Optional");
    answer(&mut g, "Yes");
    let chrome = one_in(&g, "Test Chrome", BF);
    assert_eq!(source_bags(&g, chrome), None);
    answer(&mut g, "Tap Test Chrome for mana");
    assert_eq!(mana_pool(&g, P1), [0; 6]);
    assert_eq!(asked(&g).0, "Priority");

    // "No": nothing imprinted.
    let mut g = game(2);
    put(&mut g, def_e4g("Test Ogre"), P1, ZoneId::Hand(P1));
    put(&mut g, def_e4g("Test Chrome"), P1, ZoneId::Hand(P1));
    cast_and_resolve(&mut g, "Test Chrome");
    answer(&mut g, "No");
    one_in(&g, "Test Ogre", ZoneId::Hand(P1));
    assert!(offered(&g, "Tap Test Chrome for mana"));

    // The imprinted card left exile: a new object (CR 400.7), no color.
    let mut g = game(2);
    put(&mut g, def_e4g("Test Ogre"), P1, ZoneId::Hand(P1));
    put(&mut g, def_e4g("Test Chrome"), P1, ZoneId::Hand(P1));
    cast_and_resolve(&mut g, "Test Chrome");
    answer(&mut g, "Yes");
    let ogre = one_in(&g, "Test Ogre", ZoneId::Exile);
    g.move_object(MoveRequest::new(ogre, ZoneId::Hand(P1)));
    g.ask_again();
    answer(&mut g, "Tap Test Chrome for mana");
    assert_eq!(mana_pool(&g, P1), [0; 6]);
    assert_eq!(asked(&g).0, "Priority");
}

#[test] // S5, decided 6: the colors among P1's legendary creatures
fn amber_adds_colors_among_legendary_creatures() {
    let mut g = game(2);
    put(&mut g, def_e4g("Test Partner Red"), P1, BF);
    put(&mut g, def_e4g("Test Partner Blue"), P1, BF);
    put(&mut g, def_e4g("Test Commander"), P2, BF);
    put(&mut g, def_e4g("Test Amber"), P1, BF);
    answer(&mut g, "Tap Test Amber for mana");
    assert_eq!(asked(&g), ("ChooseMana", P1, "106.4".to_owned()));
    assert_eq!(g.option_labels(), ["Add {U}", "Add {R}"]);
    answer(&mut g, "Add {U}");
    assert_eq!(mana_pool(&g, P1), [0, 1, 0, 0, 0, 0]);

    // Only an opponent's legendary creature: nothing.
    let mut g = game(2);
    put(&mut g, def_e4g("Test Commander"), P2, BF);
    let amber = put(&mut g, def_e4g("Test Amber"), P1, BF);
    assert_eq!(source_bags(&g, amber), None);
    answer(&mut g, "Tap Test Amber for mana");
    assert_eq!(mana_pool(&g, P1), [0; 6]);
    assert_eq!(asked(&g).0, "Priority");
}

/// A game where P1 controls Test Carpet and P2 `islands` Test Islands, at
/// the target of the Carpet's trigger in P1's precombat main phase of turn 3.
fn carpet_game(islands: usize) -> Game {
    let mut g = game(2);
    pass_until(&mut g, |g| g.state().turn().number() == 2);
    put(&mut g, def_e4g("Test Carpet"), P1, BF);
    for _ in 0..islands {
        put(&mut g, ISLAND, P2, BF);
    }
    pass_until(&mut g, |g| {
        g.state().turn().number() == 3 && g.pending().is_some_and(|d| d.kind.tag() != "Priority")
    });
    assert_eq!(g.state().turn().step(), Step::PrecombatMain);
    g
}

#[test] // S11, CR 106.4: any one color, as much as the target's Islands
fn carpet_counts_the_islands_of_the_target_opponent() {
    let mut g = carpet_game(3);
    assert_eq!(asked(&g), ("ChooseTarget", P1, "601.2c".to_owned()));
    assert_eq!(g.option_labels(), ["Target P2"]);
    answer(&mut g, "Target P2");
    pass_until_resolved(&mut g);
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    answer(&mut g, "Yes");
    assert_eq!(asked(&g), ("ChooseMana", P1, "106.4".to_owned()));
    assert_eq!(
        g.option_labels(),
        [
            "Add {W}{W}{W}",
            "Add {U}{U}{U}",
            "Add {B}{B}{B}",
            "Add {R}{R}{R}",
            "Add {G}{G}{G}"
        ]
    );
    answer(&mut g, "Add {G}{G}{G}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 0, 3, 0]);
}

#[test] // S11, decided 17 of plan E4b: used only once mana was added
fn carpet_with_no_islands_stays_unused() {
    let mut g = carpet_game(0);
    answer(&mut g, "Target P2");
    pass_until_resolved(&mut g);
    assert_eq!(asked(&g).0, "Optional");
    answer(&mut g, "Yes");
    assert_eq!(mana_pool(&g, P1), [0; 6]);
    assert_eq!(asked(&g).0, "Priority");
    // It triggers again at the beginning of the postcombat main phase.
    pass_until(&mut g, |g| {
        g.pending().is_some_and(|d| d.kind.tag() != "Priority")
    });
    assert_eq!(g.state().turn().number(), 3);
    assert_eq!(g.state().turn().step(), Step::PostcombatMain);
    assert_eq!(asked(&g).0, "ChooseTarget");
}

#[test] // S5 2, CR 106.7: the condition picks the mana now
fn conditional_mana_is_worked_out_now() {
    let (mut g, land) = luck_game(P1);
    assert!(offered(&g, "Tap Test Luck Land for {C}"));
    assert_eq!(source_bags(&g, land), Some(vec![[0, 0, 0, 0, 0, 1]]));
    luck_counter(&mut g, land);
    assert!(offered(&g, "Tap Test Luck Land for mana"));
    // Sorted as the old engine's: G, R, B, U, W.
    let order = vec![G, R, B, U, W];
    assert_eq!(source_bags(&g, land), Some(order.clone()));
    let one = CostReq {
        colored: [0; 5],
        colorless: 0,
        generic: 1,
    };
    // The plans see the source's bags in that order; they come out in the
    // old engine's order of plans (G4), one per color.
    let plans = enumerate_plans(&one, &g.usable_pool(P1, None), &g.mana_sources(P1));
    let planned: Vec<ManaBag> = plans.iter().map(|p| p.activations[0].2).collect();
    assert_eq!(planned, [W, U, B, R, G]);
    let steps: Vec<ManaBag> = g
        .manual_steps(P1, &one, None, None)
        .iter()
        .map(|s| match *s {
            ManaStep::Activate { bag, .. } => bag,
            ManaStep::Spend(_) => panic!("nothing in the pool"),
        })
        .collect();
    assert_eq!(steps, order);
    // Activated: asked in W U B R G order.
    answer(&mut g, "Tap Test Luck Land for mana");
    assert_eq!(
        g.option_labels(),
        ["Add {W}", "Add {U}", "Add {B}", "Add {R}", "Add {G}"]
    );
}

#[test] // J12, S5 5: a plan's outcome is added as it is, unasked
fn a_plan_fixes_the_dynamic_bag() {
    let bear = def_e4g("Test Bear");
    let mut g = game(2);
    let cradle = put(&mut g, def_e4g("Test Cradle"), P1, BF);
    put(&mut g, bear, P1, BF);
    put(&mut g, bear, P1, BF);
    let two = CostReq {
        colored: [0; 5],
        colorless: 0,
        generic: 2,
    };
    let plans = enumerate_plans(&two, &g.usable_pool(P1, None), &g.mana_sources(P1));
    let [plan] = plans.as_slice() else {
        panic!("{plans:?}");
    };
    let before = g.events().len();
    g.pay_with_plan(P1, plan, None);
    run_pushed(&mut g);
    let green = Event::ManaAdded {
        player: P1,
        mana: G,
    };
    assert_eq!(
        g.events()[before..],
        [Event::Tapped { object: cradle }, green.clone(), green]
    );
    assert_eq!(mana_pool(&g, P1), [0; 6]);
    assert_eq!(asked(&g).0, "Priority");

    // An Orchard of two colors: the plan's color, not a question.
    let mut g = game(2);
    put(&mut g, ISLAND, P2, BF);
    put(&mut g, MOUNTAIN, P2, BF);
    let orchard = put(&mut g, def_e4g("Test Orchard"), P1, BF);
    let one = CostReq {
        colored: [0; 5],
        colorless: 0,
        generic: 1,
    };
    let plans = enumerate_plans(&one, &g.usable_pool(P1, None), &g.mana_sources(P1));
    let blue = plans
        .iter()
        .find(|p| p.activations[0].2 == U)
        .unwrap_or_else(|| panic!("{plans:?}"));
    let before = g.events().len();
    g.pay_with_plan(P1, blue, None);
    run_pushed(&mut g);
    assert_eq!(
        g.events()[before..],
        [
            Event::Tapped { object: orchard },
            Event::ManaAdded {
                player: P1,
                mana: U
            }
        ]
    );
    assert_eq!(asked(&g).0, "Priority");
}

#[test] // M1-2 (plan E4g's review): the old engine's `u8` amount and product
fn times_saturates_at_255() {
    // {G}{G} 200 times is 400, and {G} 300 times is an amount of 300.
    for (mana, times) in [("{G}{G}", 200), ("{G}", 300)] {
        let mut input = synthetic_mana("Test Cradle");
        input.faces[0].name = "Test Deep Cradle".to_owned();
        let Some(Ability::Activated(a)) = input.faces[0].abilities.get_mut(0) else {
            panic!("Test Cradle's first ability is not activated");
        };
        a.effect = ir::Effect::AddMana {
            mana: ir::ManaSpec::Times {
                mana: mana.to_owned(),
                times: ir::Quantity::Fixed(times),
            },
            spend_only_on: None,
            uncounterable: false,
            to: None,
        };
        let cards = e4g_with(vec![input]);
        let deep = cards
            .by_name("Test Deep Cradle")
            .unwrap_or_else(|| panic!("the test's own card"));
        let mut g = main_phase_in(cards, 2, vec![WASTES; 20]);
        let cradle = put(&mut g, deep, P1, BF);
        assert_eq!(source_bags(&g, cradle), Some(vec![[0, 0, 0, 0, 255, 0]]));
        let tap = g
            .option_labels()
            .into_iter()
            .find(|l| l.starts_with("Tap Test Deep Cradle "))
            .unwrap_or_else(|| panic!("the Cradle is not offered"));
        answer(&mut g, &tap);
        assert_eq!(mana_pool(&g, P1), [0, 0, 0, 0, 255, 0], "{mana} {times}");
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test] // CR 702.26b: a phased-out permanent's colors are not among them
fn colors_among_skips_phased_out_permanents() {
    let mut g = game(2);
    let amber = put(&mut g, def_e4g("Test Amber"), P1, BF);
    put(&mut g, def_e4g("Test Partner Red"), P1, BF);
    let blue = put(&mut g, def_e4g("Test Partner Blue"), P1, BF);
    g.ask_again();
    assert_eq!(source_bags(&g, amber), Some(vec![R, U]));
    g.phase_out_all(&[blue]);
    g.ask_again();
    assert_eq!(source_bags(&g, amber), Some(vec![R]));
    answer(&mut g, "Tap Test Amber for {R}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 1, 0, 0]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 106.7, CR 800.4a: a player who left has no lands to read
fn a_departed_opponents_lands_add_no_colors() {
    let mut g = game(3);
    put(&mut g, ISLAND, P2, BF);
    put(&mut g, SWAMP, P3, BF);
    let orchard = put(&mut g, def_e4g("Test Orchard"), P1, BF);
    assert_eq!(source_bags(&g, orchard), Some(vec![B, U]));
    assert!(g.concede(P2));
    assert_eq!(g.opponent_land_colors(P1), Colors::single(Color::Black));
    assert_eq!(source_bags(&g, orchard), Some(vec![B]));
    answer(&mut g, "Tap Test Orchard for {B}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 1, 0, 0, 0]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}
