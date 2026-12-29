//! Test fixtures: the six synthetic lands and the E2 spells (the old engine's
//! `test_set`), the E3a pool (`e3`, decided 2), the E3b pool (`e3b`, 59
//! cards) and the same with test-only cards after it (`extra`), the E4a and
//! E4b pools (`e4a`, `e4b`), ways to reach a game position (`main_phase`,
//! `put`, `stack_library`), and ways to play by option label (`choose`,
//! `answer`, `cast`, `pass_until_resolved`, `pass_until`, `zone_names`), and
//! what a test reads of a game (`asked`, `offered`, `mana_pool`, `tapped`,
//! `life`).

use std::sync::{Arc, OnceLock};

use mettle_cards::defs::{SyntheticCard, parse_synthetic};
use mettle_cards::ir::{self, Ability, ActivatedAbility, CostPart, ManaSpec};
use mettle_types::{Color, Colors, ManaCost};

use crate::card::{CardInput, CardPool, FaceInput, Layout};
use crate::engine::Task;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::options::{GameOptions, GameRules, GameSetup};
use crate::procs::{MoveCause, MoveRequest};
use crate::state::{Commander, GameObject, Place, PlayerState, Step, ZoneId};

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

/// A made-up land with the shock land IR (decided 11 of plan E4f), as
/// `cards/defs/blood-crypt.yaml`: "As this enters, you may pay 2 life. If
/// you don't, it enters tapped." Its basic land type, of `color`, gives it
/// its mana (CR 305.6).
pub(crate) fn shockland(name: &str, color: Color) -> CardInput {
    let subtype = match color {
        Color::White => "Plains",
        Color::Blue => "Island",
        Color::Black => "Swamp",
        Color::Red => "Mountain",
        Color::Green => "Forest",
    };
    let this = ir::ObjectFilter {
        this: true,
        ..Default::default()
    };
    let enter = |to| {
        Box::new(ir::Effect::Move {
            what: ir::ObjectSet::One(ir::ObjectRef::This),
            to,
            under_owners: false,
        })
    };
    land(
        name,
        &format!("Land — {subtype}"),
        vec![Ability::Replacement(ir::ReplacementAbility {
            event: ir::ReplaceEvent::WouldEnter(this),
            instead: ir::Effect::IfDoes {
                who: ir::PlayerRef::You,
                action: Box::new(ir::Effect::Pay {
                    who: ir::PlayerRef::You,
                    cost: vec![CostPart::PayLife(ir::Quantity::Fixed(2))],
                }),
                then: enter(ir::Destination::Battlefield),
                otherwise: Some(enter(ir::Destination::BattlefieldTapped)),
            },
            condition: None,
        })],
    )
}

/// Made-up cards only the shock land tests use: searches that put lands onto
/// the battlefield.
const SHOCK_TEST_CARDS: &str = r#"
- name: Test Twin Seeker
  cost: "{G}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          seq:
            - search: { who: you, filter: { types: [land] }, count: 2, to: battlefield, reveal: false }
            - shuffle: you

- name: Test Sunken Seeker
  cost: "{G}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          seq:
            - search: { who: you, filter: { types: [land] }, count: 1, to: battlefield_tapped, reveal: false }
            - shuffle: you
"#;

/// [`spells`], then two [`shockland`]s (Test Cinder Vent, red, and Test Tide
/// Gate, blue), Test Shelter and the cards of [`SHOCK_TEST_CARDS`].
pub(crate) fn shock_pool() -> Arc<CardPool> {
    let mut cards = vec![
        shockland("Test Cinder Vent", Color::Red),
        shockland("Test Tide Gate", Color::Blue),
        synthetic("Test Shelter"),
    ];
    let made_up = parse_synthetic(SHOCK_TEST_CARDS, "the shock land tests' cards")
        .unwrap_or_else(|e| panic!("{e}"));
    cards.extend(made_up.iter().map(synthetic_input));
    spells_with(cards)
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
    spells_with(Vec::new())
}

/// The 13 E2 cards, then `extra` inputs (DefId 13 on): test-only cards.
pub(crate) fn spells_with(extra: Vec<CardInput>) -> Arc<CardPool> {
    let mut inputs = e2_inputs();
    inputs.extend(extra);
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

pub(crate) const COMMANDER: DefId = DefId(13);
pub(crate) const PARTNER_RED: DefId = DefId(14);
pub(crate) const PARTNER_BLUE: DefId = DefId(15);

/// Made-up cards only the commander tests use: an instant with an
/// alternative cost, and "return all creatures to their owners' hands".
const COMMANDER_TEST_CARDS: &str = r#"
- name: Test Usurper
  cost: "{2}{G}"
  types: Legendary Instant
  abilities:
    - spell:
        alternative_costs: [{ cost: [] }]
        effect: { gain_life: { who: you, amount: 1 } }

- name: Test Recall
  cost: "{U}"
  types: Instant
  abilities:
    - spell:
        effect: { move: { what: { all: { types: [creature] } }, to: hand } }
"#;

/// [`spells`], then Test Commander, the two Test Partners, the cards of the
/// commander tests, Test Warlord, a legendary instant with kicker, and the
/// cards of [`COMMANDER_TEST_CARDS`].
pub(crate) fn commander_pool() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(build_commander_pool).clone()
}

fn build_commander_pool() -> Arc<CardPool> {
    let mut cards = [
        "Test Commander",
        "Test Partner Red",
        "Test Partner Blue",
        "Test Tower",
        "Test Guardianship",
        "Test Flare",
        "Test Shelter",
        "Test Counterspell",
        "Test Titan",
        "Test Reckoning",
        "Test Tuck",
        "Test Thief",
        "Test Split Second",
        "Test Reflection",
    ]
    .map(synthetic)
    .to_vec();
    let made_up = parse_synthetic(COMMANDER_TEST_CARDS, "the commander tests' cards")
        .unwrap_or_else(|e| panic!("{e}"));
    // A legendary instant: lowering has no kicker on a permanent spell (plan
    // E4), and a commander's tax does not look at its types.
    cards.push(card(
        "Test Warlord",
        "{1}{G}",
        "Legendary Instant",
        None,
        vec![
            keyword(ir::Keyword::Kicker(vec![CostPart::Mana("{1}".to_owned())])),
            gain_life(1),
        ],
    ));
    cards.extend(made_up.iter().map(synthetic_input));
    cards.push(champion());
    spells_with(cards)
}

