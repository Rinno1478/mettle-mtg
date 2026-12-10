//! KD-1 is recognised as exactly the old engine's empty first turn.

use mettle_parity::cards::card_sets;
use mettle_parity::known::explain;
use mettle_parity::run::{DeckKind, Divergence, DivergenceKind, GameSpec, Input, Pilots, run_game};
use mettle_parity::snapshot::{PlayerSummary, PublicSummary, StackSummary};
use mettle_parity::suite::Config;

fn spec() -> GameSpec {
    GameSpec {
        players: 3,
        deck_size: 60,
        starting_life: 20,
        max_turns: 30,
        pass_permille: 500,
        keep_permille: 850,
        concede_permille: 0,
        checks: true,
        seed: 11,
        deck: DeckKind::Lands,
        pilots: Pilots::Random,
        concede_other_permille: 0,
    }
}

#[test]
fn starting_player_leaving_before_turn_one_is_explained() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let r = run_game(&cards, &spec(), &[Input::Concede]);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("the old engine's ghost turn 1 must show up"));
    assert_eq!(
        (d.kind, d.turn, d.explained),
        (DivergenceKind::Summary, 1, Some("KD-1"))
    );
}

fn summary(turn: u32, active: u8, in_game: [bool; 3]) -> PublicSummary {
    PublicSummary {
        turn,
        active,
        step: "Upkeep".to_owned(),
        players: in_game
            .iter()
            .map(|g| PlayerSummary {
                in_game: *g,
                life: 20,
                hand: Vec::new(),
                library: Vec::new(),
                graveyard: Vec::new(),
                mana_pool: [0; 6],
                lands_played: 0,
                mulligans: 0,
            })
            .collect(),
        battlefield: Vec::new(),
        exile: Vec::new(),
        stack: Vec::new(),
    }
}

fn divergence(kind: DivergenceKind, old: PublicSummary, new: PublicSummary) -> Divergence {
    Divergence {
        kind,
        decision: 3,
        turn: old.turn,
        step: old.step.clone(),
        old: String::new(),
        new: String::new(),
        old_summary: Some(old),
        new_summary: Some(new),
        old_events: Vec::new(),
        new_events: Vec::new(),
        explained: None,
    }
}

#[test]
fn kd1_does_not_explain_other_divergences() {
    use DivergenceKind::{Decision, Summary};
    let gone = [false, true, true];
    // The shape KD-1 is: the old engine's active player left, the new one is the next in the game.
    assert_eq!(
        explain(&divergence(
            Summary,
            summary(1, 0, gone),
            summary(1, 1, gone)
        )),
        Some("KD-1")
    );
    // A Decision divergence, even with the same summaries.
    assert_eq!(
        explain(&divergence(
            Decision,
            summary(1, 0, gone),
            summary(1, 1, gone)
        )),
        None
    );
    // Turn 1, but the old active player is still in the game.
    let all = [true; 3];
    assert_eq!(
        explain(&divergence(Summary, summary(1, 0, all), summary(1, 1, all))),
        None
    );
    // Later than turn 1.
    assert_eq!(
        explain(&divergence(
            Summary,
            summary(2, 0, gone),
            summary(2, 1, gone)
        )),
        None
    );
    // The new engine began with the wrong player (not the next one in the game).
    assert_eq!(
        explain(&divergence(
            Summary,
            summary(1, 0, gone),
            summary(1, 2, gone)
        )),
        None
    );
    // Something besides the active player differs.
    let mut other = summary(1, 1, gone);
    other.players[1].life = 19;
    assert_eq!(
        explain(&divergence(Summary, summary(1, 0, gone), other)),
        None
    );
    // Or one of the fields E2 added: a mulligan count, a stack item.
    let mut other = summary(1, 1, gone);
    other.players[2].mulligans = 1;
    assert_eq!(
        explain(&divergence(Summary, summary(1, 0, gone), other)),
        None
    );
    let mut other = summary(1, 1, gone);
    other.stack.push(StackSummary {
        name: "Test Renewal".to_owned(),
        controller: 1,
        targets: Vec::new(),
        ability: None,
        modes: Vec::new(),
    });
    assert_eq!(
        explain(&divergence(Summary, summary(1, 0, gone), other)),
        None
    );
}

