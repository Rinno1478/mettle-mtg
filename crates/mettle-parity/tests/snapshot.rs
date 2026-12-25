//! The decision snapshot carries the decision's id and payload, not only what
//! its labels show: two decisions with the same labels can still differ, and
//! two same-named cards are told apart by their place.

use std::sync::Arc;

use mettle_parity::cards::{
    CardSets, card_sets, card_sets_e4a, card_sets_e4c, card_sets_e4d, card_sets_e4e,
};
use mettle_parity::decks::{e4a_deck, land_deck};
use mettle_parity::run::{DeckKind, GameSpec, Input, Owner, panic_texts, run_game};
use mettle_parity::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, EndSnapshot, FACE_DOWN, ObjRef,
    PublicSummary, TargetRef, new_option_for_old,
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
            commanders: Vec::new(),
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
    let new_option = new_option_for_old(old, option);
    old.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    new.apply_option(new_option)
        .unwrap_or_else(|e| panic!("{e}"));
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
            commanders: Vec::new(),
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

/// Plays both engines in lockstep, `pick` choosing the option (0 if it gives
/// none), until `until` holds at a decision; every decision and every state
/// on the way is the same in both. Returns that decision and state.
fn play_until(
    old: &mut kiln_engine::Game,
    new: &mut mettle_core::Game,
    mut pick: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Option<u32>,
    until: impl Fn(&DecisionSnapshot, &PublicSummary) -> bool,
) -> (DecisionSnapshot, PublicSummary) {
    for _ in 0..20_000 {
        let d = snapshot(old, new);
        let s = PublicSummary::of_new(new);
        assert_eq!(PublicSummary::of_old(old), s, "the states at {d:?}");
        if until(&d, &s) {
            return (d, s);
        }
        let choice = pick(&d, &s);
        apply(old, new, choice.unwrap_or(0));
    }
    panic!("the scene did not come up in 20,000 decisions");
}

/// How many permanents named `name` `player` controls in `s`.
fn controlled(s: &PublicSummary, player: u8, name: &str) -> usize {
    s.battlefield
        .iter()
        .filter(|p| p.name == name && p.controller == player)
        .count()
}

/// P1 (seat 0) casts a Test Bolt at P2 and, with the Bolt on the stack, a
/// Test Echo Mage (flash) whose entering trigger copies it (CR 707.10) and
/// asks to change the copy's target (CR 115.7d): both engines ask the same
/// `ChangeTarget` (plan E4d, decided 12): option 0 keeps the target, and
/// the others are every other legal target, the Echo Mage's player first.
#[test] // CR 115.7d, CR 707.10c
fn change_target_snapshots_match() {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(
            &cards,
            &[
                "Test Mountain",
                "Test Mountain",
                "Test Bolt",
                "Test Mountain",
                "Test Mountain",
                "Test Echo Mage",
            ],
        ),
        cycle_deck(&cards, &["Test Mountain"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let (d, s) = play_until(
        &mut old,
        &mut new,
        |d, s| {
            let free = |name: &str| {
                s.battlefield
                    .iter()
                    .filter(|p| p.controller == 0 && p.name == name && !p.tapped)
                    .count()
            };
            match &d.detail {
                DecisionDetail::Priority { .. } if d.player == 0 && s.stack.len() == 1 => {
                    option(d, "Cast Test Echo Mage")
                }
                DecisionDetail::Priority { .. } if own_main(d, s) => {
                    option(d, "Play ").or_else(|| {
                        (free("Test Mountain") >= 4)
                            .then(|| option(d, "Cast Test Bolt"))
                            .flatten()
                    })
                }
                DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt" => {
                    option(d, "Target P2")
                }
                DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Echo Mage" => {
                    option(d, "Target Test Bolt")
                }
                _ => None,
            }
        },
        |d, _| d.tag == "ChangeTarget",
    );
    // The copy is on top of the Bolt and of the Echo Mage's trigger, which
    // is resolving, aimed at P2 as the Bolt is.
    let names: Vec<&str> = s.stack.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Test Bolt", "Test Echo Mage", "Test Bolt"], "{s:?}");
    assert_eq!((d.player, d.cr.as_str()), (0, "115.7d"));
    let DecisionDetail::ChangeTarget {
        spell,
        index,
        current,
        options,
    } = &d.detail
    else {
        panic!("{d:?}")
    };
    assert_eq!(
        (
            spell.name.as_str(),
            spell.zone.as_str(),
            spell.index,
            *index
        ),
        ("Test Bolt", "Stack", 1, 0)
    );
    assert_eq!(*current, TargetRef::Player(1));
    assert!(options.contains(&TargetRef::Player(0)), "{options:?}");
    assert!(!options.contains(&TargetRef::Player(1)), "{options:?}");
    assert_eq!(d.labels.len(), options.len() + 1);
    assert_eq!(d.labels[0], "Keep target P2");
    // Choosing the first other target goes on alike in both engines.
    apply(&mut old, &mut new, 1);
    let next = snapshot(&old, &new);
    assert_eq!(PublicSummary::of_old(&old), PublicSummary::of_new(&new));
    assert_ne!(next.tag, "ChangeTarget");
}

