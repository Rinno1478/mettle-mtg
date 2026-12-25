//! The decision snapshot carries the decision's id and payload, not only what
//! its labels show: two decisions with the same labels can still differ, and
//! two same-named cards are told apart by their place.

use std::sync::Arc;

use mettle_parity::cards::{CardSets, card_sets, card_sets_e4a, card_sets_e4c};
use mettle_parity::decks::{e4a_deck, land_deck};
use mettle_parity::run::{DeckKind, GameSpec, Input, Owner, panic_texts, run_game};
use mettle_parity::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, EndSnapshot, FACE_DOWN, ObjRef,
    PublicSummary, TargetRef,
};

/// A two-player game in both engines with these decks (new DefIds), seed `seed`.
fn games_with(
    cards: &CardSets,
    decks: &[Vec<u32>],
    seed: u64,
) -> (kiln_engine::Game, mettle_core::Game) {
    let old = kiln_engine::Game::new(
        Arc::clone(&cards.old),
        &kiln_engine::GameSetup {
            rules: kiln_engine::GameRules {
                starting_life: 20,
                starting_hand_size: 7,
                max_hand_size: 7,
                turn_limit: Some(30),
                log_events: true,
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| cards.old_ids[*i as usize]).collect())
                .collect(),
            seed,
            first_player: None,
            commanders: Vec::new(),
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let new = mettle_core::Game::new(
        Arc::clone(&cards.new),
        &mettle_core::GameSetup {
            rules: mettle_core::GameRules::default(),
            options: mettle_core::GameOptions {
                log_events: true,
                limits: mettle_core::GameLimits {
                    max_turns: Some(30),
                    ..mettle_core::GameLimits::default()
                },
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| mettle_core::DefId(*i)).collect())
                .collect(),
            seed,
            first_player: None,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    (old, new)
}

/// A two-player game of 40-card land decks in both engines, seed `seed`.
fn games(cards: &CardSets, seed: u64) -> (kiln_engine::Game, mettle_core::Game) {
    let decks: Vec<Vec<u32>> = (0..2).map(|seat| land_deck(seed, seat, 40)).collect();
    games_with(cards, &decks, seed)
}

/// Both engines' snapshots, which must agree.
fn snapshot(old: &kiln_engine::Game, new: &mettle_core::Game) -> DecisionSnapshot {
    let n = DecisionSnapshot::of_new(new).unwrap_or_else(|| panic!("no decision"));
    assert_eq!(DecisionSnapshot::of_old(old).as_ref(), Some(&n));
    n
}

fn apply(old: &mut kiln_engine::Game, new: &mut mettle_core::Game, option: u32) {
    old.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    new.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
}

/// The first option whose label starts with `prefix`.
fn option(d: &DecisionSnapshot, prefix: &str) -> Option<u32> {
    let i = d.labels.iter().position(|l| l.starts_with(prefix))?;
    u32::try_from(i).ok()
}

/// The cards in a player's hand in the new engine, in order, by place.
fn hand(new: &mettle_core::Game, p: mettle_core::PlayerId) -> Vec<ObjRef> {
    let s = new.state();
    s.zone(mettle_core::ZoneId::Hand(p))
        .iter()
        .filter_map(|id| s.object(*id))
        .enumerate()
        .map(|(index, o)| ObjRef {
            name: new.pool().card_name(o.card()).to_owned(),
            zone: format!("Hand({p})"),
            index,
        })
        .collect()
}

/// The names of the permanents in the new engine, in battlefield order.
fn battlefield(new: &mettle_core::Game) -> Vec<String> {
    let s = new.state();
    s.zone(mettle_core::ZoneId::Battlefield)
        .iter()
        .filter_map(|id| s.object(*id))
        .map(|o| new.pool().card_name(o.card()).to_owned())
        .collect()
}

#[test]
fn snapshots_carry_the_decision_id_and_payload() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let (mut old, mut new) = games(&cards, 7);

    // Both engines number decisions from 0 (CR 103.5: the first is a mulligan).
    let first = snapshot(&old, &new);
    assert_eq!(first.id, 0);
    assert_eq!(
        first.detail,
        DecisionDetail::Mulligan { mulligans_taken: 0 }
    );
    let starting = mettle_core::PlayerId(first.player);

    // The starting player mulligans and the other keeps; in a two-player
    // game the first mulligan costs a card (CR 103.5): one BottomCard
    // naming the hand's cards in order, by place.
    apply(&mut old, &mut new, 1);
    assert_eq!(snapshot(&old, &new).id, 1);
    apply(&mut old, &mut new, 0);
    let bottom = snapshot(&old, &new);
    assert_eq!(bottom.id, 2);
    assert_eq!(
        bottom.detail,
        DecisionDetail::BottomCard {
            remaining: 1,
            cards: hand(&new, starting),
        }
    );

    // The starting player declares again: the same kind, player and labels
    // as the first decision, but another id and one mulligan taken, so the
    // snapshots differ.
    apply(&mut old, &mut new, 0);
    let again = snapshot(&old, &new);
    assert_eq!(
        (&again.tag, again.player, &again.labels),
        (&first.tag, first.player, &first.labels)
    );
    assert_eq!(again.id, 3);
    assert_eq!(
        again.detail,
        DecisionDetail::Mulligan { mulligans_taken: 1 }
    );
    assert_ne!(again, first);

    // Keep, then pass to the starting player's first main phase: Pass, then
    // each land in hand, by place (CR 305.1).
    apply(&mut old, &mut new, 0);
    let mut main = snapshot(&old, &new);
    while !(main.tag == "Priority" && new.state().turn().step() == mettle_core::Step::PrecombatMain)
    {
        apply(&mut old, &mut new, 0);
        main = snapshot(&old, &new);
    }
    let mut want = vec![ActionSnapshot::Pass];
    want.extend(
        hand(&new, starting)
            .into_iter()
            .map(ActionSnapshot::PlayLand),
    );
    assert_eq!(main.detail, DecisionDetail::Priority { actions: want });

    // Play the first land: now its mana ability is offered, by source and
    // ability index (CR 605.3a).
    apply(&mut old, &mut new, 1);
    let tap = snapshot(&old, &new);
    let DecisionDetail::Priority { actions } = &tap.detail else {
        panic!("{tap:?}");
    };
    assert!(
        matches!(
            actions.as_slice(),
            [
                ActionSnapshot::Pass,
                ActionSnapshot::ActivateMana { ability: 0, source }
            ] if source.zone == "Battlefield" && source.index == 0
        ),
        "{actions:?}"
    );
}

#[test]
fn same_named_permanents_differ_by_their_place() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let (mut old, mut new) = games(&cards, 7);
    // Keep, play a land whenever one can be played, pass otherwise, until a
    // player can tap two lands of the same name.
    let twins = loop {
        let d = snapshot(&old, &new);
        if let DecisionDetail::Priority { actions } = &d.detail {
            let sources: Vec<&ObjRef> = actions
                .iter()
                .filter_map(|a| match a {
                    ActionSnapshot::ActivateMana { source, .. } => Some(source),
                    _ => None,
                })
                .collect();
            let pair = sources.iter().enumerate().find_map(|(i, a)| {
                sources[i + 1..]
                    .iter()
                    .find(|b| b.name == a.name)
                    .map(|b| ((*a).clone(), (*b).clone()))
            });
            if let Some(pair) = pair {
                break pair;
            }
        }
        let choice = option(&d, "Play ").unwrap_or(0);
        apply(&mut old, &mut new, choice);
    };
    let (a, b) = twins;
    assert_eq!(
        (a.zone.as_str(), b.zone.as_str()),
        ("Battlefield", "Battlefield")
    );
    assert_ne!(a.index, b.index);
    assert_ne!(a, b);
    let names = battlefield(&new);
    assert_eq!(names.get(a.index), Some(&a.name));
    assert_eq!(names.get(b.index), Some(&b.name));
}

