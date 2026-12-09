//! Playing lands and the lands' mana abilities (F5, F9).

mod common;

use common::*;
use mettle_core::{
    Event, Game, GameLimits, GameObject, ManaPool, ObjectId, PlayerId, PlayerState, Step, ZoneId,
};

fn two_players() -> Game {
    new_game(&setup(
        vec![mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ))
}

fn apply(g: &mut Game, option: u32) {
    g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
}

fn symbol(name: &str) -> &'static str {
    match name {
        "Test Plains" => "{W}",
        "Test Island" => "{U}",
        "Test Swamp" => "{B}",
        "Test Mountain" => "{R}",
        "Test Forest" => "{G}",
        _ => "{C}",
    }
}

/// P1's first land played and tapped in turn 1's first main phase.
fn p1_land_tapped(g: &mut Game) -> String {
    until(g, priority_in(Step::PrecombatMain, 1));
    let played = hand_names(g, P1)[0].clone();
    apply(g, 1);
    apply(g, 1);
    played
}

fn battlefield_of(g: &Game, p: PlayerId) -> Vec<ObjectId> {
    g.state()
        .zone(ZoneId::Battlefield)
        .iter()
        .copied()
        .filter(|id| g.state().object(*id).is_some_and(|o| o.controller() == p))
        .collect()
}

fn pool(g: &Game, p: PlayerId) -> ManaPool {
    g.state()
        .player(p)
        .map(PlayerState::mana_pool)
        .unwrap_or_else(|| panic!("no seat {p}"))
}

fn tapped(g: &Game, id: ObjectId) -> bool {
    g.state().object(id).is_some_and(GameObject::tapped)
}

#[test]
fn main_phase_offers_land_plays_then_untapped_lands() {
    let mut g = two_players();
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    let hand = hand_names(&g, P1);
    let mut want = vec!["Pass".to_owned()];
    want.extend(hand.iter().map(|n| format!("Play {n}")));
    assert_eq!(labels(&g), want);
    apply(&mut g, 1); // play the first land
    let played = hand[0].clone();
    // CR 117.3c: the player keeps priority.
    assert_eq!(g.pending().map(|d| d.player), Some(P1));
    // CR 305.2: one land per turn.
    assert_eq!(
        labels(&g),
        vec![
            "Pass".to_owned(),
            format!("Tap {played} for {}", symbol(&played))
        ]
    );
    assert!(g.events().iter().any(|e| matches!(
        e,
        Event::LandPlayed { player, .. } if *player == P1
    )));
}

#[test]
fn only_the_active_player_plays_lands_and_only_in_a_main_phase() {
    let mut g = two_players();
    // Turn 1's upkeep: P1 is the active player but it is not a main phase.
    until(&mut g, priority_in(Step::Upkeep, 1));
    assert_eq!(labels(&g), vec!["Pass"]);
    until(&mut g, |g| {
        g.pending().is_some_and(|d| d.player == P2)
            && g.state().turn().step() == Step::PrecombatMain
            && g.state().turn().number() == 1
    });
    // CR 305.1: P2 does not play lands on P1's turn.
    assert!(labels(&g).iter().all(|l| !l.starts_with("Play")));
}

#[test]
fn tapping_for_mana_fills_the_pool_and_keeps_priority() {
    let mut g = two_players();
    let played = p1_land_tapped(&mut g);
    assert_eq!(g.pending().map(|d| d.player), Some(P1));
    let mut want = ManaPool::default();
    let sym = symbol(&played);
    let index = ["{W}", "{U}", "{B}", "{R}", "{G}", "{C}"]
        .iter()
        .position(|s| *s == sym)
        .unwrap_or_else(|| panic!("no symbol"));
    want.0[index] = 1;
    assert_eq!(pool(&g, P1), want);
    let lands = battlefield_of(&g, P1);
    assert_eq!(lands.len(), 1);
    assert!(tapped(&g, lands[0]));
    assert_eq!(labels(&g), vec!["Pass"]);
    assert!(g.events().iter().any(|e| matches!(e, Event::Tapped { .. })));
    assert!(g.events().iter().any(|e| matches!(
        e,
        Event::ManaAdded { player, .. } if *player == P1
    )));
}

#[test]
fn mana_empties_between_steps() {
    let mut g = two_players();
    p1_land_tapped(&mut g);
    assert_ne!(pool(&g, P1), ManaPool::default());
    until(&mut g, priority_in(Step::BeginCombat, 1));
    // CR 500.5
    assert_eq!(pool(&g, P1), ManaPool::default());
}

#[test]
fn untap_step_untaps_only_the_active_players_permanents() {
    let mut g = two_players();
    p1_land_tapped(&mut g);
    until(&mut g, priority_in(Step::PrecombatMain, 2));
    assert_eq!(g.pending().map(|d| d.player), Some(P2));
    apply(&mut g, 1);
    apply(&mut g, 1);
    let p1_land = battlefield_of(&g, P1)[0];
    let p2_land = battlefield_of(&g, P2)[0];
    assert!(tapped(&g, p1_land) && tapped(&g, p2_land));
    until(&mut g, priority_in(Step::Upkeep, 3));
    // CR 502.3: only the active player's permanents untap.
    assert!(!tapped(&g, p1_land));
    assert!(tapped(&g, p2_land));
}

#[test]
fn wastes_taps_for_colorless() {
    let mut g = new_game(&setup(
        vec![same(WASTES, 40), same(WASTES, 40)],
        Some(P1),
        GameLimits::default(),
    ));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    apply(&mut g, 1);
    assert_eq!(labels(&g)[1], "Tap Test Wastes for {C}");
}
