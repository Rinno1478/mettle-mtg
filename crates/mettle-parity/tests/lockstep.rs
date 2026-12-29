//! Whole games in lockstep: the old engine and mettle-core with the same seeds
//! and the old engine's AI streams (F1), stopping at the first divergence.

use mettle_parity::cards::{card_sets, card_sets_e4f, card_sets_e4g, card_sets_e4h};
use mettle_parity::run::{
    DEFAULT_MAX_DECISIONS, DeckKind, DivergenceKind, GameReport, GameSpec, Input, Pilots, run_game,
};
use mettle_parity::snapshot::old_eliminations;
use mettle_parity::suite::{run_suite, smoke};

#[test]
fn smoke_games_match_old_engine() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let report = run_suite(&cards, &smoke(), Some(2));
    assert_eq!(report.games.len(), 24);
    assert_eq!(
        report.unexplained(),
        0,
        "{:?}",
        report.games.iter().find(|g| g.report.divergence.is_some())
    );
    assert_eq!(report.explained(), 0);
    for g in &report.games {
        let at = format!("{} #{}", g.config, g.index);
        assert!(g.report.decisions > 0, "{at}: no decision");
        assert!(g.report.end.is_some(), "{at}: no end");
    }
    let tags = report.tags();
    for t in ["Mulligan", "BottomCard", "Priority", "Discard"] {
        assert!(tags.get(t).copied().unwrap_or(0) > 0, "{t}");
    }
    assert!(
        report.eliminations().contains_key("Conceded"),
        "{:?}",
        report.eliminations()
    );
    let results = report.results();
    for r in ["win", "draw", "aborted"] {
        assert!(results.keys().any(|k| k.starts_with(r)), "{r}: {results:?}");
    }
}

#[test]
fn old_eliminations_are_grouped_by_consecutive_player_lost_events() {
    use kiln_engine::{Event, LossReason};
    let p = mettle_types::PlayerId;
    let events = vec![
        Event::TurnBegan {
            number: 1,
            active: p(0),
        },
        Event::PlayerLost {
            player: p(0),
            reason: LossReason::DrewFromEmptyLibrary,
        },
        Event::PlayerLost {
            player: p(1),
            reason: LossReason::DrewFromEmptyLibrary,
        },
        Event::PlayerLeft { player: p(0) },
        Event::PlayerLeft { player: p(1) },
        Event::TurnBegan {
            number: 2,
            active: p(2),
        },
        Event::PlayerLost {
            player: p(2),
            reason: LossReason::Conceded,
        },
    ];
    let got: Vec<(u8, u32, u32, u32)> = old_eliminations(&events)
        .iter()
        .map(|e| (e.player, e.turn, e.own_turn, e.group))
        .collect();
    assert_eq!(got, vec![(0, 1, 1, 0), (1, 1, 0, 0), (2, 2, 1, 1)]);
}

#[test] // CR 704.3: the losses of a group happen at once
fn old_eliminations_list_a_group_in_seat_order() {
    // The old engine logged P4's loss at 0 life before P2's to commander
    // damage, both found by one check (e4h-real, Task 9); mettle-core
    // records a group in seat order. Groups keep their order.
    use kiln_engine::{Event, LossReason};
    let p = mettle_types::PlayerId;
    let lost = |player, reason| Event::PlayerLost {
        player: p(player),
        reason,
    };
    let events = vec![
        Event::TurnBegan {
            number: 5,
            active: p(0),
        },
        lost(3, LossReason::ZeroLife),
        lost(1, LossReason::CommanderDamage),
        Event::PlayerLeft { player: p(3) },
        lost(2, LossReason::ZeroLife),
    ];
    let got: Vec<(u8, String, u32)> = old_eliminations(&events)
        .iter()
        .map(|e| (e.player, e.reason.clone(), e.group))
        .collect();
    assert_eq!(
        got,
        vec![
            (1, "CommanderDamage".to_owned(), 0),
            (3, "ZeroLife".to_owned(), 0),
            (2, "ZeroLife".to_owned(), 1)
        ]
    );
}