#[test] // CR 601.2c, CR 115.4
fn a_bolt_names_the_wall_it_may_target_by_place() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let index = |name: &str| {
        cards
            .new
            .by_name(name)
            .map_or_else(|| panic!("no {name}"), |d| d.0)
    };
    let cycle = [
        index("Test Plains"),
        index("Test Mountain"),
        index("Test Wall"),
        index("Test Bolt"),
    ];
    let deck: Vec<u32> = (0..40).map(|i| cycle[i % 4]).collect();
    let (mut old, mut new) = games_with(&cards, &[deck.clone(), deck], 7);
    // Keep, cast a Wall, play lands; cast a Bolt once a Wall is out; pay with
    // the first plan. Every snapshot on the way (plans included) must agree.
    let targets = loop {
        let d = snapshot(&old, &new);
        let wall_out = battlefield(&new).iter().any(|n| n == "Test Wall");
        if d.tag == "ChooseTarget" {
            let DecisionDetail::ChooseTarget { targets, .. } = d.detail else {
                panic!("{d:?}");
            };
            break targets;
        }
        let choice = match d.tag.as_str() {
            "Priority" => (if wall_out {
                option(&d, "Cast Test Bolt")
            } else {
                None
            })
            .or_else(|| option(&d, "Cast Test Wall"))
            .or_else(|| option(&d, "Play "))
            .unwrap_or(0),
            _ => 0,
        };
        apply(&mut old, &mut new, choice);
    };
    let walls: Vec<usize> = battlefield(&new)
        .iter()
        .enumerate()
        .filter(|(_, n)| *n == "Test Wall")
        .map(|(i, _)| i)
        .collect();
    assert!(!walls.is_empty());
    for index in walls {
        let wall = TargetRef::Object(ObjRef {
            name: "Test Wall".to_owned(),
            zone: "Battlefield".to_owned(),
            index,
        });
        assert!(targets.contains(&Some(wall)), "{targets:?}");
    }
}

