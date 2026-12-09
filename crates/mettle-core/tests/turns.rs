//! Opening hands, turns and steps, and passing priority (F2, F4, F5).

mod common;

use common::*;
use mettle_core::{
    AbortReason, Choice, ChoiceError, DecisionId, Event, GameLimits, GameResult, PlayerId, Step,
    ZoneId,
};

#[test]
fn first_priority_is_the_starting_players_upkeep() {
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40), mixed(40)],
        Some(P2),
        GameLimits::default(),
    ));
    until(&mut g, |g| {
        g.pending().is_some_and(|d| d.kind.tag() == "Priority")
    });
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    // CR 103.8, CR 117.3a: the starting player's turn; no priority in the untap step (CR 502.4).
    assert_eq!(
        (d.player, g.state().turn().number(), g.state().turn().step()),
        (P2, 1, Step::Upkeep)
    );
    assert_eq!(d.cr.to_string(), "117.1");
    assert_eq!(labels(&g), vec!["Pass"]);
}

#[test]
fn opening_hands_are_drawn_in_turn_order_from_the_starting_player() {
    // CR 103.5
    let g = new_game(&setup(
        vec![mixed(40), mixed(40), mixed(40)],
        Some(P2),
        GameLimits::default(),
    ));
    let drawers: Vec<PlayerId> = g
        .events()
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(drawers, [vec![P2; 7], vec![P3; 7], vec![P1; 7]].concat());
}

#[test]
fn every_step_but_untap_and_cleanup_gives_priority() {
    // CR 502.4, CR 514.3: no priority in untap and cleanup; CR 508.8: no
    // attackers skips declare blockers and combat damage.
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        Some(P1),
        GameLimits {
            max_turns: Some(1),
            ..GameLimits::default()
        },
    ));
    passive(&mut g);
    let steps: Vec<Step> = g
        .events()
        .iter()
        .filter_map(|e| match e {
            Event::StepBegan { step } => Some(*step),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            Step::Untap,
            Step::Upkeep,
            Step::Draw,
            Step::PrecombatMain,
            Step::BeginCombat,
            Step::DeclareAttackers,
            Step::EndCombat,
            Step::PostcombatMain,
            Step::End,
            Step::Cleanup
        ]
    );
}

#[test]
fn every_player_passing_in_succession_ends_the_step() {
    // CR 117.3d, CR 117.4, CR 500.2
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ));
    let mut seen = Vec::new();
    while seen.len() < 4 {
        if let Some(d) = g.pending().filter(|d| d.kind.tag() == "Priority") {
            seen.push((d.player, g.state().turn().step()));
        }
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        seen,
        vec![
            (P1, Step::Upkeep),
            (P2, Step::Upkeep),
            (P3, Step::Upkeep),
            (P1, Step::Draw)
        ]
    );
}

#[test]
fn only_the_two_player_starting_player_skips_the_first_draw() {
    // Two players, P1 starting: at the first priority of turn 1's draw step
    // P1 still holds 7 cards (CR 103.8a); P2 draws on its first turn.
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ));
    until(&mut g, priority_in(Step::Draw, 1));
    assert_eq!(g.pending().map(|d| d.player), Some(P1));
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), 7);
    until(&mut g, priority_in(Step::Draw, 2));
    assert_eq!(g.pending().map(|d| d.player), Some(P2));
    assert_eq!(g.state().zone(ZoneId::Hand(P2)).len(), 8);
    // Three players, P1 starting: 8 at the same point (CR 103.8c).
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ));
    until(&mut g, priority_in(Step::Draw, 1));
    assert_eq!(g.pending().map(|d| d.player), Some(P1));
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), 8);
}

#[test]
fn turn_limit_ends_before_the_next_turn() {
    for (limit, turn) in [(0, 0), (3, 3)] {
        let mut g = new_game(&setup(
            vec![mixed(60), mixed(60)],
            None,
            GameLimits {
                max_turns: Some(limit),
                ..GameLimits::default()
            },
        ));
        passive(&mut g);
        assert_eq!(
            g.result(),
            Some(&GameResult::Aborted {
                reason: AbortReason::TurnLimit,
                turn
            })
        );
    }
}

#[test]
fn apply_rejects_bad_choices_without_changing_the_game() {
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        None,
        GameLimits {
            max_turns: Some(1),
            ..GameLimits::default()
        },
    ));
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    let h = g.state_hash();
    assert_eq!(
        g.apply(Choice {
            decision: DecisionId(d.id.0 + 1),
            option: 0
        }),
        Err(ChoiceError::WrongDecision {
            expected: d.id,
            got: DecisionId(d.id.0 + 1)
        })
    );
    let n = d.option_count();
    assert_eq!(
        g.apply_option(99),
        Err(ChoiceError::OutOfRange {
            decision: d.id,
            option: 99,
            count: n
        })
    );
    assert_eq!(g.state_hash(), h);
    passive(&mut g);
    let h = g.state_hash();
    assert_eq!(g.apply_option(0), Err(ChoiceError::NoDecision));
    assert_eq!(g.state_hash(), h);
}
