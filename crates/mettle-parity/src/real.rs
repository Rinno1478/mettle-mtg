//! The real cards of E4f: both engines' pools from the local card database in
//! Oracle ID order, and the four verified decks with the cards either engine
//! refuses replaced by basic lands (plan E4f, decided 12).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mettle_cards::defs::{CardFile, load_dir};
use mettle_core::CardInput;
use mettle_data::{CardDb, CardRecord, NameMatch};
use mettle_types::{Color, Colors};

use crate::cards::{CardSets, printed_abilities};

/// The verified decks of `tests/fixtures/decks/`, in the order the games
/// rotate through them.
pub const VERIFIED_DECKS: [&str; 4] = [
    "kinnan-verified",
    "thrasios-tymna",
    "najeela",
    "rograkh-silas",
];

/// A deck document: card names, one entry per copy, in the document's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckList {
    pub name: String,
    pub commanders: Vec<String>,
    pub cards: Vec<String>,
}

/// Reads a deck document. It holds `//` comments, blank lines, the headers
/// `Commander` and `Deck`, and `<count> <name>` lines under them; any other
/// line is an error (decided 12).
pub fn parse_deck(name: &str, text: &str) -> Result<DeckList, String> {
    let mut deck = DeckList {
        name: name.to_owned(),
        commanders: Vec::new(),
        cards: Vec::new(),
    };
    // Whether the lines are the commanders'; `None` before the first header.
    let mut commander = None;
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        match line {
            "" => {}
            "Commander" => commander = Some(true),
            "Deck" => commander = Some(false),
            _ if line.starts_with("//") => {}
            _ => {
                let bad = || format!("{name} line {}: {line:?}", number + 1);
                let (count, card) = line.split_once(' ').ok_or_else(bad)?;
                let count: usize = count.parse().map_err(|_| bad())?;
                let card = card.trim();
                if count == 0 || card.is_empty() {
                    return Err(bad());
                }
                let section = match commander.ok_or_else(bad)? {
                    true => &mut deck.commanders,
                    false => &mut deck.cards,
                };
                section.extend(std::iter::repeat_n(card.to_owned(), count));
            }
        }
    }
    Ok(deck)
}

/// The basic land that replaces the `k`th refused card (from 0) of a deck of
/// this color identity: its colors in WUBRG order, round and round (decided
/// 12). A colorless identity has none.
pub fn basics_for(identity: Colors, k: usize) -> Result<&'static str, String> {
    let colors: Vec<Color> = identity.iter().collect();
    let color = k
        .checked_rem(colors.len())
        .map(|i| colors[i])
        .ok_or("a colorless deck has no basic land to use")?;
    Ok(match color {
        Color::White => "Plains",
        Color::Blue => "Island",
        Color::Black => "Swamp",
        Color::Red => "Mountain",
        Color::Green => "Forest",
    })
}

/// The commanders and cards of `deck` as played: a refused commander is left
/// out, and every other refused card is a basic land in its place.
fn substitute(
    deck: &DeckList,
    identity: Colors,
    accepts: impl Fn(&str) -> bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let commanders = deck
        .commanders
        .iter()
        .filter(|c| accepts(c))
        .cloned()
        .collect();
    let mut replaced = 0;
    let cards = deck
        .cards
        .iter()
        .map(|card| {
            if accepts(card) {
                return Ok(card.clone());
            }
            let basic = basics_for(identity, replaced)?;
            replaced += 1;
            Ok(basic.to_owned())
        })
        .collect::<Result<_, String>>()?;
    Ok((commanders, cards))
}

/// A deck of the real card sets, in new DefIds.
#[derive(Debug, Clone)]
pub struct RealDeck {
    pub name: String,
    pub commanders: Vec<u32>,
    pub cards: Vec<u32>,
}

/// Both engines' pools of real cards with the decks, and the cards of the
/// decks that either engine refuses, by name, each with the reason.
#[derive(Debug, Clone)]
pub struct RealCards {
    pub sets: CardSets,
    /// The database's identifier ([`CardDb::id`]).
    pub db_id: String,
    /// The cards the decks name, by name, that both engines accept.
    pub accepted: usize,
    pub refused: Vec<(String, String)>,
}

/// A card both engines accept, as each takes it.
struct Card {
    old: kiln_engine::CardDef,
    new: CardInput,
}

fn record<'a>(db: &'a CardDb, name: &str) -> Result<&'a CardRecord, String> {
    match db.resolve(name, "commander") {
        NameMatch::Exact(i) => Ok(&db.cards()[i]),
        _ => Err("not in the card database".to_owned()),
    }
}

