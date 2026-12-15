//! Each known difference is recognised as exactly its shape and nothing
//! else, and a lockstep game reproduces it against the old engine (spec
//! §5.9). KD-3 and KD-4 are reproduced by scripts: an unscripted E3a game's
//! first inputs, then another seat's concession ([`conceding_at`]), found by
//! the `#[ignore]`d search [`find_kd_scripts`]. So are KD-2 for an activation
//! and KD-3 for a mana ability's cost, in E3b games, found by
//! [`find_e3b_kd_scripts`].

use mettle_parity::cards::{
    CardSets, card_sets, card_sets_e3, card_sets_e3b, card_sets_e3b_with_rod,
};
use mettle_parity::decks::{e3_deck, e3b_deck, e3b_rod_deck};
use mettle_parity::known::explain;
use mettle_parity::run::{
    DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input, Pilots, run_game,
};
use mettle_parity::snapshot::{
    DecisionDetail, DecisionSnapshot, ObjRef, PermanentSummary, PlayerSummary, PublicSummary,
    StackSummary, TargetRef,
};
use mettle_parity::suite::Config;
use mettle_types::PlayerId;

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
        last_input: None,
        previous: None,
        previous_summary: None,
        old_decision: None,
        new_decision: None,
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
    // (d) The old top is an ability: no card goes to a hand.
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

/// P1's Test Rod, untapped, and P2's Test Wall on the battlefield; the old
/// stack holds P1's activation of the Rod (ability 1) aimed at the Wall.
fn rewound_activation_pair() -> (PublicSummary, PublicSummary) {
    let permanent = |name: &str, owner: u8| PermanentSummary {
        name: name.to_owned(),
        owner,
        controller: owner,
        tapped: false,
        damage: 0,
    };
    let mut new = summary(4, 0, [true, true, false]);
    new.battlefield = vec![permanent("Test Rod", 0), permanent("Test Island", 0)];
    let mut old = new.clone();
    old.stack = vec![StackSummary {
        name: "Test Rod".into(),
        controller: 0,
        targets: vec![TargetRef::Object(obj("Test Wall", "Battlefield", 2))],
        ability: Some(0),
        modes: Vec::new(),
    }];
    (old, new)
}

/// The shape of a rewound activation: P3 conceded at the target choice of
/// P1's Test Rod (the state before is the new one, with P3 still in).
fn rewound_activation(kind: DivergenceKind) -> Divergence {
    let (old, new) = rewound_activation_pair();
    let mut before = new.clone();
    before.players[2].in_game = true;
    let target = DecisionDetail::ChooseTarget {
        spell: obj("Test Rod", "Battlefield", 0),
        slot: 0,
        targets: vec![Some(TargetRef::Object(obj("Test Wall", "Battlefield", 2)))],
    };
    let mut d = divergence(kind, old, new);
    d.previous_summary = Some(before);
    d.last_input = Some(Input::ConcedeSeat(2));
    d.previous = Some(decision(30, "ChooseTarget", 0, target));
    d
}

#[test] // CR 602.2b, 733.1
fn a_rewound_activation_is_explained_only_as_the_ability_leaving() {
    use DivergenceKind::{Decision, Ending, Summary};
    for kind in [Decision, Summary] {
        assert_eq!(explain(&rewound_activation(kind)), Some("KD-2"));
    }
    assert_eq!(explain(&rewound_activation(Ending)), None);
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = rewound_activation(Decision);
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    let summaries = |d: &mut Divergence, f: &dyn Fn(&mut PublicSummary, &mut PublicSummary)| {
        if let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) {
            f(old, new);
        }
    };
    // The new engine still has the ability on its stack.
    refused(&|d| summaries(d, &|old, new| new.stack = old.stack.clone()));
    // The source is not a permanent its controller controls in the new state.
    refused(&|d| summaries(d, &|_, new| new.battlefield[0].name = "Test Island".into()));
    refused(&|d| summaries(d, &|_, new| new.battlefield[0].controller = 1));
    refused(&|d| {
        summaries(d, &|_, new| {
            new.battlefield.remove(0);
        });
    });
    // Another Test Rod elsewhere on the battlefield does not stand in for it.
    refused(&|d| {
        summaries(d, &|_, new| {
            new.battlefield[0].name = "Test Island".into();
            new.battlefield[1].name = "Test Rod".into();
        });
    });
    // The source's definition is not the item's.
    refused(&|d| summaries(d, &|old, _| old.stack[0].name = "Test Signet".into()));
    // The source's state differs, or a card went to the hand.
    refused(&|d| summaries(d, &|_, new| new.battlefield[0].tapped = true));
    refused(&|d| summaries(d, &|_, new| new.players[0].hand.push("Test Rod".into())));
    refused(&|d| summaries(d, &|_, new| new.players[1].life = 19));
    // The old top is not the only difference: another item stays below it.
    refused(&|d| {
        summaries(d, &|old, _| {
            old.stack.insert(0, spell("Test Bolt", 1));
        });
    });
    // No concession was the last input, or the one given at another choice.
    refused(&|d| d.last_input = None);
    refused(&|d| d.last_input = Some(Input::Choose(0)));
    refused(&|d| d.previous = None);
    refused(&|d| d.previous_summary = None);
    refused(&|d| d.previous = Some(priority(30, 0)));
    // The target choice is of another source, or of one not on the battlefield.
    refused(&|d| {
        d.previous = Some(decision(
            30,
            "ChooseTarget",
            0,
            DecisionDetail::ChooseTarget {
                spell: obj("Test Rod", "Stack", 0),
                slot: 0,
                targets: Vec::new(),
            },
        ));
    });
    refused(&|d| {
        d.previous = Some(decision(
            30,
            "ChooseTarget",
            0,
            DecisionDetail::ChooseTarget {
                spell: obj("Test Island", "Battlefield", 1),
                slot: 0,
                targets: Vec::new(),
            },
        ));
    });
    // The Rod's owner is the conceding seat: it left, so it cannot be here.
    refused(&|d| d.last_input = Some(Input::ConcedeSeat(0)));
}

