//! Each known difference is recognised as exactly its shape and nothing
//! else, and a lockstep game reproduces it against the old engine (spec
//! §5.9). KD-3 and KD-4 are reproduced by scripts: an unscripted E3a game's
//! first inputs, then another seat's concession ([`conceding_at`]), found by
//! the `#[ignore]`d search [`find_kd_scripts`]. So are KD-2 for an activation
//! and KD-3 for a mana ability's cost, in E3b games, found by
//! [`find_e3b_kd_scripts`]. KD-5, KD-6 and KD-7 are reproduced by E4a games
//! whose every input comes from a [`Plan`] played on the old engine alone
//! ([`steered`]), a concession added for KD-6, found by
//! [`find_e4a_kd_scripts`].

use mettle_parity::cards::{
    CardSets, card_sets, card_sets_e3, card_sets_e3b, card_sets_e3b_with_rod, card_sets_e4a,
};
use mettle_parity::decks::{e3_deck, e3b_deck, e3b_rod_deck, e4a_deck};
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

/// A permanent of `owner`'s that it controls, untapped, with nothing on it
/// and in no combat; a noncreature (no power or toughness).
fn permanent(name: &str, owner: u8) -> PermanentSummary {
    PermanentSummary {
        name: name.to_owned(),
        owner,
        controller: owner,
        tapped: false,
        damage: 0,
        power: None,
        toughness: None,
        counters: Vec::new(),
        token: false,
        attacking: None,
        blocking: None,
    }
}

/// A creature of `owner`'s with this power and toughness.
fn creature(name: &str, owner: u8, power: i32, toughness: i32) -> PermanentSummary {
    PermanentSummary {
        power: Some(power),
        toughness: Some(toughness),
        ..permanent(name, owner)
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
        new_unpaired_first_strikers: 0,
        new_declared_attackers: false,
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

/// `spec`'s E3a, E3b or E4a game on the old engine alone, before any input.
fn old_game(cards: &CardSets, spec: &GameSpec) -> kiln_engine::Game {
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
                DeckKind::E4a { land_permille } => {
                    e4a_deck(spec.seed, seat, spec.deck_size, land_permille)
                }
                _ => panic!("an E3a, E3b or E4a game"),
            };
            deck.iter().map(|i| cards.old_ids[*i as usize]).collect()
        })
        .collect();
    kiln_engine::Game::new(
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
    .unwrap_or_else(|e| panic!("{e:?}"))
}

/// The old engine's decision before each of `inputs` and the seats in the
/// game then, replaying `spec`'s E3a, E3b or E4a game on the old engine alone.
fn old_decisions(
    cards: &CardSets,
    spec: &GameSpec,
    inputs: &[Input],
) -> Vec<(DecisionSnapshot, Vec<u8>)> {
    let mut g = old_game(cards, spec);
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

/// The divergence of [`kd2_covers_a_rewound_activation`].
fn rewound_rod() -> Divergence {
    e3b_conceding_at(&e3b_spec(45, true), 631, 2)
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-2"))
}

#[test] // CR 602.2b, 733.1
fn kd2_takes_a_bare_concede_as_the_deciders_own() {
    // The same rewind, but the one who conceded is the decider, named by
    // `Input::Concede`: the decider is the seat whose creature left.
    let mut d = rewound_rod();
    assert_eq!(explain(&d), Some("KD-2"));
    d.last_input = Some(Input::Concede);
    let previous = d.previous.as_mut().unwrap_or_else(|| panic!("the target"));
    previous.player = 2;
    assert_eq!(explain(&d), Some("KD-2"), "{d:?}");
    // The decider is the Rod's owner: their Rod would have left with them.
    let owner = d
        .previous_summary
        .as_ref()
        .and_then(|s| s.battlefield.iter().find(|p| p.name == "Test Rod"))
        .map(|p| p.owner)
        .unwrap_or_else(|| panic!("the Rod on the battlefield"));
    if let Some(previous) = d.previous.as_mut() {
        previous.player = owner;
    }
    assert_eq!(explain(&d), None, "{d:?}");
}

/// The divergence of [`kd3_covers_a_mana_abilitys_cost`].
fn nested_signet_payment() -> Divergence {
    e3b_conceding_at(&e3b_spec(46, false), 257, 2)
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-3"))
}

#[test] // CR 605.3b, 601.2h
fn kd_3_mana_ability_cost_needs_its_source_on_the_battlefield() {
    let mut d = nested_signet_payment();
    assert_eq!(explain(&d), Some("KD-3"));
    // The state then shows no Test Signet at the payment's place.
    if let Some(before) = d.previous_summary.as_mut() {
        before.battlefield.retain(|p| p.name != "Test Signet");
    }
    assert_eq!(explain(&d), None, "{d:?}");
}

#[test] // CR 605.3b, 601.2h
fn kd_3_mana_ability_cost_needs_the_same_options() {
    let mut d = nested_signet_payment();
    assert_eq!(explain(&d), Some("KD-3"));
    // mettle-core asks the payment again with one option shown otherwise.
    let new = d
        .new_decision
        .as_mut()
        .unwrap_or_else(|| panic!("the payment asked again"));
    let label = new
        .labels
        .first_mut()
        .unwrap_or_else(|| panic!("a payment option"));
    label.push_str(" (changed)");
    assert_eq!(explain(&d), None, "{d:?}");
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

/// `s` with its step named `step`.
fn at_step(mut s: PublicSummary, step: &str) -> PublicSummary {
    s.step = step.to_owned();
    s
}

/// P1's turn after its attack: lands and P2's Test Bear on the battlefield,
/// no creature attacking (P1's Test Raider died in the graveyard).
fn after_attack() -> PublicSummary {
    let mut s = summary(5, 0, [true, true, false]);
    s.battlefield = vec![
        permanent("Test Mountain", 0),
        permanent("Test Forest", 1),
        creature("Test Bear", 1, 2, 2),
    ];
    s.players[0].graveyard = vec!["Test Raider".into(), "Test Bolt".into()];
    s
}

/// KD-5's shape: P1's only attacker left in the declare attackers step,
/// every player passed, and the old engine went on to the end of combat
/// while mettle-core goes on to the declare blockers step.
fn attackers_removed() -> Divergence {
    let before = at_step(after_attack(), "DeclareAttackers");
    let mut d = divergence(
        DivergenceKind::Summary,
        at_step(after_attack(), "EndCombat"),
        at_step(after_attack(), "DeclareBlockers"),
    );
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(40, 1));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(41, 0));
    d.new_decision = Some(priority(41, 0));
    d.new_declared_attackers = true;
    d
}

