//! Mana that can be spent only on some spells (plan E4g, Task 3; decided 7,
//! CR 106.6): Test Burrower's second ability adds mana marked on the pool,
//! which pays only for a legendary spell, goes first when it does and makes
//! that spell uncounterable (CR 101.2). It is no payment source, it empties
//! with the pool (CR 500.5) and it leaves with its player (CR 800.4a). Every
//! decision answered is checked to be asked the same again (Q55).

use std::sync::Arc;

use crate::card::{AbilityRef, AbilitySlot, CardPool, ManaType};
use crate::decision::DecisionKind;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{RestrictedMana, StackItem, Step, ZoneId};
use crate::testing::{
    FOREST, ISLAND, WASTES, cast, choose, def_e4g, e4g, e4g_with, green_drawer, main_phase_in,
    pass_until, pass_until_resolved, put, ready, zone_names,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const BF: ZoneId = ZoneId::Battlefield;

const G: [u32; 6] = [0, 0, 0, 0, 1, 0];

/// `players` players over `pool` with 20 Test Wastes each (a hand of lands
/// only), at P1's first priority in turn 1's precombat main phase, with a
/// Test Burrower of P1's that is not summoning sick (CR 302.6).
fn burrower_game(pool: Arc<CardPool>, players: usize) -> (Game, ObjectId) {
    let mut g = main_phase_in(pool, players, vec![WASTES; 20]);
    let burrower = put(&mut g, def_e4g("Test Burrower"), P1, BF);
    ready(&mut g, burrower);
    g.ask_again();
    (g, burrower)
}

/// Checks that the pending decision asks the same when asked again (Q55),
/// then applies the option with this label.
fn answer(g: &mut Game, label: &str) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    choose(g, label);
}

fn offered(g: &Game, label: &str) -> bool {
    g.option_labels().iter().any(|l| l == label)
}

fn pool(g: &Game, p: PlayerId) -> [u32; 6] {
    g.state().player(p).map_or([0; 6], |s| s.mana_pool().0)
}

/// `p`'s restricted mana, in the order it was added.
fn restricted(g: &Game, p: PlayerId) -> Vec<RestrictedMana> {
    g.state()
        .player(p)
        .map_or_else(Vec::new, |s| s.restricted().to_vec())
}

/// Test Burrower's second ability, the one that adds restricted mana.
fn burrower_mana(g: &Game, burrower: ObjectId) -> AbilityRef {
    g.chars(burrower)
        .map(|c| c.ability(AbilitySlot::Printed(1)))
        .unwrap_or_else(|| panic!("no Test Burrower"))
}

/// P1 activates Test Burrower's second ability with priority and adds
/// `mana` (`{G}`): one unit marked restricted.
fn burrow(g: &mut Game, mana: &str) {
    answer(g, "Activate Test Burrower for mana");
    answer(g, &format!("Add {mana}"));
}

/// Two players: P1 has the ready Test Burrower, a Test Forest and Test
/// Titan (legendary, `{G}`) in hand; P2 has two Test Islands and Test
/// Counterspell in hand.
fn counter_scene() -> (Game, ObjectId) {
    let (mut g, burrower) = burrower_game(e4g(), 2);
    put(&mut g, FOREST, P1, BF);
    put(&mut g, def_e4g("Test Titan"), P1, ZoneId::Hand(P1));
    for _ in 0..2 {
        put(&mut g, ISLAND, P2, BF);
    }
    put(&mut g, def_e4g("Test Counterspell"), P2, ZoneId::Hand(P2));
    (g, burrower)
}

/// P1 casts Test Titan with the first payment plan and passes; P2 casts
/// Test Counterspell at it. Returns the Titan spell.
fn titan_meets_a_counterspell(g: &mut Game) -> ObjectId {
    answer(g, "Cast Test Titan");
    let titan = g.state().zone(ZoneId::Stack)[0];
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    answer(g, "Pass");
    cast(g, "Test Counterspell", &["Target Test Titan"]);
    titan
}

fn countered(g: &Game) -> bool {
    g.events()
        .iter()
        .any(|e| matches!(e, Event::Countered { .. }))
}