/// A 3-player game of E3a decks with random pilots, where only the script
/// concedes.
fn e3_spec(seed: u64) -> GameSpec {
    GameSpec {
        players: 3,
        deck_size: 40,
        starting_life: 20,
        max_turns: 40,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        seed,
        deck: DeckKind::E3 { land_permille: 400 },
        pilots: Pilots::Random,
        concede_other_permille: 0,
    }
}

/// The game of `spec` played by its AI streams up to `len` inputs, then
/// `seat` concedes (CR 104.3a): the script is the unscripted game's first
/// `len` inputs and `ConcedeSeat(seat)`.
fn conceding_at(cards: &CardSets, spec: &GameSpec, len: usize, seat: u8) -> GameReport {
    let played = run_game(cards, spec, &[]);
    let mut script = played
        .inputs
        .get(..len)
        .unwrap_or_else(|| panic!("the game has {} inputs", played.inputs.len()))
        .to_vec();
    script.push(Input::ConcedeSeat(seat));
    run_game(cards, spec, &script)
}

/// The old engine's decision before each of `inputs` and the seats in the
/// game then, replaying `spec`'s E3a or E3b game on the old engine alone.
fn old_decisions(
    cards: &CardSets,
    spec: &GameSpec,
    inputs: &[Input],
) -> Vec<(DecisionSnapshot, Vec<u8>)> {
    let decks = (0..spec.players)
        .map(|seat| {
            let deck = match spec.deck {
                DeckKind::E3 { land_permille } => {
                    e3_deck(spec.seed, seat, spec.deck_size, land_permille)
                }
                DeckKind::E3b { land_permille } => {
                    e3b_deck(spec.seed, seat, spec.deck_size, land_permille)
                }
                DeckKind::E3bRod { land_permille } => {
                    e3b_rod_deck(spec.seed, seat, spec.deck_size, land_permille)
                }
                _ => panic!("an E3a or E3b game"),
            };
            deck.iter().map(|i| cards.old_ids[*i as usize]).collect()
        })
        .collect();
    let mut g = kiln_engine::Game::new(
        cards.old.clone(),
        &kiln_engine::GameSetup {
            rules: kiln_engine::GameRules {
                starting_life: spec.starting_life,
                starting_hand_size: 7,
                max_hand_size: 7,
                turn_limit: Some(spec.max_turns),
                log_events: true,
            },
            decks,
            seed: spec.seed,
            first_player: None,
            commanders: Vec::new(),
        },
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let mut out = Vec::new();
    for input in inputs {
        let Some(d) = DecisionSnapshot::of_old(&g) else {
            break;
        };
        let seats = (0..spec.players)
            .filter_map(|s| u8::try_from(s).ok())
            .filter(|s| g.player_state(PlayerId(*s)).in_game())
            .collect();
        match *input {
            Input::Choose(o) => g.apply_option(o).unwrap_or_else(|e| panic!("{e:?}")),
            Input::Concede => assert!(g.concede(PlayerId(d.player))),
            Input::ConcedeSeat(p) => assert!(g.concede(PlayerId(p))),
        }
        out.push((d, seats));
    }
    out
}

/// Finds the seeds and script lengths of the KD-3 and KD-4 tests, and shows
/// what a concession does at those places: in unscripted E3a games, at each
/// effect payment (a `PayMana` for Test Tax or Test Pierce after an
/// answered `Optional{PayUnless}`) and each Parity Pact question (an
/// `Optional{May}` about a card in exile), every seat in the game concedes in
/// turn, the asker too. Prints each unexplained divergence and a tally. Run
/// in release (about 6 minutes): `cargo test --release -p mettle-parity
/// --test known -- --ignored --nocapture find_kd_scripts`.
#[test]
#[ignore = "a search tool; its finds are pinned below"]
fn find_kd_scripts() {
    let cards = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
    let mut tally: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for seed in 0..400 {
        let spec = e3_spec(seed);
        let played = run_game(&cards, &spec, &[]);
        let old = old_decisions(&cards, &spec, &played.inputs);
        for (k, (d, seats)) in old.iter().enumerate() {
            let payment = matches!(&d.detail, DecisionDetail::PayMana { spell, .. }
                if spell.zone == "Stack")
                && k > 0
                && matches!(&old[k - 1].0.detail, DecisionDetail::Optional { kind, .. } if kind == "PayUnless");
            let pact = matches!(&d.detail, DecisionDetail::Optional { source, kind }
                if kind == "May" && source.zone == "Exile");
            if !payment && !pact {
                continue;
            }
            for seat in seats {
                let r = conceding_at(&cards, &spec, k, *seat);
                let what = format!(
                    "{} {}",
                    if payment { "payment" } else { "pact" },
                    if *seat == d.player { "asker" } else { "other" }
                );
                let outcome = r.divergence.as_ref().map_or("none".to_owned(), |x| {
                    format!("{:?} {:?}", x.kind, x.explained)
                });
                *tally.entry(format!("{what}: {outcome}")).or_default() += 1;
                if let Some(x) = r.divergence.as_ref().filter(|x| x.explained.is_none()) {
                    println!(
                        "{what} seed {seed} len {k} seat {seat}: {:?}\n  old: {}\n  new: {}",
                        x.kind, x.old, x.new
                    );
                }
            }
        }
    }
    for (outcome, n) in &tally {
        println!("{outcome}: {n}");
    }
}

/// A 3-player game of E3b decks (Test Rod among them if `rod`) with random
/// pilots, where only the script concedes.
fn e3b_spec(seed: u64, rod: bool) -> GameSpec {
    let land_permille = 400;
    GameSpec {
        deck: if rod {
            DeckKind::E3bRod { land_permille }
        } else {
            DeckKind::E3b { land_permille }
        },
        ..e3_spec(seed)
    }
}

/// Finds the seeds and script lengths of the E3b tests, and shows what a
/// concession does at those places, in unscripted E3b games, every seat in
/// the game conceding in turn, the decider too: at each target chosen for an
/// activated ability of Test Rod (`rod`), at each payment nested in a mana
/// ability (a `PayMana` for a permanent on the battlefield), at each cost
/// chosen for a spell (`ChooseCost`) and at each target chosen when it is the
/// only candidate of a spell on the stack. Prints each divergence with what
/// explains it, and a tally. Run in release: `cargo test --release
/// -p mettle-parity --test known -- --ignored --nocapture find_e3b_kd_scripts`.
#[test]
#[ignore = "a search tool; its finds are pinned below"]
fn find_e3b_kd_scripts() {
    const SEEDS: u64 = 120;
    let rod_cards = card_sets_e3b_with_rod().unwrap_or_else(|e| panic!("{e}"));
    let cards = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
    let mut tally: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for seed in 0..SEEDS {
        for rod in [true, false] {
            let cards = if rod { &rod_cards } else { &cards };
            let spec = e3b_spec(seed, rod);
            let played = run_game(cards, &spec, &[]);
            let old = old_decisions(cards, &spec, &played.inputs);
            for (k, (d, seats)) in old.iter().enumerate() {
                let activation = rod
                    && matches!(&d.detail, DecisionDetail::ChooseTarget { spell, .. }
                        if spell.zone == "Battlefield" && spell.name == "Test Rod");
                let nested = matches!(&d.detail, DecisionDetail::PayMana { spell, .. }
                    if spell.zone == "Battlefield");
                let cost = matches!(&d.detail, DecisionDetail::ChooseCost { .. });
                let only = matches!(&d.detail, DecisionDetail::ChooseTarget { spell, targets, .. }
                    if spell.zone == "Stack" && targets.len() == 1);
                if !activation && !nested && !cost && !only {
                    continue;
                }
                for seat in seats {
                    let r = conceding_at(cards, &spec, k, *seat);
                    let kind = if activation {
                        "rod target"
                    } else if nested {
                        "nested payment"
                    } else if cost {
                        "cost"
                    } else {
                        "only target"
                    };
                    let what = format!(
                        "{kind} {}",
                        if *seat == d.player {
                            "decider"
                        } else {
                            "other"
                        }
                    );
                    let outcome = r.divergence.as_ref().map_or("none".to_owned(), |x| {
                        format!("{:?} {:?}", x.kind, x.explained)
                    });
                    *tally.entry(format!("{what}: {outcome}")).or_default() += 1;
                    if let Some(x) = r.divergence.as_ref().filter(|x| x.explained.is_none()) {
                        println!(
                            "{what} seed {seed} len {k} seat {seat}: {:?}\n  old: {}\n  new: {}",
                            x.kind, x.old, x.new
                        );
                    } else if let Some(x) = &r.divergence {
                        println!("{what} seed {seed} len {k} seat {seat}: {:?}", x.explained);
                    }
                }
            }
        }
    }
    for (outcome, n) in &tally {
        println!("{outcome}: {n}");
    }
}

/// `spec`'s game with `seat` conceding after its first `len` inputs
/// ([`conceding_at`]), on the pool with or without Test Rod.
fn e3b_conceding_at(spec: &GameSpec, len: usize, seat: u8) -> GameReport {
    let cards = if matches!(spec.deck, DeckKind::E3bRod { .. }) {
        card_sets_e3b_with_rod()
    } else {
        card_sets_e3b()
    }
    .unwrap_or_else(|e| panic!("{e}"));
    conceding_at(&cards, spec, len, seat)
}

#[test] // CR 602.2b, 733.1, spec §5.9: a test that reproduces it
fn kd2_covers_a_rewound_activation() {
    // Seed 45, with Test Rod in the decks: a player has activated its Test
    // Rod, whose target must be a creature, and is asked for it with one
    // candidate, a creature of P3 (the old engine's decision 631), and P3
    // concedes. The old engine goes on with the ability on the stack;
    // mettle-core rewinds the activation (CR 733.1), and the Rod stays on the
    // battlefield.
    let r = e3b_conceding_at(&e3b_spec(45, true), 631, 2);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-2"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-2")),
        "{d:?}"
    );
    assert_eq!(d.last_input, Some(Input::ConcedeSeat(2)));
    let previous = d.previous.unwrap_or_else(|| panic!("the target"));
    let DecisionDetail::ChooseTarget { spell, targets, .. } = &previous.detail else {
        panic!("{previous:?}")
    };
    // The Rod's activation, whose only candidate left.
    assert_eq!(
        (spell.name.as_str(), spell.zone.as_str()),
        ("Test Rod", "Battlefield")
    );
    assert_eq!(targets.len(), 1, "{targets:?}");
    assert_ne!(previous.player, 2);
    // The old engine's stack still holds the ability, mettle-core's none.
    let old = d.old_summary.unwrap_or_else(|| panic!("the old state"));
    let new = d.new_summary.unwrap_or_else(|| panic!("the new state"));
    assert!(
        old.stack
            .iter()
            .any(|i| i.name == "Test Rod" && i.ability == Some(0))
    );
    assert!(new.stack.iter().all(|i| i.ability.is_none()));
    assert!(new.battlefield.iter().any(|p| p.name == "Test Rod"));
}

