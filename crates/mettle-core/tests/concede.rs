//! Concession (F8, CR 104.3a) and what follows it.

mod common;

use common::*;
use mettle_core::{Elimination, Game, GameLimits, GameResult, LossReason, PlayerId, Step, ZoneId};

/// Option 0 until `stop` holds, then `who` concedes.
fn concede_when(g: &mut Game, stop: impl Fn(&Game) -> bool, who: PlayerId) {
    until(g, stop);
    assert!(g.pending().is_some(), "the game ended before the stop");
    assert!(g.concede(who));
}

/// Every object `p` owns is gone from every zone (CR 800.4a).
fn owns_nothing(g: &Game, p: PlayerId) -> bool {
    let s = g.state();
    [ZoneId::Library(p), ZoneId::Hand(p), ZoneId::Graveyard(p)]
        .iter()
        .all(|z| s.zone(*z).is_empty())
        && [
            ZoneId::Battlefield,
            ZoneId::Stack,
            ZoneId::Exile,
            ZoneId::Command,
        ]
        .iter()
        .all(|z| {
            s.zone(*z)
                .iter()
                .all(|id| s.object(*id).is_none_or(|o| o.owner() != p))
        })
}

#[test]
fn concession_records_group_turn_and_own_turn() {
    let mut g = new_game(&setup(
        vec![mixed(60); 3],
        Some(P1),
        GameLimits {
            max_turns: Some(8),
            ..GameLimits::default()
        },
    ));
    concede_when(&mut g, |g| g.state().turn().number() == 5, P3);
    assert_eq!(
        g.eliminations(),
        &[Elimination {
            player: P3,
            reason: LossReason::Conceded,
            turn: 5,
            own_turn: 1,
            group: 0
        }]
    );
}

#[test]
fn conceding_on_your_own_turn_hands_priority_on() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits::default()));
    concede_when(&mut g, priority_in(Step::PrecombatMain, 4), P1);
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    // CR 800.4j
    assert_eq!(
        (d.kind.tag(), d.player, g.state().turn().step()),
        ("Priority", P2, Step::PrecombatMain)
    );
    // Nobody else's decision in the rest of turn 4; turn 5 is P2's (CR 800.4k).
    let mut seen = Vec::new();
    while g.state().turn().number() == 4 {
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        seen.push(d.player);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
    assert!(seen.iter().all(|p| *p != P1));
    assert_eq!(g.state().turn().active(), P2);
}

#[test]
fn conceding_during_a_bottom_choice_moves_on() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits::default()));
    // P2 alone mulligans twice; the second leaves one card to put on the bottom (CR 103.5c).
    let mut taken = 0;
    while g.pending().is_some_and(|d| d.kind.tag() != "BottomCard") {
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        let take = d.kind.tag() == "Mulligan" && d.player == P2 && taken < 2;
        taken += u32::from(take);
        g.apply_option(u32::from(take))
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.kind.tag(), d.player), ("BottomCard", P2));
    assert!(g.concede(P2));
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.kind.tag(), d.player), ("Priority", P1));
    assert_eq!(
        (g.state().turn().number(), g.state().turn().step()),
        (1, Step::Upkeep)
    );
    assert!(owns_nothing(&g, P2)); // CR 800.4a
}

#[test]
fn conceding_at_a_discard_ends_the_cleanup() {
    let mut g = new_game(&setup(vec![mixed(20); 3], Some(P1), GameLimits::default()));
    concede_when(
        &mut g,
        |g| g.pending().is_some_and(|d| d.kind.tag() == "Discard"),
        P1,
    );
    assert_eq!(g.state().turn().number(), 2);
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!(
        (d.kind.tag(), d.player, g.state().turn().step()),
        ("Priority", P2, Step::Upkeep)
    );
    assert!(owns_nothing(&g, P1));
}

#[test]
fn starting_player_who_left_before_the_first_turn_takes_no_turn() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits::default()));
    assert!(g.concede(P1)); // at the first Mulligan decision (CR 104.3a)
    assert_eq!(
        g.pending().map(|d| (d.kind.tag(), d.player)),
        Some(("Mulligan", P2))
    );
    until(&mut g, |g| {
        g.pending().is_some_and(|d| d.kind.tag() == "Priority")
    });
    let t = g.state().turn();
    // CR 800.4k (KD-1)
    assert_eq!(
        (t.number(), t.active(), t.own_turns(P1), t.own_turns(P2)),
        (1, P2, 0, 1)
    );
}

#[test]
fn concession_after_the_end_or_by_a_departed_player_does_nothing() {
    let mut g = new_game(&setup(vec![mixed(60); 2], Some(P1), GameLimits::default()));
    let decisions = g.decisions_applied();
    assert!(g.concede(P1));
    assert_eq!(g.decisions_applied(), decisions); // not an answer
    assert_eq!(
        g.result(),
        Some(&GameResult::Win {
            winner: P2,
            turn: 0
        })
    );
    let hash = g.state_hash();
    assert!(!g.concede(P1));
    assert!(!g.concede(P2));
    assert_eq!(g.state_hash(), hash);
}

#[test]
fn a_seat_that_does_not_exist_concedes_nothing_and_reads_as_none() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits::default()));
    let hash = g.state_hash();
    let nobody = PlayerId(5);
    assert!(!g.concede(nobody));
    assert!(!g.concede(PlayerId(200)));
    assert_eq!(g.state_hash(), hash);
    assert!(g.state().player(nobody).is_none());
    assert!(g.view(P1).player(nobody).is_none());
    assert!(g.view(P1).player(P2).is_some());
    // A view for a seat that does not exist shows nothing.
    let v = g.view(nobody);
    assert!(v.pending().is_none() && v.hand().is_empty());
}