#[test]
fn a_scripted_game_reports_its_inputs_and_matches() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    // Like a p2-s60 smoke game; the script makes the starting player take a
    // mulligan at the first decision (CR 103.5), then the AI streams play on.
    let spec = GameSpec {
        players: 2,
        deck_size: 60,
        starting_life: 20,
        max_turns: 30,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 500,
        keep_permille: 500,
        concede_permille: 0,
        checks: true,
        seed: 7,
        deck: DeckKind::Lands,
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 0,
    };
    let report = run_game(&cards, &spec, &[Input::Choose(1)]);
    assert!(report.divergence.is_none(), "{:?}", report.divergence);
    assert_eq!(report.inputs.first(), Some(&Input::Choose(1)));
    assert_eq!(report.inputs.len() as u64, report.decisions);
    assert!(
        report.tags.get("Mulligan").copied().unwrap_or(0) >= 2,
        "{:?}",
        report.tags
    );
    assert!(report.end.is_some());
    assert_eq!(report.decks.len(), 2);
    assert!(report.decks.iter().all(|d| d.len() == 60));
}

#[test] // plan E4b, Task 10: the harness's decision cap
fn a_game_that_reaches_its_decision_cap_stops_as_capped() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let spec = GameSpec {
        players: 2,
        deck_size: 60,
        starting_life: 20,
        max_turns: 30,
        max_decisions: 25,
        pass_permille: 500,
        keep_permille: 500,
        concede_permille: 0,
        checks: true,
        seed: 7,
        deck: DeckKind::Lands,
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 0,
    };
    let capped = run_game(&cards, &spec, &[]);
    assert!(capped.divergence.is_none(), "{:?}", capped.divergence);
    assert_eq!(capped.decisions, 25);
    assert_eq!(
        capped.end.as_ref().map(|e| e.result.as_str()),
        Some("capped at 25 decisions")
    );
    // Without the cap the same game goes on past it, with the same inputs
    // up to the cap, to a real end.
    let full = run_game(
        &cards,
        &GameSpec {
            max_decisions: DEFAULT_MAX_DECISIONS,
            ..spec
        },
        &[],
    );
    assert!(full.divergence.is_none(), "{:?}", full.divergence);
    assert!(full.decisions > 25, "{}", full.decisions);
    assert_eq!(full.inputs.get(..25), Some(&capped.inputs[..]));
    assert!(
        full.end
            .as_ref()
            .is_some_and(|e| e.result != "none" && !e.result.starts_with("capped")),
        "{:?}",
        full.end
    );
}

#[test]
fn a_refused_input_stops_the_game_with_what_reproduces_it() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let spec = GameSpec {
        players: 3,
        deck_size: 40,
        starting_life: 20,
        max_turns: 10,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 500,
        keep_permille: 500,
        concede_permille: 0,
        checks: true,
        seed: 11,
        deck: DeckKind::Lands,
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 0,
    };
    // The first decision is a mulligan (two options): option 5 is refused by both.
    let report = run_game(&cards, &spec, &[Input::Choose(5)]);
    let d = report.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(
        (d.kind, d.decision, d.turn, d.step.as_str()),
        (DivergenceKind::Decision, 0, 0, "Untap")
    );
    assert!(d.old.contains("OutOfRange") && d.new.contains("OutOfRange"));
    assert_eq!(d.explained, None);
    assert!(d.old_summary.is_some() && d.new_summary.is_some());
    assert!(!d.old_events.is_empty() && d.old_events.len() <= 12);
    assert!(!d.new_events.is_empty() && d.new_events.len() <= 12);
    assert_eq!(report.inputs, vec![Input::Choose(5)]);
    assert_eq!((report.decisions, report.end), (0, None));
}