#[test] // CR 605.3b, 601.2h, spec §5.9: a test that reproduces it
fn kd3_covers_a_mana_abilitys_cost() {
    // Seed 46: P1 (seat 0) activates its Test Signet, whose cost {1} is paid
    // inside the activation (decision 257 on the old engine), and P3 (seat
    // 2) concedes. The old engine skips the nested payment and adds the
    // mana; mettle-core asks it again.
    let r = e3b_conceding_at(&e3b_spec(46, false), 257, 2);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-3"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-3")),
        "{d:?}"
    );
    assert_eq!(d.last_input, Some(Input::ConcedeSeat(2)));
    let previous = d.previous.unwrap_or_else(|| panic!("the payment"));
    assert!(
        matches!(&previous.detail, DecisionDetail::PayMana { spell, .. }
            if spell.name == "Test Signet" && spell.zone == "Battlefield"),
        "{previous:?}"
    );
    let tag = |x: Option<DecisionSnapshot>| x.map(|x| x.tag);
    assert_ne!(previous.player, 2);
    assert_eq!(tag(d.old_decision.clone()), Some("Priority".to_owned()));
    assert_eq!(tag(d.new_decision), Some("PayMana".to_owned()));
}

#[test] // CR 800.4a, 605.3b, 601.2h
fn the_payer_leaving_a_mana_abilitys_cost_is_no_difference() {
    // The same place as `kd3_covers_a_mana_abilitys_cost`, but the Signet's
    // controller concedes (the payer is the decider): its permanents leave
    // (CR 800.4a), and both engines go on alike, so nothing needs explaining.
    // Both add the Signet's {W}{U} to the departed player's pool (the old
    // engine skips the payment and adds the mana, mettle-core asks the payer,
    // who is gone, nothing and adds it): the summaries, which show every
    // seat's pool, are equal on every later step.
    let spec = e3b_spec(46, false);
    let cards = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
    let played = run_game(&cards, &spec, &[]);
    let old = old_decisions(&cards, &spec, &played.inputs);
    let (d, _) = &old[257];
    assert!(
        matches!(&d.detail, DecisionDetail::PayMana { spell, .. }
        if spell.name == "Test Signet" && spell.zone == "Battlefield"),
        "{d:?}"
    );
    let r = conceding_at(&cards, &spec, 257, d.player);
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    // The game went on past the concession.
    assert!(r.decisions > 257);
}

