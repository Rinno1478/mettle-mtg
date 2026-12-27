//! Shared helpers for mettle-core's integration tests: the six synthetic lands
//! (the old engine's `CardPool::test_set()` prefix), decks, setups and ways to
//! play a game forward.

#![allow(
    dead_code,
    reason = "each test binary uses a different part of these helpers"
)]

use std::sync::Arc;

use mettle_cards::defs::parse_synthetic;
use mettle_cards::ir::{self, Ability, ActivatedAbility, CostPart, ManaSpec};
use mettle_core::{
    CardInput, CardPool, DefId, FaceInput, Game, GameLimits, GameOptions, GameRules, GameSetup,
    Layout, PlayerId, Step, ZoneId,
};
use mettle_types::{Colors, ManaCost};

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
pub const WALL: DefId = DefId(6);
pub const BOLT: DefId = DefId(7);
pub const BLAST: DefId = DefId(8);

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
        color_identity: Colors::COLORLESS,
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
        commanders: Vec::new(),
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

/// A spell or creature face with a mana cost (colors from the cost, CR 202.2).
pub fn spell_card(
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
        color_identity: Colors::COLORLESS,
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

/// "~ deals N damage to any target."
fn damage_any(n: i64) -> Ability {
    Ability::Spell(ir::SpellAbility {
        targets: vec![ir::TargetSpec {
            what: ir::TargetKind::Any,
            up_to: None,
        }],
        effect: ir::Effect::DealDamage {
            to: ir::Recipient::Target(0),
            amount: ir::Quantity::Fixed(n),
        },
        alternative_costs: Vec::new(),
        additional_costs: Vec::new(),
        per_extra_target: Vec::new(),
        cost_reduction: None,
    })
}

/// The six lands, then Test Wall (`{1}{W}`, 0/4, Defender), Test Bolt (`{R}`
/// instant, 3 damage to any target) and Test Blast (`{2}{R}` sorcery, 5
/// damage to any target): DefId 0 to 8, the old engine's `test_set` prefix.
pub fn spells() -> Arc<CardPool> {
    spells_with(Vec::new())
}

/// [`spells`], then `extra` (DefId 9 on).
pub fn spells_with(extra: Vec<CardInput>) -> Arc<CardPool> {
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
    inputs.push(spell_card(
        "Test Wall",
        "{1}{W}",
        "Creature — Wall",
        Some((0, 4)),
        vec![Ability::Keyword(ir::Keyword::Defender)],
    ));
    inputs.push(spell_card(
        "Test Bolt",
        "{R}",
        "Instant",
        None,
        vec![damage_any(3)],
    ));
    inputs.push(spell_card(
        "Test Blast",
        "{2}{R}",
        "Sorcery",
        None,
        vec![damage_any(5)],
    ));
    inputs.extend(extra);
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// A two-player game over [`spells`] with the given decks, P1 first, seed 7,
/// and `hand` cards in each opening hand (a deck of `hand` cards opens with
/// all of them, in no known order).
pub fn spell_game(decks: Vec<Vec<DefId>>, hand: u32) -> Game {
    let mut s = setup(decks, Some(P1), GameLimits::default());
    s.rules.starting_hand_size = hand;
    Game::new(spells(), &s).unwrap_or_else(|e| panic!("{e}"))
}

/// Option 0 for every decision, except that a land is played whenever one can
/// be, until `stop` holds or the game ends. Every decision is first checked to
/// be askable again (Q48).
pub fn passive_playing_lands(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    while g.pending().is_some() && !stop(g) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let play = g
            .option_labels()
            .iter()
            .position(|l| l.starts_with("Play "));
        let option = play.map_or(0, |i| u32::try_from(i).unwrap_or(0));
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Answers the pending decision with the option labelled exactly `label`.
pub fn choose_label(g: &mut Game, label: &str) {
    let labels = g.option_labels();
    let Some(i) = labels.iter().position(|l| l == label) else {
        panic!("no option {label:?} among {labels:?}");
    };
    g.apply_option(u32::try_from(i).unwrap_or(u32::MAX))
        .unwrap_or_else(|e| panic!("{e}"));
}

/// The card `name` of plan E4g's synthetic mana cards, as a pool input.
pub fn mana_card(name: &str) -> CardInput {
    card_from(
        include_str!("../../../../tests/fixtures/synthetic-mana-cards.yaml"),
        "synthetic-mana-cards.yaml",
        name,
    )
}

/// The card `name` of the synthetic YAML `text` (from `file`), as a pool
/// input.
pub fn card_from(text: &str, file: &str, name: &str) -> CardInput {
    let cards = parse_synthetic(text, file).unwrap_or_else(|e| panic!("{e}"));
    let c = cards
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no {name}"));
    let cost: Option<ManaCost> = c.cost.as_deref().map(|s| {
        s.parse()
            .unwrap_or_else(|e| panic!("{name}: cost {s:?}: {e:?}"))
    });
    CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        color_identity: Colors::COLORLESS,
        faces: vec![FaceInput {
            name: c.name.clone(),
            colors: cost.as_ref().map_or(Colors::COLORLESS, ManaCost::colors),
            mana_cost: cost,
            type_line: c
                .types
                .parse()
                .unwrap_or_else(|e| panic!("{name}: types {:?}: {e:?}", c.types)),
            power: c.pt.map(|[p, _]| p),
            toughness: c.pt.map(|[_, t]| t),
            loyalty: None,
            abilities: c.abilities.clone(),
        }],
    }
}
