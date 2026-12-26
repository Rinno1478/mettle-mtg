//! The commander rules through the public API (plan E4f): casting a commander
//! from the command zone (CR 903.8), mana of the commander's color
//! identity (CR 903.4) and commander damage (CR 903.10a). Games that need a
//! set-up board are unit tests in the crate.

mod common;

use std::sync::Arc;

use common::{P1, P2, choose_label, labels, setup, until};
use mettle_cards::defs::parse_synthetic;
use mettle_core::{
    CardInput, CardPool, DefId, FaceInput, Game, GameLimits, GameRules, Layout, LossReason,
    PlayerId, PlayerState, PlayerStatus, Step, ZoneId,
};
use mettle_types::{Colors, ManaCost};

const FOREST: DefId = DefId(0);
const TOWER: DefId = DefId(1);
const COMMANDER: DefId = DefId(2);
const PARTNER_RED: DefId = DefId(3);
const PARTNER_BLUE: DefId = DefId(4);
const TITAN: DefId = DefId(5);

/// A Test Forest, then the named cards of the synthetic YAML.
fn pool() -> Arc<CardPool> {
    let text = include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml");
    let cards = parse_synthetic(text, "synthetic-ir-cards.yaml").unwrap_or_else(|e| panic!("{e}"));
    let face = |name: &str, types: &str| FaceInput {
        name: name.into(),
        mana_cost: None,
        type_line: types.parse().unwrap_or_default(),
        colors: Colors::COLORLESS,
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::new(),
    };
    let input = |face| CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        color_identity: Colors::COLORLESS,
        faces: vec![face],
    };
    let mut inputs = vec![input(face("Test Forest", "Basic Land — Forest"))];
    for name in [
        "Test Tower",
        "Test Commander",
        "Test Partner Red",
        "Test Partner Blue",
        "Test Titan",
    ] {
        let c = cards.iter().find(|c| c.name == name);
        let c = c.unwrap_or_else(|| panic!("no {name}"));
        let cost: Option<ManaCost> = c.cost.as_deref().map(|s| s.parse().unwrap_or_default());
        inputs.push(input(FaceInput {
            colors: cost.as_ref().map_or(Colors::COLORLESS, ManaCost::colors),
            mana_cost: cost,
            power: c.pt.map(|[p, _]| p),
            toughness: c.pt.map(|[_, t]| t),
            abilities: c.abilities.clone(),
            ..face(&c.name, &c.types)
        }));
    }
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// A two-player game, P1 first, each with 20 copies of `land`.
fn game(land: DefId, commanders: Vec<Vec<DefId>>) -> Game {
    let mut s = setup(vec![vec![land; 20]; 2], Some(P1), GameLimits::default());
    s.commanders = commanders;
    Game::new(pool(), &s).unwrap_or_else(|e| panic!("{e}"))
}

/// `p`'s first priority in the precombat main phase of turn `turn`.
fn to_main(g: &mut Game, p: PlayerId, turn: u32) {
    until(g, |g| {
        g.state().turn().number() == turn
            && g.state().turn().step() == Step::PrecombatMain
            && g.pending()
                .is_some_and(|d| d.player == p && d.kind.tag() == "Priority")
    });
}

fn pool_of(g: &Game, p: PlayerId) -> [u32; 6] {
    g.state().player(p).map_or([0; 6], |s| s.mana_pool().0)
}

/// [`game`] with the starting life of a Commander game.
fn commander_game(land: DefId, commanders: Vec<Vec<DefId>>) -> Game {
    let mut s = setup(vec![vec![land; 20]; 2], Some(P1), GameLimits::default());
    s.rules = GameRules::commander();
    s.commanders = commanders;
    Game::new(pool(), &s).unwrap_or_else(|e| panic!("{e}"))
}

