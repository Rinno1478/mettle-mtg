//! The same six synthetic lands for both engines.

use std::sync::Arc;

use mettle_cards::ir::Ability;
use mettle_core::{CardInput, FaceInput, Layout};
use mettle_types::Colors;

/// Name and type line of DefId 0 to 5 (the old engine's `CardPool::test_set()` prefix).
pub const LANDS: [(&str, &str); 6] = [
    ("Test Plains", "Basic Land — Plains"),
    ("Test Island", "Basic Land — Island"),
    ("Test Swamp", "Basic Land — Swamp"),
    ("Test Mountain", "Basic Land — Mountain"),
    ("Test Forest", "Basic Land — Forest"),
    ("Test Wastes", "Land"),
];

/// Both engines' card pools.
#[derive(Debug, Clone)]
pub struct CardSets {
    pub old: Arc<kiln_engine::CardPool>,
    pub new: Arc<mettle_core::CardPool>,
}

/// The new engine's inputs for [`LANDS`]. Test Wastes taps for {C}.
pub fn new_land_inputs() -> Vec<CardInput> {
    LANDS
        .iter()
        .map(|(name, type_line)| {
            let abilities: Vec<Ability> = if *name == "Test Wastes" {
                vec![kiln_engine::card::tap_for(kiln_engine::ManaType::Colorless)]
            } else {
                Vec::new()
            };
            CardInput {
                oracle_id: None,
                layout: Layout::Normal,
                faces: vec![FaceInput {
                    name: (*name).into(),
                    mana_cost: None,
                    type_line: type_line.parse().unwrap_or_default(),
                    colors: Colors::COLORLESS,
                    power: None,
                    toughness: None,
                    loyalty: None,
                    abilities,
                }],
            }
        })
        .collect()
}

/// Builds both pools; errors if DefId 0 to 5 are not [`LANDS`] in both.
pub fn land_sets() -> Result<CardSets, String> {
    let old = kiln_engine::CardPool::test_set();
    let new = mettle_core::CardPool::from_inputs(&new_land_inputs()).map_err(|e| e.to_string())?;
    for (i, (name, _)) in LANDS.iter().enumerate() {
        let id = u32::try_from(i).map_err(|e| e.to_string())?;
        let old_name = &old.get(kiln_engine::DefId(id)).name;
        if old_name != name {
            return Err(format!(
                "old engine DefId {id} is {old_name:?}, expected {name:?}"
            ));
        }
        let new_name = new.card_name(mettle_core::DefId(id));
        if new_name != *name {
            return Err(format!(
                "new engine DefId {id} is {new_name:?}, expected {name:?}"
            ));
        }
    }
    Ok(CardSets {
        old: Arc::new(old),
        new: Arc::new(new),
    })
}
