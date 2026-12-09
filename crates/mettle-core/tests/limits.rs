//! The own-turn limit and the decision limit.

mod common;

use common::*;
use mettle_core::{AbortReason, GameLimits, GameResult};

#[test]
fn own_turn_limit_stops_before_a_players_next_turn() {
    let mut g = new_game(&setup(
        vec![mixed(60); 3],
        Some(P1),
        GameLimits {
            max_turns_per_player: Some(2),
            ..GameLimits::default()
        },
    ));
    passive(&mut g);
    assert_eq!(
        g.result(),
        Some(&GameResult::Aborted {
            reason: AbortReason::OwnTurnLimit,
            turn: 6
        })
    );
    assert_eq!(
        [P1, P2, P3].map(|p| g.state().turn().own_turns(p)),
        [2, 2, 2]
    );
}

#[test]
fn own_turn_limit_counts_only_turns_taken() {
    let mut g = new_game(&setup(
        vec![mixed(60); 3],
        Some(P1),
        GameLimits {
            max_turns_per_player: Some(2),
            ..GameLimits::default()
        },
    ));
    assert!(g.concede(P2)); // at the first decision, before any turn
    passive(&mut g);
    assert_eq!(
        g.result(),
        Some(&GameResult::Aborted {
            reason: AbortReason::OwnTurnLimit,
            turn: 4
        })
    );
    assert_eq!(
        [P1, P2, P3].map(|p| g.state().turn().own_turns(p)),
        [2, 0, 2]
    );
}

#[test]
fn decision_limit_aborts_after_the_last_allowed_choice() {
    let mut g = new_game(&setup(
        vec![mixed(60); 2],
        None,
        GameLimits {
            max_decisions: Some(5),
            ..GameLimits::default()
        },
    ));
    passive(&mut g);
    assert_eq!(g.decisions_applied(), 5);
    assert!(matches!(
        g.result(),
        Some(GameResult::Aborted {
            reason: AbortReason::DecisionLimit,
            ..
        })
    ));
}

#[test]
fn a_decision_limit_of_zero_aborts_at_the_first_decision() {
    // Like the old harness, which stopped before deciding once the count of
    // answered decisions reached the limit.
    let g = new_game(&setup(
        vec![mixed(60); 2],
        None,
        GameLimits {
            max_decisions: Some(0),
            ..GameLimits::default()
        },
    ));
    assert_eq!(g.decisions_applied(), 0);
    assert!(g.pending().is_none());
    assert_eq!(
        g.result(),
        Some(&GameResult::Aborted {
            reason: AbortReason::DecisionLimit,
            turn: 0
        })
    );
}

#[test]
fn a_decision_limit_of_one_allows_exactly_one_answer() {
    let mut g = new_game(&setup(
        vec![mixed(60); 2],
        None,
        GameLimits {
            max_decisions: Some(1),
            ..GameLimits::default()
        },
    ));
    assert!(g.pending().is_some());
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(g.decisions_applied(), 1);
    assert!(matches!(
        g.result(),
        Some(GameResult::Aborted {
            reason: AbortReason::DecisionLimit,
            ..
        })
    ));
}

#[test]
fn decision_limit_reached_on_the_final_choice_keeps_the_real_result() {
    let decks = vec![same(FOREST, 10), same(FOREST, 10)];
    let mut free = new_game(&setup(decks.clone(), Some(P1), GameLimits::default()));
    passive(&mut free);
    let n = free.decisions_applied();
    let mut capped = new_game(&setup(
        decks,
        Some(P1),
        GameLimits {
            max_decisions: Some(n),
            ..GameLimits::default()
        },
    ));
    passive(&mut capped);
    assert_eq!(capped.result(), free.result());
    assert_eq!(
        free.result(),
        Some(&GameResult::Win {
            winner: P1,
            turn: 8
        })
    );
}
