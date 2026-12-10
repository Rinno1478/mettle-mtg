//! Shared helpers for mettle-core's integration tests: the six synthetic lands
//! (the old engine's `CardPool::test_set()` prefix), decks, setups and ways to
//! play a game forward.

#![allow(
    dead_code,
    reason = "each test binary uses a different part of these helpers"
)]

use std::sync::Arc;

use mettle_cards::ir::{self, Ability, ActivatedAbility, CostPart, ManaSpec};
use mettle_core::{
    CardInput, CardPool, DefId, FaceInput, Game, GameLimits, GameOptions, GameRules, GameSetup,
    Layout, PlayerId, Step, ZoneId,
};
use mettle_types::Colors;

pub const P1: PlayerId = PlayerId(0);
pub const P2: PlayerId = PlayerId(1);
pub const P3: PlayerId = PlayerId(2);
pub const P4: PlayerId = PlayerId(3);
pub const P5: PlayerId = PlayerId(4);

pub const PLAINS: DefId = DefId(0);
pub const ISLAND: DefId = DefId(1);
pub const SWAMP: DefId = DefId(2);
pub const MOUNTAIN: DefId = DefId(3);
pub const FOREST: DefId = DefId(4);
pub const WASTES: DefId = DefId(5);

/// `{T}: Add <symbol>.`
fn tap_for(symbol: &str) -> Ability {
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

fn land(name: &str, type_line: &str, abilities: Vec<Ability>) -> CardInput {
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

/// Test Plains, Island, Swamp, Mountain, Forest (basic lands) and Test Wastes
/// (`Land`, `{T}: Add {C}`), DefId 0 to 5.
pub fn lands() -> Arc<CardPool> {
    let mut inputs: Vec<CardInput> = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .iter()
        .map(|s| {
            land(
                &format!("Test {s}"),
                &format!("Basic Land — {s}"),
                Vec::new(),
            )
        })
        .collect();
    inputs.push(land("Test Wastes", "Land", vec![tap_for("{C}")]));
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// `n` copies of one card.
pub fn same(card: DefId, n: usize) -> Vec<DefId> {
    vec![card; n]
}

/// `n` cards cycling through the six lands.
pub fn mixed(n: u32) -> Vec<DefId> {
    (0..n).map(|i| DefId(i % 6)).collect()
}

/// The default rules, event logging on, seed 7.
pub fn setup(decks: Vec<Vec<DefId>>, first: Option<PlayerId>, limits: GameLimits) -> GameSetup {
    GameSetup {
        rules: GameRules::default(),
        options: GameOptions {
            log_events: true,
            limits,
        },
        decks,
        seed: 7,
        first_player: first,
    }
}

pub fn new_game(setup: &GameSetup) -> Game {
    Game::new(lands(), setup).unwrap_or_else(|e| panic!("{e}"))
}

/// Option 0 for every decision until the game ends.
/// Every decision is first checked to be askable again (Q48).
pub fn passive(g: &mut Game) {
    while g.pending().is_some() {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Option 0 for every decision until `stop` holds or the game ends.
pub fn until(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    while g.pending().is_some() && !stop(g) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
}

pub fn labels(g: &Game) -> Vec<String> {
    g.option_labels()
}

/// The names of the cards in a player's hand, in hand order.
pub fn hand_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.state()
        .zone(ZoneId::Hand(p))
        .iter()
        .filter_map(|id| g.state().object(*id))
        .map(|o| g.pool().card_name(o.card()).to_owned())
        .collect()
}

/// A priority decision in `step` of turn `turn`.
pub fn priority_in(step: Step, turn: u32) -> impl Fn(&Game) -> bool {
    move |g| {
        g.pending().is_some_and(|d| d.kind.tag() == "Priority")
            && g.state().turn().step() == step
            && g.state().turn().number() == turn
    }
}
