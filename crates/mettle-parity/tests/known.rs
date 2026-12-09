//! KD-1 is recognised as exactly the old engine's empty first turn.

use mettle_parity::cards::card_sets;
use mettle_parity::known::explain;
use mettle_parity::run::{DeckKind, Divergence, DivergenceKind, GameSpec, Input, Pilots, run_game};
use mettle_parity::snapshot::{PlayerSummary, PublicSummary, StackSummary};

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