#[test] // CR 601.2h, 118.12a, spec §5.9: a test that reproduces it
fn kd_3_an_effect_payment_is_asked_again() {
    // Seed 368: Test Tax resolves, its target P1 chose to pay and is asked
    // how (decision 430), and P2 concedes. The old engine had pushed the
    // payment's next part before asking, so it runs that and the Tax ends
    // unpaid; mettle-core asks the same payment again.
    let cards = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
    let r = conceding_at(&cards, &e3_spec(368), 430, 1);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-3"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-3"))
    );
    assert_eq!(d.last_input, Some(Input::ConcedeSeat(1)));
    let previous = d.previous.unwrap_or_else(|| panic!("the payment"));
    assert!(
        matches!(&previous.detail, DecisionDetail::PayMana { spell, .. } if spell.name == "Test Tax"),
        "{previous:?}"
    );
    let tag = |x: Option<DecisionSnapshot>| x.map(|x| x.tag);
    assert_eq!(tag(d.old_decision), Some("Priority".to_owned()));
    assert_eq!(tag(d.new_decision), Some("PayMana".to_owned()));
}

#[test] // CR 601.2h, 118.12a, 800.4a, 608.2c
fn kd_3_a_payment_for_a_spell_whose_owner_left_is_asked_again() {
    // Seed 117: P1's Test Tax resolves, its target P3 chose to pay and is
    // asked how (decision 1022), and P1 concedes. The Tax leaves the game
    // with its owner (CR 800.4a) but its instructions go on (CR 608.2c):
    // mettle-core asks P3 the same payment for a spell that is gone; the
    // old engine skips it.
    let cards = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
    let r = conceding_at(&cards, &e3_spec(117), 1022, 0);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-3"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-3"))
    );
    assert_eq!(d.last_input, Some(Input::ConcedeSeat(0)));
    let new = d.new_decision.unwrap_or_else(|| panic!("the payment"));
    assert!(
        matches!(&new.detail, DecisionDetail::PayMana { spell, .. } if spell.zone == "gone"),
        "{new:?}"
    );
    assert_eq!(Some(new.labels), d.previous.map(|p| p.labels));
}