/// The DefId of `name` in [`commander_pool`]; panics if absent.
pub(crate) fn def_cmd(name: &str) -> DefId {
    commander_pool()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the commander pool"))
}

/// Two players over [`commander_pool`] with these commanders, at P1's first
/// priority in turn 1's precombat main phase.
pub(crate) fn commander_main(commanders: [&[&str]; 2]) -> Game {
    commander_table(&commanders)
}

/// [`commander_main`] for as many players as `commanders` has seats.
pub(crate) fn commander_table(commanders: &[&[&str]]) -> Game {
    let seats = commanders.len();
    let mut s = setup(vec![vec![MURDER; 20]; seats], Some(PlayerId(0)));
    s.commanders = commanders
        .iter()
        .map(|c| c.iter().map(|name| def_cmd(name)).collect())
        .collect();
    let mut g = Game::new(commander_pool(), &s).unwrap_or_else(|e| panic!("{e}"));
    to_main_phase(&mut g);
    g
}

/// Two players over [`e4g`] with these commanders and 20 Test Wastes each,
/// at P1's first priority in turn 1's precombat main phase (plan E4g).
pub(crate) fn e4g_commander_main(commanders: [&[&str]; 2]) -> Game {
    commander_main_in(e4g(), &commanders)
}

/// Three players with `mixed(10)` each, seed 7, no fixed first player: P1's
/// commander is Test Commander, P3's the two partners, P2 has none.
pub(crate) fn commander_setup() -> GameSetup {
    let mut s = setup(vec![mixed(10); 3], None);
    s.commanders = vec![vec![COMMANDER], Vec::new(), vec![PARTNER_RED, PARTNER_BLUE]];
    s
}

/// The inputs of the 13 E2 cards (DefId 0 to 12).
fn e2_inputs() -> Vec<CardInput> {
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
    inputs
}

/// Decided 2: the synthetic IR cards of the E3a pool (DefId 13 to 41), in
/// the order of `tests/fixtures/synthetic-ir-cards.yaml`.
const E3_SYNTHETIC: [&str; 29] = [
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
];

/// Every card of the synthetic YAML (the old engine's `m3_test_set` reads it too).
pub(crate) fn synthetic_cards() -> &'static [SyntheticCard] {
    static CARDS: OnceLock<Vec<SyntheticCard>> = OnceLock::new();
    CARDS.get_or_init(|| {
        let text = include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml");
        parse_synthetic(text, "synthetic-ir-cards.yaml").unwrap_or_else(|e| panic!("{e}"))
    })
}

/// The input of a made-up card. It mirrors the old engine's `card::synthetic`
/// (as `mettle_library::from_synthetic` does; mettle-core may not depend on
/// that crate, design §5.1): the colors come from the cost (CR 202.2), and
/// there is no Oracle id and no loyalty.
pub(crate) fn synthetic_input(c: &SyntheticCard) -> CardInput {
    let cost: Option<ManaCost> = c.cost.as_deref().map(|s| s.parse().unwrap_or_default());
    CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        color_identity: Colors::COLORLESS,
        faces: vec![FaceInput {
            name: c.name.clone(),
            colors: cost.as_ref().map_or(Colors::COLORLESS, ManaCost::colors),
            mana_cost: cost,
            type_line: c.types.parse().unwrap_or_default(),
            power: c.pt.map(|[p, _]| p),
            toughness: c.pt.map(|[_, t]| t),
            loyalty: None,
            abilities: c.abilities.clone(),
        }],
    }
}

/// The input of the synthetic YAML's card `name`; panics if there is none.
pub(crate) fn synthetic(name: &str) -> CardInput {
    let card = synthetic_cards().iter().find(|c| c.name == name);
    synthetic_input(card.unwrap_or_else(|| panic!("no {name:?} in the synthetic YAML")))
}

/// Decided 2: the two cards only parity uses (DefId 42 and 43), which run
/// the card-specific procedures (decided 13). The `text` of an escape is
/// our own summary; nothing reads it. A copy of
/// `crates/mettle-parity/cards/escapes.yaml`, which both engines read in
/// parity (mettle-core may not read another crate's file); the two must
/// stay equal.
const PARITY_ESCAPES_YAML: &str = r#"
- name: Parity Doomsday
  cost: "{B}{B}{B}"
  types: Instant
  abilities:
    - spell:
        effect:
          seq:
            - escape:
                function: doomsday
                text: keep five cards from library and graveyard on top in any order, exile the rest
            - lose_life: { who: you, amount: { half_rounded_up: { life_of: you } } }

- name: Parity Pact
  cost: "{1}{B}"
  types: Instant
  abilities:
    - spell:
        effect:
          escape:
            function: tainted_pact
            text: exile the top card repeatedly; take one, or stop at a repeated name
"#;

/// The inputs of the E3a pool (decided 2): the E2 cards, the synthetic
/// ones, then Parity Doomsday and Parity Pact.
fn e3_inputs() -> Vec<CardInput> {
    let mut inputs = e2_inputs();
    inputs.extend(E3_SYNTHETIC.iter().map(|name| synthetic(name)));
    let parity = parse_synthetic(PARITY_ESCAPES_YAML, "testing.rs (parity escapes)")
        .unwrap_or_else(|e| panic!("{e}"));
    inputs.extend(parity.iter().map(synthetic_input));
    inputs
}

/// The E3a pool (decided 2), built once.
pub(crate) fn e3() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e3_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// The DefId of `name` in [`e3`]; panics if absent.
pub(crate) fn def(name: &str) -> DefId {
    e3().by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E3a pool"))
}

/// Test-only cards after the E3b pool's, in the synthetic YAML's form; Tasks
/// 3 to 9 add theirs here. Not in the parity pool.
const TEST_ONLY_YAML: &str = r#"
- name: Test Triple
  cost: "{3}"
  types: Instant
  abilities:
    - spell:
        effect: { gain_life: { who: you, amount: 1 } }

- name: Test Maybe
  cost: "{U}"
  types: Instant
  abilities:
    - spell:
        effect: { may: { draw: { who: you, amount: 1 } } }

- name: Test Offer
  cost: "{B}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          if_does:
            who: you
            action: { lose_life: { who: you, amount: 2 } }
            then: { draw: { who: you, amount: 2 } }

- name: Test Round
  cost: "{G}"
  types: Sorcery
  abilities:
    - spell:
        effect: { for_each_player: { players: any, effect: { draw: { who: each, amount: 1 } } } }