#[test] // CR 508.8
fn kd5_does_not_cover_other_step_differences() {
    assert_eq!(explain(&attackers_removed()), Some("KD-5"));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = attackers_removed();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    let both = |d: &mut Divergence, f: &dyn Fn(&mut PublicSummary)| {
        if let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) {
            f(old);
            f(new);
        }
    };
    // Nothing was declared as an attacker in mettle-core: CR 508.8 then
    // skips the step, so mettle-core must not be in it (a regression, not KD-5).
    refused(&|d| d.new_declared_attackers = false);
    // An attacking permanent is still there (on either side).
    refused(&|d| both(d, &|s| s.battlefield[2].attacking = Some(1)));
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[2].attacking = Some(1);
        }
    });
    // Something besides the step differs.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[1].life = 17;
        }
    });
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[0].tapped = true;
        }
    });
    // The last decision was not a priority in the declare attackers step.
    refused(&|d| d.previous_summary = Some(at_step(after_attack(), "PrecombatMain")));
    refused(&|d| d.previous_summary = Some(at_step(after_attack(), "DeclareBlockers")));
    refused(&|d| d.previous_summary = None);
    refused(&|d| {
        d.previous = Some(decision(
            40,
            "DeclareAttacker",
            0,
            DecisionDetail::DeclareAttacker {
                creature: obj("Test Raider", "Battlefield", 1),
                targets: vec![None, Some(1)],
            },
        ));
    });
    refused(&|d| d.previous = None);
    // Other steps on either side.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.step = "CombatDamage".into();
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.step = "EndCombat".into();
        }
    });
    // The decisions differ too: not a state divergence.
    refused(&|d| d.kind = DivergenceKind::Decision);
}

/// The event text of a block, as both engines log it.
fn block_event(blocker: u32, attacker: u32) -> String {
    format!(
        "BlockerDeclared {{ blocker: ObjectId {{ index: {blocker}, generation: 0 }}, attacker: ObjectId {{ index: {attacker}, generation: 0 }} }}"
    )
}

/// Events a game logs before and while a player concedes.
fn conceding_events() -> Vec<String> {
    [
        "StepBegan { step: DeclareBlockers }",
        "PlayerLost { player: PlayerId(2), reason: Conceded }",
        "ZoneChange { card: DefId(59), owner: PlayerId(2), from: Battlefield, to: Exile, old: ObjectId { index: 9, generation: 0 }, new: ObjectId { index: 30, generation: 0 } }",
        "PlayerLeft { player: PlayerId(2) }",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// P1's Test Raider attacks P2 and its Test Ogre attacks P3; P2 has a Test
/// Bear, P3 had a Test Wall.
fn blocking_board(in_game: [bool; 3]) -> PublicSummary {
    let mut s = at_step(summary(6, 0, in_game), "DeclareBlockers");
    s.battlefield = vec![
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Raider", 0, 2, 1)
        },
        PermanentSummary {
            attacking: Some(2),
            tapped: true,
            ..creature("Test Ogre", 0, 3, 2)
        },
        creature("Test Bear", 1, 2, 2),
    ];
    if in_game[2] {
        s.battlefield.push(creature("Test Wall", 2, 0, 4));
    }
    s
}

/// P2 is asked whether its Test Bear blocks P1's Test Raider.
fn bear_blocks(id: u64) -> DecisionSnapshot {
    decision(
        id,
        "DeclareBlocker",
        1,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Bear", "Battlefield", 2),
            attackers: vec![None, Some(obj("Test Raider", "Battlefield", 0))],
        },
    )
}

/// KD-6 (i), first form: P2 concedes while asked about its Test Bear; the
/// old engine drops the whole declaration and gives P1 priority, mettle-core
/// asks P3 about its Test Wall.
fn deciding_defender_concedes() -> Divergence {
    let before = blocking_board([true; 3]);
    let mut after = blocking_board([true, false, true]);
    after.battlefield.remove(2);
    let mut d = divergence(DivergenceKind::Decision, after.clone(), after);
    d.last_input = Some(Input::Concede);
    d.previous = Some(bear_blocks(50));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(51, 0));
    d.new_decision = Some(decision(
        51,
        "DeclareBlocker",
        2,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Wall", "Battlefield", 2),
            attackers: vec![None, Some(obj("Test Ogre", "Battlefield", 1))],
        },
    ));
    d.old_events = conceding_events();
    d.new_events = conceding_events();
    d
}

/// KD-6 (i), second form: P2 blocked the Raider with its Bear and finished;
/// P3, the last defender, concedes while asked about its Wall. The old
/// engine asks P3 again (one decision more) and drops every block;
/// mettle-core declares P2's: the Bear blocks the Raider, and the block is
/// logged. Both give P1 priority.
fn last_defender_concedes() -> Divergence {
    let before = blocking_board([true; 3]);
    let old = blocking_board([true, true, false]);
    let mut new = old.clone();
    new.battlefield[2].blocking = Some(obj("Test Raider", "Battlefield", 0));
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.last_input = Some(Input::ConcedeSeat(2));
    d.previous = Some(decision(
        52,
        "DeclareBlocker",
        2,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Wall", "Battlefield", 3),
            attackers: vec![None, Some(obj("Test Ogre", "Battlefield", 1))],
        },
    ));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(54, 0));
    d.new_decision = Some(priority(53, 0));
    let events = conceding_events();
    d.old_events = events.clone();
    d.new_events = events;
    d.new_events.push(block_event(7, 3));
    d
}