#[test]
fn the_same_setup_refusal_from_both_engines_is_no_divergence() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    for players in [1, 9] {
        let spec = GameSpec {
            players,
            deck_size: 40,
            starting_life: 20,
            max_turns: 10,
            max_decisions: DEFAULT_MAX_DECISIONS,
            pass_permille: 500,
            keep_permille: 500,
            concede_permille: 0,
            checks: true,
            seed: 3,
            deck: DeckKind::Lands,
            pilots: Pilots::Random,
            concede_other_permille: 0,
            game: 0,
        };
        let report = run_game(&cards, &spec, &[]);
        assert_eq!(report.divergence, None, "{players} players");
        assert_eq!(
            (report.decisions, report.end),
            (0, None),
            "{players} players"
        );
    }
}

#[test]
fn the_report_does_not_depend_on_the_thread_count() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let configs = &smoke()[..2];
    assert_eq!(
        run_suite(&cards, configs, Some(1)),
        run_suite(&cards, configs, Some(3))
    );
}

#[test]
fn spell_games_match_decision_by_decision() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let mut tags = std::collections::BTreeSet::new();
    for seed in 0..12 {
        let spec = GameSpec {
            players: 2 + (seed % 3) as usize,
            deck_size: 40,
            starting_life: 20,
            max_turns: 60,
            max_decisions: DEFAULT_MAX_DECISIONS,
            pass_permille: 300,
            keep_permille: 700,
            concede_permille: 0,
            checks: true,
            seed,
            deck: DeckKind::Spells { land_permille: 450 },
            pilots: Pilots::Random,
            concede_other_permille: 0,
            game: 0,
        };
        let r = run_game(&cards, &spec, &[]);
        assert!(r.divergence.is_none(), "seed {seed}: {:?}", r.divergence);
        tags.extend(r.tags.keys().cloned());
    }
    for tag in ["ChooseTarget", "PayMana", "Priority"] {
        assert!(tags.contains(tag), "{tag}: {tags:?}");
    }
}

#[test]
fn greedy_pilots_and_concessions_of_others_match() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let mut conceded_others = 0;
    for seed in 0..10 {
        let spec = GameSpec {
            players: 4,
            deck_size: 40,
            starting_life: 20,
            max_turns: 80,
            max_decisions: DEFAULT_MAX_DECISIONS,
            pass_permille: 300,
            keep_permille: 700,
            concede_permille: 3,
            checks: true,
            seed,
            deck: DeckKind::Spells { land_permille: 400 },
            pilots: if seed % 2 == 0 {
                Pilots::Greedy
            } else {
                Pilots::Random
            },
            concede_other_permille: 8,
            game: 0,
        };
        let r = run_game(&cards, &spec, &[]);
        assert!(
            r.divergence.as_ref().is_none_or(|d| d.explained.is_some()),
            "seed {seed}: {:?}",
            r.divergence
        );
        conceded_others += r
            .inputs
            .iter()
            .filter(|i| matches!(i, Input::ConcedeSeat(_)))
            .count();
    }
    assert!(conceded_others > 0);
}

/// A 4-player E4f game, with commanders (CR 903.6), to its end. Seed 1: a
/// commander is cast from the command zone (CR 903.8), and its owner is
/// offered to put it back there
/// (CR 903.9a).
#[test] // plan E4f, Task 7
fn a_commander_game_agrees_to_the_end() {
    let cards = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
    let spec = GameSpec {
        players: 4,
        deck_size: 60,
        starting_life: 40,
        max_turns: 60,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        seed: 1,
        deck: DeckKind::E4f { land_permille: 400 },
        pilots: Pilots::Greedy,
        concede_other_permille: 0,
        game: 0,
    };
    let r = run_game(&cards, &spec, &[]);
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    assert!(r.end.is_some_and(|e| !e.is_capped()));
    assert!(r.command_casts > 0);
    assert!(r.commander_offers > 0);
}

