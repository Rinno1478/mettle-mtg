//! The cards for both engines. E2: the old engine's synthetic definitions,
//! compiled once more by mettle-core. E3a: those, then made-up IR cards from
//! the synthetic YAML, built by each engine from the same YAML.

use std::sync::Arc;

use mettle_cards::defs::{SyntheticCard, parse_synthetic};
use mettle_cards::ir::Ability;
use mettle_core::{CardInput, FaceInput, Layout};
use mettle_types::CardType;

/// The E2 cards (decision 1); new DefId i is E2_CARDS[i]. Six lands, Test Wall
/// (a defender never offered as an attacker, CR 702.3b) and six spells, all
/// from the old engine's `CardPool::test_set()`.
pub const E2_CARDS: [&str; 13] = [
    "Test Plains",
    "Test Island",
    "Test Swamp",
    "Test Mountain",
    "Test Forest",
    "Test Wastes",
    "Test Wall",
    "Test Bolt",
    "Test Blast",
    "Test Murder",
    "Test Insight",
    "Test Study",
    "Test Renewal",
];

/// Both engines' card pools.
#[derive(Debug, Clone)]
pub struct CardSets {
    pub old: Arc<kiln_engine::CardPool>,
    pub new: Arc<mettle_core::CardPool>,
    /// The old DefId of new DefId i.
    pub old_ids: Vec<kiln_engine::DefId>,
}

/// Both pools; the new one is built from the old test set's definitions
/// (characteristics and IR) of E2_CARDS, so both run the same cards.
pub fn card_sets() -> Result<CardSets, String> {
    let old = kiln_engine::CardPool::test_set();
    let mut old_ids = Vec::with_capacity(E2_CARDS.len());
    let mut inputs = Vec::with_capacity(E2_CARDS.len());
    for name in E2_CARDS {
        let id = old
            .by_name(name)
            .ok_or_else(|| format!("the old test set has no {name:?}"))?;
        old_ids.push(id);
        inputs.push(new_input(old.get(id))?);
    }
    let new = mettle_core::CardPool::from_inputs(&inputs).map_err(|e| e.to_string())?;
    Ok(CardSets {
        old: Arc::new(old),
        new: Arc::new(new),
        old_ids,
    })
}

/// The E3a cards (plan E3a, decided 2); new and old DefId i is E3_CARDS[i]:
/// the E2 cards (0 to 12), 29 cards of `tests/fixtures/synthetic-ir-cards.yaml`
/// in the file's order (13 to 41), and the two cards only parity uses, from
/// `cards/escapes.yaml` (42 and 43).
pub const E3_CARDS: [&str; 44] = [
    "Test Plains",
    "Test Island",
    "Test Swamp",
    "Test Mountain",
    "Test Forest",
    "Test Wastes",
    "Test Wall",
    "Test Bolt",
    "Test Blast",
    "Test Murder",
    "Test Insight",
    "Test Study",
    "Test Renewal",
    "Test Tutor",
    "Test Land Seeker",
    "Test Seal",
    "Test Scry",
    "Test Ponder",
    "Test Brainstorm",
    "Test Windfall",
    "Test Exile",
    "Test Ritual",
    "Test Prism",
    "Test Tax",
    "Test Consult",
    "Test Gamble",
    "Test Purge",
    "Test Mind Rot",
    "Test Ascension",
    "Test Reckoning",
    "Test Bounce",
    "Test Bargain",
    "Test Seer",
    "Test Sign",
    "Test Charm",
    "Test Command",
    "Test Counterspell",
    "Test Pierce",
    "Test Enchantment",
    "Test Blade",
    "Test Reversal",
    "Test Tuck",
    "Parity Doomsday",
    "Parity Pact",
];

/// The E3b cards (plan E3b, decided 2); new and old DefId i is E3B_CARDS[i]:
/// the E3a cards (0 to 43), then 15 cards of
/// `tests/fixtures/synthetic-ir-cards.yaml` in the file's order (44 to 58).
pub const E3B_CARDS: [&str; 59] = [
    "Test Plains",
    "Test Island",
    "Test Swamp",
    "Test Mountain",
    "Test Forest",
    "Test Wastes",
    "Test Wall",
    "Test Bolt",
    "Test Blast",
    "Test Murder",
    "Test Insight",
    "Test Study",
    "Test Renewal",
    "Test Tutor",
    "Test Land Seeker",
    "Test Seal",
    "Test Scry",
    "Test Ponder",
    "Test Brainstorm",
    "Test Windfall",
    "Test Exile",
    "Test Ritual",
    "Test Prism",
    "Test Tax",
    "Test Consult",
    "Test Gamble",
    "Test Purge",
    "Test Mind Rot",
    "Test Ascension",
    "Test Reckoning",
    "Test Bounce",
    "Test Bargain",
    "Test Seer",
    "Test Sign",
    "Test Charm",
    "Test Command",
    "Test Counterspell",
    "Test Pierce",
    "Test Enchantment",
    "Test Blade",
    "Test Reversal",
    "Test Tuck",
    "Parity Doomsday",
    "Parity Pact",
    "Test Will",
    "Test Probe",
    "Test Flare",
    "Test Fireball",
    "Test Offering",
    "Test Volley",
    "Test Rock",
    "Test Petal",
    "Test Tomb",
    "Test Confluence",
    "Test Signet",
    "Test Fetch",
    "Test Totem",
    "Test Kicker Bolt",
    "Test Split Second",
];

