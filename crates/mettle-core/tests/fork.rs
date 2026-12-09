//! Forking a game, and the pinned state hash (decision 10).

mod common;

use common::*;
use mettle_core::{
    DecisionKind, Game, GameLimits, GameObject, ManaPool, PlayerState, Step, ZoneId,
};

#[test]
fn fork_copies_the_state_but_not_the_events() {
    let g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        None,
        GameLimits::default(),
    ));
    let f = g.fork();
    assert_eq!(f.state_hash(), g.state_hash());
    assert!(f.events().is_empty() && !g.events().is_empty());
    assert_eq!(f.decisions_applied(), g.decisions_applied());
}

#[test]
fn forks_evolve_independently_and_deterministically() {
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        None,
        GameLimits::default(),
    ));
    until(&mut g, priority_in(mettle_core::Step::Upkeep, 2));
    let before = g.state_hash();
    let (mut f1, mut f2) = (g.fork(), g.fork());
    passive(&mut f1);
    passive(&mut f2);
    assert!(f1.result().is_some());
    assert_eq!(f1.state_hash(), f2.state_hash());
    assert_eq!(g.state_hash(), before);
    assert!(g.result().is_none());
    assert!(f1.check_invariants().is_ok());
}

#[test]
fn state_hash_of_a_fixed_game_is_pinned() {
    // Two players, mixed(40) each, no first player, seed 7, no limits, passive,
    // at the first decision of turn 3. If GameState changes shape, raise
    // STATE_HASH_VERSION and rewrite this value (decision 10).
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        None,
        GameLimits::default(),
    ));
    until(&mut g, |g| g.state().turn().number() == 3);
    assert_eq!(g.state_hash(), 17_760_619_700_632_572_144);
}

// More pinned hashes, each over parts the first one leaves at their defaults,
// so a layout change there also forces a STATE_HASH_VERSION bump.

#[test]
fn state_hash_after_a_concession_is_pinned() {
    // Three players, mixed(40) each, P1 first, seed 7, passive; P2 concedes
    // at the first priority of turn 2's upkeep (CR 104.3a, CR 800.4a): the
    // elimination record, the status and the emptied seat are hashed.
    let mut g = new_game(&setup(vec![mixed(40); 3], Some(P1), GameLimits::default()));
    until(&mut g, priority_in(Step::Upkeep, 2));
    assert!(g.concede(P2));
    assert_eq!(g.eliminations().len(), 1);
    assert!(g.state().zone(ZoneId::Library(P2)).is_empty());
    assert_eq!(g.state_hash(), PINNED_AFTER_CONCESSION);
}

#[test]
fn state_hash_at_a_pending_discard_is_pinned() {
    // Two players, mixed(40) each, P1 first, seed 7, passive, at the first
    // cleanup discard (CR 514.1): the pending decision is hashed.
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    until(&mut g, |g| {
        g.pending()
            .is_some_and(|d| matches!(d.kind, DecisionKind::Discard { .. }))
    });
    assert!(g.pending().is_some());
    assert_eq!(g.state_hash(), PINNED_AT_DISCARD);
}

#[test]
fn state_hash_with_mana_in_a_pool_and_a_tapped_land_is_pinned() {
    // Two players, mixed(40) each, P1 first, seed 7: in turn 1's first main
    // phase P1 plays their first land (CR 305.1) and taps it for mana
    // (CR 605.3b); the pool and the tapped permanent are hashed.
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose(&mut g, "Play ");
    choose(&mut g, "Tap ");
    let land = g.state().zone(ZoneId::Battlefield)[0];
    assert!(g.state().object(land).is_some_and(GameObject::tapped));
    assert_ne!(
        g.state().player(P1).map(PlayerState::mana_pool),
        Some(ManaPool::default())
    );
    assert_eq!(g.state_hash(), PINNED_WITH_MANA);
}

const PINNED_AFTER_CONCESSION: u64 = 4_427_264_965_547_493_060;
const PINNED_AT_DISCARD: u64 = 12_700_141_101_887_545_848;
const PINNED_WITH_MANA: u64 = 17_049_055_635_372_285_778;

/// Answers the pending decision with its first option whose label starts with `prefix`.
fn choose(g: &mut Game, prefix: &str) {
    let i = labels(g)
        .iter()
        .position(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no option {prefix}…: {:?}", labels(g)));
    g.apply_option(u32::try_from(i).unwrap_or(u32::MAX))
        .unwrap_or_else(|e| panic!("{e}"));
}