/// KD-6 (i), second form with no block chosen before: P3 concedes while
/// asked about its Wall, and the old engine's priority is only one decision
/// later.
fn nothing_chosen_before() -> Divergence {
    let mut d = last_defender_concedes();
    if let Some(new) = &mut d.new_summary {
        new.battlefield[2].blocking = None;
    }
    d.new_events.pop();
    d
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_covers_a_deciding_defender_who_concedes() {
    assert_eq!(explain(&deciding_defender_concedes()), Some("KD-6"));
    assert_eq!(explain(&last_defender_concedes()), Some("KD-6"));
    assert_eq!(explain(&nothing_chosen_before()), Some("KD-6"));
    // The window of events: the old engine's first event has gone out of
    // the new one's, which ends with the block.
    let mut d = last_defender_concedes();
    d.old_events.insert(
        0,
        "Untapped { object: ObjectId { index: 1, generation: 0 } }".into(),
    );
    assert_eq!(explain(&d), Some("KD-6"), "{d:?}");
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_needs_the_decider_to_concede_at_a_block() {
    for fixture in [
        deciding_defender_concedes,
        last_defender_concedes,
        nothing_chosen_before,
    ] {
        let refused = |change: &dyn Fn(&mut Divergence)| {
            let mut d = fixture();
            change(&mut d);
            assert_eq!(explain(&d), None, "{d:?}");
        };
        // Another seat conceded, or nobody did.
        refused(&|d| {
            d.last_input = Some(Input::ConcedeSeat(
                if d.previous.as_ref().is_some_and(|p| p.player == 1) {
                    2
                } else {
                    1
                },
            ));
        });
        refused(&|d| d.last_input = Some(Input::Choose(0)));
        refused(&|d| d.last_input = None);
        // The concession was not given at a block.
        refused(&|d| d.previous = Some(priority(50, 1)));
        refused(&|d| d.previous = None);
        // Not the declare blockers step.
        refused(&|d| {
            if let Some(new) = &mut d.new_summary {
                new.step = "FirstStrikeDamage".into();
            }
        });
        refused(&|d| {
            if let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) {
                old.step = "DeclareAttackers".into();
                new.step = "DeclareAttackers".into();
            }
        });
        // The states differ in more than blocks.
        refused(&|d| {
            if let Some(new) = &mut d.new_summary {
                new.players[0].life = 18;
            }
        });
        refused(&|d| {
            if let Some(old) = &mut d.old_summary {
                old.battlefield[0].tapped = false;
            }
        });
        // The old engine does not give priority.
        refused(&|d| d.old_decision = Some(bear_blocks(51)));
    }
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_first_form_is_another_defender_asked() {
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = deciding_defender_concedes();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // mettle-core asks the one who left, or gives priority.
    refused(&|d| d.new_decision = Some(bear_blocks(51)));
    refused(&|d| d.new_decision = Some(priority(51, 0)));
    refused(&|d| d.new_decision = None);
    // A block shows on one side.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[2].blocking = Some(obj("Test Ogre", "Battlefield", 1));
        }
    });
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_second_form_is_only_the_blocks_the_old_engine_dropped() {
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = last_defender_concedes();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // mettle-core logged no block, or something else as well.
    refused(&|d| {
        d.new_events.pop();
    });
    refused(&|d| {
        d.new_events
            .push("Tapped { object: ObjectId { index: 7, generation: 0 } }".into());
    });
    refused(&|d| {
        d.new_events.insert(
            2,
            "Destroyed { object: ObjectId { index: 4, generation: 0 } }".into(),
        );
        d.new_events.remove(0);
    });
    // The old engine logged a block too.
    refused(&|d| d.old_events.push(block_event(7, 3)));
    // More blocks shown than logged, or fewer.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[1].blocking = Some(obj("Test Raider", "Battlefield", 0));
        }
    });
    refused(&|d| d.new_events.push(block_event(1, 3)));
    // The old engine shows a block, or neither does.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[2].blocking = Some(obj("Test Raider", "Battlefield", 0));
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[2].blocking = None;
        }
    });
    // The priorities differ in more than the old engine's one decision
    // more: the same number, two more, another player's, other options.
    refused(&|d| d.old_decision = Some(priority(53, 0)));
    refused(&|d| d.old_decision = Some(priority(55, 0)));
    refused(&|d| d.old_decision = Some(priority(54, 1)));
    refused(&|d| {
        if let Some(o) = &mut d.old_decision {
            o.labels.push("Pass".into());
        }
    });
    // Only the states differ: not this divergence.
    refused(&|d| d.kind = DivergenceKind::Summary);
    // With no block chosen before, only the decision number may differ.
    let refused_bare = |change: &dyn Fn(&mut Divergence)| {
        let mut d = nothing_chosen_before();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    refused_bare(&|d| d.old_decision = Some(priority(53, 0)));
    refused_bare(&|d| d.old_events.push(block_event(7, 3)));
    refused_bare(&|d| {
        d.new_events
            .push("Tapped { object: ObjectId { index: 7, generation: 0 } }".into());
    });
}

/// KD-6 (ii): P2 chose to block P1's Raider with its Bear and is asked about
/// its Test Ogre; P1 concedes. The old engine still declares the Bear's
/// block of the Raider, which is gone, and logs it; mettle-core does not.
fn attacker_left_before_its_blocks() -> Divergence {
    let mut before = blocking_board([true; 3]);
    before.battlefield.push(creature("Test Ogre", 1, 3, 2));
    let mut new = at_step(summary(6, 0, [false, true, true]), "DeclareBlockers");
    new.battlefield = vec![
        creature("Test Bear", 1, 2, 2),
        creature("Test Wall", 2, 0, 4),
        creature("Test Ogre", 1, 3, 2),
    ];
    let mut old = new.clone();
    old.battlefield[0].blocking = Some(obj("?", "gone", 0));
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::ConcedeSeat(0));
    d.previous = Some(decision(
        54,
        "DeclareBlocker",
        1,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Ogre", "Battlefield", 4),
            attackers: vec![None, Some(obj("Test Raider", "Battlefield", 0))],
        },
    ));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(55, 1));
    d.new_decision = Some(priority(55, 1));
    let events = conceding_events();
    d.new_events = events.clone();
    d.old_events = events;
    d.old_events.push(block_event(8, 3));
    d
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_covers_blocks_of_an_attacker_that_left() {
    assert_eq!(explain(&attacker_left_before_its_blocks()), Some("KD-6"));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = attacker_left_before_its_blocks();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // The block names an object still on the battlefield.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[0].blocking = Some(obj("Test Wall", "Battlefield", 1));
        }
    });
    // Declared before its attacker left: both engines logged the block,
    // and only the old engine shows it.
    let mut declared_before = attacker_left_before_its_blocks();
    declared_before.new_events.push(block_event(8, 3));
    assert_eq!(explain(&declared_before), Some("KD-6"));
    // The old engine logged two blocks more for one shown, or mettle-core
    // one more than the old engine.
    refused(&|d| d.old_events.push(block_event(9, 4)));
    refused(&|d| {
        d.old_events.pop();
        d.new_events.push(block_event(8, 3));
    });
    // Something besides blocks differs, in the state or the events.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[2].damage = 1;
        }
    });
    refused(&|d| {
        d.old_events.insert(
            1,
            "Tapped { object: ObjectId { index: 2, generation: 0 } }".into(),
        );
    });
    // Not the declare blockers step.
    refused(&|d| {
        if let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) {
            old.step = "CombatDamage".into();
            new.step = "CombatDamage".into();
        }
    });
    // No concession by another seat at a block.
    refused(&|d| d.last_input = Some(Input::Choose(1)));
    refused(&|d| d.last_input = Some(Input::Concede));
    refused(&|d| d.previous = Some(priority(54, 1)));
    // The decisions differ.
    refused(&|d| d.kind = DivergenceKind::Decision);
}