#[test] // CR 608.2c, spec §5.9: a test that reproduces it
fn kd_4_tainted_pact_exiles_nothing_more() {
    // Seed 91: P3's Parity Pact exiled a card and asks whether to take it
    // (decision 23), and P1 concedes. The old engine runs the asked step
    // again: in release it exiles the next card and asks about that one; in
    // a debug build its assertion panics. mettle-core asks the same question.
    let cards = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
    let r = conceding_at(&cards, &e3_spec(91), 23, 0);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-4"));
    let kind = if cfg!(debug_assertions) {
        DivergenceKind::Panic
    } else {
        DivergenceKind::Decision
    };
    assert_eq!((d.kind, d.explained), (kind, Some("KD-4")), "{d:?}");
    assert_eq!(d.last_input, Some(Input::ConcedeSeat(0)));
    let previous = d.previous.unwrap_or_else(|| panic!("the question"));
    assert!(
        matches!(&previous.detail, DecisionDetail::Optional { source, kind }
            if kind == "May" && source.zone == "Exile"),
        "{previous:?}"
    );
}

fn decision(id: u64, tag: &str, player: u8, detail: DecisionDetail) -> DecisionSnapshot {
    DecisionSnapshot {
        id,
        tag: tag.to_owned(),
        player,
        decider: player,
        cr: String::new(),
        labels: Vec::new(),
        detail,
    }
}

fn obj(name: &str, zone: &str, index: usize) -> ObjRef {
    ObjRef {
        name: name.to_owned(),
        zone: zone.to_owned(),
        index,
    }
}

/// `player` is asked how to pay for `spell`, second from the bottom of the
/// stack.
fn pay(id: u64, player: u8, spell: &str) -> DecisionSnapshot {
    pay_at(id, player, spell, 1)
}

/// `player` is asked how to pay for `spell` at `index` on the stack.
fn pay_at(id: u64, player: u8, spell: &str, index: usize) -> DecisionSnapshot {
    let detail = DecisionDetail::PayMana {
        spell: obj(spell, "Stack", index),
        plans: Vec::new(),
    };
    decision(id, "PayMana", player, detail)
}

fn priority(id: u64, player: u8) -> DecisionSnapshot {
    let detail = DecisionDetail::Priority {
        actions: Vec::new(),
    };
    decision(id, "Priority", player, detail)
}

fn spell(name: &str, controller: u8) -> StackSummary {
    StackSummary {
        name: name.into(),
        controller,
        targets: Vec::new(),
        ability: None,
        modes: Vec::new(),
    }
}

/// The state while P2 is asked to pay for P1's Test Tax, above P3's Test
/// Bolt: each player has cards in hand, library and graveyard.
fn paying() -> PublicSummary {
    let mut before = summary(4, 0, [true; 3]);
    let cards = ["Test Bolt", "Test Wall", "Test Murder"];
    for (player, card) in before.players.iter_mut().zip(cards) {
        player.hand = vec![card.into(), "Test Island".into()];
        player.library = vec!["Test Swamp".into(), card.into()];
        player.graveyard = vec![card.into()];
    }
    before.stack = vec![spell("Test Bolt", 2), spell("Test Tax", 0)];
    before
}

