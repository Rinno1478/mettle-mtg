//! The real cards of E4f (plan E4f, decided 12), from the local card database.
//!
//! Runs only with a local card database (`METTLE_CARD_DB`, else
//! `data/cache/current`), which is never committed; without one it passes
//! doing nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use mettle_data::CardDb;
use mettle_parity::real::{DeckList, RealCards, VERIFIED_DECKS, load_real_cards, parse_deck};
use mettle_parity::run::{DEFAULT_MAX_DECISIONS, DeckKind, GameSpec, Pilots, run_game};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn real() -> Option<RealCards> {
    let real = load_real_cards(&repo_root()).unwrap_or_else(|e| panic!("{e}"));
    if real.is_none() {
        eprintln!("skipping: no card DB (set METTLE_CARD_DB or run `mettle data build`)");
    }
    real
}

fn lists() -> Vec<DeckList> {
    VERIFIED_DECKS
        .iter()
        .map(|name| {
            let path = repo_root().join(format!("tests/fixtures/decks/{name}.txt"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            parse_deck(name, &text).unwrap_or_else(|e| panic!("{e}"))
        })
        .collect()
}

#[test] // decided 12
fn real_pools_line_up_in_oracle_id_order() {
    let Some(real) = real() else {
        return;
    };
    let sets = &real.sets;
    assert!(sets.old_ids.len() <= sets.new.len());
    let mut last = None;
    for (i, old_id) in sets.old_ids.iter().enumerate() {
        let old = sets.old.get(*old_id);
        let i = u32::try_from(i).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(sets.new.card_name(mettle_core::DefId(i)), old.name);
        assert!(old.oracle_id.is_some(), "{}", old.name);
        assert!(old.oracle_id > last, "{} is out of order", old.name);
        last = old.oracle_id;
    }
}

#[test] // decided 12
fn the_real_decks_keep_their_size() {
    let Some(real) = real() else {
        return;
    };
    let refused: BTreeSet<&str> = real.refused.iter().map(|(c, _)| c.as_str()).collect();
    let name = |i: &u32| real.sets.new.card_name(mettle_core::DefId(*i)).to_owned();
    let basics = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    assert_eq!(real.sets.decks.len(), 4);
    for (list, deck) in lists().iter().zip(&real.sets.decks) {
        assert_eq!(deck.name, list.name);
        let commanders: Vec<String> = deck.commanders.iter().map(name).collect();
        let want: Vec<&String> = list
            .commanders
            .iter()
            .filter(|c| !refused.contains(c.as_str()))
            .collect();
        assert_eq!(commanders.iter().collect::<Vec<_>>(), want, "{}", list.name);
        assert_eq!(deck.cards.len(), list.cards.len(), "{}", list.name);
        let mut replaced = 0;
        for (had, has) in list.cards.iter().zip(deck.cards.iter().map(name)) {
            if refused.contains(had.as_str()) {
                assert!(basics.contains(&has.as_str()), "{had} became {has}");
                replaced += 1;
            } else {
                assert_eq!(&has, had);
            }
        }
        let count = list
            .cards
            .iter()
            .filter(|c| refused.contains(c.as_str()))
            .count();
        assert_eq!(replaced, count, "{}", list.name);
    }
}

#[test] // decided 1
fn the_accepted_count_is_printed() {
    let Some(real) = real() else {
        return;
    };
    let explicit = std::env::var_os("METTLE_CARD_DB").map(PathBuf::from);
    let db = CardDb::locate(explicit.as_deref(), &repo_root().join("data/cache"))
        .and_then(|p| CardDb::load(&p))
        .unwrap_or_else(|e| panic!("{e}"));
    let distinct: BTreeSet<String> = lists()
        .into_iter()
        .flat_map(|d| d.commanders.into_iter().chain(d.cards))
        .collect();
    println!(
        "{}: {} of {} cards accepted",
        db.id(),
        distinct.len() - real.refused.len(),
        distinct.len()
    );
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for (card, reason) in &real.refused {
        println!("  refused {card}: {reason}");
        *reasons.entry(reason).or_default() += 1;
    }
    println!("refusal reasons:");
    for (reason, n) in reasons {
        println!("  {n:>3}  {reason}");
    }
}

#[test] // decided 12
fn a_real_game_rotates_the_four_decks() {
    let Some(real) = real() else {
        return;
    };
    let spec = GameSpec {
        players: 4,
        deck_size: 100,
        starting_life: 40,
        max_turns: 2,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        seed: 1,
        deck: DeckKind::Real,
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 3,
    };
    let r = run_game(&real.sets, &spec, &[]);
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    for (seat, deck) in r.decks.iter().enumerate() {
        let want: Vec<&str> = real.sets.decks[(seat + 3) % 4]
            .cards
            .iter()
            .map(|i| real.sets.new.card_name(mettle_core::DefId(*i)))
            .collect();
        assert_eq!(deck, &want, "seat {seat}");
    }
}
