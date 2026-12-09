//! Test fixtures: the six synthetic lands (the old engine's `test_set` prefix).

use std::sync::Arc;

use mettle_cards::ir::{self, Ability, ActivatedAbility, CostPart, ManaSpec};
use mettle_types::Colors;

use crate::card::{CardInput, CardPool, FaceInput, Layout};
use crate::ids::{DefId, PlayerId};
use crate::options::{GameOptions, GameRules, GameSetup};

pub(crate) fn tap_for(symbol: &str) -> Ability {
    Ability::Activated(ActivatedAbility {
        cost: vec![CostPart::Tap],
        targets: Vec::new(),
        effect: ir::Effect::AddMana {
            mana: ManaSpec::Fixed(symbol.to_owned()),
            spend_only_on: None,
            uncounterable: false,
            to: None,
        },
        timing: ir::Timing::Any,
        once_per_turn: false,
        condition: None,
        zone: None,
        cost_reduction: None,
    })
}

pub(crate) fn land(name: &str, type_line: &str, abilities: Vec<Ability>) -> CardInput {
    CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        faces: vec![FaceInput {
            name: name.into(),
            mana_cost: None,
            type_line: type_line.parse().unwrap_or_default(),
            colors: Colors::COLORLESS,
            power: None,
            toughness: None,
            loyalty: None,
            abilities,
        }],
    }
}

pub(crate) const PLAINS: DefId = DefId(0);
pub(crate) const ISLAND: DefId = DefId(1);
pub(crate) const SWAMP: DefId = DefId(2);
pub(crate) const MOUNTAIN: DefId = DefId(3);
pub(crate) const FOREST: DefId = DefId(4);
pub(crate) const WASTES: DefId = DefId(5);

/// Test Plains, Island, Swamp, Mountain, Forest, Wastes (DefId 0 to 5).
pub(crate) fn lands() -> Arc<CardPool> {
    let mut inputs: Vec<CardInput> = [
        ("Test Plains", "Plains"),
        ("Test Island", "Island"),
        ("Test Swamp", "Swamp"),
        ("Test Mountain", "Mountain"),
        ("Test Forest", "Forest"),
    ]
    .iter()
    .map(|(n, s)| land(n, &format!("Basic Land — {s}"), Vec::new()))
    .collect();
    inputs.push(land("Test Wastes", "Land", vec![tap_for("{C}")]));
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// A setup with the default rules, logging on, no limits and seed 7.
pub(crate) fn setup(decks: Vec<Vec<DefId>>, first_player: Option<PlayerId>) -> GameSetup {
    GameSetup {
        rules: GameRules::default(),
        options: GameOptions {
            log_events: true,
            ..GameOptions::default()
        },
        decks,
        seed: 7,
        first_player,
    }
}

/// `n` cards cycling through the six lands.
pub(crate) fn mixed(n: u32) -> Vec<DefId> {
    (0..n).map(|i| DefId(i % 6)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::DefId;

    #[test]
    fn six_lands_in_order() {
        let pool = lands();
        assert_eq!(pool.len(), 6);
        assert_eq!(pool.by_name("Test Wastes"), Some(DefId(5)));
        let names = [PLAINS, ISLAND, SWAMP, MOUNTAIN, FOREST, WASTES].map(|d| pool.card_name(d));
        assert_eq!(
            names,
            [
                "Test Plains",
                "Test Island",
                "Test Swamp",
                "Test Mountain",
                "Test Forest",
                "Test Wastes"
            ]
        );
    }
}