/// `before` once `seat` has left (CR 800.4a): their cards gone, and their
/// items off the stack.
fn left(before: &PublicSummary, seat: usize) -> PublicSummary {
    let mut after = before.clone();
    let player = &mut after.players[seat];
    player.in_game = false;
    player.hand.clear();
    player.library.clear();
    player.graveyard.clear();
    after
        .stack
        .retain(|item| usize::from(item.controller) != seat);
    after
}

/// KD-3's shape: P2 is asked to pay for the Tax and P3 concedes. mettle-core
/// asks P2 again for the Tax, now one place lower, and its state shows only
/// P3 leaving; the old engine gives P1 priority, its Tax in P1's graveyard
/// (the old state is not what KD-3 reads).
fn payment_asked_again() -> Divergence {
    let before = paying();
    let new = left(&before, 2);
    let mut old = new.clone();
    old.stack.clear();
    old.players[0].graveyard.push("Test Tax".into());
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.previous_summary = Some(before);
    d.last_input = Some(Input::ConcedeSeat(2));
    d.previous = Some(pay(30, 1, "Test Tax"));
    d.old_decision = Some(priority(31, 0));
    d.new_decision = Some(pay_at(31, 1, "Test Tax", 0));
    d
}

/// KD-3 when the Tax's controller P1 concedes: the Tax left with them, and
/// mettle-core asks P2 the same payment (same labels) for a spell gone.
fn payment_for_a_spell_gone() -> Divergence {
    let labels = vec![
        "Pay with Test Swamp, Test Swamp".to_owned(),
        "Pay manually".to_owned(),
    ];
    let mut d = payment_asked_again();
    d.new_summary = d.previous_summary.as_ref().map(|before| left(before, 0));
    d.last_input = Some(Input::ConcedeSeat(0));
    d.previous = Some(pay(30, 1, "Test Tax")).map(|mut x| {
        x.labels.clone_from(&labels);
        x
    });
    d.old_decision = Some(priority(31, 1));
    d.new_decision = Some(decision(
        31,
        "PayMana",
        1,
        DecisionDetail::PayMana {
            spell: obj("?", "gone", 0),
            plans: Vec::new(),
        },
    ))
    .map(|mut x| {
        x.labels = labels;
        x
    });
    d
}

#[test] // CR 601.2h, 118.12a
fn kd_3_is_only_a_payment_the_old_engine_skips() {
    // The concession moved the Tax down the stack: still the same spell.
    assert_eq!(explain(&payment_asked_again()), Some("KD-3"));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = payment_asked_again();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // The payer concedes, or the decider does.
    refused(&|d| d.last_input = Some(Input::ConcedeSeat(1)));
    refused(&|d| d.last_input = Some(Input::Concede));
    refused(&|d| d.last_input = Some(Input::Choose(1)));
    // Both engines ask the payment again (a cast's payment).
    refused(&|d| d.old_decision = Some(pay(31, 1, "Test Tax")));
    // mettle-core asks something else: another spell's payment, another
    // player's, or no payment.
    refused(&|d| d.new_decision = Some(pay(31, 1, "Test Pierce")));
    refused(&|d| d.new_decision = Some(pay(31, 0, "Test Tax")));
    refused(&|d| d.new_decision = Some(priority(31, 0)));
    refused(&|d| d.new_decision = None);
    // The last input was not given at a payment for a spell on the stack.
    refused(&|d| d.previous = Some(priority(30, 1)));
    refused(&|d| d.previous = None);
    refused(&|d| {
        d.previous = Some(decision(
            30,
            "PayMana",
            1,
            DecisionDetail::PayMana {
                spell: obj("Test Tax", "Hand(P1)", 0),
                plans: Vec::new(),
            },
        ));
    });
    // Not a decision divergence.
    refused(&|d| d.kind = DivergenceKind::Summary);
}

#[test] // CR 601.2h, 118.12a, 800.4a, 608.2c
fn kd_3_takes_a_spell_gone_only_with_the_seat_that_controlled_it() {
    assert_eq!(explain(&payment_for_a_spell_gone()), Some("KD-3"));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = payment_for_a_spell_gone();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // The seat that conceded controlled another spell, not the Tax.
    refused(&|d| d.last_input = Some(Input::ConcedeSeat(2)));
    // The state at `previous` is missing, or its item there is another
    // spell, or the Tax was the conceding seat's but somewhere else.
    refused(&|d| d.previous_summary = None);
    refused(&|d| {
        if let Some(s) = &mut d.previous_summary {
            s.stack[1].name = "Test Pierce".into();
        }
    });
    refused(&|d| {
        if let Some(s) = &mut d.previous_summary {
            s.stack.swap(0, 1);
            s.stack[0].controller = 0;
            s.stack[1].controller = 2;
        }
    });
    // Other options, or another player asked.
    refused(&|d| {
        if let Some(x) = &mut d.new_decision {
            x.labels.pop();
        }
    });
    refused(&|d| {
        if let Some(x) = &mut d.new_decision {
            x.player = 2;
        }
    });
    // The old engine asks that payment too.
    refused(&|d| d.old_decision = d.new_decision.clone());
}