/// P1 casts a Test Bear and then a Test Reflection at it: the token copy
/// is named, and has the power and toughness, of what it copies (CR 707.2),
/// in both summaries; it is a token (CR 111.1) though a Test Bear is not.
#[test] // CR 707.2, CR 111.1
fn a_token_copy_is_named_as_what_it_copies() {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(
            &cards,
            &[
                "Test Forest",
                "Test Mountain",
                "Test Mountain",
                "Test Bear",
                "Test Mountain",
                "Test Reflection",
            ],
        ),
        cycle_deck(&cards, &["Test Mountain"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let (_, s) = play_until(
        &mut old,
        &mut new,
        |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) && d.player == 0 => {
                option(d, "Play ").or_else(|| {
                    if controlled(s, 0, "Test Bear") == 0 {
                        option(d, "Cast Test Bear")
                    } else {
                        option(d, "Cast Test Reflection")
                    }
                })
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Reflection" => {
                option(d, "Target Test Bear")
            }
            _ => None,
        },
        |_, s| controlled(s, 0, "Test Bear") == 2,
    );
    let bears: Vec<(bool, Option<i32>, Option<i32>)> = s
        .battlefield
        .iter()
        .filter(|p| p.name == "Test Bear")
        .map(|p| (p.token, p.power, p.toughness))
        .collect();
    assert_eq!(
        bears,
        [(false, Some(2), Some(2)), (true, Some(2), Some(2))],
        "{s:?}"
    );
}

/// A Test Opal makes a Test Anthem, an enchantment, a creature with the
/// power and toughness of its mana value, 3/3 (CR 613.1d, 613.4b). The old
/// engine's view shows no power or toughness for it, as no definition it
/// has prints them, and so does mettle-core's summary (plan E4d, decided
/// 18), though it has them.
#[test] // CR 613.4b
fn an_animated_enchantment_shows_no_power() {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(
            &cards,
            &[
                "Test Plains",
                "Test Plains",
                "Test Anthem",
                "Test Plains",
                "Test Plains",
                "Test Opal",
            ],
        ),
        cycle_deck(&cards, &["Test Mountain"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let (_, s) = play_until(
        &mut old,
        &mut new,
        |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) && d.player == 0 => {
                option(d, "Play ").or_else(|| {
                    if controlled(s, 0, "Test Anthem") == 0 {
                        option(d, "Cast Test Anthem")
                    } else {
                        option(d, "Cast Test Opal")
                    }
                })
            }
            _ => None,
        },
        |_, s| controlled(s, 0, "Test Opal") == 1 && controlled(s, 0, "Test Anthem") == 1,
    );
    let anthem = s
        .battlefield
        .iter()
        .find(|p| p.name == "Test Anthem")
        .unwrap_or_else(|| panic!("no Anthem"));
    assert_eq!((anthem.power, anthem.toughness), (None, None));
    // mettle-core's Anthem is a creature all the same: 3/3 from its mana
    // value, and 4/4 with its own +1/+1 (it is a creature its controller has).
    let id = new
        .state()
        .zone(mettle_core::ZoneId::Battlefield)
        .iter()
        .copied()
        .find(|id| new.copiable_def(*id).map(|d| new.pool().card_name(d)) == Some("Test Anthem"))
        .unwrap_or_else(|| panic!("no Anthem in mettle-core"));
    let seen = new
        .view(mettle_core::PlayerId(0))
        .object(id)
        .unwrap_or_else(|| panic!("no view of the Anthem"));
    assert_eq!((seen.power, seen.toughness), (Some(4), Some(4)));
}