- name: Test Ransack
  cost: "{B}"
  types: Sorcery
  abilities:
    - spell:
        effect: { discard: { who: you, what: { random: 2 } } }

- name: Test Ogre
  cost: "{2}{R}"
  types: Creature — Ogre
  pt: [3, 3]

- name: Test Sift
  cost: "{B}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          seq:
            - exile: { what: { chosen_from: { who: you, zone: graveyard, filter: { types: [creature] }, count: 1 } } }
            - move: { what: { chosen_from: { who: you, zone: graveyard, filter: {}, count: 1 } }, to: hand }

- name: Test Toll
  cost: "{1}{U}"
  types: Instant
  abilities:
    - spell:
        targets: [{ what: { player: any } }]
        effect:
          unless:
            payer: { target: 0 }
            cost: [{ mana: "{1}" }]
            effect: { draw: { who: you, amount: 2 } }

- name: Test Duo
  cost: "{B}"
  types: Instant
  abilities:
    - spell:
        targets: [{ what: { object: { types: [creature] } } }, { what: { object: { types: [creature] } } }]
        effect:
          modal:
            min: 2
            max: 2
            modes:
              - destroy: { one: { target: 0 } }
              - deal_damage: { to: { target: 1 }, amount: 2 }
              - gain_life: { who: you, amount: 3 }

- name: Test Split
  cost: "{R}"
  types: Instant
  abilities:
    - spell:
        targets: [{ what: { object: { types: [creature] } } }, { what: { player: any } }]
        effect:
          modal:
            min: 2
            max: 2
            modes:
              - destroy: { one: { target: 0 } }
              - deal_damage: { to: { target: 1 }, amount: 1 }

- name: Test Hybrid Bolt
  cost: "{R/G}"
  types: Instant
  abilities:
    - spell:
        targets: [{ what: any }]
        effect: { deal_damage: { to: { target: 0 }, amount: 2 } }

- name: Test Mite
  cost: "{U/P}"
  types: Sorcery
  abilities:
    - spell:
        effect: { draw: { who: you, amount: 1 } }

- name: Test Burn
  cost: "{X}{R}"
  types: Sorcery
  abilities:
    - spell:
        targets: [{ what: any }]
        effect: { deal_damage: { to: { target: 0 }, amount: x } }

- name: Test Life Toll
  cost: "{1}{U}"
  types: Instant
  abilities:
    - spell:
        targets: [{ what: { spell: {} } }]
        effect:
          unless:
            payer: { controller_of: { target: 0 } }
            cost: [{ pay_life: 2 }]
            effect: { counter: { one: { target: 0 } } }

- name: Test Bargainer
  cost: "{B}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          if_does:
            who: you
            action: { pay: { who: you, cost: [{ sacrifice: { chosen_from: { who: you, zone: battlefield, filter: { types: [creature] }, count: 1 } } }] } }
            then: { draw: { who: you, amount: 2 } }

- name: Test Tithe
  cost: "{B}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          if_does:
            who: you
            action: { pay: { who: you, cost: [{ pay_life: 1 }, { mana: "{1}" }, { discard: { chosen: { count: 1 } } }] } }
            then: { draw: { who: you, amount: 2 } }

- name: Test Tapper
  cost: "{U}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          if_does:
            who: you
            action: { pay: { who: you, cost: [{ tap_untapped: { what: { types: [creature] }, count: 1 } }] } }
            then: { draw: { who: you, amount: 1 } }

- name: Test Rod
  cost: "{1}"
  types: Artifact
  abilities:
    - activated:
        cost: [{ mana: "{1}" }, tap]
        targets: [{ what: { object: { types: [creature] } } }]
        effect: { deal_damage: { to: { target: 0 }, amount: 1 } }
"#;

fn test_only_cards() -> Vec<CardInput> {
    let cards = parse_synthetic(TEST_ONLY_YAML, "testing.rs").unwrap_or_else(|e| panic!("{e}"));
    cards.iter().map(synthetic_input).collect()
}

/// Decided 2: the 15 synthetic IR cards plan E3b adds (DefId 44 to 58), in
/// the order of `tests/fixtures/synthetic-ir-cards.yaml`.
const E3B_SYNTHETIC: [&str; 15] = [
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

/// The inputs of the E3b pool (decided 2): the E3a pool, then the 15 cards.
fn e3b_inputs() -> Vec<CardInput> {
    let mut inputs = e3_inputs();
    inputs.extend(E3B_SYNTHETIC.iter().map(|name| synthetic(name)));
    inputs
}

/// The E3b pool (decided 2): 59 cards, built once.
pub(crate) fn e3b() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e3b_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// The DefId of `name` in [`e3b`]; panics if absent.
pub(crate) fn def_b(name: &str) -> DefId {
    e3b()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E3b pool"))
}

/// Decided 3: the 17 creatures of the old engine's `test_set()` that the
/// E3b pool lacks (DefId 59 to 75), in its order, with its characteristics
/// (`kiln-engine`'s `card.rs`): name, cost, types, power, toughness, keywords.
#[expect(
    clippy::type_complexity,
    reason = "a table of the old engine's characteristics"
)]
fn e4a_creatures() -> Vec<CardInput> {
    use ir::Keyword::{
        Deathtouch, DoubleStrike, FirstStrike, Flying, Haste, Lifelink, Menace, Reach, Trample,
        Vigilance,
    };
    let table: [(&str, &str, &str, i32, i32, Vec<ir::Keyword>); 15] = [
        ("Test Bear", "{1}{G}", "Creature — Bear", 2, 2, vec![]),
        ("Test Ogre", "{2}{R}", "Creature — Ogre", 3, 2, vec![]),
        ("Test Bird", "{1}{U}", "Creature — Bird", 1, 1, vec![Flying]),
        (
            "Test Archer",
            "{1}{G}",
            "Creature — Elf Archer",
            1,
            2,
            vec![Reach],
        ),
        (
            "Test Knight",
            "{1}{W}{W}",
            "Creature — Human Knight",
            2,
            2,
            vec![FirstStrike],
        ),
        (
            "Test Duelist",
            "{2}{R}{W}",
            "Creature — Human Warrior",
            2,
            2,
            vec![DoubleStrike],
        ),
        (
            "Test Assassin",
            "{1}{B}",
            "Creature — Human Assassin",
            1,
            1,
            vec![Deathtouch],
        ),
        (
            "Test Vampire",
            "{1}{B}",
            "Creature — Vampire",
            2,
            1,
            vec![Lifelink],
        ),
        (
            "Test Rhino",
            "{3}{G}",
            "Creature — Rhino",
            4,
            3,
            vec![Trample],
        ),
        (
            "Test Sentry",
            "{2}{W}",
            "Creature — Human Soldier",
            2,
            3,
            vec![Vigilance],
        ),
        (
            "Test Raider",
            "{1}{R}",
            "Creature — Goblin",
            2,
            1,
            vec![Haste],
        ),
        (
            "Test Brute",
            "{2}{B}",
            "Creature — Ogre",
            3,
            2,
            vec![Menace],
        ),
        (
            "Test Wurm",
            "{4}{G}{G}",
            "Creature — Wurm",
            6,
            6,
            vec![Trample],
        ),
        (
            "Test Drake",
            "{2}{U}",
            "Creature — Drake",
            2,
            2,
            vec![Flying, FirstStrike],
        ),
        (
            "Test Golem",
            "{3}",
            "Artifact Creature — Golem",
            2,
            2,
            vec![],
        ),
    ];
    let mut inputs: Vec<CardInput> = table
        .into_iter()
        .map(|(name, cost, types, p, t, kws)| {
            card(
                name,
                cost,
                types,
                Some((p, t)),
                kws.into_iter().map(keyword).collect(),
            )
        })
        .collect();
    inputs.push(card(
        "Test Elf",
        "{G}",
        "Creature — Elf Druid",
        Some((1, 1)),
        vec![tap_for("{G}")],
    ));
    inputs.push(champion());
    inputs
}