#[test] // CR 733.1
fn a_rewound_cast_is_explained() {
    // old: P1's Test Murder on the stack (no targets); new: the same card last in P1's hand.
    let mut old = summary(4, 0, [true, true, false]);
    old.stack = vec![StackSummary {
        name: "Test Murder".into(),
        controller: 0,
        targets: vec![],
        ability: None,
        modes: Vec::new(),
    }];
    let mut new = summary(4, 0, [true, true, false]);
    new.players[0].hand.push("Test Murder".into());
    assert_eq!(
        explain(&divergence(
            DivergenceKind::Decision,
            old.clone(),
            new.clone()
        )),
        Some("KD-2")
    );
    // Anything else different too: not explained.
    new.players[1].life = 19;
    assert_eq!(
        explain(&divergence(DivergenceKind::Decision, old, new)),
        None
    );
}

/// The rewound shape of `a_rewound_cast_is_explained`, with one thing changed.
fn rewound_pair() -> (PublicSummary, PublicSummary) {
    let mut old = summary(4, 0, [true, true, false]);
    old.stack = vec![StackSummary {
        name: "Test Murder".into(),
        controller: 0,
        targets: vec![],
        ability: None,
        modes: Vec::new(),
    }];
    let mut new = summary(4, 0, [true, true, false]);
    new.players[0].hand.push("Test Murder".into());
    (old, new)
}

#[test] // CR 733.1, spec §5.9: a test that reproduces it
fn a_rewound_cast_against_the_old_engine_is_explained() {
    // A 3-player spell game: P1's Murder has only one target, the Wall of
    // the player who concedes while the target is being chosen.
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let c = Config {
        name: "kd2".into(),
        players: 3,
        deck_size: 40,
        starting_life: 20,
        max_turns: 80,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        games: 1,
        seed: 0x5EED_0000,
        first_game: 0,
        deck: DeckKind::Spells { land_permille: 400 },
        pilots: Pilots::Random,
        concede_other_permille: 2,
    };
    let r = run_game(&cards, &c.spec(1352), &[]);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-2"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-2"))
    );
    assert!(
        matches!(r.inputs.last(), Some(Input::ConcedeSeat(_))),
        "the last input was {:?}",
        r.inputs.last()
    );
}

#[test] // CR 733.1
fn kd2_refuses_what_is_not_the_exact_rewind() {
    use DivergenceKind::Decision;
    let refused = |old: PublicSummary, new: PublicSummary| {
        assert_eq!(explain(&divergence(Decision, old, new)), None);
    };
    // (a) A different card went to the hand.
    let (old, mut new) = rewound_pair();
    new.players[0].hand = vec!["Test Bolt".into()];
    refused(old, new);
    // (b) The card went to another player's hand.
    let (old, mut new) = rewound_pair();
    new.players[0].hand.clear();
    new.players[1].hand.push("Test Murder".into());
    refused(old, new);
    // (c) The card is in the hand but not last.
    let (old, mut new) = rewound_pair();
    new.players[0].hand.push("Test Island".into());
    refused(old, new);
    // (d) The old top is an ability, not a spell.
    let (mut old, new) = rewound_pair();
    old.stack[0].ability = Some(0);
    refused(old, new);
    // The new engine still has the spell on its stack.
    let (old, mut new) = rewound_pair();
    new.players[0].hand.clear();
    new.stack = old.stack.clone();
    refused(old, new);
}

#[test] // CR 733.1
fn kd2_explains_only_decision_and_summary_divergences() {
    use DivergenceKind::{Decision, Ending, Setup, Summary};
    let (old, new) = rewound_pair();
    for kind in [Decision, Summary] {
        assert_eq!(
            explain(&divergence(kind, old.clone(), new.clone())),
            Some("KD-2")
        );
    }
    // (e) Any other kind, same shape.
    for kind in [Setup, Ending] {
        assert_eq!(explain(&divergence(kind, old.clone(), new.clone())), None);
    }
}