/// P1's Test Bear was blocked by P2's Test Knight and is gone; P1's priority
/// in the declare blockers step.
fn knight_left_blocking() -> PublicSummary {
    let mut s = at_step(summary(7, 0, [true, true, false]), "DeclareBlockers");
    s.battlefield = vec![
        permanent("Test Mountain", 0),
        creature("Test Knight", 1, 2, 2),
    ];
    s.players[0].graveyard = vec!["Test Bear".into(), "Test Bolt".into()];
    s
}

/// KD-7's shape: every player passed in the declare blockers step. The old
/// engine went on to the combat damage step, mettle-core to the first
/// strike damage step, where nothing was dealt; mettle-core's Knight is a
/// blocking creature with first strike that blocks no creature (the
/// diagnostic is 1).
fn first_strike_step_kept() -> Divergence {
    let mut d = divergence(
        DivergenceKind::Summary,
        at_step(knight_left_blocking(), "CombatDamage"),
        at_step(knight_left_blocking(), "FirstStrikeDamage"),
    );
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(60, 1));
    d.previous_summary = Some(knight_left_blocking());
    d.old_decision = Some(priority(61, 0));
    d.new_decision = Some(priority(61, 0));
    d.new_unpaired_first_strikers = 1;
    d
}

/// KD-7 where the old engine's combat damage step dealt damage, as it can:
/// P2's Test Sentry blocked P1's Test Raider, dealing 2 and taking 2, P1's
/// unblocked Test Ogre dealt 3 to P2, and P2's Test Wall blocked P1's Test
/// Wurm, dealing 1 and taking 6. The Raider died, so the old engine dropped
/// its block: the Sentry blocks nothing, and the permanents after the
/// Raider, the Wurm the Wall blocks among them, are one place lower.
fn regular_damage_dealt() -> Divergence {
    let mut before = knight_left_blocking();
    before.battlefield.extend([
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Raider", 0, 2, 1)
        },
        PermanentSummary {
            blocking: Some(obj("Test Raider", "Battlefield", 2)),
            ..creature("Test Sentry", 1, 2, 3)
        },
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Ogre", 0, 3, 2)
        },
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Wurm", 0, 6, 6)
        },
        PermanentSummary {
            blocking: Some(obj("Test Wurm", "Battlefield", 5)),
            ..creature("Test Wall", 1, 1, 8)
        },
    ]);
    let mut old = at_step(before.clone(), "CombatDamage");
    old.players[1].life -= 3;
    old.battlefield[3].damage = 2;
    old.battlefield[3].blocking = None;
    old.battlefield[5].damage = 1;
    old.battlefield[6].damage = 6;
    old.battlefield[6].blocking = Some(obj("Test Wurm", "Battlefield", 4));
    old.battlefield.remove(2);
    old.players[0].graveyard.push("Test Raider".into());
    let mut d = first_strike_step_kept();
    d.old_summary = Some(old);
    d.new_summary = Some(at_step(before.clone(), "FirstStrikeDamage"));
    d.previous_summary = Some(before);
    d
}

/// KD-7 where P2 had made mana in the declare blockers step: it empties as
/// the step ends (CR 500.5).
fn mana_emptied() -> Divergence {
    let mut d = first_strike_step_kept();
    if let Some(before) = &mut d.previous_summary {
        before.players[1].mana_pool = [0, 0, 0, 0, 1, 0];
    }
    d
}

#[test] // CR 509.1g, 510.4, 510.1d, 500.5
fn kd7_is_only_a_first_strike_step_where_nothing_was_dealt() {
    assert_eq!(explain(&first_strike_step_kept()), Some("KD-7"));
    assert_eq!(explain(&regular_damage_dealt()), Some("KD-7"));
    assert_eq!(explain(&mana_emptied()), Some("KD-7"));
    for fixture in [first_strike_step_kept, regular_damage_dealt, mana_emptied] {
        // No blocking creature of mettle-core's strikes first and blocks no
        // creature: its first strike step has no reason (CR 510.4).
        let mut spurious = fixture();
        spurious.new_unpaired_first_strikers = 0;
        assert_eq!(explain(&spurious), None, "{spurious:?}");
        // The old engine is on another turn, or another player's.
        let mut later = fixture();
        if let Some(old) = &mut later.old_summary {
            old.turn += 1;
        }
        assert_eq!(explain(&later), None, "{later:?}");
        let mut other = fixture();
        if let Some(old) = &mut other.old_summary {
            old.active = 1;
        }
        assert_eq!(explain(&other), None, "{other:?}");
    }
    // The mana stayed: not the end of the step.
    let mut kept = mana_emptied();
    if let Some(new) = &mut kept.new_summary {
        new.players[1].mana_pool = [0, 0, 0, 0, 1, 0];
    }
    assert_eq!(explain(&kept), None, "{kept:?}");
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = first_strike_step_kept();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // mettle-core's state differs from the one before in more than the
    // step: damage dealt in its first strike step, to a player or a
    // creature, or anything else.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[0].life = 18;
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[1].damage = 2;
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[0].tapped = true;
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[1].hand.push("Test Bolt".into());
        }
    });
    // The last decision was in another step, or not a priority.
    refused(&|d| d.previous_summary = Some(at_step(knight_left_blocking(), "DeclareAttackers")));
    refused(&|d| d.previous_summary = Some(at_step(knight_left_blocking(), "FirstStrikeDamage")));
    refused(&|d| d.previous = Some(bear_blocks(60)));
    refused(&|d| d.previous = None);
    // Other steps.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.step = "EndCombat".into();
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.step = "CombatDamage".into();
        }
    });
    // The decisions differ.
    refused(&|d| d.kind = DivergenceKind::Decision);
}

/// A 2- or 3-player game of E4a decks (40 cards, 400 lands per mille, 40
/// turns) whose inputs come from a script, a [`steered`] game's.
fn e4a_spec(seed: u64, players: usize) -> GameSpec {
    GameSpec {
        players,
        deck: DeckKind::E4a { land_permille: 400 },
        ..e3_spec(seed)
    }
}