/// [`E3B_CARDS`] and Test Rod (DefId 59), the one card only a parity test
/// uses ([`card_sets_e3b_with_rod`]).
const E3B_CARDS_WITH_ROD: [&str; 60] = {
    let mut cards = [""; 60];
    let mut i = 0;
    while i < E3B_CARDS.len() {
        cards[i] = E3B_CARDS[i];
        i += 1;
    }
    cards[59] = "Test Rod";
    cards
};

/// Both E3a pools. The old one starts empty and gets E3_CARDS in order: the
/// E2 cards as copies of the old test set's definitions, the others built by
/// the old engine from the YAML (`card::synthetic`, `CardDef::new`). The new
/// one gets the E2 cards from those same old definitions and the others from
/// the YAML (`mettle_library::from_synthetic`). The E2 suites keep
/// [`card_sets`].
pub fn card_sets_e3() -> Result<CardSets, String> {
    sets_of(&E3_CARDS)
}

/// Both E3b pools (decided 2): [`card_sets_e3`]'s 44 cards, then the 15 of
/// E3b, built the same way.
pub fn card_sets_e3b() -> Result<CardSets, String> {
    sets_of(&E3B_CARDS)
}

/// [`card_sets_e3b`] and Test Rod after its 59 cards (DefId 59), for the
/// test of an activation with a target (KD-2). No suite uses it.
pub fn card_sets_e3b_with_rod() -> Result<CardSets, String> {
    sets_of(&E3B_CARDS_WITH_ROD)
}

/// Both pools of `names`, whose first 13 are [`E2_CARDS`]; the old DefId i
/// and the new one are of `names[i]`.
fn sets_of(names: &[&str]) -> Result<CardSets, String> {
    let e2 = kiln_engine::CardPool::test_set();
    let mut old = kiln_engine::CardPool::new();
    let mut old_ids = Vec::with_capacity(names.len());
    let mut inputs = Vec::with_capacity(names.len());
    for name in E2_CARDS {
        let def = e2.get(
            e2.by_name(name)
                .ok_or_else(|| format!("the old test set has no {name:?}"))?,
        );
        inputs.push(new_input(def)?);
        old_ids.push(old.try_add(def.clone()).map_err(|e| e.to_string())?);
    }
    for card in synthetic_cards(&names[E2_CARDS.len()..])? {
        let ch = kiln_engine::card::synthetic(
            &card.name,
            card.cost.as_deref(),
            &card.types,
            card.pt.map(|[p, t]| (p, t)),
        );
        let def =
            kiln_engine::CardDef::new(ch, card.abilities.clone()).map_err(|e| e.to_string())?;
        old_ids.push(old.try_add(def).map_err(|e| e.to_string())?);
        inputs.push(mettle_library::from_synthetic(&card));
    }
    let new = mettle_core::CardPool::from_inputs(&inputs).map_err(|e| e.to_string())?;
    Ok(CardSets {
        old: Arc::new(old),
        new: Arc::new(new),
        old_ids,
    })
}

/// The made-up cards named `names`, in that order: from the synthetic YAML
/// and the parity-only `cards/escapes.yaml` and `cards/rod.yaml`.
fn synthetic_cards(names: &[&str]) -> Result<Vec<SyntheticCard>, String> {
    let read = |text: &str, file: &str| parse_synthetic(text, file).map_err(|e| e.to_string());
    let mut cards = read(
        include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml"),
        "synthetic-ir-cards.yaml",
    )?;
    cards.extend(read(include_str!("../cards/escapes.yaml"), "escapes.yaml")?);
    cards.extend(read(include_str!("../cards/rod.yaml"), "rod.yaml")?);
    names
        .iter()
        .map(|name| {
            cards
                .iter()
                .find(|c| c.name == *name)
                .cloned()
                .ok_or_else(|| format!("no made-up card named {name:?}"))
        })
        .collect()
}

/// The made-up cards of E3_CARDS after the E2 ones (13 to 43), in that order.
#[cfg(test)]
fn e3_synthetic_cards() -> Result<Vec<SyntheticCard>, String> {
    synthetic_cards(&E3_CARDS[E2_CARDS.len()..])
}

/// The new engine's input for an old definition.
fn new_input(def: &kiln_engine::CardDef) -> Result<CardInput, String> {
    Ok(CardInput {
        oracle_id: def.oracle_id,
        layout: Layout::Normal,
        faces: vec![FaceInput {
            name: def.name.clone(),
            mana_cost: def.mana_cost.clone(),
            type_line: def.type_line.clone(),
            colors: def.colors,
            power: def.power,
            toughness: def.toughness,
            loyalty: def.loyalty,
            abilities: printed_abilities(def)?,
        }],
    })
}