/// Test Champion, a legendary creature for the legend rule.
fn champion() -> CardInput {
    card(
        "Test Champion",
        "{2}{W}",
        "Legendary Creature — Human Soldier",
        Some((3, 3)),
        Vec::new(),
    )
}

/// Decided 2: the synthetic IR cards of the E4a pool (DefId 76 on), in the
/// order of `tests/fixtures/synthetic-ir-cards.yaml`, all 13 of plan E4a
/// (Test Paladin is the last). The token definitions follow the inputs
/// (decided 7): Treasure, Clue and Beast Token, DefId 89 on.
const E4A_SYNTHETIC: [&str; 13] = [
    "Test Hexproof Bear",
    "Test Shroud Bear",
    "Test Flash Bear",
    "Test Guardian",
    "Test Prism Bird",
    "Test Pinger",
    "Test Treasure Maker",
    "Test Clue Maker",
    "Test Beast Gift",
    "Test Growth Counter",
    "Test Wither",
    "Test Battery",
    "Test Paladin",
];

/// The inputs of the E4a pool (decided 2): the E3b pool, the 17 creatures,
/// then the synthetic IR cards.
fn e4a_inputs() -> Vec<CardInput> {
    let mut inputs = e3b_inputs();
    inputs.extend(e4a_creatures());
    inputs.extend(E4A_SYNTHETIC.iter().map(|name| synthetic(name)));
    inputs
}

/// The E4a pool (decided 2), built once.
pub(crate) fn e4a() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4a_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// The DefId of `name` in [`e4a`]; panics if absent.
pub(crate) fn def_a(name: &str) -> DefId {
    e4a()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E4a pool"))
}

/// Decided 2, R1: the 17 synthetic IR cards of the E4b pool (DefId 89 to
/// 105), in the order of `tests/fixtures/synthetic-ir-cards.yaml`; Parity
/// Bloom comes after them (DefId 106). The token definitions follow the
/// inputs (decided 7): Treasure, Clue, Beast Token and Zombie Army Token,
/// DefId 107 on.
const E4B_SYNTHETIC: [&str; 17] = [
    "Test Watcher",
    "Test Leech",
    "Test Herald",
    "Test Breaker",
    "Test Martyr",
    "Test Mourner",
    "Test Tactician",
    "Test Archer Lord",
    "Test Pact",
    "Test Drain",
    "Test Bonder",
    "Test Hoarder",
    "Test Muster",
    "Test Warden",
    "Test Mirror",
    "Test Bond",
    "Test Blood",
];

/// Decided 2, 17: the card only parity uses in the E4b pool, which no
/// synthetic card replaces: "unused this turn" (L9), shaped after
/// `cards/defs/carpet-of-flowers.yaml` with no target, so it uses the stack.
/// A copy of `crates/mettle-parity/cards/bloom.yaml` (plan E4b's Task 9),
/// which both engines read in parity; the two must stay equal.
const PARITY_BLOOM_YAML: &str = r#"
- name: Parity Bloom
  cost: "{1}{G}"
  types: Enchantment
  abilities:
    - triggered:
        trigger: { beginning_of: { step: main, whose: you } }
        condition: unused_this_turn
        effect: { may: { add_mana: { mana: { fixed: "{G}" } } } }
"#;

/// The inputs of the E4b pool (decided 2): the E4a pool, the E4b cards,
/// then Parity Bloom.
fn e4b_inputs() -> Vec<CardInput> {
    let mut inputs = e4a_inputs();
    inputs.extend(E4B_SYNTHETIC.iter().map(|name| synthetic(name)));
    let bloom = parse_synthetic(PARITY_BLOOM_YAML, "testing.rs (parity bloom)")
        .unwrap_or_else(|e| panic!("{e}"));
    inputs.extend(bloom.iter().map(synthetic_input));
    inputs
}