/// How every seat of a [`steered`] game plays: it plays a land when it can
/// and casts the first of `casts` it can in its own main phases; the
/// creatures `attacks(seat, name)` allows attack (each the player at its
/// place on the battlefield, modulo the players it may attack); a creature
/// blocks the first attacker `blocks(state, blocker, attacker)` allows; and
/// at a
/// priority with an empty stack where `bolt_when` holds, Test Bolt is cast
/// at the first target whose label starts with `Target {bolt_at}`.
/// Everything else is the first option: a pass, no attack, no block, the
/// first plan of payment.
struct Plan<'a> {
    casts: &'a [&'a str],
    attacks: fn(u8, &str) -> bool,
    blocks: fn(&PublicSummary, &str, &str) -> bool,
    bolt_when: fn(&PublicSummary) -> bool,
    bolt_at: &'a str,
}

/// The first option of `d` whose label starts with `prefix`.
fn labelled(d: &DecisionSnapshot, prefix: &str) -> Option<u32> {
    d.labels
        .iter()
        .position(|l| l.starts_with(prefix))
        .and_then(|i| u32::try_from(i).ok())
}

/// The option `plan` takes at `d`, the state being `s`.
fn steer(plan: &Plan, d: &DecisionSnapshot, s: &PublicSummary) -> u32 {
    let at = |i: usize| u32::try_from(i).unwrap_or(0);
    match &d.detail {
        DecisionDetail::Priority { .. } if s.stack.is_empty() => {
            let own_main = s.active == d.player && s.step.ends_with("Main");
            let bolt = (plan.bolt_when)(s).then(|| labelled(d, "Cast Test Bolt"));
            let land = own_main.then(|| labelled(d, "Play "));
            let cast = own_main.then(|| {
                plan.casts
                    .iter()
                    .find_map(|c| labelled(d, &format!("Cast {c}")))
            });
            [bolt, land, cast]
                .into_iter()
                .find_map(Option::flatten)
                .unwrap_or(0)
        }
        DecisionDetail::DeclareAttacker { creature, targets } => {
            let players: Vec<usize> = (0..targets.len())
                .filter(|i| targets[*i].is_some())
                .collect();
            if (plan.attacks)(d.player, &creature.name) && !players.is_empty() {
                at(players[creature.index % players.len()])
            } else {
                targets.iter().position(Option::is_none).map_or(0, at)
            }
        }
        DecisionDetail::DeclareBlocker {
            creature,
            attackers,
        } => attackers
            .iter()
            .position(|a| {
                a.as_ref()
                    .is_some_and(|a| (plan.blocks)(s, &creature.name, &a.name))
            })
            .or_else(|| attackers.iter().position(Option::is_none))
            .map_or(0, at),
        DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt" => {
            labelled(d, &format!("Target {}", plan.bolt_at)).unwrap_or(0)
        }
        _ => 0,
    }
}

/// `spec`'s game played by `plan` on the old engine alone, to its end: each
/// decision, the state then and the input given.
fn steered(
    cards: &CardSets,
    spec: &GameSpec,
    plan: &Plan,
) -> Vec<(DecisionSnapshot, PublicSummary, Input)> {
    let mut g = old_game(cards, spec);
    let mut out = Vec::new();
    while let Some(d) = DecisionSnapshot::of_old(&g) {
        let s = PublicSummary::of_old(&g);
        let o = steer(plan, &d, &s);
        g.apply_option(o).unwrap_or_else(|e| panic!("{e:?}"));
        out.push((d, s, Input::Choose(o)));
    }
    out
}

/// The inputs of a [`steered`] game.
fn script_of(trace: &[(DecisionSnapshot, PublicSummary, Input)]) -> Vec<Input> {
    trace.iter().map(|(_, _, i)| *i).collect()
}

/// KD-5's plan: Test Raider is cast and attacks, and Test Bolt is cast at it
/// while it attacks in the declare attackers step.
fn raider_plan() -> Plan<'static> {
    Plan {
        casts: &["Test Raider"],
        attacks: |_, name| name == "Test Raider",
        blocks: |_, _, _| false,
        bolt_when: |s| {
            s.step == "DeclareAttackers"
                && s.battlefield
                    .iter()
                    .any(|p| p.name == "Test Raider" && p.attacking.is_some())
        },
        bolt_at: "Test Raider",
    }
}

/// KD-7's plan: Test Bear attacks, Test Knight blocks it, and Test Bolt is
/// cast at the Bear in the declare blockers step.
fn knight_plan() -> Plan<'static> {
    Plan {
        casts: &["Test Knight", "Test Bear"],
        attacks: |_, name| name == "Test Bear",
        blocks: |_, blocker, attacker| blocker == "Test Knight" && attacker == "Test Bear",
        bolt_when: |s| {
            s.step == "DeclareBlockers"
                && s.battlefield.iter().any(|p| {
                    p.name == "Test Knight"
                        && p.blocking.as_ref().is_some_and(|a| a.name == "Test Bear")
                })
        },
        bolt_at: "Test Bear",
    }
}

/// The creatures among the E4a cards.
const E4A_CREATURES: [&str; 25] = [
    "Test Bear",
    "Test Ogre",
    "Test Bird",
    "Test Archer",
    "Test Knight",
    "Test Duelist",
    "Test Assassin",
    "Test Vampire",
    "Test Rhino",
    "Test Sentry",
    "Test Raider",
    "Test Brute",
    "Test Wurm",
    "Test Drake",
    "Test Golem",
    "Test Elf",
    "Test Champion",
    "Test Wall",
    "Test Hexproof Bear",
    "Test Shroud Bear",
    "Test Flash Bear",
    "Test Guardian",
    "Test Prism Bird",
    "Test Pinger",
    "Test Paladin",
];

/// Whether every player in the game but the active one controls an
/// untapped creature.
fn every_defender_can_block(s: &PublicSummary) -> bool {
    (0..s.players.len())
        .filter_map(|p| u8::try_from(p).ok())
        .filter(|p| *p != s.active && s.players[usize::from(*p)].in_game)
        .all(|p| {
            s.battlefield
                .iter()
                .any(|c| c.controller == p && c.power.is_some() && !c.tapped)
        })
}

/// KD-6's plan: every creature is cast; P1's attack, and the defenders block
/// only while each of them can.
fn melee_plan() -> Plan<'static> {
    Plan {
        casts: &E4A_CREATURES,
        attacks: |seat, _| seat == 0,
        blocks: |s, _, _| every_defender_can_block(s),
        bolt_when: |_| false,
        bolt_at: "",
    }
}

