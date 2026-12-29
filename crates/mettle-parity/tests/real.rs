//! The real cards of E4f (plan E4f, decided 12), from the local card database.
//!
//! Runs only with a local card database (`METTLE_CARD_DB`, else
//! `data/cache/current`), which is never committed; without one it passes
//! doing nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use mettle_cards::defs::load_dir;
use mettle_cards::ir;
use mettle_data::CardDb;
use mettle_parity::real::{DeckList, RealCards, load_real_cards, real_cards, verified_decks};
use mettle_parity::run::{DEFAULT_MAX_DECISIONS, DeckKind, GameReport, GameSpec, Pilots, run_game};
use mettle_parity::suite::{
    Config, SuiteReport, e4f_real_smoke, e4g_real_smoke, e4h_real_smoke, run_suite,
};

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
    verified_decks(&repo_root()).unwrap_or_else(|e| panic!("{e}"))
}

/// Runs a real smoke set and checks that it played 40 games and that no
/// divergence is unexplained; the panic message lists the unexplained ones.
fn run_real_smoke(real: &RealCards, configs: &[Config]) -> SuiteReport {
    let r = run_suite(&real.sets, configs, None);
    assert_eq!(r.games.len(), 40);
    let unexplained: Vec<String> = r
        .games
        .iter()
        .filter_map(|g| {
            let d = g.report.divergence.as_ref()?;
            d.explained.is_none().then(|| {
                format!(
                    "{} game {}: {:?} at decision {}: old {} / new {}",
                    g.config, g.index, d.kind, d.decision, d.old, d.new
                )
            })
        })
        .collect();
    assert_eq!(r.unexplained(), 0, "{unexplained:#?}");
    r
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

#[test] // plan E4h, decided 15, CR 702.124
fn the_real_decks_have_their_partners() {
    let Some(real) = real() else {
        return;
    };
    let name = |i: &u32| real.sets.new.card_name(mettle_core::DefId(*i)).to_owned();
    for (at, deck, partners) in [
        (
            1,
            "thrasios-tymna",
            ["Thrasios, Triton Hero", "Tymna the Weaver"],
        ),
        (
            3,
            "rograkh-silas",
            ["Rograkh, Son of Rohgahh", "Silas Renn, Seeker Adept"],
        ),
    ] {
        let had = &real.sets.decks[at];
        assert_eq!(had.name, deck);
        let commanders: Vec<String> = had.commanders.iter().map(name).collect();
        assert_eq!(commanders, partners, "{deck}");
    }
}

/// The local card database; call only once [`real`] found one.
fn card_db() -> CardDb {
    let cache = repo_root().join("data/cache");
    let explicit = std::env::var_os("METTLE_CARD_DB").map(PathBuf::from);
    let path = CardDb::locate(explicit.as_deref(), &cache).unwrap_or_else(|e| panic!("{e}"));
    CardDb::load(&path).unwrap_or_else(|e| panic!("{e}"))
}

#[test] // decided 12
fn a_card_the_database_lacks_is_an_error() {
    if real().is_none() {
        return;
    }
    let db = card_db();
    let mut decks = lists();
    decks[0].cards[0] = "No Such Card".to_owned();
    let e = real_cards(&db, &[], &decks).err().unwrap_or_default();
    assert_eq!(e, "No Such Card: not in the card database");
}

#[test] // decided 12, CR 903.4
fn a_refused_commander_still_counts_for_the_identity() {
    if real().is_none() {
        return;
    }
    // Both engines accept Silas Renn, Seeker Adept since plan E4h (Task 4):
    // here its trigger is one on discarding, which the old engine accepts
    // and mettle-core refuses (plan E4), so the deck loses its commander.
    let mut files = load_dir(&repo_root().join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    let silas = files
        .iter_mut()
        .find(|f| f.card == "Silas Renn, Seeker Adept")
        .unwrap_or_else(|| panic!("no card file for Silas"));
    let trigger = silas
        .faces
        .iter_mut()
        .flat_map(|f| f.abilities.iter_mut())
        .find_map(|a| match a {
            ir::Ability::Triggered(t) => Some(t),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Silas has no trigger"));
    trigger.trigger = ir::Trigger::Discards {
        by: ir::PlayerRel::You,
    };
    let lists = lists();
    let real = real_cards(&card_db(), &files, &lists).unwrap_or_else(|e| panic!("{e}"));
    let (list, deck) = (&lists[3], &real.sets.decks[3]);
    assert_eq!(list.name, "rograkh-silas");
    let reason = real
        .refused
        .iter()
        .find(|(c, _)| c == "Silas Renn, Seeker Adept")
        .map(|(_, r)| r.as_str());
    assert!(
        reason.is_some_and(|r| r.contains("trigger discards (plan E4)")),
        "{reason:?}"
    );
    assert_eq!(deck.commanders.len(), list.commanders.len() - 1);
    let replacements: BTreeSet<&str> = list
        .cards
        .iter()
        .zip(&deck.cards)
        .filter(|(had, _)| real.refused.iter().any(|(c, _)| c == *had))
        .map(|(_, has)| real.sets.new.card_name(mettle_core::DefId(*has)))
        .collect();
    for basic in ["Island", "Swamp"] {
        assert!(replacements.contains(basic), "{basic}: {replacements:?}");
    }
}

#[test] // decided 1
fn the_accepted_count_is_printed() {
    let Some(real) = real() else {
        return;
    };
    let distinct: BTreeSet<String> = lists()
        .into_iter()
        .flat_map(|d| d.commanders.into_iter().chain(d.cards))
        .collect();
    assert_eq!(real.accepted + real.refused.len(), distinct.len());
    println!(
        "{}: {} of {} cards accepted",
        real.db_id,
        real.accepted,
        distinct.len()
    );
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for (card, reason) in &real.refused {
        println!("  refused {card}: {reason}");
        *reasons.entry(reason).or_default() += 1;
    }
    // The cards of plan E4g (the verified decks' mana and lands) and of plan
    // E4h (their commanders and combat) are all accepted.
    for card in [
        "Exotic Orchard",
        "Fellwar Stone",
        "Gaea's Cradle",
        "Chrome Mox",
        "Mox Amber",
        "Carpet of Flowers",
        "Boseiju, Who Endures",
        "Otawara, Soaring City",
        "Elvish Spirit Guide",
        "Mox Opal",
        "Lion's Eye Diamond",
        "Delighted Halfling",
        "Gemstone Caverns",
        "City of Brass",
        "Mana Vault",
        "Thrasios, Triton Hero",
        "Tymna the Weaver",
        "Silas Renn, Seeker Adept",
        "Najeela, the Blade-Blossom",
        "Pestermite",
        "Deceiver Exarch",
        "Displacer Kitten",
        "Kiki-Jiki, Mirror Breaker",
        "Heat Shimmer",
        "Faerie Mastermind",
    ] {
        assert!(distinct.contains(card), "{card} is in no deck");
        assert!(
            !real.refused.iter().any(|(c, _)| c == card),
            "{card} is refused"
        );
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
    assert_eq!((r.decks.len(), r.commanders.len()), (4, 4));
    let names = |ids: &[u32]| -> Vec<&str> {
        ids.iter()
            .map(|i| real.sets.new.card_name(mettle_core::DefId(*i)))
            .collect()
    };
    for (seat, (deck, commanders)) in r.decks.iter().zip(&r.commanders).enumerate() {
        let want = &real.sets.decks[(seat + 3) % 4];
        assert_eq!(deck, &names(&want.cards), "seat {seat}");
        assert_eq!(commanders, &names(&want.commanders), "seat {seat}");
    }
    // A deck whose commanders are all refused has none; the check above
    // compares something only while other decks keep theirs.
    let kept: BTreeSet<&Vec<String>> = r.commanders.iter().filter(|c| !c.is_empty()).collect();
    assert!(kept.len() >= 2, "{:?}", r.commanders);
}

#[test] // plan E4f, Task 9
fn e4f_real_smoke_has_no_unexplained_divergence() {
    let Some(real) = real() else {
        return;
    };
    let r = run_real_smoke(&real, &e4f_real_smoke());
    // The counts depend on the database's version: printed, not pinned.
    let sum = |f: fn(&GameReport) -> u64| r.games.iter().map(|g| f(&g.report)).sum::<u64>();
    println!(
        "e4f-real-smoke: {} decisions, {} explained, {} capped, command casts {}, offers {}, \
         redirects {}, commander damage losses {}, shock land questions {}",
        r.decisions(),
        r.explained(),
        r.capped(),
        sum(|g| g.command_casts),
        sum(|g| g.commander_offers),
        sum(|g| g.commander_redirects),
        sum(|g| g.commander_damage_losses),
        sum(|g| g.shock_questions),
    );
}

#[test] // plan E4g, Task 7
fn e4g_real_smoke_has_no_unexplained_divergence() {
    let Some(real) = real() else {
        return;
    };
    let r = run_real_smoke(&real, &e4g_real_smoke());
    // The counts depend on the database's version: printed, not pinned.
    let sum = |f: fn(&GameReport) -> u64| r.games.iter().map(|g| f(&g.report)).sum::<u64>();
    println!(
        "e4g-real-smoke: {} decisions, {} explained, {} capped, hand activations {}, opening \
         hand actions {}, restricted mana {}, tapped triggers {}",
        r.decisions(),
        r.explained(),
        r.capped(),
        sum(|g| g.hand_activations),
        sum(|g| g.opening_hand_actions),
        sum(|g| g.restricted_mana),
        sum(|g| g.tapped_triggers),
    );
}

#[test] // plan E4h, Task 8
fn e4h_real_smoke_has_no_unexplained_divergence() {
    let Some(real) = real() else {
        return;
    };
    let r = run_real_smoke(&real, &e4h_real_smoke());
    // The counts depend on the database's version: printed, not pinned.
    let sum = |f: fn(&GameReport) -> u64| r.games.iter().map(|g| f(&g.report)).sum::<u64>();
    println!(
        "e4h-real-smoke: {} decisions, {} explained, {} capped, command casts {}, attack \
         triggers {}, entered attacking {}, extra combats {}, graveyard casts {}, flickered {}, \
         tap or untap {}, trigger modes {}, second draw triggers {}",
        r.decisions(),
        r.explained(),
        r.capped(),
        sum(|g| g.command_casts),
        sum(|g| g.attack_triggers),
        sum(|g| g.entered_attacking),
        sum(|g| g.extra_combats),
        sum(|g| g.graveyard_casts),
        sum(|g| g.flickered),
        sum(|g| g.tap_or_untap),
        sum(|g| g.trigger_modes),
        sum(|g| g.second_draw_triggers),
    );
}
