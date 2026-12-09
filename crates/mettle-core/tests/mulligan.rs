//! The London mulligan and the multiplayer free mulligan (F3, CR 103.5).

mod common;

use common::*;
use mettle_core::{
    DecisionKind, Event, Game, GameLimits, PendingDecision, PlayerSet, PlayerState, ZoneId,
};

/// Answers every decision with `f` until the game ends.
fn script(g: &mut Game, mut f: impl FnMut(&PendingDecision) -> u32) {
    while let Some(d) = g.pending() {
        let option = f(d);
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
}

fn pending(g: &Game) -> (&'static str, mettle_core::PlayerId) {
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    (d.kind.tag(), d.player)
}

#[test]
fn declarations_go_in_turn_order_from_the_starting_player() {
    let mut g = new_game(&setup(vec![mixed(40); 3], Some(P2), GameLimits::default()));
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    // CR 103.5
    assert_eq!(
        (d.kind.tag(), d.player, d.cr.to_string()),
        ("Mulligan", P2, "103.5".to_owned())
    );
    assert_eq!(labels(&g), vec!["Keep", "Mulligan"]);
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending(&g), ("Mulligan", P3));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending(&g), ("Mulligan", P1));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending(&g), ("Priority", P2));
}

#[test]
fn first_mulligan_is_free_in_multiplayer() {
    // CR 103.5c
    let mut g = new_game(&setup(vec![mixed(40); 4], Some(P1), GameLimits::default()));
    g.apply_option(1).unwrap_or_else(|e| panic!("{e}")); // P1 mulligans
    for _ in 0..3 {
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // P2, P3, P4 keep
    }
    // No BottomCard; round two is P1 alone.
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!(
        (d.kind.clone(), d.player),
        (DecisionKind::Mulligan { mulligans_taken: 1 }, P1)
    );
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), 7);
    assert!(g.events().contains(&Event::Mulligan {
        player: P1,
        count: 1
    }));
}

#[test]
fn two_player_mulligan_bottoms_one_card() {
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.player, d.cr.to_string()), (P1, "103.5".to_owned()));
    let DecisionKind::BottomCard { remaining, cards } = &d.kind else {
        panic!("{:?}", d.kind);
    };
    assert_eq!(
        (*remaining, cards.as_slice()),
        (1, g.state().zone(ZoneId::Hand(P1)))
    );
    let expected: Vec<String> = hand_names(&g, P1)
        .iter()
        .map(|n| format!("Bottom {n}"))
        .collect();
    assert_eq!(expected.len(), 7);
    assert_eq!(labels(&g), expected);
    let chosen_name = hand_names(&g, P1)[3].clone();
    g.apply_option(3).unwrap_or_else(|e| panic!("{e}"));
    let bottom = g.state().zone(ZoneId::Library(P1))[0];
    let o = g.state().object(bottom).unwrap_or_else(|| panic!("gone"));
    assert_eq!(g.pool().card_name(o.card()), chosen_name);
    let only_p1 = PlayerSet::empty().with(P1);
    assert_eq!(
        (o.knowledge().identity, o.knowledge().position),
        (only_p1, only_p1)
    );
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), 6);
}

#[test]
fn bottoms_come_after_every_declaration() {
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    let mut seen = Vec::new();
    for _ in 0..6 {
        seen.push(pending(&g));
        // The first four decisions: both mulligan, then both bottom the first card.
        let option = u32::from(seen.len() <= 2);
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        seen,
        vec![
            ("Mulligan", P1),
            ("Mulligan", P2),
            ("BottomCard", P1),
            ("BottomCard", P2),
            ("Mulligan", P1),
            ("Mulligan", P2),
        ]
    );
}

#[test]
fn mulligans_continue_until_the_hand_would_be_empty() {
    // CR 103.5, CR 103.5c
    for (seats, asked) in [(2usize, 7u32), (4, 8)] {
        let mut g = new_game(&setup(
            vec![mixed(40); seats],
            Some(P1),
            GameLimits {
                max_turns: Some(1),
                ..GameLimits::default()
            },
        ));
        let mut mulligans = 0;
        let mut bottoms = 0;
        script(&mut g, |d| match (&d.kind, d.player) {
            (DecisionKind::Mulligan { .. }, p) if p == P1 => {
                mulligans += 1;
                1
            }
            (DecisionKind::BottomCard { .. }, p) if p == P1 => {
                bottoms += 1;
                0
            }
            _ => 0,
        });
        assert_eq!((mulligans, bottoms), (asked, 28), "{seats} seats");
        assert_eq!(
            g.state().player(P1).map(PlayerState::mulligans),
            Some(asked)
        );
        // The starting player of a two-player game skips the first draw (CR 103.8a).
        let expected_hand = if seats == 2 { 0 } else { 1 };
        assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), expected_hand);
    }
}