/// The card both ways, or why one engine refuses it. The old engine builds it
/// from its card file, or from the record alone without one; mettle-core gets
/// the record with the same abilities (none for a basic land, CR 305.6).
fn accept(db: &CardDb, files: &BTreeMap<&str, &CardFile>, name: &str) -> Result<Card, String> {
    let rec = record(db, name)?;
    let (old, abilities) = match files.get(name) {
        Some(file) => {
            let face = file.faces.first().ok_or("no faces")?;
            let old = kiln_engine::CardDef::from_record_ir(rec, face).map_err(|e| e.reason)?;
            (old, face.abilities.clone())
        }
        None => {
            let old = kiln_engine::CardDef::from_record(rec).map_err(|e| e.reason)?;
            let abilities = printed_abilities(&old)?;
            (old, abilities)
        }
    };
    kiln_engine::CardPool::new()
        .try_add(old.clone())
        .map_err(|e| e.reason)?;
    let new = mettle_library::from_record(rec, &abilities).map_err(|e| e.reason)?;
    mettle_core::CardPool::from_inputs(std::slice::from_ref(&new)).map_err(|e| e.reason)?;
    Ok(Card { old, new })
}

/// The pools of the cards of `decks` that both engines accept and of the basic
/// lands that replace the others, in Oracle ID order (decided 12; design
/// section 5.9), and the decks in their new DefIds.
pub fn real_cards(
    db: &CardDb,
    files: &[CardFile],
    decks: &[DeckList],
) -> Result<RealCards, String> {
    let files: BTreeMap<&str, &CardFile> = files.iter().map(|f| (f.card.as_str(), f)).collect();
    let names: BTreeSet<&str> = decks
        .iter()
        .flat_map(|d| d.commanders.iter().chain(&d.cards))
        .map(String::as_str)
        .collect();
    let mut cards: BTreeMap<String, Card> = BTreeMap::new();
    let mut refused = Vec::new();
    for name in names {
        // A name the database lacks is a data error, not a card an engine
        // refuses (decided 12).
        record(db, name).map_err(|e| format!("{name}: {e}"))?;
        match accept(db, &files, name) {
            Ok(card) => {
                cards.insert(name.to_owned(), card);
            }
            Err(reason) => refused.push((name.to_owned(), reason)),
        }
    }

    let accepted = cards.len();
    let mut played = Vec::with_capacity(decks.len());
    for deck in decks {
        // CR 903.4: the identity of every commander, a refused one included.
        let mut identity = Colors::COLORLESS;
        for commander in &deck.commanders {
            let rec = record(db, commander).map_err(|e| format!("{commander}: {e}"))?;
            identity = identity.union(rec.color_identity);
        }
        let (commanders, list) = substitute(deck, identity, |name| cards.contains_key(name))
            .map_err(|e| format!("{}: {e}", deck.name))?;
        played.push((deck.name.clone(), commanders, list));
    }

    // The cards the decks hold now: the accepted ones and the basic lands.
    let used: BTreeSet<&str> = played
        .iter()
        .flat_map(|(_, commanders, list)| commanders.iter().chain(list))
        .map(String::as_str)
        .collect();
    let mut order = Vec::with_capacity(used.len());
    for name in used {
        if !cards.contains_key(name) {
            let basic = accept(db, &files, name).map_err(|e| format!("{name}: {e}"))?;
            cards.insert(name.to_owned(), basic);
        }
        order.push((record(db, name)?.oracle_id, name));
    }
    order.sort();

    let mut old = kiln_engine::CardPool::new();
    let mut old_ids = Vec::with_capacity(order.len());
    let mut inputs = Vec::with_capacity(order.len());
    let mut ids: BTreeMap<&str, u32> = BTreeMap::new();
    for ((_, name), id) in order.into_iter().zip(0u32..) {
        let card = &cards[name];
        old_ids.push(old.try_add(card.old.clone()).map_err(|e| e.to_string())?);
        inputs.push(card.new.clone());
        ids.insert(name, id);
    }
    let new = mettle_core::CardPool::from_inputs(&inputs).map_err(|e| e.to_string())?;
    let new_ids =
        |names: &[String]| -> Vec<u32> { names.iter().map(|n| ids[n.as_str()]).collect() };
    let decks = played
        .iter()
        .map(|(name, commanders, list)| RealDeck {
            name: name.clone(),
            commanders: new_ids(commanders),
            cards: new_ids(list),
        })
        .collect();
    Ok(RealCards {
        sets: CardSets {
            old: Arc::new(old),
            new: Arc::new(new),
            old_ids,
            decks,
        },
        db_id: db.id(),
        accepted,
        refused,
    })
}

/// [`real_cards`] of the local card database (`METTLE_CARD_DB`, else the one
/// `data/cache/current` names), `cards/defs` and [`VERIFIED_DECKS`];
/// `Ok(None)` when there is no database. A `METTLE_CARD_DB` or a `current`
/// that names no database file, or a `current` that can't be read, is an
/// error.
pub fn load_real_cards(repo_root: &Path) -> Result<Option<RealCards>, String> {
    let explicit = std::env::var_os("METTLE_CARD_DB").map(PathBuf::from);
    let Some(path) = card_db_path(explicit.as_deref(), &repo_root.join("data/cache"))? else {
        return Ok(None);
    };
    let db = CardDb::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let files = load_dir(&repo_root.join("cards/defs")).map_err(|e| e.to_string())?;
    real_cards(&db, &files, &verified_decks(repo_root)?).map(Some)
}

