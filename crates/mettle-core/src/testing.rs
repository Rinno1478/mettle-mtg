//! Test fixtures: the six synthetic lands and the E2 spells (the old engine's
//! `test_set`).

use std::sync::Arc;

use mettle_cards::ir::{self, Ability, ActivatedAbility, CostPart, ManaSpec};
use mettle_types::{Colors, ManaCost};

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

/// A face with the given cost, type line and power and toughness; its colors
/// come from the cost (CR 202.2), as in the old engine's `synthetic`.
pub(crate) fn card(
    name: &str,
    cost: &str,
    type_line: &str,
    pt: Option<(i32, i32)>,
    abilities: Vec<Ability>,
) -> CardInput {
    let cost: ManaCost = cost.parse().unwrap_or_default();
    CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        faces: vec![FaceInput {
            name: name.into(),
            colors: cost.colors(),
            mana_cost: Some(cost),
            type_line: type_line.parse().unwrap_or_default(),
            power: pt.map(|(p, _)| p),
            toughness: pt.map(|(_, t)| t),
            loyalty: None,
            abilities,
        }],
    }
}

pub(crate) fn keyword(k: ir::Keyword) -> Ability {
    Ability::Keyword(k)
}

fn spell(targets: Vec<ir::TargetSpec>, effect: ir::Effect) -> Ability {
    Ability::Spell(ir::SpellAbility {
        targets,
        effect,
        alternative_costs: Vec::new(),
        additional_costs: Vec::new(),
        per_extra_target: Vec::new(),
        cost_reduction: None,
    })
}

fn one_target(what: ir::TargetKind) -> Vec<ir::TargetSpec> {
    vec![ir::TargetSpec { what, up_to: None }]
}

/// "~ deals N damage to any target."
pub(crate) fn damage_any(n: i64) -> Ability {
    spell(
        one_target(ir::TargetKind::Any),
        ir::Effect::DealDamage {
            to: ir::Recipient::Target(0),
            amount: ir::Quantity::Fixed(n),
        },
    )
}

/// "Destroy target creature."
pub(crate) fn destroy_creature() -> Ability {
    spell(
        one_target(ir::TargetKind::Object(ir::ObjectFilter {
            types: vec!["creature".into()],
            ..Default::default()
        })),
        ir::Effect::Destroy(ir::ObjectSet::One(ir::ObjectRef::Target(0))),
    )
}

/// "Draw N cards."
pub(crate) fn draw(n: i64) -> Ability {
    spell(
        Vec::new(),
        ir::Effect::Draw {
            who: ir::PlayerRef::You,
            amount: ir::Quantity::Fixed(n),
        },
    )
}

/// "You gain N life."
pub(crate) fn gain_life(n: i64) -> Ability {
    spell(
        Vec::new(),
        ir::Effect::GainLife {
            who: ir::PlayerRef::You,
            amount: ir::Quantity::Fixed(n),
        },
    )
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

pub(crate) const WALL: DefId = DefId(6);
pub(crate) const BOLT: DefId = DefId(7);
pub(crate) const BLAST: DefId = DefId(8);
pub(crate) const MURDER: DefId = DefId(9);
pub(crate) const INSIGHT: DefId = DefId(10);
pub(crate) const STUDY: DefId = DefId(11);
pub(crate) const RENEWAL: DefId = DefId(12);

/// The 13 E2 cards: the six lands, Test Wall, and six spells (DefId 0 to 12).
pub(crate) fn spells() -> Arc<CardPool> {
    let mut inputs: Vec<CardInput> = vec![
        land("Test Plains", "Basic Land — Plains", Vec::new()),
        land("Test Island", "Basic Land — Island", Vec::new()),
        land("Test Swamp", "Basic Land — Swamp", Vec::new()),
        land("Test Mountain", "Basic Land — Mountain", Vec::new()),
        land("Test Forest", "Basic Land — Forest", Vec::new()),
        land("Test Wastes", "Land", vec![tap_for("{C}")]),
        card(
            "Test Wall",
            "{1}{W}",
            "Creature — Wall",
            Some((0, 4)),
            vec![keyword(ir::Keyword::Defender)],
        ),
    ];
    for (name, cost, types, ability) in [
        ("Test Bolt", "{R}", "Instant", damage_any(3)),
        ("Test Blast", "{2}{R}", "Sorcery", damage_any(5)),
        ("Test Murder", "{1}{B}{B}", "Instant", destroy_creature()),
        ("Test Insight", "{1}{U}", "Instant", draw(2)),
        ("Test Study", "{2}{U}", "Sorcery", draw(3)),
        ("Test Renewal", "{W}", "Instant", gain_life(4)),
    ] {
        inputs.push(card(name, cost, types, None, vec![ability]));
    }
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