/// One line about a divergence for the search tools.
fn line(d: &Divergence) -> String {
    let step = |s: &Option<PublicSummary>| s.as_ref().map_or("-".to_owned(), |s| s.step.clone());
    let asked = |x: &Option<DecisionSnapshot>| {
        x.as_ref().map_or("-".to_owned(), |x| {
            format!("{} of P{}", x.tag, x.player + 1)
        })
    };
    let blocks = |s: &Option<PublicSummary>| {
        s.as_ref().map_or(0, |s| {
            s.battlefield
                .iter()
                .filter(|p| p.blocking.is_some())
                .count()
        })
    };
    format!(
        "{:?} {:?} decision {} turn {}: old {} {} new {} {}, previous {} in {}, last {:?}, blocks old {} new {}",
        d.kind,
        d.explained,
        d.decision,
        d.turn,
        step(&d.old_summary),
        asked(&d.old_decision),
        step(&d.new_summary),
        asked(&d.new_decision),
        asked(&d.previous),
        step(&d.previous_summary),
        d.last_input,
        blocks(&d.old_summary),
        blocks(&d.new_summary),
    )
}

/// Finds the seeds and script lengths of the E4a reproductions: steered
/// 2-player games where Test Bolt is cast, for KD-5 ([`raider_plan`], seeds
/// below 400) and KD-7 ([`knight_plan`], seeds below 3,200: a Knight blocks
/// a Bear in about one game in a hundred, and Bolt is rarely there too);
/// 3-player games ([`melee_plan`], seeds below 400, those where two
/// defenders are asked in one declaration) where, at each block asked, the
/// decider concedes, or the active player, or the other seat. Prints each
/// divergence with what explains it, and a tally. Run in release (about
/// three minutes): `cargo test --release -p mettle-parity --test known --
/// --ignored --nocapture find_e4a_kd_scripts`.
#[test]
#[ignore = "a search tool; its finds are pinned below"]
fn find_e4a_kd_scripts() {
    const SEEDS: u64 = 400;
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let mut tally: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for seed in 0..SEEDS * 8 {
        for (what, plan) in [("raider", raider_plan()), ("knight", knight_plan())] {
            if what == "raider" && seed >= SEEDS {
                continue;
            }
            let spec = e4a_spec(seed, 2);
            let trace = steered(&cards, &spec, &plan);
            let bolted = trace.iter().any(|(d, _, _)| {
                matches!(&d.detail, DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt")
            });
            if !bolted {
                continue;
            }
            let r = run_game(&cards, &spec, &script_of(&trace));
            let outcome = r.divergence.as_ref().map_or("none".to_owned(), |x| {
                format!("{:?} {:?}", x.kind, x.explained)
            });
            *tally.entry(format!("{what}: {outcome}")).or_default() += 1;
            if let Some(x) = &r.divergence {
                println!("{what} seed {seed}: {}", line(x));
            }
        }
        if seed >= SEEDS {
            continue;
        }
        let spec = e4a_spec(seed, 3);
        let trace = steered(&cards, &spec, &melee_plan());
        let script = script_of(&trace);
        let two_defenders = trace.windows(2).any(|w| {
            matches!(w[0].0.detail, DecisionDetail::DeclareBlocker { .. })
                && matches!(w[1].0.detail, DecisionDetail::DeclareBlocker { .. })
                && w[0].0.player != w[1].0.player
        });
        if !two_defenders {
            continue;
        }
        for (k, (d, s, _)) in trace.iter().enumerate() {
            if !matches!(d.detail, DecisionDetail::DeclareBlocker { .. }) {
                continue;
            }
            let seats = (0..3u8).filter(|p| s.players[usize::from(*p)].in_game);
            for seat in seats {
                let who = if seat == d.player {
                    "decider"
                } else if seat == s.active {
                    "active"
                } else {
                    "other"
                };
                let mut conceding = script[..k].to_vec();
                conceding.push(if seat == d.player {
                    Input::Concede
                } else {
                    Input::ConcedeSeat(seat)
                });
                let r = run_game(&cards, &spec, &conceding);
                let outcome = r.divergence.as_ref().map_or("none".to_owned(), |x| {
                    let asked = x.new_decision.as_ref().map_or("-", |n| n.tag.as_str());
                    format!("{:?} {:?}, {asked} asked", x.kind, x.explained)
                });
                *tally.entry(format!("block, {who}: {outcome}")).or_default() += 1;
                if let Some(x) = &r.divergence {
                    println!("block, {who} seed {seed} len {k} seat {seat}: {}", line(x));
                }
            }
        }
    }
    for (outcome, n) in &tally {
        println!("{outcome}: {n}");
    }
}

/// The option a [`steered`] game chose at its decision `k`.
fn chosen(trace: &[(DecisionSnapshot, PublicSummary, Input)], k: usize) -> Option<usize> {
    match trace.get(k)?.2 {
        Input::Choose(o) => usize::try_from(o).ok(),
        Input::Concede | Input::ConcedeSeat(_) => None,
    }
}

/// Whether a graveyard of `s` holds a card named `name`.
fn in_a_graveyard(s: &PublicSummary, name: &str) -> bool {
    s.players
        .iter()
        .any(|p| p.graveyard.iter().any(|c| c == name))
}

#[test] // CR 508.8, spec §5.9: a test that reproduces it
fn kd5_covers_attackers_removed_before_blocks() {
    // Seed 86, two players steered by `raider_plan`: P1's Test Raider
    // attacks, and Test Bolt is cast at it in the declare attackers step.
    // Every player passes; the old engine goes on to the end of combat,
    // mettle-core to the declare blockers step (CR 508.8).
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let spec = e4a_spec(86, 2);
    let trace = steered(&cards, &spec, &raider_plan());
    let r = run_game(&cards, &spec, &script_of(&trace));
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-5"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-5")),
        "{d:?}"
    );
    let at = usize::try_from(d.decision).unwrap_or(usize::MAX);
    let step = |s: &Option<PublicSummary>| s.as_ref().map(|s| s.step.clone());
    assert_eq!(step(&d.old_summary).as_deref(), Some("EndCombat"));
    assert_eq!(step(&d.new_summary).as_deref(), Some("DeclareBlockers"));
    assert_eq!(d.new_unpaired_first_strikers, 0);
    // This combat: the Raider was declared as an attacker, then Test Bolt
    // was cast at it.
    let combat = trace[..at]
        .iter()
        .rposition(|(_, s, _)| s.step != "DeclareAttackers")
        .map_or(0, |k| k + 1);
    let attacked = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::DeclareAttacker { creature, targets }
            if creature.name == "Test Raider"
                && chosen(&trace, k).is_some_and(|o| targets.get(o).is_some_and(Option::is_some)))
    });
    let bolted = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt")
            && chosen(&trace, k).is_some_and(|o| {
                trace[k].0.labels[o].starts_with("Target Test Raider")
            })
    });
    assert!(attacked && bolted, "{:?}", &trace[combat..at]);
    // At the last priority of the step, the Raider is in a graveyard.
    let before = d.previous_summary.unwrap_or_else(|| panic!("the state"));
    assert_eq!(before.step, "DeclareAttackers");
    assert!(in_a_graveyard(&before, "Test Raider"), "{before:?}");
    assert!(!before.battlefield.iter().any(|p| p.name == "Test Raider"));
}