/// The E4b pool (decided 2, R1), built once.
pub(crate) fn e4b() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4b_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// [`e4b`]'s cards, then the cards of the synthetic YAML `extra` (DefId 107
/// on): a test's own made-up cards. Built each time, not cached.
pub(crate) fn e4b_with(extra: &str) -> Arc<CardPool> {
    let mut inputs = e4b_inputs();
    let cards = parse_synthetic(extra, "a test's cards").unwrap_or_else(|e| panic!("{e}"));
    inputs.extend(cards.iter().map(synthetic_input));
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// The DefId of `name` in [`e4b`]; panics if absent.
pub(crate) fn def_e4b(name: &str) -> DefId {
    e4b()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E4b pool"))
}

/// Decided 2 (plan E4c): the 12 synthetic IR cards of the E4c pool (DefId 107
/// to 118), in the order of `tests/fixtures/synthetic-ir-cards.yaml`. The
/// token definitions follow the inputs (decided 7): Treasure, Clue, Beast
/// Token and Zombie Army Token, DefId 119 on.
const E4C_SYNTHETIC: [&str; 12] = [
    "Test Decay",
    "Test Tapland",
    "Test Frost Orb",
    "Test Thief",
    "Test Maniac",
    "Test Abstainer",
    "Test Vault",
    "Test Diamond",
    "Test Hoard Seer",
    "Test Orb",
    "Test Abolisher",
    "Test Ballista",
];

/// The inputs of the E4c pool (decided 2): the E4b pool, then the E4c cards.
fn e4c_inputs() -> Vec<CardInput> {
    let mut inputs = e4b_inputs();
    inputs.extend(E4C_SYNTHETIC.iter().map(|name| synthetic(name)));
    inputs
}

/// The E4c pool (decided 2): used by plan E4c's tests and its parity gate
/// only; built once.
pub(crate) fn e4c() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4c_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// [`e4c`]'s cards, then the cards of the synthetic YAML `extra` (DefId 119
/// on): a test's own made-up cards. Built each time, not cached.
pub(crate) fn e4c_with(extra: &str) -> Arc<CardPool> {
    let mut inputs = e4c_inputs();
    let cards = parse_synthetic(extra, "a test's cards").unwrap_or_else(|e| panic!("{e}"));
    inputs.extend(cards.iter().map(synthetic_input));
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// The DefId of `name` in [`e4c`]; panics if absent.
pub(crate) fn def_e4c(name: &str) -> DefId {
    e4c()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E4c pool"))
}

/// Decided 2 (plan E4d): the 12 synthetic IR cards of the E4d pool (DefId 119
/// to 130), in the order of `tests/fixtures/synthetic-ir-cards.yaml`. The
/// token definitions follow the inputs (decided 7): Treasure, Clue, Beast
/// Token, Zombie Army Token, DefId 131 on, then Copy token.
const E4D_SYNTHETIC: [&str; 12] = [
    "Test Growth",
    "Test Moon",
    "Test Crypt",
    "Test Humbler",
    "Test Opal",
    "Test Anthem",
    "Test Reflection",
    "Test Echo Mage",
    "Test Usurper",
    "Test Blessing",
    "Test Sword",
    "Test Rally",
];

/// The inputs of the E4d pool (decided 2): the E4c pool, then the E4d cards.
fn e4d_inputs() -> Vec<CardInput> {
    let mut inputs = e4c_inputs();
    inputs.extend(E4D_SYNTHETIC.iter().map(|name| synthetic(name)));
    inputs
}

/// The E4d pool (decided 2): used by plan E4d's tests and its parity gate
/// only; built once.
pub(crate) fn e4d() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4d_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// [`e4d`]'s cards, then the cards of the synthetic YAML `extra` (DefId 131
/// on): a test's own made-up cards. Built each time, not cached.
pub(crate) fn e4d_with(extra: &str) -> Arc<CardPool> {
    let mut inputs = e4d_inputs();
    let cards = parse_synthetic(extra, "a test's cards").unwrap_or_else(|e| panic!("{e}"));
    inputs.extend(cards.iter().map(synthetic_input));
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// The DefId of `name` in [`e4d`]; panics if absent.
pub(crate) fn def_e4d(name: &str) -> DefId {
    e4d()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E4d pool"))
}

/// Decided 2 (plan E4e): the 5 synthetic IR cards of the E4e pool (DefId 131
/// to 135), in the order of `tests/fixtures/synthetic-ir-cards.yaml`. The
/// token definitions follow the inputs, DefId 136 on.
const E4E_SYNTHETIC: [&str; 5] = [
    "Test Sentinel",
    "Test Scepter",
    "Test Mimic",
    "Test Overseer",
    "Test Shelter",
];

/// The inputs of the E4e pool (decided 2): the E4d pool, then the E4e cards.
fn e4e_inputs() -> Vec<CardInput> {
    let mut inputs = e4d_inputs();
    inputs.extend(E4E_SYNTHETIC.iter().map(|name| synthetic(name)));
    inputs
}

/// The E4e pool (decided 2): used by plan E4e's tests and its parity gate
/// only; built once.
pub(crate) fn e4e() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4e_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// [`e4e`]'s cards, then the cards of the synthetic YAML `extra` (DefId 136
/// on): a test's own made-up cards. Built each time, not cached.
pub(crate) fn e4e_with(extra: &str) -> Arc<CardPool> {
    let mut inputs = e4e_inputs();
    let cards = parse_synthetic(extra, "a test's cards").unwrap_or_else(|e| panic!("{e}"));
    inputs.extend(cards.iter().map(synthetic_input));
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// The DefId of `name` in [`e4e`]; panics if absent.
pub(crate) fn def_e4e(name: &str) -> DefId {
    e4e()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E4e pool"))
}

/// Decided 2 (plan E4f): the 6 commander cards of the E4f pool (DefId 136 to
/// 141), in the order of `tests/fixtures/synthetic-ir-cards.yaml`.
const E4F_SYNTHETIC: [&str; 6] = [
    "Test Commander",
    "Test Titan",
    "Test Partner Red",
    "Test Partner Blue",
    "Test Tower",
    "Test Guardianship",
];

/// Every card of `tests/fixtures/synthetic-mana-cards.yaml` (plan E4g,
/// decided 2), in the file's order.
fn synthetic_mana_cards() -> &'static [SyntheticCard] {
    static CARDS: OnceLock<Vec<SyntheticCard>> = OnceLock::new();
    CARDS.get_or_init(|| {
        let text = include_str!("../../../tests/fixtures/synthetic-mana-cards.yaml");
        parse_synthetic(text, "synthetic-mana-cards.yaml").unwrap_or_else(|e| panic!("{e}"))
    })
}

/// The card `name` of `tests/fixtures/synthetic-mana-cards.yaml`, as a
/// pool input.
pub(crate) fn synthetic_mana(name: &str) -> CardInput {
    let card = synthetic_mana_cards().iter().find(|c| c.name == name);
    synthetic_input(card.unwrap_or_else(|| panic!("no {name:?} in the synthetic mana YAML")))
}

/// The inputs of the E4f pool (decided 2 of plan E4f): the E4e pool, then
/// the 6 E4f cards (to DefId 141). The token definitions follow the inputs.
fn e4f_inputs() -> Vec<CardInput> {
    let mut inputs = e4e_inputs();
    inputs.extend(E4F_SYNTHETIC.iter().map(|name| synthetic(name)));
    inputs
}

/// The E4f pool (decided 2 of plan E4f), built once: a pool with no card
/// that has an action from an opening hand.
pub(crate) fn e4f() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4f_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// The inputs of the E4g pool (decided 2 of plan E4g): the E4f pool's (to
/// DefId 141), then the cards of the E4g fixture (DefId 142 on). The token
/// definitions follow the inputs.
fn e4g_inputs() -> Vec<CardInput> {
    let mut inputs = e4f_inputs();
    inputs.extend(synthetic_mana_cards().iter().map(synthetic_input));
    inputs
}

/// The E4g pool (decided 2 of plan E4g), built once.
pub(crate) fn e4g() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4g_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// [`e4g`]'s cards, then `extra` before the token definitions: a test's own
/// made-up cards. Built each time, not cached.
pub(crate) fn e4g_with(extra: Vec<CardInput>) -> Arc<CardPool> {
    let mut inputs = e4g_inputs();
    inputs.extend(extra);
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// The DefId of `name` in [`e4g`]; panics if absent.
pub(crate) fn def_e4g(name: &str) -> DefId {
    e4g()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E4g pool"))
}

/// Every card of `tests/fixtures/synthetic-combat-cards.yaml` (plan E4h,
/// decided 2), in the file's order.
fn synthetic_combat_cards() -> &'static [SyntheticCard] {
    static CARDS: OnceLock<Vec<SyntheticCard>> = OnceLock::new();
    CARDS.get_or_init(|| {
        let text = include_str!("../../../tests/fixtures/synthetic-combat-cards.yaml");
        parse_synthetic(text, "synthetic-combat-cards.yaml").unwrap_or_else(|e| panic!("{e}"))
    })
}

/// The inputs of the E4h pool (decided 2 of plan E4h): the E4g pool's (to
/// DefId 155), then the cards of the E4h fixture (DefId 156 on). The token
/// definitions follow the inputs.
fn e4h_inputs() -> Vec<CardInput> {
    let mut inputs = e4g_inputs();
    inputs.extend(synthetic_combat_cards().iter().map(synthetic_input));
    inputs
}

/// The E4h pool (decided 2 of plan E4h), built once.
pub(crate) fn e4h() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(CardPool::from_inputs(&e4h_inputs()).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// [`e4h`]'s cards, then `extra` before the token definitions: a test's own
/// made-up cards. Built each time, not cached.
pub(crate) fn e4h_with(extra: Vec<CardInput>) -> Arc<CardPool> {
    let mut inputs = e4h_inputs();
    inputs.extend(extra);
    Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
}

/// The DefId of `name` in [`e4h`]; panics if absent.
pub(crate) fn def_e4h(name: &str) -> DefId {
    e4h()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the E4h pool"))
}

/// The made-up cards of `yaml` (the synthetic file's shape), as pool inputs;
/// `file` names where they come from in an error.
pub(crate) fn made_up(yaml: &str, file: &str) -> Vec<CardInput> {
    let cards = parse_synthetic(yaml, file).unwrap_or_else(|e| panic!("{e}"));
    cards.iter().map(synthetic_input).collect()
}

/// `times` lands of each color for `p`, in WUBRG order (Test Blossom's
/// ability costs {W}{U}{B}{R}{G}).
pub(crate) fn wubrg(g: &mut Game, p: PlayerId, times: usize) {
    for _ in 0..times {
        for land in [PLAINS, ISLAND, SWAMP, MOUNTAIN, FOREST] {
            put(g, land, p, ZoneId::Battlefield);
        }
    }
}

/// As many players as `commanders` has seats over `pool`, each with those
/// commanders and 20 Test Wastes, at P1's first priority in turn 1's
/// precombat main phase.
pub(crate) fn commander_main_in(pool: Arc<CardPool>, commanders: &[&[&str]]) -> Game {
    let mut s = setup(vec![vec![WASTES; 20]; commanders.len()], Some(PlayerId(0)));
    s.commanders = commanders
        .iter()
        .map(|c| {
            c.iter()
                .map(|name| {
                    pool.by_name(name)
                        .unwrap_or_else(|| panic!("no {name:?} in the pool"))
                })
                .collect()
        })
        .collect();
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    to_main_phase(&mut g);
    g
}

/// A made-up land named `name` whose one ability is ability 1 of
/// `cards/defs/gemstone-caverns.yaml`, copied as it is: {C}, or one mana of
/// any color while it has a luck counter (decided 6 of plan E4g).
pub(crate) fn luck_land(name: &str) -> CardInput {
    let yaml = format!(
        r#"
- name: {name}
  types: Land
  abilities:
    - activated:
        cost: [tap]
        effect:
          if:
            condition: {{ at_least: [{{ counters_on: {{ what: this, counter: luck }} }}, 1] }}
            then: {{ add_mana: {{ mana: {{ any_color: 1 }} }} }}
            otherwise: {{ add_mana: {{ mana: {{ fixed: "{{C}}" }} }} }}
"#
    );
    let cards = parse_synthetic(&yaml, "testing.rs (luck land)").unwrap_or_else(|e| panic!("{e}"));
    let [card] = cards.as_slice() else {
        panic!("one luck land, not {}", cards.len());
    };
    synthetic_input(card)
}

/// A made-up `{1}` artifact named `name` with "{G}: Draw a card." (plan
/// E4g, Task 3): an ability whose cost restricted mana can't pay (CR
/// 106.6).
pub(crate) fn green_drawer(name: &str) -> CardInput {
    let yaml = format!(
        r#"
- name: {name}
  cost: "{{1}}"
  types: Artifact
  abilities:
    - activated: {{ cost: [{{ mana: "{{G}}" }}], effect: {{ draw: {{ who: you, amount: 1 }} }} }}
"#
    );
    let cards =
        parse_synthetic(&yaml, "testing.rs (green drawer)").unwrap_or_else(|e| panic!("{e}"));
    let [card] = cards.as_slice() else {
        panic!("one green drawer, not {}", cards.len());
    };
    synthetic_input(card)
}

/// A made-up `{1}` 1/1 creature named `name` with Test Brass's trigger
/// ("whenever this becomes tapped, it deals 1 damage to you", copied from
/// `cards/defs/city-of-brass.yaml`; plan E4g, Task 5), with vigilance if
/// `vigilant` (CR 702.20b).
pub(crate) fn brass_creature(name: &str, vigilant: bool) -> CardInput {
    let vigilance = if vigilant {
        "\n    - keyword: vigilance"
    } else {
        ""
    };
    let yaml = format!(
        r#"
- name: {name}
  cost: "{{1}}"
  types: Creature — Golem
  pt: [1, 1]
  abilities:{vigilance}
    - triggered:
        trigger: {{ becomes_tapped: {{ this: true }} }}
        effect: {{ deal_damage: {{ to: {{ player: you }}, amount: 1 }} }}
"#
    );
    let cards =
        parse_synthetic(&yaml, "testing.rs (brass creature)").unwrap_or_else(|e| panic!("{e}"));
    let [card] = cards.as_slice() else {
        panic!("one brass creature, not {}", cards.len());
    };
    synthetic_input(card)
}

/// Makes `id` not summoning sick (CR 302.6): it came under its controller's
/// control on turn 0. A player who has had no turn yet has last turn 0, so a
/// creature of theirs stays sick whatever it is given (K5): start from a turn
/// after their first for one that must be ready.
pub(crate) fn ready(g: &mut Game, id: ObjectId) {
    g.state_mut().set_control_since(id, 0);
}

/// The DefId of `name` in `g`'s pool; panics if absent.
pub(crate) fn named(g: &Game, name: &str) -> DefId {
    g.pool()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the game's pool"))
}

/// `owner`'s permanent named `name`; one that can attack this turn if
/// `ready_to_attack` (CR 302.6).
pub(crate) fn permanent(
    g: &mut Game,
    name: &str,
    owner: PlayerId,
    ready_to_attack: bool,
) -> ObjectId {
    let card = named(g, name);
    let id = put(g, card, owner, ZoneId::Battlefield);
    if ready_to_attack {
        ready(g, id);
        g.ask_again();
    }
    id
}

/// Moves `p`'s commander to `zone` without asking the pending decision
/// again: nothing has checked state-based actions yet. Into its owner's
/// hand or library, its owner is taken to have said no to the command zone
/// (CR 903.9b), so the move is not one made unasked.
pub(crate) fn move_unchecked(g: &mut Game, p: PlayerId, zone: ZoneId) {
    let id = commander_of(g, p);
    decline_command_zone(g, id, zone);
    g.move_object(MoveRequest::new(id, zone))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
}

/// Records its owner's "no" for the set-up move of commander `id` to
/// `zone`, if CR 903.9b would ask about it.
pub(crate) fn decline_command_zone(g: &mut Game, id: ObjectId, zone: ZoneId) {
    let Some(from) = g.state().zone_of(id) else {
        return;
    };
    let owner = g
        .state()
        .object(id)
        .map(GameObject::owner)
        .unwrap_or_else(|| panic!("no object"));
    if g.state().commanders().choice_needed(id, from, zone, owner) {
        g.state_mut().commanders_mut().answer(id, false);
    }
}

/// The object of the first commander `p` owns.
pub(crate) fn commander_of(g: &Game, p: PlayerId) -> ObjectId {
    g.state()
        .commanders()
        .list()
        .iter()
        .find(|c| c.owner() == p)
        .and_then(Commander::object)
        .unwrap_or_else(|| panic!("no commander"))
}

/// Whether the pending decision is of kind `tag`.
pub(crate) fn asks(tag: &'static str) -> impl Fn(&Game) -> bool {
    move |g| g.pending().is_some_and(|d| d.kind.tag() == tag)
}

/// [`e3b`]'s cards, then the test-only cards (after the last E3b DefId), built once.
pub(crate) fn extra() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let mut inputs = e3b_inputs();
        inputs.extend(test_only_cards());
        Arc::new(CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}")))
    })
    .clone()
}

/// The DefId of `name` in [`extra`]; panics if absent.
pub(crate) fn extra_def(name: &str) -> DefId {
    extra()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the extra pool"))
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
        commanders: Vec::new(),
    }
}