#[test] // Q49 (1)
fn a_panic_is_told_on_the_side_that_panicked() {
    let texts = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        panic_texts(Owner::MettleCore, "boom"),
        texts("no panic", "panic in mettle-core: boom")
    );
    assert_eq!(
        panic_texts(Owner::KilnEngine, "boom"),
        texts("panic in kiln-engine: boom", "no panic")
    );
    // The harness itself is neither engine: both sides tell it.
    assert_eq!(
        panic_texts(Owner::MettleParity, "boom"),
        texts(
            "panic in mettle-parity: boom",
            "panic in mettle-parity: boom"
        )
    );
}

/// Both engines set up as `run_game` sets them up for `spec` with `decks`.
fn games_of(
    cards: &CardSets,
    spec: &GameSpec,
    decks: &[Vec<u32>],
) -> (kiln_engine::Game, mettle_core::Game) {
    let old = kiln_engine::Game::new(
        Arc::clone(&cards.old),
        &kiln_engine::GameSetup {
            rules: kiln_engine::GameRules {
                starting_life: spec.starting_life,
                starting_hand_size: 7,
                max_hand_size: 7,
                turn_limit: Some(spec.max_turns),
                log_events: true,
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| cards.old_ids[*i as usize]).collect())
                .collect(),
            seed: spec.seed,
            first_player: None,
            commanders: Vec::new(),
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let new = mettle_core::Game::new(
        Arc::clone(&cards.new),
        &mettle_core::GameSetup {
            rules: mettle_core::GameRules {
                starting_life: spec.starting_life,
                starting_hand_size: 7,
                max_hand_size: 7,
            },
            options: mettle_core::GameOptions {
                log_events: true,
                limits: mettle_core::GameLimits {
                    max_turns: Some(spec.max_turns),
                    ..mettle_core::GameLimits::default()
                },
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| mettle_core::DefId(*i)).collect())
                .collect(),
            seed: spec.seed,
            first_player: None,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    (old, new)
}

/// The e4a gate's game 16 (Test Battery's counters spent again and again)
/// replayed in both engines from its inputs up to the loop it finds (CR
/// 732.2a); there the proposer repeats the loop the fewest times offered, so
/// each other player is asked to accept or shorten it (CR 732.2b). Each
/// snapshot agrees, and so does each state, to the game's end.
#[test] // CR 732.2a, CR 732.2b, plan E4b decided 22
fn shortcut_decisions_snapshot_alike() {
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let c = mettle_parity::suite::e4a()
        .into_iter()
        .find(|c| c.name == "p3-x100-land600-pass700-keep700-concede0-random")
        .unwrap_or_else(|| panic!("the e4a row"));
    let spec = c.spec(16);
    let DeckKind::E4a { land_permille } = spec.deck else {
        panic!("{spec:?}")
    };
    let played = run_game(&cards, &spec, &[]);
    assert!(played.divergence.is_none(), "{:?}", played.divergence);
    let decks: Vec<Vec<u32>> = (0..spec.players)
        .map(|seat| e4a_deck(spec.seed, seat, spec.deck_size, land_permille))
        .collect();
    let (mut old, mut new) = games_of(&cards, &spec, &decks);
    let mut inputs = played.inputs.iter();
    let mut proposal: Option<DecisionSnapshot> = None;
    let mut responses: Vec<DecisionSnapshot> = Vec::new();
    while new.result().is_none() {
        let Some(n) = DecisionSnapshot::of_new(&new) else {
            break;
        };
        assert_eq!(DecisionSnapshot::of_old(&old).as_ref(), Some(&n));
        assert_eq!(PublicSummary::of_old(&old), PublicSummary::of_new(&new));
        let choice = match n.tag.as_str() {
            "ProposeShortcut" if proposal.is_none() => {
                proposal = Some(n.clone());
                option(&n, "Repeat the loop ").unwrap_or_else(|| panic!("{n:?}"))
            }
            "RespondShortcut" => {
                responses.push(n.clone());
                0
            }
            // After the shortcut, the game goes on with the first option.
            _ if proposal.is_some() => 0,
            _ => match inputs.next() {
                Some(Input::Choose(i)) => *i,
                other => panic!("game 16 has no concession: {other:?}"),
            },
        };
        apply(&mut old, &mut new, choice);
    }
    // The proposal: option 0 plays on, option i repeats the loop counts[i - 1]
    // times (CR 732.2a).
    let proposal = proposal.unwrap_or_else(|| panic!("no ProposeShortcut"));
    let DecisionDetail::ProposeShortcut { counts } = &proposal.detail else {
        panic!("{proposal:?}")
    };
    assert_eq!(proposal.cr, "732.2a");
    assert!(!counts.is_empty(), "{proposal:?}");
    let mut labels = vec!["Don't take a shortcut".to_owned()];
    labels.extend(counts.iter().map(|n| format!("Repeat the loop {n} times")));
    assert_eq!(proposal.labels, labels);
    // Each other player in turn order: accept the proposed count (option
    // 0), or shorten it to a stop, 0 first: act before the next iteration
    // (CR 732.2b, CR 732.5).
    assert_eq!(responses.len(), spec.players - 1, "{responses:?}");
    for r in &responses {
        let DecisionDetail::RespondShortcut { proposed, stops } = &r.detail else {
            panic!("{r:?}")
        };
        assert_ne!(r.player, proposal.player);
        assert_eq!((r.cr.as_str(), *proposed), ("732.2b", Some(counts[0])));
        assert_eq!(stops.first(), Some(&0), "{r:?}");
        assert!(stops.iter().all(|s| *s < counts[0]), "{r:?}");
        let mut labels = vec![
            format!("Accept {} iterations", counts[0]),
            "Act before the next iteration".to_owned(),
        ];
        labels.extend(
            stops[1..]
                .iter()
                .map(|s| format!("Stop after {s} iterations")),
        );
        assert_eq!(r.labels, labels);
    }
    assert_eq!(
        EndSnapshot::of_old(&old),
        EndSnapshot::of_new(&new),
        "the same ending"
    );
}

/// A 40-card deck cycling through `cycle`, names of `cards`' new pool.
fn cycle_deck(cards: &CardSets, cycle: &[&str]) -> Vec<u32> {
    let ids: Vec<u32> = cycle
        .iter()
        .map(|n| {
            cards
                .new
                .by_name(n)
                .map_or_else(|| panic!("no {n:?} in the pool"), |d| d.0)
        })
        .collect();
    (0..40).map(|i| ids[i % ids.len()]).collect()
}

/// Whether `d` is a priority in its player's own main phase with an empty
/// stack, the state being `s`.
fn own_main(d: &DecisionSnapshot, s: &PublicSummary) -> bool {
    d.tag == "Priority" && s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty()
}

/// P1 (seat 0) casts Test Thieves over Islands and Swamps; once two are on
/// the battlefield, P2 (seat 1) casts Test Insight. Each of its draws is
/// one both Thieves would replace (CR 614.11), so P2 chooses which applies
/// (CR 616.1): both engines ask the same decision, each option the Thief by
/// place and its replacement ability's number, 1 (plan E4c, decided 19).
#[test] // CR 616.1, CR 614.11
fn choose_replacement_snapshots_match() {
    let cards = card_sets_e4c().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(&cards, &["Test Island", "Test Swamp", "Test Thief"]),
        cycle_deck(&cards, &["Test Island", "Test Insight"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let thieves = |s: &PublicSummary| -> Vec<ObjRef> {
        s.battlefield
            .iter()
            .enumerate()
            .filter(|(_, p)| p.name == "Test Thief" && p.controller == 0)
            .map(|(index, p)| ObjRef {
                name: p.name.clone(),
                zone: "Battlefield".to_owned(),
                index,
            })
            .collect()
    };
    let choice = loop {
        let d = snapshot(&old, &new);
        let s = PublicSummary::of_new(&new);
        assert_eq!(PublicSummary::of_old(&old), s);
        if d.tag == "ChooseReplacement" {
            break d;
        }
        let pick = own_main(&d, &s)
            .then(|| {
                option(&d, "Play ").or_else(|| match d.player {
                    0 => option(&d, "Cast Test Thief"),
                    _ if thieves(&s).len() >= 2 => option(&d, "Cast Test Insight"),
                    _ => None,
                })
            })
            .flatten();
        apply(&mut old, &mut new, pick.unwrap_or(0));
    };
    let s = PublicSummary::of_new(&new);
    let both = thieves(&s);
    assert_eq!(both.len(), 2, "{s:?}");
    assert_eq!((choice.player, choice.cr.as_str()), (1, "616.1"));
    assert_eq!(
        choice.detail,
        DecisionDetail::ChooseReplacement {
            options: both.into_iter().map(|t| (t, 1)).collect(),
        }
    );
    assert_eq!(choice.labels, vec!["Apply Test Thief ability 1"; 2]);
    // The second Thief's replacement applies: P1 draws instead (CR 614.6),
    // and Insight's second draw asks again, alike in both engines.
    let hand = s.players[0].hand.len();
    apply(&mut old, &mut new, 1);
    let again = snapshot(&old, &new);
    let after = PublicSummary::of_new(&new);
    assert_eq!(PublicSummary::of_old(&old), after);
    assert_eq!(again.tag, "ChooseReplacement");
    assert_eq!(again.detail, choice.detail);
    assert_eq!(after.players[0].hand.len(), hand + 1);
}

/// P1 and P2 cast Test Hoard Seers over Swamps: the first exiles the top
/// card of its caster's library face down (CR 406.3), a card nobody knows.
/// Both summaries show it in exile as [`FACE_DOWN`], not by its name (plan
/// E4c, decided 14).
#[test] // CR 406.3, CR 400.7
fn face_down_exile_is_masked_in_both_summaries() {
    let cards = card_sets_e4c().unwrap_or_else(|e| panic!("{e}"));
    let deck = cycle_deck(&cards, &["Test Swamp", "Test Hoard Seer"]);
    let (mut old, mut new) = games_with(&cards, &[deck.clone(), deck], 7);
    let summary = loop {
        let d = snapshot(&old, &new);
        let s = PublicSummary::of_new(&new);
        assert_eq!(PublicSummary::of_old(&old), s);
        if !s.exile.is_empty() {
            break s;
        }
        let pick = own_main(&d, &s)
            .then(|| option(&d, "Play ").or_else(|| option(&d, "Cast Test Hoard Seer")))
            .flatten();
        apply(&mut old, &mut new, pick.unwrap_or(0));
    };
    assert_eq!(summary.exile, vec![FACE_DOWN.to_owned()]);
    assert_eq!(
        PublicSummary::of_old(&old).exile,
        vec![FACE_DOWN.to_owned()]
    );
    // mettle-core's exiled card is face down, and its name is not shown.
    let s = new.state();
    let exiled = s.zone(mettle_core::ZoneId::Exile);
    assert_eq!(exiled.len(), 1);
    let face = s.object(exiled[0]).map(|o| o.face().face_down);
    assert_eq!(face, Some(true));
}