#[test] // CR 509.1g, 510.4, spec §5.9: a test that reproduces it
fn kd7_covers_a_first_strike_blocker_whose_attacker_left() {
    // Seed 2163, two players steered by `knight_plan`: a Test Bear attacks,
    // a Test Knight blocks it, and Test Bolt kills the Bear in the declare
    // blockers step. The Knight is still a blocking creature with first
    // strike (CR 509.1g), so mettle-core goes on to the first strike damage
    // step (CR 510.4); the old engine to the combat damage step.
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let spec = e4a_spec(2163, 2);
    let trace = steered(&cards, &spec, &knight_plan());
    let r = run_game(&cards, &spec, &script_of(&trace));
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-7"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-7")),
        "{d:?}"
    );
    let at = usize::try_from(d.decision).unwrap_or(usize::MAX);
    let step = |s: &Option<PublicSummary>| s.as_ref().map(|s| s.step.clone());
    assert_eq!(step(&d.old_summary).as_deref(), Some("CombatDamage"));
    assert_eq!(step(&d.new_summary).as_deref(), Some("FirstStrikeDamage"));
    // mettle-core's Knight is a blocking creature with first strike that
    // blocks no creature (CR 509.1g, 510.1d).
    assert!(d.new_unpaired_first_strikers >= 1, "{d:?}");
    // This combat: the Knight blocked the Bear, then Test Bolt was cast at
    // the Bear.
    let combat = trace[..at]
        .iter()
        .rposition(|(_, s, _)| s.step != "DeclareBlockers")
        .map_or(0, |k| k + 1);
    let blocked = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::DeclareBlocker { creature, attackers }
        if creature.name == "Test Knight"
            && chosen(&trace, k).is_some_and(|o| {
                attackers.get(o).is_some_and(|a| a.as_ref().is_some_and(|a| a.name == "Test Bear"))
            }))
    });
    let bolted = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt")
            && chosen(&trace, k)
                .is_some_and(|o| trace[k].0.labels[o].starts_with("Target Test Bear"))
    });
    assert!(blocked && bolted, "{:?}", &trace[combat..at]);
    // At the last priority of the step, the Bear is in a graveyard and the
    // Knight on the battlefield, blocking nothing.
    let before = d.previous_summary.unwrap_or_else(|| panic!("the state"));
    assert_eq!(before.step, "DeclareBlockers");
    assert!(in_a_graveyard(&before, "Test Bear"), "{before:?}");
    assert!(
        before
            .battlefield
            .iter()
            .any(|p| p.name == "Test Knight" && p.blocking.is_none())
    );
}

#[test] // CR 509.1g, 510.4, 500.5, spec §5.9: a test that reproduces it
fn kd7_covers_a_first_strike_step_after_mana_was_made() {
    // Seed 80's steered 3-player game: P3 concedes at decision 873, and the
    // AI plays on. P2's Test Duelist (double strike) blocks P1's attacker,
    // which Test Tuck puts into its owner's library in the declare blockers
    // step, and P2 taps a Test Forest for mana there. mettle-core goes on to
    // the first strike damage step, the old engine to the combat damage
    // step, both with P2's mana gone (CR 500.5).
    let (_, d) = melee_conceding(80, 873, Input::ConcedeSeat(2));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-7")),
        "{d:?}"
    );
    let step = |s: &Option<PublicSummary>| s.as_ref().map(|s| s.step.clone());
    assert_eq!(step(&d.old_summary).as_deref(), Some("CombatDamage"));
    assert_eq!(step(&d.new_summary).as_deref(), Some("FirstStrikeDamage"));
    // The Duelist: a blocking creature with double strike that blocks no
    // creature (CR 509.1g, 510.1d).
    assert!(d.new_unpaired_first_strikers >= 1, "{d:?}");
    let before = d.previous_summary.unwrap_or_else(|| panic!("the state"));
    assert_eq!(before.step, "DeclareBlockers");
    assert!(
        before.players.iter().any(|p| p.mana_pool != [0; 6]),
        "{before:?}"
    );
    assert!(before.battlefield.iter().any(|p| p.name == "Test Duelist"));
}

/// Seed `seed`'s steered 3-player game ([`melee_plan`]): P1 attacks P2 and
/// P3, who block while both can. Its first `len` inputs, then `input`, on
/// both engines (the AI plays on after them); and the old engine's decision
/// there.
fn melee_conceding(seed: u64, len: usize, input: Input) -> (DecisionSnapshot, Divergence) {
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let spec = e4a_spec(seed, 3);
    let trace = steered(&cards, &spec, &melee_plan());
    let mut script = script_of(&trace[..len]);
    script.push(input);
    let r = run_game(&cards, &spec, &script);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must diverge"));
    (trace[len].0.clone(), d)
}

/// How many permanents of `s` block.
fn blocking(s: &Option<PublicSummary>) -> usize {
    s.as_ref().map_or(0, |s| {
        s.battlefield
            .iter()
            .filter(|p| p.blocking.is_some())
            .count()
    })
}