/// Test Moon makes every nonbasic land a Mountain that loses its other
/// abilities (CR 305.7, 613.1d, 613.1f), Test Crypt included, which then has
/// the one mana ability, number 0, in both engines' `ActivateMana`
/// (plan E4d, decided 18).
#[test] // CR 305.7
fn a_moon_land_offers_its_one_mana_ability_alike() {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(
            &cards,
            &[
                "Test Crypt",
                "Test Mountain",
                "Test Mountain",
                "Test Moon",
                "Test Mountain",
            ],
        ),
        cycle_deck(&cards, &["Test Mountain"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let (d, s) = play_until(
        &mut old,
        &mut new,
        |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) && d.player == 0 => {
                option(d, "Play Test Crypt")
                    .or_else(|| option(d, "Play "))
                    .or_else(|| option(d, "Cast Test Moon"))
            }
            _ => None,
        },
        |d, s| {
            controlled(s, 0, "Test Moon") == 1
                && controlled(s, 0, "Test Crypt") == 1
                && matches!(&d.detail, DecisionDetail::Priority { actions }
                    if actions.iter().any(|a| matches!(a,
                        ActionSnapshot::ActivateMana { source, .. } if source.name == "Test Crypt")))
        },
    );
    let DecisionDetail::Priority { actions } = &d.detail else {
        panic!("{d:?}")
    };
    let crypt: Vec<&ActionSnapshot> = actions
        .iter()
        .filter(|a| matches!(a, ActionSnapshot::ActivateMana { source, .. } if source.name == "Test Crypt"))
        .collect();
    assert_eq!(crypt.len(), 1, "{actions:?} at {s:?}");
    assert!(
        matches!(crypt[0], ActionSnapshot::ActivateMana { ability: 0, .. }),
        "{crypt:?}"
    );
}

/// P1 casts a Test Thief and a Test Reflection at it: its token copy has
/// the Thief's replacement effect, so when P2 draws with Test Insight, both
/// apply and P2 chooses which (CR 616.1, 614.11). Both engines ask the
/// same `ChooseReplacement`: each Thief by name, which is the token's
/// copiable definition's, and place (plan E4d, decided 16, 18).
#[test] // CR 616.1, CR 707.2
fn choose_replacement_with_a_token_copy_of_the_thief() {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(
            &cards,
            &[
                "Test Island",
                "Test Swamp",
                "Test Mountain",
                "Test Mountain",
                "Test Thief",
                "Test Reflection",
            ],
        ),
        cycle_deck(&cards, &["Test Island", "Test Insight"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let (d, s) = play_until(
        &mut old,
        &mut new,
        |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) => {
                option(d, "Play ").or_else(|| match d.player {
                    0 if controlled(s, 0, "Test Thief") == 0 => option(d, "Cast Test Thief"),
                    0 if controlled(s, 0, "Test Thief") == 1 => option(d, "Cast Test Reflection"),
                    _ if controlled(s, 0, "Test Thief") >= 2 => option(d, "Cast Test Insight"),
                    _ => None,
                })
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Reflection" => {
                option(d, "Target Test Thief")
            }
            _ => None,
        },
        |d, _| d.tag == "ChooseReplacement",
    );
    let thieves: Vec<(ObjRef, u8)> = s
        .battlefield
        .iter()
        .enumerate()
        .filter(|(_, p)| p.name == "Test Thief")
        .map(|(index, p)| {
            (
                ObjRef {
                    name: p.name.clone(),
                    zone: "Battlefield".to_owned(),
                    index,
                },
                1,
            )
        })
        .collect();
    assert_eq!(thieves.len(), 2, "{s:?}");
    assert_eq!(
        d.detail,
        DecisionDetail::ChooseReplacement { options: thieves }
    );
    // Applying the token copy's replacement goes on alike.
    apply(&mut old, &mut new, 1);
    snapshot(&old, &new);
    assert_eq!(PublicSummary::of_old(&old), PublicSummary::of_new(&new));
}