/// `n` cards cycling through the six lands.
pub(crate) fn mixed(n: u32) -> Vec<DefId> {
    (0..n).map(|i| DefId(i % 6)).collect()
}

/// P1 first with `players` copies of `deck`; everyone keeps; runs to P1's
/// first priority in turn 1's precombat main phase.
pub(crate) fn main_phase(players: usize, deck: Vec<DefId>) -> Game {
    main_phase_in(spells(), players, deck)
}

/// [`main_phase`] with a pool of the caller's (see [`spells_with`]).
pub(crate) fn main_phase_in(pool: Arc<CardPool>, players: usize, deck: Vec<DefId>) -> Game {
    let p1 = PlayerId(0);
    let mut g =
        Game::new(pool, &setup(vec![deck; players], Some(p1))).unwrap_or_else(|e| panic!("{e}"));
    to_main_phase(&mut g);
    g
}

/// Keeps every hand and passes to P1's first priority in turn 1's precombat
/// main phase.
fn to_main_phase(g: &mut Game) {
    let p1 = PlayerId(0);
    let there = |g: &Game| {
        let turn = g.state().turn();
        turn.number() == 1
            && turn.step() == Step::PrecombatMain
            && g.pending()
                .is_some_and(|d| d.player == p1 && d.kind.tag() == "Priority")
    };
    // Option 0 keeps every hand and passes every priority.
    while !there(g) {
        assert!(
            g.pending().is_some(),
            "the game ended before turn 1's main phase"
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Creates `card` for `owner` in `zone` through the pipeline (a stack object
/// gets a stack item cast by its owner), then asks the pending decision again.
pub(crate) fn put(g: &mut Game, card: DefId, owner: PlayerId, zone: ZoneId) -> ObjectId {
    // The card joins its owner's deck, so the invariants still hold.
    let creates = g.pool().get(card).creates().to_vec();
    g.runtime_mut().add_card(card, owner);
    g.runtime_mut().add_creates(&creates);
    let id = if zone == ZoneId::Stack {
        let in_hand = g.create_object(card, owner, ZoneId::Hand(owner), Place::Top);
        let cast = MoveCause::Cast {
            caster: owner,
            face: 0,
        };
        g.move_object(
            MoveRequest::new(in_hand, ZoneId::Stack)
                .controller(owner)
                .cause(cast),
        )
        .moved()
        .unwrap_or_else(|| panic!("{card:?} could not be cast"))
    } else {
        g.create_object(card, owner, zone, Place::Top)
    };
    g.ask_again();
    id
}

/// Puts cards of these names on top of `p`'s library, the first one on top.
pub(crate) fn stack_library(g: &mut Game, p: PlayerId, top_first: &[&str]) {
    for name in top_first.iter().rev() {
        let card = g
            .pool()
            .by_name(name)
            .unwrap_or_else(|| panic!("no {name:?} in the game's pool"));
        put(g, card, p, ZoneId::Library(p));
    }
}

/// Runs the effect and spend tasks on top of the task stack to the end,
/// as the engine would once a decision has been answered; the first other
/// task stays. For tests that call a procedure which pushes tasks.
pub(crate) fn run_pushed(g: &mut Game) {
    loop {
        match g.state_mut().procedure_mut().pop_task() {
            Some(Task::Effect(t)) => g.effect_step(t),
            Some(Task::SpendMana {
                player,
                spend,
                spell,
            }) => g.spend_mana_for(player, spend, spell),
            Some(other) => {
                g.push_task(other);
                break;
            }
            None => break,
        }
    }
}

/// Applies the first option with this label; panics if there is none.
pub(crate) fn choose(g: &mut Game, label: &str) {
    let labels = g.option_labels();
    let Some(i) = labels.iter().position(|l| l == label) else {
        panic!("no option {label:?} among {labels:?}");
    };
    let option = u32::try_from(i).unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
}

/// Chooses `Cast {card}`, then each target label in order, then the first payment plan.
pub(crate) fn cast(g: &mut Game, card: &str, targets: &[&str]) {
    choose(g, &format!("Cast {card}"));
    for target in targets {
        choose(g, target);
    }
    let tag = g.pending().map(|d| d.kind.tag());
    assert_eq!(tag, Some("PayMana"), "casting {card}");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
}

/// Option 0 while the decision is Priority and the stack is not empty.
pub(crate) fn pass_until_resolved(g: &mut Game) {
    while g.pending().is_some_and(|d| d.kind.tag() == "Priority") && !g.state().stack().is_empty() {
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Option 0 until `stop` holds (or the game ends), checking every decision
/// on the way as [`answer`] does.
pub(crate) fn pass_until(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    while g.pending().is_some() && !stop(g) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Checks that the pending decision asks the same when asked again (Q55),
/// then applies the option with this label, as [`choose`] does.
pub(crate) fn answer(g: &mut Game, label: &str) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    choose(g, label);
}

/// The pending decision's tag, player and rule; panics if the game is over.
pub(crate) fn asked(g: &Game) -> (&'static str, PlayerId, String) {
    let d = g.pending().unwrap_or_else(|| panic!("the game is over"));
    (d.kind.tag(), d.player, d.cr.to_string())
}

/// Whether the pending decision offers an option with this label.
pub(crate) fn offered(g: &Game, label: &str) -> bool {
    g.option_labels().iter().any(|l| l == label)
}

/// `p`'s mana pool: W, U, B, R, G, C.
pub(crate) fn mana_pool(g: &Game, p: PlayerId) -> [u32; 6] {
    g.state().player(p).map_or([0; 6], |s| s.mana_pool().0)
}

/// Whether `id` is tapped.
pub(crate) fn tapped(g: &Game, id: ObjectId) -> bool {
    g.state().object(id).is_some_and(GameObject::tapped)
}

/// `p`'s life total.
pub(crate) fn life(g: &Game, p: PlayerId) -> i64 {
    g.state().player(p).map_or(0, PlayerState::life)
}

/// The card names in zone `z`, in its order.
pub(crate) fn zone_names(g: &Game, z: ZoneId) -> Vec<String> {
    g.state()
        .zone(z)
        .iter()
        .filter_map(|id| g.state().object(*id))
        .map(|o| g.pool().card_name(o.card()).to_owned())
        .collect()
}

/// `p`'s priority in `step` of turn `turn`.
pub(crate) fn priority_in(turn: u32, step: Step, p: PlayerId) -> impl Fn(&Game) -> bool {
    move |g| {
        g.state().turn().number() == turn
            && g.state().turn().step() == step
            && g.pending()
                .is_some_and(|d| d.player == p && d.kind.tag() == "Priority")
    }
}

/// The steps that began since event `from`, in order.
pub(crate) fn steps_began(g: &Game, from: usize) -> Vec<Step> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            crate::events::Event::StepBegan { step } => Some(*step),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::DefId;

    const P1: PlayerId = PlayerId(0);

    #[test] // CR 601.2, CR 601.2h
    fn cast_chooses_the_targets_then_the_first_payment_plan() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target P2"]);
        assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Bolt"]);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    }

    #[test]
    fn pass_until_stops_once_the_condition_holds() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(g.state().turn().number(), 2);
        assert!(g.pending().is_some());
    }

    #[test]
    fn extra_starts_with_the_e3_cards() {
        let (e3, extra) = (e3(), extra());
        assert!(extra.len() >= e3.len());
        for i in 0..u32::try_from(e3.len()).unwrap_or_else(|e| panic!("{e}")) {
            assert_eq!(extra.card_name(DefId(i)), e3.card_name(DefId(i)));
        }
    }

    /// Test Rod is also in mettle-parity's `cards/rod.yaml` (plan E3b, task 9).
    /// mettle-core can't depend on mettle-parity, so it reads the file and
    /// pins the two copies equal.
    #[test]
    fn test_rod_matches_the_parity_copy() {
        const PARITY: &str = include_str!("../../mettle-parity/cards/rod.yaml");
        let tail = |s: &'static str| -> Vec<&'static str> {
            let at = s
                .find("- name: Test Rod")
                .unwrap_or_else(|| panic!("no Test Rod"));
            s[at..]
                .lines()
                .map(str::trim_end)
                .filter(|l| !l.is_empty())
                .collect()
        };
        assert_eq!(tail(PARITY), tail(TEST_ONLY_YAML));
    }

    /// Parity Bloom is mettle-parity's `cards/bloom.yaml` (plan E4b, Task 9),
    /// which both engines read in parity: the two copies stay equal.
    #[test]
    fn parity_bloom_matches_the_parity_copy() {
        const PARITY: &str = include_str!("../../mettle-parity/cards/bloom.yaml");
        let tail = |s: &'static str| -> Vec<&'static str> {
            let at = s
                .find("- name: Parity Bloom")
                .unwrap_or_else(|| panic!("no Parity Bloom"));
            s[at..]
                .lines()
                .map(str::trim_end)
                .filter(|l| !l.is_empty())
                .collect()
        };
        assert_eq!(tail(PARITY), tail(PARITY_BLOOM_YAML));
    }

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