/// A 4-player E4g game, with the E4f commanders, to its end (plan E4g,
/// decided 12). Seed 8 stops at the turn limit; on the way a player begins
/// the game with a card from their opening hand (CR 103.6a), abilities are
/// activated from a hand (CR 113.6m), mana that can be spent only on some
/// spells is added (CR 106.6) and a trigger fires when a permanent becomes
/// tapped (CR 603.2e).
#[test] // plan E4g, Task 6
fn an_e4g_game_agrees_to_the_end() {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let spec = GameSpec {
        players: 4,
        deck_size: 60,
        starting_life: 40,
        max_turns: 60,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        seed: 8,
        deck: DeckKind::E4g { land_permille: 400 },
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 0,
    };
    let r = run_game(&cards, &spec, &[]);
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    assert!(r.end.as_ref().is_some_and(|e| !e.is_capped()));
    assert_eq!(
        (
            r.opening_hand_actions,
            r.hand_activations,
            r.restricted_mana,
            r.tapped_triggers,
        ),
        (1, 2, 1, 16)
    );
}

/// A 4-player E4h game, with the E4h commanders, to its end (plan E4h,
/// Task 7). Seed 1063 stops at the turn limit; on the way attack triggers
/// are put on the stack (CR 508.3a), tokens enter attacking (CR 508.4), a
/// combat phase is added (CR 500.8), and a permanent is exiled and returns
/// (CR 400.7). Of the four mechanisms the plan asks for, a cast from a
/// graveyard (CR 601.3) is the one no seed of 1 to 1700 has together with
/// the others; seed 855 has one with attack triggers and tokens entering
/// attacking.
#[test] // plan E4h, Task 7
fn an_e4h_game_agrees_to_the_end() {
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let spec = |seed| GameSpec {
        players: 4,
        deck_size: 60,
        starting_life: 40,
        max_turns: 60,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        seed,
        deck: DeckKind::E4h { land_permille: 400 },
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 0,
    };
    let counts = |r: &GameReport| {
        (
            r.attack_triggers,
            r.entered_attacking,
            r.extra_combats,
            r.graveyard_casts,
            r.flickered,
        )
    };
    let r = run_game(&cards, &spec(1063), &[]);
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    assert!(r.end.as_ref().is_some_and(|e| !e.is_capped()));
    assert_eq!(counts(&r), (2, 2, 1, 0, 1));
    let r = run_game(&cards, &spec(855), &[]);
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    assert!(r.end.as_ref().is_some_and(|e| !e.is_capped()));
    assert_eq!(counts(&r), (2, 2, 0, 1, 0));
}

/// A game stopped by a divergence counts its casts from the command zone and
/// its commander damage losses as a finished one does: seed 3 has both, and
/// the same game with its last input replaced by one neither engine takes
/// still reports them.
#[test] // plan E4f, Task 8: a follow-up of Task 7's review
fn a_stopped_commander_game_keeps_its_commander_counts() {
    let cards = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
    let spec = GameSpec {
        players: 4,
        deck_size: 60,
        starting_life: 40,
        max_turns: 500,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: false,
        seed: 3,
        deck: DeckKind::E4f { land_permille: 400 },
        pilots: Pilots::Greedy,
        concede_other_permille: 0,
        game: 0,
    };
    let whole = run_game(&cards, &spec, &[]);
    assert!(whole.divergence.is_none(), "{:?}", whole.divergence);
    assert!(whole.command_casts > 0);
    assert!(whole.commander_damage_losses > 0);
    let mut script = whole.inputs.clone();
    script.pop();
    script.push(Input::Choose(u32::MAX));
    let stopped = run_game(&cards, &spec, &script);
    assert!(stopped.divergence.is_some());
    assert_eq!(stopped.command_casts, whole.command_casts);
    assert!(stopped.commander_damage_losses > 0);
}