/// The database file to load: `explicit` (`METTLE_CARD_DB`), else the one
/// `cache/current` names. `Ok(None)` only when neither names one.
fn card_db_path(explicit: Option<&Path>, cache: &Path) -> Result<Option<PathBuf>, String> {
    let (path, source) = match explicit {
        Some(path) => (path.to_owned(), "METTLE_CARD_DB".to_owned()),
        None => {
            let pointer = cache.join("current");
            match std::fs::read_to_string(&pointer) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(format!("{}: {e}", pointer.display())),
                Ok(_) => {}
            }
            let path =
                CardDb::locate(None, cache).map_err(|e| format!("{}: {e}", pointer.display()))?;
            (path, pointer.display().to_string())
        }
    };
    if !path.is_file() {
        return Err(format!(
            "{source} names {}, which is not a card database file",
            path.display()
        ));
    }
    Ok(Some(path))
}

/// [`VERIFIED_DECKS`], read and parsed.
pub fn verified_decks(repo_root: &Path) -> Result<Vec<DeckList>, String> {
    VERIFIED_DECKS
        .iter()
        .map(|name| {
            let path = repo_root.join(format!("tests/fixtures/decks/{name}.txt"));
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            parse_deck(name, &text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] // decided 12
    fn the_four_verified_decks_parse() {
        let commanders: [&[&str]; 4] = [
            &["Kinnan, Bonder Prodigy"],
            &["Thrasios, Triton Hero", "Tymna the Weaver"],
            &["Najeela, the Blade-Blossom"],
            &["Rograkh, Son of Rohgahh", "Silas Renn, Seeker Adept"],
        ];
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let decks = verified_decks(&root).unwrap_or_else(|e| panic!("{e}"));
        for ((name, want), deck) in VERIFIED_DECKS.iter().zip(commanders).zip(decks) {
            assert_eq!(deck.name, *name);
            assert_eq!(deck.commanders, want, "{name}");
            assert_eq!(deck.commanders.len() + deck.cards.len(), 100, "{name}");
        }
    }

    #[test] // decided 12
    fn only_the_lack_of_any_database_is_no_database() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let missing = root.join("no-such-dir");
        assert_eq!(card_db_path(None, &missing), Ok(None));
        let e = card_db_path(Some(&missing), &missing).err();
        let e = e.unwrap_or_default();
        assert!(
            e.contains("METTLE_CARD_DB") && e.contains("no-such-dir"),
            "{e}"
        );
    }

    #[test] // decided 12
    fn a_line_out_of_the_format_is_an_error() {
        for bad in [
            "Deck\nSideboard\n",
            "Deck\n1x Sol Ring\n",
            "Deck\n1\n",
            "Deck\n0 Sol Ring\n",
            "Deck\nSol Ring\n",
            "1 Sol Ring\n",
        ] {
            assert!(parse_deck("bad", bad).is_err(), "{bad:?}");
        }
        let text = "// a note\n\nCommander\n1 A, B\n\nDeck\n2 C D\n1 E\n";
        let deck = parse_deck("good", text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(deck.commanders, ["A, B"]);
        assert_eq!(deck.cards, ["C D", "C D", "E"]);
    }

    #[test] // decided 12
    fn basics_cycle_through_the_identity_in_wubrg_order() {
        let ug: Colors = [Color::Green, Color::Blue].into_iter().collect();
        let got: Vec<_> = (0..3).map(|k| basics_for(ug, k)).collect();
        assert_eq!(got, [Ok("Island"), Ok("Forest"), Ok("Island")]);
        let all: Vec<_> = (0..6).map(|k| basics_for(Colors::ALL, k)).collect();
        assert_eq!(
            all,
            [
                Ok("Plains"),
                Ok("Island"),
                Ok("Swamp"),
                Ok("Mountain"),
                Ok("Forest"),
                Ok("Plains")
            ]
        );
        assert!(basics_for(Colors::COLORLESS, 0).is_err());
    }

    #[test] // decided 12
    fn refused_cards_become_basics_in_place() {
        let deck = DeckList {
            name: "made-up".into(),
            commanders: vec!["No Boss".into(), "Boss".into()],
            cards: ["A", "No B", "C", "No D", "No B"]
                .map(str::to_owned)
                .to_vec(),
        };
        let ug: Colors = [Color::Blue, Color::Green].into_iter().collect();
        let (commanders, cards) = substitute(&deck, ug, |name| !name.starts_with("No "))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(commanders, ["Boss"]);
        assert_eq!(cards, ["A", "Island", "C", "Forest", "Island"]);
    }
}