/// P1 casts a Test Bear, then a Test Mimic, which asks what to copy as it
/// enters (CR 707.5, 614.12a): both engines ask the same `ChooseCard` for
/// `Copy`, "Stop" first (plan E4e, decided 11).
#[test] // CR 707.5, CR 608.2d
fn copy_choice_snapshots_match() {
    let cards = card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(
            &cards,
            &["Test Island", "Test Forest", "Test Bear", "Test Mimic"],
        ),
        cycle_deck(&cards, &["Test Island"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let (d, s) = play_until(
        &mut old,
        &mut new,
        |d, s| {
            (own_main(d, s) && d.player == 0)
                .then(|| {
                    option(d, "Play ").or_else(|| match controlled(s, 0, "Test Bear") {
                        0 => option(d, "Cast Test Bear"),
                        _ => option(d, "Cast Test Mimic"),
                    })
                })
                .flatten()
        },
        |d, _| d.tag == "ChooseCard",
    );
    let DecisionDetail::ChooseCard {
        purpose,
        cards: offered,
        ..
    } = &d.detail
    else {
        panic!("{d:?}")
    };
    assert_eq!((purpose.as_str(), d.cr.as_str()), ("Copy", "608.2d"));
    assert_eq!(offered[0], None);
    assert!(offered.len() >= 2, "{s:?}");
    assert_eq!(d.labels[1], "Copy Test Bear (P1)");
    apply(&mut old, &mut new, 1);
    snapshot(&old, &new);
    let after = PublicSummary::of_new(&new);
    assert_eq!(PublicSummary::of_old(&old), after);
    assert_eq!(controlled(&after, 0, "Test Bear"), 2, "{after:?}");
}

/// P1 casts a Test Overseer; P2's Test Tutor search is controlled by P1
/// (CR 723.5), who picks the card exiled. P1 may then play or cast it from
/// exile: both engines offer the same `PlayLand` or `Cast` of an object in
/// exile (plan E4e, decided 11).
#[test] // CR 723.5, CR 607.2a
fn exile_actions_snapshot_alike() {
    let cards = card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
    for (found, land) in [("Test Island", true), ("Test Bear", false)] {
        let decks = [
            cycle_deck(&cards, &["Test Island", "Test Swamp", "Test Overseer"]),
            cycle_deck(&cards, &["Test Swamp", "Test Tutor", found]),
        ];
        let (mut old, mut new) = games_with(&cards, &decks, 7);
        let in_exile = |d: &DecisionSnapshot| match &d.detail {
            DecisionDetail::Priority { actions } if d.player == 0 => actions.iter().any(|a| {
                matches!(a, ActionSnapshot::PlayLand(o) if land && o.zone == "Exile")
                    || matches!(a, ActionSnapshot::Cast(o) if !land && o.zone == "Exile")
            }),
            _ => false,
        };
        let (d, s) = play_until(
            &mut old,
            &mut new,
            |d, s| match &d.detail {
                DecisionDetail::Priority { .. } if own_main(d, s) => match d.player {
                    0 => option(d, "Play ").or_else(|| {
                        (controlled(s, 0, "Test Overseer") == 0)
                            .then(|| option(d, "Cast Test Overseer"))
                            .flatten()
                    }),
                    _ => option(d, "Play ").or_else(|| {
                        (controlled(s, 0, "Test Overseer") > 0)
                            .then(|| option(d, "Cast Test Tutor"))
                            .flatten()
                    }),
                },
                DecisionDetail::ChooseCard { purpose, .. } if purpose == "Search" => {
                    option(d, &format!("Find {found}"))
                }
                _ => None,
            },
            |d, _| in_exile(d),
        );
        assert_eq!(s.exile, vec![found.to_owned()], "{d:?}");
        let prefix = if land { "Play " } else { "Cast " };
        assert!(d.labels.contains(&format!("{prefix}{found}")), "{d:?}");
    }
}

/// P1 casts a Test Thief and a Test Mimic copying it, so when P2 draws with
/// Test Insight both replacements apply and P2 chooses which (CR 616.1).
/// The snapshots name each by its copiable definition and place in both
/// engines (plan E4e, decided 11; Q55).
#[test] // CR 616.1, CR 707.2
fn choose_replacement_with_a_mimic_copy_of_the_thief() {
    let cards = card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        cycle_deck(
            &cards,
            &["Test Island", "Test Swamp", "Test Thief", "Test Mimic"],
        ),
        cycle_deck(&cards, &["Test Island", "Test Insight"]),
    ];
    let (mut old, mut new) = games_with(&cards, &decks, 7);
    let (d, s) = play_until(
        &mut old,
        &mut new,
        |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) => {
                option(d, "Play ").or_else(|| match d.player {
                    0 if controlled(s, 0, "Test Thief") == 0 => option(d, "Cast Test Thief"),
                    0 if controlled(s, 0, "Test Thief") == 1 => option(d, "Cast Test Mimic"),
                    _ if controlled(s, 0, "Test Thief") >= 2 => option(d, "Cast Test Insight"),
                    _ => None,
                })
            }
            DecisionDetail::ChooseCard { purpose, .. } if purpose == "Copy" => {
                option(d, "Copy Test Thief")
            }
            _ => None,
        },
        |d, _| d.tag == "ChooseReplacement",
    );
    let thieves: Vec<(ObjRef, u8)> = s
        .battlefield
        .iter()
        .enumerate()
        .filter(|(_, p)| p.name == "Test Thief")
        .map(|(index, p)| {
            (
                ObjRef {
                    name: p.name.clone(),
                    zone: "Battlefield".to_owned(),
                    index,
                },
                1,
            )
        })
        .collect();
    assert_eq!(thieves.len(), 2, "{s:?}");
    assert_eq!(
        d.detail,
        DecisionDetail::ChooseReplacement { options: thieves }
    );
    // Applying the Mimic copy's replacement goes on alike.
    apply(&mut old, &mut new, 1);
    snapshot(&old, &new);
    assert_eq!(PublicSummary::of_old(&old), PublicSummary::of_new(&new));
}