#[test] // CR 605.1a, CR 106.4, CR 106.6, decided 7
fn burrower_offers_restricted_mana_at_priority_only() {
    let (mut g, burrower) = burrower_game(e4g(), 2);
    for label in [
        "Tap Test Burrower for {C}",
        "Activate Test Burrower for mana",
    ] {
        assert!(offered(&g, label), "{label}: {:?}", g.option_labels());
    }
    // Only the {C} ability is a payment source (the old engine's
    // `tap_only`): the restricted one is not {T} only.
    let slots: Vec<AbilitySlot> = g
        .mana_sources(P1)
        .iter()
        .filter(|s| s.object == burrower)
        .flat_map(|s| s.abilities.iter().map(|(a, _)| a.slot))
        .collect();
    assert_eq!(slots, [AbilitySlot::Printed(0)]);
    // A legendary spell's payment: its plans and the steps of paying by
    // hand tap the Burrower for {C} only (CR 601.2g, CR 601.2h).
    let mut paying = g.fork();
    put(&mut paying, def_e4g("Test Commander"), P1, ZoneId::Hand(P1));
    put(&mut paying, FOREST, P1, BF);
    answer(&mut paying, "Cast Test Commander");
    let Some(DecisionKind::PayMana { plans, .. }) = paying.pending().map(|d| d.kind.clone()) else {
        panic!("{:?}", paying.pending());
    };
    assert!(!plans.is_empty());
    for plan in &plans {
        for (source, ability, _) in &plan.activations {
            assert!(
                *source != burrower || ability.slot == AbilitySlot::Printed(0),
                "{plan:?}"
            );
        }
    }
    answer(&mut paying, "Pay manually");
    assert_eq!(
        paying.option_labels(),
        ["Tap Test Burrower for {C}", "Tap Test Forest for {G}"]
    );
    paying.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    // With priority: one mana of any color, chosen (CR 106.4).
    answer(&mut g, "Activate Test Burrower for mana");
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!(
        (d.kind.tag(), d.player, d.cr.to_string()),
        ("ChooseMana", P1, "106.4".to_owned())
    );
    assert_eq!(
        g.option_labels(),
        ["Add {W}", "Add {U}", "Add {B}", "Add {R}", "Add {G}"]
    );
    answer(&mut g, "Add {G}");
    assert_eq!(pool(&g, P1), G);
    assert_eq!(
        restricted(&g, P1),
        [RestrictedMana {
            mana: ManaType::Green,
            ability: burrower_mana(&g, burrower),
            uncounterable: true,
        }]
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 106.6, CR 601.2h, CR 602.2b, decided 7 (Review Focus)
fn restricted_mana_pays_only_for_legendary_spells() {
    let cards = e4g_with(vec![green_drawer("Test Drawer")]);
    let drawer = cards
        .by_name("Test Drawer")
        .unwrap_or_else(|| panic!("no Test Drawer"));
    let (mut g, _) = burrower_game(cards, 2);
    let forest = put(&mut g, FOREST, P1, BF);
    let bear = put(&mut g, def_e4g("Test Bear"), P1, ZoneId::Hand(P1));
    let commander = put(&mut g, def_e4g("Test Commander"), P1, ZoneId::Hand(P1));
    put(&mut g, drawer, P1, BF);
    burrow(&mut g, "{G}");
    assert_eq!(pool(&g, P1), G);
    // {1}{G} with the marked {G} and the Forest: Test Bear can't spend the
    // mark, legendary Test Commander can.
    assert!(!offered(&g, "Cast Test Bear"), "{:?}", g.option_labels());
    assert!(
        offered(&g, "Cast Test Commander"),
        "{:?}",
        g.option_labels()
    );
    // The Drawer's {G} is paid by the Forest; with the Forest tapped only
    // the mark is left, which no ability's cost may spend.
    assert!(offered(&g, "Activate Test Drawer ability 1"));
    g.state_mut().set_tapped(forest, true);
    g.ask_again();
    assert!(!offered(&g, "Activate Test Drawer ability 1"));
    // The pool as an effect's payment sees it (no spell), and as each
    // card's cast does.
    assert_eq!(g.usable_pool(P1, None).0, [0; 6]);
    assert_eq!(g.usable_pool(P1, Some(bear)).0, [0; 6]);
    assert_eq!(g.usable_pool(P1, Some(commander)).0, G);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 106.6, CR 101.2, decided 7 (Review Focus)
fn restricted_mana_is_spent_first_and_makes_the_spell_uncounterable() {
    let (mut g, _) = counter_scene();
    answer(&mut g, "Tap Test Forest for {G}");
    burrow(&mut g, "{G}");
    assert_eq!(pool(&g, P1), [0, 0, 0, 0, 2, 0]);
    let titan = titan_meets_a_counterspell(&mut g);
    // The plan spent the marked {G}; the plain one is left.
    assert_eq!(pool(&g, P1), G);
    assert!(restricted(&g, P1).is_empty());
    assert!(
        g.state()
            .stack_item(titan)
            .is_some_and(StackItem::uncounterable)
    );
    assert!(g.cant_be_countered(titan));
    pass_until_resolved(&mut g);
    // The counterspell resolved and did nothing; the Titan resolved.
    assert!(!countered(&g));
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Counterspell"]);
    assert!(zone_names(&g, BF).contains(&"Test Titan".to_owned()));
    assert!(zone_names(&g, ZoneId::Graveyard(P1)).is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 106.6, CR 601.2g, CR 101.2, decided 7
fn paying_by_hand_spends_the_restricted_mana_first() {
    let (mut g, _) = counter_scene();
    answer(&mut g, "Tap Test Forest for {G}");
    burrow(&mut g, "{G}");
    answer(&mut g, "Cast Test Titan");
    let titan = g.state().zone(ZoneId::Stack)[0];
    answer(&mut g, "Pay manually");
    // One step: the two {G} are one type to spend.
    assert_eq!(g.option_labels(), ["Spend {G}"]);
    answer(&mut g, "Spend {G}");
    assert_eq!(pool(&g, P1), G);
    assert!(restricted(&g, P1).is_empty());
    assert!(g.cant_be_countered(titan));
    assert_eq!(
        g.pending().map(|d| (d.kind.tag(), d.player)),
        Some(("Priority", P1))
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 106.6, CR 701.6a
fn a_spell_paid_with_plain_mana_can_be_countered() {
    let (mut g, burrower) = counter_scene();
    answer(&mut g, "Tap Test Forest for {G}");
    // A marked {W}: Test Titan's {G} can't be paid with it.
    burrow(&mut g, "{W}");
    let titan = titan_meets_a_counterspell(&mut g);
    assert_eq!(pool(&g, P1), [1, 0, 0, 0, 0, 0]);
    assert_eq!(
        restricted(&g, P1),
        [RestrictedMana {
            mana: ManaType::White,
            ability: burrower_mana(&g, burrower),
            uncounterable: true,
        }]
    );
    assert!(!g.cant_be_countered(titan));
    pass_until_resolved(&mut g);
    assert!(countered(&g));
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Titan"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 500.5, decided 7
fn restricted_mana_empties_with_the_pool() {
    let (mut g, _) = burrower_game(e4g(), 2);
    burrow(&mut g, "{G}");
    assert_eq!(restricted(&g, P1).len(), 1);
    // The summary's pool counts the marked mana.
    assert_eq!(g.view(P2).player(P1).map(|p| p.mana_pool), Some(G));
    pass_until(&mut g, |g| g.state().turn().step() != Step::PrecombatMain);
    assert_eq!(g.state().turn().step(), Step::BeginCombat);
    assert_eq!(pool(&g, P1), [0; 6]);
    assert!(restricted(&g, P1).is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 800.4a, decided 7
fn a_leaving_player_takes_their_restricted_mana() {
    let (mut g, _) = burrower_game(e4g(), 3);
    burrow(&mut g, "{G}");
    assert_eq!(restricted(&g, P1).len(), 1);
    assert!(g.concede(P1));
    assert_eq!(pool(&g, P1), [0; 6]);
    assert!(restricted(&g, P1).is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}
