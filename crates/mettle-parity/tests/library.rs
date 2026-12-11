//! A real-data check of mettle-library against the old engine: for every card
//! file in `cards/defs`, the old `Characteristics::from_record` and
//! `mettle_library::from_record` accept or refuse its record alike (with the
//! same reason) and agree on what they accept; `from_db` gives the same, in
//! file order. Then mettle-core compiles each accepted input on its own, and
//! the reasons it refuses are counted and printed (`--nocapture`).
//!
//! Runs only with a local card database (`METTLE_CARD_DB`, else
//! `data/cache/current`), which is never committed; without one it passes
//! doing nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mettle_cards::defs::load_dir;
use mettle_core::{CardInput, CardPool, Unsupported};
use mettle_data::{CardDb, NameMatch};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The local card database's path: `METTLE_CARD_DB`, else the one
/// `data/cache/current` names; `None` if there is neither.
fn db_path() -> Option<PathBuf> {
    let explicit = std::env::var_os("METTLE_CARD_DB").map(PathBuf::from);
    CardDb::locate(explicit.as_deref(), &repo_root().join("data/cache")).ok()
}

/// What every refusal of mettle-core's `lower` ends with when it is about one
/// ability: the plan that brings it, or why it never compiles.
const ABILITY_REASON_ENDS: [&str; 4] = [
    "(plan E3b)",
    "(plan E4)",
    "(not registered)",
    "(multi-face layouts come after the switch)",
];

/// A refusal reason without what varies from card to card, so that the same
/// reason counts once: the ability's index (`ability 3: `) and the mana cost
/// (`mana cost {2}{U/P}: ` becomes `mana cost: `).
fn reason_key(reason: &str) -> String {
    let mut r = reason;
    if let Some(rest) = r.strip_prefix("ability ")
        && let Some((index, rest)) = rest.split_once(": ")
        && index.bytes().all(|b| b.is_ascii_digit())
    {
        r = rest;
    }
    match r
        .strip_prefix("mana cost ")
        .and_then(|rest| rest.split_once(": "))
    {
        Some((_, what)) => format!("mana cost: {what}"),
        None => r.to_owned(),
    }
}

/// A reason about the whole card (its faces, types, cost or spell ability),
/// not about one of its abilities.
fn card_wide(reason: &str) -> bool {
    !reason.starts_with("ability ")
}

/// Counts in descending order, then by reason, one per line.
fn counted(counts: &BTreeMap<String, usize>) -> String {
    let mut lines: Vec<(&String, &usize)> = counts.iter().collect();
    lines.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    lines
        .iter()
        .map(|(reason, n)| format!("  {n:>5}  {reason}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn library_inputs_agree_with_the_old_characteristics() {
    let Some(path) = db_path() else {
        eprintln!("skipping: no card DB (set METTLE_CARD_DB or run `mettle data build`)");
        return;
    };
    let db = CardDb::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let files = load_dir(&repo_root().join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    assert!(!files.is_empty(), "no card files in cards/defs");

    // Each file the old way and the new, joined to its record by exact
    // Commander name as `from_db` does.
    let mut want_inputs: Vec<CardInput> = Vec::new();
    let mut want_refused: Vec<Unsupported> = Vec::new();
    for file in &files {
        let refuse = |reason: &str| Unsupported {
            name: file.card.clone(),
            reason: reason.to_owned(),
        };
        let NameMatch::Exact(i) = db.resolve(&file.card, "commander") else {
            want_refused.push(refuse("not in the card database"));
            continue;
        };
        let Some(face) = file.faces.first() else {
            want_refused.push(refuse("no faces"));
            continue;
        };
        let rec = &db.cards()[i];
        let old = kiln_engine::Characteristics::from_record(rec);
        let new = mettle_library::from_record(rec, &face.abilities);
        match (old, new) {
            (Ok(ch), Ok(input)) => {
                let [f] = input.faces.as_slice() else {
                    panic!("{}: {} faces", file.card, input.faces.len());
                };
                assert_eq!(
                    (
                        &f.name,
                        input.oracle_id,
                        &f.mana_cost,
                        &f.type_line,
                        f.colors,
                        (f.power, f.toughness),
                        f.loyalty
                    ),
                    (
                        &ch.name,
                        ch.oracle_id,
                        &ch.mana_cost,
                        &ch.type_line,
                        ch.colors,
                        (ch.power, ch.toughness),
                        ch.loyalty
                    ),
                    "{}",
                    file.card
                );
                assert_eq!(f.abilities, face.abilities, "{}", file.card);
                want_inputs.push(input);
            }
            (Err(o), Err(n)) => {
                assert_eq!((&n.name, &n.reason), (&o.name, &o.reason), "{}", file.card);
                want_refused.push(n);
            }
            (o, n) => panic!(
                "{}: the old engine {}, mettle-library {}",
                file.card,
                o.map_or_else(
                    |e| format!("refuses it ({})", e.reason),
                    |_| "accepts it".to_owned()
                ),
                n.map_or_else(
                    |e| format!("refuses it ({})", e.reason),
                    |_| "accepts it".to_owned()
                ),
            ),
        }
    }
    let (inputs, refused) = mettle_library::from_db(&db, &files);
    assert_eq!(inputs, want_inputs);
    assert_eq!(refused, want_refused);

    // mettle-core's lower, one card at a time.
    let mut lowered = 0;
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let mut unexplained = Vec::new();
    for input in &inputs {
        match CardPool::from_inputs(std::slice::from_ref(input)) {
            Ok(_) => lowered += 1,
            Err(e) => {
                if !card_wide(&e.reason)
                    && !ABILITY_REASON_ENDS
                        .iter()
                        .any(|end| e.reason.ends_with(end))
                {
                    unexplained.push(e.to_string());
                }
                *reasons.entry(reason_key(&e.reason)).or_default() += 1;
            }
        }
    }
    let mut library_reasons: BTreeMap<String, usize> = BTreeMap::new();
    for e in &refused {
        *library_reasons.entry(e.reason.clone()).or_default() += 1;
    }
    println!(
        "{} card files: mettle-library refused {}, mettle-core lowered {} of {} inputs",
        files.len(),
        refused.len(),
        lowered,
        inputs.len()
    );
    println!("mettle-library refusals:\n{}", counted(&library_reasons));
    println!("mettle-core lower refusals:\n{}", counted(&reasons));
    assert!(
        unexplained.is_empty(),
        "refusals that name no plan:\n{}",
        unexplained.join("\n")
    );
}

#[test]
fn reasons_are_counted_without_what_varies_by_card() {
    assert_eq!(
        reason_key("ability 3: triggered ability (plan E4)"),
        "triggered ability (plan E4)"
    );
    assert_eq!(
        reason_key("mana cost {2}{U/P}: Phyrexian symbols (plan E3b)"),
        "mana cost: Phyrexian symbols (plan E3b)"
    );
    assert_eq!(
        reason_key("ability 0: mana cost {X}: X (plan E3b)"),
        "mana cost: X (plan E3b)"
    );
    assert_eq!(
        reason_key("an instant or sorcery needs one spell ability"),
        "an instant or sorcery needs one spell ability"
    );
    assert!(card_wide("card type planeswalker (plan E4)"));
    assert!(!card_wide(
        "ability 1: only instants and sorceries have a spell ability"
    ));
}