#[test] // CR 800.4a, 509.1a, 802.4, spec §5.9: a test that reproduces it
fn kd6_covers_a_deciding_defender_who_concedes_in_a_game() {
    // First form: P2 is asked about a block (the old engine's decision 659)
    // and concedes. The old engine ends the declaration and gives P1
    // priority; mettle-core asks P3, the next defender (CR 802.4).
    let (asked, d) = melee_conceding(19, 659, Input::Concede);
    assert!(
        matches!(asked.detail, DecisionDetail::DeclareBlocker { .. }) && asked.player == 1,
        "{asked:?}"
    );
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-6")),
        "{d:?}"
    );
    let tag = |x: &Option<DecisionSnapshot>| x.as_ref().map(|x| (x.tag.clone(), x.player));
    assert_eq!(tag(&d.old_decision), Some(("Priority".to_owned(), 0)));
    assert_eq!(tag(&d.new_decision), Some(("DeclareBlocker".to_owned(), 2)));
    assert_eq!(d.old_summary, d.new_summary);

    // Second form: P2 chose its blocks and P3, the last defender, is asked
    // (decision 662) and concedes. The old engine gives P1 priority one
    // decision later, with no block; mettle-core declares P2's blocks and
    // logs them (CR 509.1a).
    let (asked, d) = melee_conceding(19, 662, Input::Concede);
    assert!(
        matches!(asked.detail, DecisionDetail::DeclareBlocker { .. }) && asked.player == 2,
        "{asked:?}"
    );
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-6")),
        "{d:?}"
    );
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert_eq!((o.tag.as_str(), o.player, o.id), ("Priority", 0, n.id + 1));
    assert_eq!(blocking(&d.old_summary), 0);
    let shown = blocking(&d.new_summary);
    assert!(shown > 0, "{d:?}");
    let logged = d
        .new_events
        .iter()
        .rev()
        .take_while(|e| e.starts_with("BlockerDeclared"))
        .count();
    assert_eq!(logged, shown, "{:?}", d.new_events);
}

#[test] // CR 800.4a, 509.1a, 802.4, spec §5.9: a test that reproduces it
fn kd6_covers_blocks_of_an_attacker_that_left_in_a_game() {
    // P2 chose to block one of P1's attackers and is asked about another
    // creature (decision 660), or P2 has finished and P3 is asked (decisions
    // 571 and 662); P1 concedes, and its attackers leave (CR 800.4a). The
    // old engine still declares P2's block of an attacker that left, and
    // keeps it in its state; mettle-core does not keep it (CR 506.4). At
    // 660 and 571 the old engine also logs the block and mettle-core does
    // not; at 662, where P2 finished before P1 left, both log it.
    for (len, defender, logged_by_both) in [(660, 1, false), (571, 2, false), (662, 2, true)] {
        let (asked, d) = melee_conceding(19, len, Input::ConcedeSeat(0));
        assert!(
            matches!(asked.detail, DecisionDetail::DeclareBlocker { .. })
                && asked.player == defender,
            "{asked:?}"
        );
        assert_eq!(
            (d.kind, d.explained),
            (DivergenceKind::Summary, Some("KD-6")),
            "{d:?}"
        );
        let old = d.old_summary.clone().unwrap_or_else(|| panic!("the state"));
        let gone: Vec<&PermanentSummary> = old
            .battlefield
            .iter()
            .filter(|p| p.blocking.as_ref().is_some_and(|a| a.zone == "gone"))
            .collect();
        assert!(
            !gone.is_empty() && gone.iter().all(|p| p.controller != 0),
            "{old:?}"
        );
        assert_eq!(blocking(&d.new_summary), 0);
        let declared = |events: &[String]| {
            events
                .iter()
                .filter(|e| e.starts_with("BlockerDeclared"))
                .count()
        };
        assert_eq!(
            declared(&d.old_events) == declared(&d.new_events),
            logged_by_both,
            "{d:?}"
        );
    }
}

// ---- KD-8: the old engine proposes a loop shortcut (CR 732.2a); temporary ----

/// The old engine asks P1 for a shortcut where mettle-core gives P1 priority
/// (the same decision number, the same state).
fn shortcut_proposed() -> Divergence {
    let state = summary(66, 0, [true; 3]);
    Divergence {
        old_decision: Some(decision(7, "ProposeShortcut", 0, DecisionDetail::Other)),
        new_decision: Some(priority(7, 0)),
        ..divergence(DivergenceKind::Decision, state.clone(), state)
    }
}

#[test] // CR 732.2a; temporary until plan E4b
fn kd_8_explains_a_proposed_shortcut_where_mettle_core_gives_priority() {
    assert_eq!(explain(&shortcut_proposed()), Some("KD-8"));
}

#[test] // CR 732.2a, 732.2b, 732.4: only the proposal is covered
fn kd_8_does_not_explain_near_misses() {
    // A different player asked.
    let mut d = shortcut_proposed();
    d.new_decision = Some(priority(7, 1));
    assert_eq!(explain(&d), None, "a different player");
    // The states differ.
    let mut d = shortcut_proposed();
    if let Some(s) = d.new_summary.as_mut() {
        s.players[0].life = 21;
    }
    assert_eq!(explain(&d), None, "summaries that differ");
    // mettle-core's decision is not a priority.
    let mut d = shortcut_proposed();
    d.new_decision = Some(decision(7, "PayMana", 0, DecisionDetail::Other));
    assert_eq!(explain(&d), None, "not a priority");
    // The old decision is a response to a shortcut, not a proposal.
    let mut d = shortcut_proposed();
    d.old_decision = Some(decision(7, "RespondShortcut", 0, DecisionDetail::Other));
    assert_eq!(explain(&d), None, "a response");
    // The decision numbers differ.
    let mut d = shortcut_proposed();
    d.new_decision = Some(priority(8, 0));
    assert_eq!(explain(&d), None, "an id mismatch");
    // A state divergence is not covered, nor is a missing decision.
    let mut d = shortcut_proposed();
    d.kind = DivergenceKind::Summary;
    assert_eq!(explain(&d), None, "a summary divergence");
    let mut d = shortcut_proposed();
    d.old_decision = None;
    assert_eq!(explain(&d), None, "no old decision");
}

#[test] // CR 732.2a: the e4a gate's game 16 (Test Battery's counters removed again and again)
fn the_gates_long_battery_game_proposes_the_same_shortcut() {
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let c = mettle_parity::suite::e4a()
        .into_iter()
        .find(|c| c.name == "p3-x100-land600-pass700-keep700-concede0-random")
        .unwrap_or_else(|| panic!("the e4a row"));
    let r = run_game(&cards, &c.spec(16), &[]);
    // KD-8 explained this game at decision 2387 until plan E4b's Task 8
    // brought loops (CR 732) to mettle-core: both engines now propose the
    // shortcut there, and the game goes on alike to its end.
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    assert!(r.decisions > 2387, "{}", r.decisions);
    assert!(
        r.tags.get("ProposeShortcut").is_some_and(|n| *n >= 1),
        "{:?}",
        r.tags
    );
}