#[test] // CR 601.2h, 118.12a, 800.4a
fn kd_3_asks_the_same_options_at_the_place_the_concession_leaves() {
    let refused = |fixture: fn() -> Divergence, change: &dyn Fn(&mut Divergence)| {
        let mut d = fixture();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    let labels = |d: &mut Divergence, labels: &[&str]| {
        if let Some(x) = &mut d.new_decision {
            x.labels = labels.iter().map(|l| (*l).to_owned()).collect();
        }
    };
    // The same spell, but other options (another cost, other plans).
    refused(payment_asked_again, &|d| labels(d, &["Pay manually"]));
    refused(payment_for_a_spell_gone, &|d| labels(d, &["Pay manually"]));
    // The Tax not moved down, though P3's Bolt below it left.
    refused(payment_asked_again, &|d| {
        d.new_decision = Some(pay_at(31, 1, "Test Tax", 1));
    });
    // The state then shows another spell at the payment's place.
    refused(payment_asked_again, &|d| {
        if let Some(s) = &mut d.previous_summary {
            s.stack[1].name = "Test Pierce".into();
        }
    });
    // The conceding seat's own spell still on the stack: it must have left.
    refused(payment_for_a_spell_gone, &|d| {
        if let Some(x) = &mut d.new_decision {
            x.detail = DecisionDetail::PayMana {
                spell: obj("Test Tax", "Stack", 1),
                plans: Vec::new(),
            };
        }
    });
    // The old engine asks the payer a payment, even with other options.
    refused(payment_asked_again, &|d| {
        d.old_decision = Some(pay_at(31, 1, "Test Tax", 0)).map(|mut x| {
            x.labels = vec!["Pay manually".to_owned()];
            x
        });
    });
}

#[test] // CR 800.4a
fn kd_3_sees_only_the_conceding_seat_leave() {
    let refused = |change: &dyn Fn(&mut PublicSummary)| {
        let mut d = payment_asked_again();
        if let Some(new) = &mut d.new_summary {
            change(new);
        }
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // Another seat's life, or a card moved in another seat's hand, library
    // or graveyard.
    refused(&|s| s.players[0].life = 19);
    refused(&|s| s.players[1].hand.swap(0, 1));
    refused(&|s| {
        let card = s.players[1].hand.pop();
        s.players[1].graveyard.extend(card);
    });
    refused(&|s| {
        let card = s.players[0].library.pop();
        s.players[0].hand.extend(card);
    });
    refused(&|s| s.players[1].graveyard.clear());
    // A stack item that should have left and did not, or one that left and
    // should not have.
    refused(&|s| s.stack.insert(0, spell("Test Bolt", 2)));
    refused(&|s| s.stack.clear());
    refused(&|s| s.stack[0].targets.push(TargetRef::Player(1)));
    // Neither state can be read.
    let mut d = payment_asked_again();
    d.new_summary = None;
    assert_eq!(explain(&d), None);
    let mut d = payment_asked_again();
    d.previous_summary = None;
    assert_eq!(explain(&d), None);
    // The conceding seat's own cards are not compared: they left.
    let mut d = payment_asked_again();
    if let Some(s) = &mut d.new_summary {
        s.players[2].hand = vec!["Test Bolt".into()];
    }
    assert_eq!(explain(&d), Some("KD-3"));
}

/// P3 is asked whether to take the card Parity Pact exiled (Test Bolt).
fn pact_question(id: u64) -> DecisionSnapshot {
    let detail = DecisionDetail::Optional {
        source: obj("Test Bolt", "Exile", 1),
        kind: "May".to_owned(),
    };
    decision(id, "Optional", 2, detail)
}

/// KD-4's shape in release: P1 concedes while P3's Parity Pact asks about
/// Test Bolt; the old engine has exiled Test Wall, the top of P3's library,
/// and asks about it; mettle-core asks about Test Bolt again.
fn pact_asked_again() -> Divergence {
    let pact = StackSummary {
        name: "Parity Pact".into(),
        controller: 2,
        targets: Vec::new(),
        ability: None,
        modes: Vec::new(),
    };
    let mut new = summary(4, 2, [false, true, true]);
    new.players[2].library = vec!["Test Island".into(), "Test Wall".into()];
    new.exile = vec!["Test Murder".into(), "Test Bolt".into()];
    new.stack = vec![pact];
    let mut old = new.clone();
    old.players[2].library.pop();
    old.exile.push("Test Wall".into());
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.last_input = Some(Input::ConcedeSeat(0));
    d.previous = Some(pact_question(40));
    d.old_decision = Some(pact_question(41)).map(|mut x| {
        x.detail = DecisionDetail::Optional {
            source: obj("Test Wall", "Exile", 2),
            kind: "May".to_owned(),
        };
        x
    });
    d.new_decision = Some(pact_question(41));
    d
}

/// KD-4 when the card the old engine exiled repeats a name (or its library
/// is empty, then with no card exiled): the old Pact ends and goes to P3's
/// graveyard, and the old engine gives P3 priority.
fn pact_finished(exiled: bool) -> Divergence {
    let mut d = pact_asked_again();
    if let (Some(old), Some(new)) = (&mut d.old_summary, &d.new_summary) {
        if !exiled {
            old.clone_from(new);
        }
        old.stack.clear();
        old.players[2].graveyard.push("Parity Pact".into());
    }
    d.old_decision = Some(priority(41, 2));
    d
}

#[test] // CR 608.2c
fn kd_4_is_only_tainted_pact_exiling_again() {
    assert_eq!(explain(&pact_asked_again()), Some("KD-4"));
    // The old engine's step ended the Pact: a repeated name, or no library.
    assert_eq!(explain(&pact_finished(true)), Some("KD-4"));
    assert_eq!(explain(&pact_finished(false)), Some("KD-4"));
    let refused_finished = |change: &dyn Fn(&mut Divergence)| {
        let mut d = pact_finished(true);
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // A Pact in the old graveyard while the new stack lacks it too.
    refused_finished(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.stack.clear();
        }
    });
    // Another card in the old graveyard, or the Pact in another's.
    refused_finished(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.players[2].graveyard = vec!["Test Bolt".into()];
        }
    });
    refused_finished(&|d| {
        if let Some(old) = &mut d.old_summary {
            let pact = old.players[2].graveyard.pop();
            old.players[1].graveyard.extend(pact);
        }
    });
    // The same summaries: neither engine moved anything the other did not.
    refused_finished(&|d| d.old_summary.clone_from(&d.new_summary));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = pact_asked_again();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // mettle-core asks something else: about another card, another
    // player, or no question.
    refused(&|d| {
        if let Some(x) = &mut d.new_decision {
            x.detail = DecisionDetail::Optional {
                source: obj("Test Murder", "Exile", 0),
                kind: "May".to_owned(),
            };
        }
    });
    refused(&|d| {
        if let Some(x) = &mut d.new_decision {
            x.player = 1;
        }
    });
    refused(&|d| d.new_decision = Some(priority(41, 2)));
    // The card went back to another library, or a different card is on top.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            let card = new.players[2].library.pop();
            new.players[1].library.extend(card);
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[2].library.swap(0, 1);
        }
    });
    // Something else differs too.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[1].life = 19;
        }
    });
    // The question is not about a card in exile, or not a "may".
    refused(&|d| {
        d.previous = Some(pact_question(40)).map(|mut x| {
            x.detail = DecisionDetail::Optional {
                source: obj("Test Bolt", "Stack", 0),
                kind: "May".to_owned(),
            };
            x
        });
    });
    refused(&|d| {
        d.previous = Some(pact_question(40)).map(|mut x| {
            x.detail = DecisionDetail::Optional {
                source: obj("Test Bolt", "Exile", 1),
                kind: "IfDoes".to_owned(),
            };
            x
        });
    });
    refused(&|d| d.previous = Some(priority(40, 2)));
    // The asker concedes, or no one does.
    refused(&|d| d.last_input = Some(Input::Concede));
    refused(&|d| d.last_input = Some(Input::ConcedeSeat(2)));
    refused(&|d| d.last_input = Some(Input::Choose(0)));
    // Not a decision divergence.
    refused(&|d| d.kind = DivergenceKind::Summary);
}

