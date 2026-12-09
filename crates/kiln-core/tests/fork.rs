//! Forking a game, and the pinned state hash (decision 10).

mod common;

use common::*;
use kiln_core::GameLimits;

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
    until(&mut g, priority_in(kiln_core::Step::Upkeep, 2));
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
    assert_eq!(g.state_hash(), 12_090_564_643_071_280_517);
}
