//! Card inputs for `mettle-core`, built from synthetic cards, card-database
//! records and card files.
//!
//! `mettle-core` takes [`CardInput`]s and may not depend on the card database
//! (design section 5.1); this crate is the one that knows both. The
//! constructors copy the old engine's (`kiln-engine`'s `card::synthetic` and
//! `Characteristics::from_record`), so both engines see the same card.

use mettle_cards::defs::{CardFile, SyntheticCard};
use mettle_cards::ir::Ability;
use mettle_core::{CardInput, FaceInput, Layout, Unsupported};
use mettle_data::{CardDb, CardRecord, NameMatch};
use mettle_types::{CardType, Colors, ManaCost, ManaSymbol, PrintedStat};

/// A synthetic card (`parse_synthetic`): colors from the cost (CR 202.2), no
/// Oracle ID, no loyalty; the old engine's `card::synthetic`.
///
/// A cost or type line that does not parse counts as empty, as in the old
/// engine; `parse_synthetic` has already checked the card's IR.
pub fn from_synthetic(card: &SyntheticCard) -> CardInput {
    let cost: Option<ManaCost> = card.cost.as_deref().map(|s| s.parse().unwrap_or_default());
    CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        color_identity: Colors::COLORLESS,
        faces: vec![FaceInput {
            name: card.name.clone(),
            colors: cost.as_ref().map_or(Colors::COLORLESS, ManaCost::colors),
            mana_cost: cost,
            type_line: card.types.parse().unwrap_or_default(),
            power: card.pt.map(|[p, _]| p),
            toughness: card.pt.map(|[_, t]| t),
            loyalty: None,
            abilities: card.abilities.clone(),
        }],
    }
}

/// Whether a cost symbol can be paid by the engine: not snow and not a symbol
/// from non-tournament cards; `{X}` is fine (CR 107.3), `{Y}` and `{Z}` are not.
fn payable_symbol(s: &ManaSymbol) -> bool {
    !matches!(s, ManaSymbol::Snow | ManaSymbol::Unsupported(_))
        && !matches!(s, ManaSymbol::Variable(c) if *c != 'X')
}

/// A database record with its abilities. Refuses, with the old engine's reasons
/// (`Characteristics::from_record`): "multi-face layouts", "non-standard type
/// line", "mana cost with snow or non-tournament symbols", "printed stat {s}",
/// "creature without fixed power/toughness".
pub fn from_record(rec: &CardRecord, abilities: &[Ability]) -> Result<CardInput, Unsupported> {
    let unsupported = |reason: &str| Unsupported {
        name: rec.name.clone(),
        reason: reason.to_owned(),
    };
    if rec.faces.len() != 1 {
        return Err(unsupported("multi-face layouts"));
    }
    let f = rec.front();
    if !f.type_line.other.is_empty() {
        return Err(unsupported("non-standard type line"));
    }
    if f.mana_cost
        .as_ref()
        .is_some_and(|c| !c.symbols().iter().all(payable_symbol))
    {
        return Err(unsupported("mana cost with snow or non-tournament symbols"));
    }
    let stat = |s: &Option<PrintedStat>| match s {
        Some(PrintedStat::Fixed(n)) => Ok(Some(*n)),
        None => Ok(None),
        Some(other) => Err(unsupported(&format!("printed stat {other}"))),
    };
    let power = stat(&f.power)?;
    let toughness = stat(&f.toughness)?;
    if f.type_line.has_type(CardType::Creature) && (power.is_none() || toughness.is_none()) {
        return Err(unsupported("creature without fixed power/toughness"));
    }
    Ok(CardInput {
        oracle_id: Some(rec.oracle_id),
        layout: Layout::Normal,
        color_identity: rec.color_identity,
        faces: vec![FaceInput {
            name: rec.name.clone(),
            mana_cost: f.mana_cost.clone(),
            type_line: f.type_line.clone(),
            colors: f.colors,
            power,
            toughness,
            loyalty: match &f.loyalty {
                Some(PrintedStat::Fixed(n)) => Some(*n),
                _ => None,
            },
            abilities: abilities.to_vec(),
        }],
    })
}