/// Casts `name` in `p`'s main phase of turn `turn` after a land drop, and
/// lets it resolve.
fn cast_commander(g: &mut Game, p: PlayerId, turn: u32, land: &str, name: &str) {
    to_main(g, p, turn);
    choose_label(g, &format!("Play {land}"));
    choose_label(g, &format!("Cast {name}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    until(g, |g| g.state().stack().is_empty());
}

/// Attacks P2 with `names`, the only creatures asked about, and plays on to
/// the postcombat main phase or the end of the game.
fn attack(g: &mut Game, turn: u32, names: &[&str]) {
    let first = format!("{} attacks P2", names[0]);
    until(g, |g| {
        g.state().turn().number() == turn && labels(g).contains(&first)
    });
    for name in names {
        choose_label(g, &format!("{name} attacks P2"));
    }
    until(g, |g| g.state().turn().step() == Step::PostcombatMain);
}

fn life(g: &Game, p: PlayerId) -> i64 {
    g.state().player(p).map_or(0, PlayerState::life)
}

#[test] // CR 903.10a, CR 704.6c
fn twenty_one_from_one_commander_loses() {
    let mut g = commander_game(FOREST, vec![vec![TITAN], Vec::new()]);
    cast_commander(&mut g, P1, 1, "Test Forest", "Test Titan");
    // P2 has a permanent for the loss to remove (CR 800.4a).
    to_main(&mut g, P2, 2);
    choose_label(&mut g, "Play Test Forest");
    let of_p2 = |g: &Game| {
        g.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|id| g.state().object(*id))
            .filter(|o| o.owner() == P2)
            .count()
    };
    assert_eq!(of_p2(&g), 1);
    attack(&mut g, 3, &["Test Titan"]);
    assert_eq!(life(&g, P2), 19);
    assert_eq!(g.state().commanders().list()[0].damage_to(P2), 21);
    assert_eq!(
        g.state().player(P2).map(PlayerState::status),
        Some(PlayerStatus::Lost(LossReason::CommanderDamage))
    );
    assert_eq!(of_p2(&g), 0);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 702.124d
fn partner_damage_is_counted_apart() {
    let mut g = commander_game(TOWER, vec![vec![PARTNER_RED, PARTNER_BLUE], Vec::new()]);
    cast_commander(&mut g, P1, 1, "Test Tower", "Test Partner Red");
    cast_commander(&mut g, P1, 3, "Test Tower", "Test Partner Blue");
    attack(&mut g, 3, &["Test Partner Red", "Test Partner Blue"]);
    // 21 in all, but no one commander dealt 21.
    assert_eq!(life(&g, P2), 19);
    assert_eq!(g.result(), None);
    let list = g.state().commanders().list();
    assert_eq!((list[0].damage_to(P2), list[1].damage_to(P2)), (11, 10));
}

#[test] // CR 903.8, CR 903.6
fn a_commander_is_cast_from_the_command_zone() {
    let mut g = game(FOREST, vec![vec![COMMANDER], Vec::new()]);
    to_main(&mut g, P1, 1);
    choose_label(&mut g, "Play Test Forest");
    assert!(!labels(&g).contains(&"Cast Test Commander".to_owned()));
    to_main(&mut g, P1, 3);
    choose_label(&mut g, "Play Test Forest");
    // CR 903.8: offered before the permanents' abilities (the hand's lands
    // can't be played now).
    let l = labels(&g);
    assert_eq!(
        l[..3],
        ["Pass", "Cast Test Commander", "Tap Test Forest for {G}"],
        "{l:?}"
    );
    choose_label(&mut g, "Cast Test Commander");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    until(&mut g, |g| g.state().stack().is_empty());
    let commander = &g.state().commanders().list()[0];
    assert_eq!(commander.casts(), 1);
    let id = commander.object().unwrap_or_else(|| panic!("gone"));
    assert_eq!(g.state().zone_of(id), Some(ZoneId::Battlefield));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 903.4, CR 106.4
fn the_tower_adds_one_of_the_identity_colors() {
    let mut g = game(
        TOWER,
        vec![vec![PARTNER_RED, PARTNER_BLUE], vec![COMMANDER]],
    );
    to_main(&mut g, P1, 1);
    choose_label(&mut g, "Play Test Tower");
    choose_label(&mut g, "Tap Test Tower for mana");
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!(
        (d.kind.tag(), d.cr.to_string()),
        ("ChooseMana", "106.4".to_owned())
    );
    // In W U B R G order, not the order of the commanders.
    assert_eq!(labels(&g), ["Add {U}", "Add {R}"]);
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    choose_label(&mut g, "Add {R}");
    assert_eq!(pool_of(&g, P1), [0, 0, 0, 1, 0, 0]);

    // One color is added without asking.
    to_main(&mut g, P2, 2);
    choose_label(&mut g, "Play Test Tower");
    choose_label(&mut g, "Tap Test Tower for {G}");
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    assert_eq!(pool_of(&g, P2), [0, 0, 0, 0, 1, 0]);
}

#[test] // CR 903.4f: with no commander there is no identity
fn a_tower_without_a_commander_adds_nothing() {
    let mut g = game(TOWER, Vec::new());
    to_main(&mut g, P1, 1);
    choose_label(&mut g, "Play Test Tower");
    choose_label(&mut g, "Tap Test Tower for mana");
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    assert_eq!(pool_of(&g, P1), [0; 6]);
    // It was tapped all the same.
    assert!(!labels(&g).contains(&"Tap Test Tower for mana".to_owned()));
}