#[test] // CR 608.2c
fn kd_4_explains_the_old_engines_assertion_in_debug_builds() {
    let panic = |old: &str, new: &str, last: Input| {
        let mut d = pact_asked_again();
        d.kind = DivergenceKind::Panic;
        d.old = old.to_owned();
        d.new = new.to_owned();
        d.last_input = Some(last);
        explain(&d)
    };
    let assertion = "panic in kiln-engine: an asked Tainted Pact frame is answered, not run";
    assert_eq!(
        panic(assertion, "no panic", Input::ConcedeSeat(0)),
        Some("KD-4")
    );
    // The asker's own concession runs the asked step again too: a debug
    // build panics the same way (in release nothing shows, R24).
    assert_eq!(panic(assertion, "no panic", Input::Concede), Some("KD-4"));
    assert_eq!(
        panic(assertion, "no panic", Input::ConcedeSeat(2)),
        Some("KD-4")
    );
    // Another panic, or mettle-core's, or one after an answer.
    let other = "panic in kiln-engine: index out of bounds";
    assert_eq!(panic(other, "no panic", Input::ConcedeSeat(0)), None);
    let core = "panic in mettle-core: an asked Tainted Pact frame is answered, not run";
    assert_eq!(panic("no panic", core, Input::ConcedeSeat(0)), None);
    assert_eq!(panic(assertion, "no panic", Input::Choose(0)), None);
}