/// An old definition's abilities without the intrinsic mana abilities of its
/// basic land types, which the old definition appends after the printed ones
/// and mettle-core adds by itself (CR 305.6).
fn printed_abilities(def: &kiln_engine::CardDef) -> Result<Vec<Ability>, String> {
    let intrinsic: Vec<Ability> = if def.type_line.has_type(CardType::Land) {
        def.type_line
            .basic_land_types()
            .map(|(_, color)| kiln_engine::card::tap_for(kiln_engine::ManaType::of_color(color)))
            .collect()
    } else {
        Vec::new()
    };
    let printed = def.abilities.len().checked_sub(intrinsic.len());
    match printed {
        Some(n) if def.abilities[n..] == intrinsic[..] => Ok(def.abilities[..n].to_vec()),
        _ => Err(format!(
            "{}: the old definition does not end with its basic land types' mana abilities",
            def.name
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def_id(i: usize) -> u32 {
        u32::try_from(i).expect("44 cards fit in a u32")
    }

    #[test] // decided 2
    fn e3_card_sets_match_in_order() {
        let c = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E3_CARDS[..13], &E2_CARDS[..]);
        assert_eq!(&E3_CARDS[42..], &["Parity Doomsday", "Parity Pact"]);
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (44, 44, 44));
        for (i, name) in E3_CARDS.iter().enumerate() {
            assert_eq!(c.new.card_name(mettle_core::DefId(def_id(i))), *name);
            // The same DefId in the old pool: no hidden definition or token
            // was added before it.
            assert_eq!(c.old_ids[i], kiln_engine::DefId(def_id(i)), "{name}");
            assert_eq!(&c.old.get(c.old_ids[i]).name, name);
        }
    }

    /// The old `CardDef::new` appends abilities for some keywords (storm,
    /// equip, ward, cumulative upkeep) and a basic land type's mana ability
    /// (CR 305.6); mettle-core gets the YAML's abilities as they are, so the
    /// old definitions of the YAML cards must add nothing (Q55).
    #[test]
    fn old_definitions_add_nothing_to_the_yaml_abilities() {
        let c = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
        let yaml = e3_synthetic_cards().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(yaml.len(), 31);
        for (i, card) in yaml.iter().enumerate() {
            assert_eq!(card.name, E3_CARDS[13 + i]);
            let old = c.old.get(c.old_ids[13 + i]);
            assert_eq!(old.abilities, card.abilities, "{}", card.name);
            assert_eq!(old.hidden_from, None, "{}", card.name);
        }
    }

    #[test] // decided 2
    fn e3b_sets_line_up_59_cards() {
        let c = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E3B_CARDS[..44], &E3_CARDS[..]);
        assert_eq!(
            &E3B_CARDS[44..],
            &[
                "Test Will",
                "Test Probe",
                "Test Flare",
                "Test Fireball",
                "Test Offering",
                "Test Volley",
                "Test Rock",
                "Test Petal",
                "Test Tomb",
                "Test Confluence",
                "Test Signet",
                "Test Fetch",
                "Test Totem",
                "Test Kicker Bolt",
                "Test Split Second",
            ]
        );
        // Building the new pool lowered every card (`CardPool::from_inputs`).
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (59, 59, 59));
        for (i, name) in E3B_CARDS.iter().enumerate() {
            assert_eq!(c.new.card_name(mettle_core::DefId(def_id(i))), *name);
            assert_eq!(c.old_ids[i], kiln_engine::DefId(def_id(i)), "{name}");
            assert_eq!(&c.old.get(c.old_ids[i]).name, name);
        }
        // The old definitions add no ability to the YAML's, and the guard
        // that strips a basic land type's mana abilities finds the same
        // printed abilities as the new core is given (Q55).
        let yaml = synthetic_cards(&E3B_CARDS[13..]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(yaml.len(), 46);
        for (i, card) in yaml.iter().enumerate() {
            assert_eq!(card.name, E3B_CARDS[13 + i]);
            let old = c.old.get(c.old_ids[13 + i]);
            assert_eq!(old.abilities, card.abilities, "{}", card.name);
            assert_eq!(old.hidden_from, None, "{}", card.name);
            assert_eq!(
                printed_abilities(old).unwrap_or_else(|e| panic!("{e}")),
                card.abilities,
                "{}",
                card.name
            );
        }
    }

    #[test] // task 9: the one parity-only card after the 59
    fn the_rod_pool_adds_one_card_after_the_59() {
        let c = card_sets_e3b_with_rod().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (60, 60, 60));
        assert_eq!(c.new.card_name(mettle_core::DefId(59)), "Test Rod");
        assert_eq!(c.old.get(c.old_ids[59]).name, "Test Rod");
        assert_eq!(card_sets_e3b().map(|c| c.new.len()), Ok(59));
    }
}
