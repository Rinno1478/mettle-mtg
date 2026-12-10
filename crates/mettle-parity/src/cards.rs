//! The E2 cards for both engines: the old engine's synthetic definitions,
//! compiled once more by mettle-core.

use std::sync::Arc;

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
