//! Cleanup discards, drawing from an empty library, eliminations and the end
//! of the game (F6, F7).

mod common;

use common::*;
use mettle_core::{
    DecisionKind, DefId, DrawReason, Elimination, GameLimits, GameObject, GameResult, LossReason,
    PlayerId, PlayerState, PlayerStatus, Step, ZoneId,
};

fn e(player: PlayerId, reason: LossReason, turn: u32, own_turn: u32, group: u32) -> Elimination {
    Elimination {
        player,
        reason,
        turn,
        own_turn,
        group,
    }
}
const EMPTY: LossReason = LossReason::DrewFromEmptyLibrary;

#[test]
fn two_player_deck_out() {
    let mut g = new_game(&setup(
        vec![same(FOREST, 10), same(FOREST, 10)],
        Some(P1),
        GameLimits::default(),
    ));
    passive(&mut g);
    assert_eq!(
        g.result(),
        Some(&GameResult::Win {
            winner: P1,
            turn: 8
        })
    );
    assert_eq!(g.eliminations(), &[e(P2, EMPTY, 8, 4, 0)]);
}

#[test]
fn four_player_deck_out_order() {
    let mut g = new_game(&setup(
        vec![same(FOREST, 10); 4],
        Some(P1),
        GameLimits::default(),
    ));
    passive(&mut g);
    assert_eq!(
        g.eliminations(),
        &[
            e(P1, EMPTY, 13, 4, 0),
            e(P2, EMPTY, 14, 4, 1),
            e(P3, EMPTY, 15, 4, 2)
        ]
    );
    assert_eq!(
        g.result(),
        Some(&GameResult::Win {
            winner: P4,
            turn: 15
        })
    );
}

#[test]
fn decks_smaller_than_a_hand_lose_together_at_the_first_check() {
    let mut g = new_game(&setup(
        vec![same(FOREST, 5), same(ISLAND, 5), same(SWAMP, 20)],
        Some(P1),
        GameLimits::default(),
    ));
    passive(&mut g);
    assert_eq!(
        g.eliminations(),
        &[e(P1, EMPTY, 1, 1, 0), e(P2, EMPTY, 1, 0, 0)]
    );
    assert_eq!(
        g.result(),
        Some(&GameResult::Win {
            winner: P3,
            turn: 1
        })
    );
}

#[test]
fn everyone_losing_at_once_is_a_draw() {
    let mut g = new_game(&setup(
        vec![same(FOREST, 5), same(ISLAND, 5)],
        Some(P1),
        GameLimits::default(),
    ));
    passive(&mut g);
    assert_eq!(
        g.result(),
        Some(&GameResult::Draw {
            reason: DrawReason::AllLost,
            turn: 1
        })
    );
    assert_eq!(
        g.eliminations(),
        &[e(P1, EMPTY, 1, 1, 0), e(P2, EMPTY, 1, 0, 0)]
    );
}

#[test]
fn cleanup_discards_down_to_seven_one_card_at_a_time() {
    let mut g = new_game(&setup(
        vec![mixed(20), mixed(20)],
        Some(P1),
        GameLimits::default(),
    ));
    until(&mut g, |g| {
        g.pending().is_some_and(|d| d.kind.tag() == "Discard")
    });
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    // CR 514.1
    assert_eq!(
        (d.player, g.state().turn().number(), d.cr.to_string()),
        (P2, 2, "514.1".to_owned())
    );
    assert!(matches!(d.kind, DecisionKind::Discard { remaining: 1, .. }));
    let hand = hand_names(&g, P2);
    assert_eq!(
        labels(&g),
        hand.iter()
            .map(|n| format!("Discard {n}"))
            .collect::<Vec<_>>()
    );
    g.apply_option(7).unwrap_or_else(|e| panic!("{e}"));
    let top = *g
        .state()
        .zone(ZoneId::Graveyard(P2))
        .last()
        .unwrap_or_else(|| panic!("empty graveyard"));
    assert_eq!(
        g.pool()
            .card_name(g.state().object(top).map_or(DefId(9), GameObject::card)),
        hand[7]
    );
    assert_eq!(g.state().zone(ZoneId::Hand(P2)).len(), 7);
}

#[test]
fn the_turn_continues_without_its_active_player() {
    let mut g = new_game(&setup(
        vec![same(FOREST, 10); 4],
        Some(P1),
        GameLimits::default(),
    ));
    until(&mut g, priority_in(Step::Draw, 13));
    assert_eq!(
        g.state().player(P1).map(PlayerState::status),
        Some(PlayerStatus::Lost(EMPTY))
    );
    assert_eq!(g.state().turn().active(), P1);
    assert_eq!(g.pending().map(|d| d.player), Some(P2)); // CR 800.4j
    let mut deciders = Vec::new();
    while g.state().turn().number() == 13 {
        deciders.extend(g.pending().map(|d| d.player));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
    assert!(!deciders.contains(&P1)); // no discard decision in cleanup either
    assert_eq!(g.state().turn().active(), P2); // CR 800.4k
}