/// One input per card file, in file order, joined to its record by exact name
/// (Commander names, as `mettle_testkit::real::add_real_cards`); the refused
/// ones with their reasons. A name the database doesn't have exactly is
/// refused as "not in the card database".
pub fn from_db(db: &CardDb, files: &[CardFile]) -> (Vec<CardInput>, Vec<Unsupported>) {
    let mut inputs = Vec::new();
    let mut refused = Vec::new();
    for file in files {
        let refuse = |reason: &str| Unsupported {
            name: file.card.clone(),
            reason: reason.to_owned(),
        };
        let NameMatch::Exact(i) = db.resolve(&file.card, "commander") else {
            refused.push(refuse("not in the card database"));
            continue;
        };
        let Some(face) = file.faces.first() else {
            refused.push(refuse("no faces"));
            continue;
        };
        match from_record(&db.cards()[i], &face.abilities) {
            Ok(input) => inputs.push(input),
            Err(e) => refused.push(e),
        }
    }
    (inputs, refused)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use mettle_cards::defs::{CardFile, SyntheticCard, parse_synthetic};
    use mettle_cards::ir::{Ability, FaceIr, Keyword};
    use mettle_data::{CardDb, CardDbVersion, CardRecord, FaceRecord, Layout};
    use mettle_types::{Color, Colors, ManaCost, OracleId, PrintedStat, TypeLine};

    use super::*;

    fn synthetic_cards() -> Vec<SyntheticCard> {
        let text = include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml");
        parse_synthetic(text, "synthetic-ir-cards.yaml").unwrap_or_else(|e| panic!("{e}"))
    }

    fn synthetic(name: &str) -> mettle_core::CardInput {
        let cards = synthetic_cards();
        let card = cards
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no {name:?} in the synthetic YAML"));
        from_synthetic(card)
    }

    #[test]
    fn synthetic_cards_take_their_colors_from_the_cost() {
        let flare = synthetic("Test Flare");
        assert_eq!(flare.oracle_id, None);
        assert_eq!(flare.layout, mettle_core::Layout::Normal);
        let face = &flare.faces[0];
        assert_eq!(
            face.colors,
            [Color::Red, Color::Green].into_iter().collect()
        );
        assert_eq!(face.loyalty, None);

        let bear = synthetic("Test Hexproof Bear");
        assert_eq!(
            (bear.faces[0].power, bear.faces[0].toughness),
            (Some(2), Some(2))
        );
        assert_eq!(bear.faces[0].colors, Colors::single(Color::Green));

        let tomb = synthetic("Test Tomb");
        assert_eq!(tomb.oracle_id, None);
        assert_eq!(tomb.faces[0].colors, Colors::COLORLESS);
        assert_eq!(tomb.faces[0].mana_cost, None);
    }

    fn id(n: u8) -> OracleId {
        format!("00000000-0000-4000-8000-0000000000{n:02}")
            .parse()
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn face(
        name: &str,
        cost: Option<&str>,
        types: &str,
        pt: Option<(PrintedStat, PrintedStat)>,
    ) -> FaceRecord {
        let (power, toughness) = pt.unzip();
        FaceRecord {
            name: name.into(),
            mana_cost: cost.map(|c| c.parse::<ManaCost>().unwrap_or_else(|e| panic!("{e}"))),
            type_line: types.parse::<TypeLine>().unwrap_or_else(|e| panic!("{e}")),
            oracle_text: String::new(),
            reminder_stripped: String::new(),
            self_ref_text: String::new(),
            power,
            toughness,
            loyalty: None,
            defense: None,
            colors: cost
                .map(|c| {
                    c.parse::<ManaCost>()
                        .unwrap_or_else(|e| panic!("{e}"))
                        .colors()
                })
                .unwrap_or_default(),
            color_indicator: None,
        }
    }

    fn record(n: u8, faces: Vec<FaceRecord>) -> CardRecord {
        CardRecord {
            oracle_id: id(n),
            name: faces[0].name.clone(),
            layout: Layout::Normal,
            faces: faces.into(),
            color_identity: Colors::COLORLESS,
            computed_color_identity: Colors::COLORLESS,
            legalities: BTreeMap::new(),
            game_changer: false,
            reserved: false,
            keywords: Vec::new(),
            produced_mana: Vec::new(),
            games: vec!["paper".into()],
            set_type: "core".into(),
            edhrec_rank: None,
            all_parts: Vec::new(),
            rulings: None,
            issues: Vec::new(),
        }
    }

    fn fixed(n: i32) -> PrintedStat {
        PrintedStat::Fixed(n)
    }

    fn reason(r: Result<mettle_core::CardInput, mettle_core::Unsupported>) -> String {
        r.expect_err("the record should be refused").reason
    }

    #[test] // CR 903.4
    fn a_records_color_identity_is_carried() {
        let mut rec = record(7, vec![face("Made-up Shrine", None, "Land", None)]);
        rec.color_identity = [Color::White, Color::Black].into_iter().collect();
        let input = from_record(&rec, &[]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(input.color_identity, rec.color_identity);
    }

    #[test]
    fn records_are_refused_for_the_old_reasons() {
        let bear = || {
            face(
                "Made-up Bear",
                Some("{1}{G}"),
                "Creature — Bear",
                Some((fixed(2), fixed(2))),
            )
        };

        let two_faces = record(1, vec![bear(), bear()]);
        assert_eq!(reason(from_record(&two_faces, &[])), "multi-face layouts");

        let star = record(
            2,
            vec![face(
                "Made-up Star",
                Some("{2}{G}"),
                "Creature — Beast",
                Some((PrintedStat::Star { offset: 0 }, fixed(1))),
            )],
        );
        assert!(reason(from_record(&star, &[])).starts_with("printed stat *"));

        let snow = record(
            3,
            vec![face("Made-up Snow", Some("{S}{G}"), "Sorcery", None)],
        );
        assert_eq!(
            reason(from_record(&snow, &[])),
            "mana cost with snow or non-tournament symbols"
        );

        let odd_type = record(
            4,
            vec![face("Made-up Odd", None, "Token Creature — Made-up", None)],
        );
        assert_eq!(
            reason(from_record(&odd_type, &[])),
            "non-standard type line"
        );

        let no_stats = record(
            5,
            vec![face("Made-up Blank", Some("{G}"), "Creature — Bear", None)],
        );
        assert_eq!(
            reason(from_record(&no_stats, &[])),
            "creature without fixed power/toughness"
        );

        // What is accepted is copied over.
        let abilities = [Ability::Keyword(Keyword::Hexproof)];
        let rec = record(6, vec![bear()]);
        let input = from_record(&rec, &abilities).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(input.oracle_id, Some(id(6)));
        assert_eq!(input.layout, mettle_core::Layout::Normal);
        let f = &input.faces[0];
        assert_eq!(f.name, "Made-up Bear");
        assert_eq!(f.mana_cost, rec.front().mana_cost);
        assert_eq!(f.type_line, rec.front().type_line);
        assert_eq!(f.colors, Colors::single(Color::Green));
        assert_eq!((f.power, f.toughness, f.loyalty), (Some(2), Some(2), None));
        assert_eq!(f.abilities, abilities);
    }

    fn db(records: Vec<CardRecord>) -> CardDb {
        let version = CardDbVersion {
            source: "test".into(),
            source_date: "unknown".into(),
            pipeline_version: 1,
            overrides_hash: "none".into(),
            input_sha256: "0".into(),
        };
        CardDb::new(version, records).unwrap_or_else(|e| panic!("{e}"))
    }

    fn file(card: &str, abilities: Vec<Ability>) -> CardFile {
        CardFile {
            card: card.into(),
            faces: vec![FaceIr { abilities }],
        }
    }

    #[test]
    fn cards_are_joined_to_records_by_exact_name() {
        let db = db(vec![
            record(
                1,
                vec![face(
                    "Made-up Bear",
                    Some("{1}{G}"),
                    "Creature — Bear",
                    Some((fixed(2), fixed(2))),
                )],
            ),
            record(
                2,
                vec![face(
                    "Made-up Wall",
                    Some("{1}"),
                    "Artifact Creature — Wall",
                    Some((fixed(0), fixed(4))),
                )],
            ),
        ]);
        let files = [
            file("Made-up Wall", vec![]),
            file("Made-up Bearr", vec![]),
            file("Made-up Bear", vec![Ability::Keyword(Keyword::Hexproof)]),
        ];
        let (inputs, refused) = from_db(&db, &files);
        let names: Vec<&str> = inputs.iter().map(|i| i.faces[0].name.as_str()).collect();
        assert_eq!(names, ["Made-up Wall", "Made-up Bear"], "file order");
        assert_eq!(
            inputs[1].faces[0].abilities,
            [Ability::Keyword(Keyword::Hexproof)]
        );
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].name, "Made-up Bearr");
        assert_eq!(refused[0].reason, "not in the card database");
    }
}
