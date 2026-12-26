use mettle_cards::ir;
use mettle_core::{
    AbilitySlot, CardInput, CardPool, DefId, EngineAbility, FaceInput, Layout, ManaType,
};
use mettle_types::{Colors, ManaCost};

fn face(name: &str) -> FaceInput {
    FaceInput {
        name: name.into(),
        mana_cost: None::<ManaCost>,
        type_line: Default::default(),
        colors: Colors::COLORLESS,
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::new(),
    }
}

fn input() -> CardInput {
    CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        color_identity: Colors::COLORLESS,
        faces: Vec::new(),
    }
}

fn land(name: &str, type_line: &str, abilities: Vec<ir::Ability>) -> CardInput {
    CardInput {
        faces: vec![FaceInput {
            type_line: type_line.parse().unwrap_or_default(),
            abilities,
            ..face(name)
        }],
        ..input()
    }
}

/// `{T}: Add <symbol>.`, the same shape as `kiln_engine::card::tap_for`.
fn tap_for(symbol: &str) -> ir::Ability {
    ir::Ability::Activated(ir::ActivatedAbility {
        cost: vec![ir::CostPart::Tap],
        targets: Vec::new(),
        effect: ir::Effect::AddMana {
            mana: ir::ManaSpec::Fixed(symbol.into()),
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

fn pool(inputs: &[CardInput]) -> CardPool {
    CardPool::from_inputs(inputs).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn basic_land_gets_its_intrinsic_mana_ability() {
    // CR 305.6
    let pool = pool(&[land("Test Forest", "Basic Land — Forest", vec![])]);
    let face = pool.get(DefId(0)).front();
    assert!(face.is_land());
    let m = face.mana_abilities();
    assert_eq!(m.len(), 1);
    assert_eq!(
        m[0].slot,
        AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Green))
    );
    assert_eq!(m[0].bags.as_slice(), &[[0, 0, 0, 0, 1, 0]]);
    assert!(m[0].tap_only);
}

#[test]
fn printed_mana_abilities_come_before_intrinsic_ones() {
    let pool = pool(&[land(
        "Test Dual",
        "Land — Forest Island",
        vec![tap_for("{C}")],
    )]);
    let slots: Vec<AbilitySlot> = pool
        .get(DefId(0))
        .front()
        .mana_abilities()
        .iter()
        .map(|m| m.slot)
        .collect();
    assert_eq!(
        slots,
        vec![
            AbilitySlot::Printed(0),
            AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Blue)),
            AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Green)),
        ]
    );
}

#[test]
fn unsupported_card_types_and_abilities_name_the_plan() {
    let walker = CardInput {
        faces: vec![FaceInput {
            type_line: "Planeswalker — Tester".parse().unwrap_or_default(),
            ..face("Test Walker")
        }],
        ..input()
    };
    let err = CardPool::from_inputs(&[walker])
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        err.contains("Test Walker") && err.ends_with("card type planeswalker (plan E4)"),
        "{err}"
    );
}

#[test] // CR 702.124a, decided 10 of plan E4f
fn partner_is_accepted_and_partner_with_is_refused() {
    let with = |k: ir::Keyword| {
        CardPool::from_inputs(&[land(
            "Test Pair Land",
            "Land",
            vec![ir::Ability::Keyword(k)],
        )])
    };
    // Partner does nothing in a game: it makes no ability.
    let pool = with(ir::Keyword::Partner).unwrap_or_else(|e| panic!("{e}"));
    assert!(pool.get(DefId(0)).front().mana_abilities().is_empty());
    let err = with(ir::Keyword::PartnerWith("Test Twin".into()))
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        err.ends_with("ability 0: keyword partner with (plan E4)"),
        "{err}"
    );
}

#[test]
fn triggered_abilities_lower_and_number_from_one() {
    // CR 603.1: "When this enters, draw a card."
    let herald = CardInput {
        faces: vec![FaceInput {
            type_line: "Enchantment".parse().unwrap_or_default(),
            abilities: vec![
                ir::Ability::Keyword(ir::Keyword::Flash),
                ir::Ability::Triggered(ir::TriggeredAbility {
                    trigger: ir::Trigger::Enters(ir::ObjectFilter {
                        this: true,
                        ..Default::default()
                    }),
                    condition: None,
                    targets: Vec::new(),
                    effect: ir::Effect::Draw {
                        who: ir::PlayerRef::You,
                        amount: ir::Quantity::Fixed(1),
                    },
                    resolves_anyway: false,
                }),
            ],
            ..face("Test Omen")
        }],
        ..input()
    };
    let pool = pool(&[herald]);
    assert!(pool.get(DefId(0)).front().mana_abilities().is_empty());
    // L1: labels and summaries count abilities from 1.
    assert_eq!(AbilitySlot::Printed(1).number(), 2);
    assert_eq!(
        AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Green)).number(),
        0
    );
}

#[test]
fn pool_ids_follow_input_order_and_names_resolve() {
    let pool = pool(&[
        land("Test Plains", "Basic Land — Plains", vec![]),
        land("Test Island", "Basic Land — Island", vec![]),
    ]);
    assert_eq!(pool.by_name("Test Island"), Some(DefId(1)));
    assert_eq!(pool.card_name(DefId(1)), "Test Island");
    assert_eq!(pool.name(pool.get(DefId(0)).front().name()), "Test Plains");
    assert_eq!(pool.len(), 2);
}

#[test]
fn duplicate_names_are_rejected() {
    let p = land("Test Plains", "Basic Land — Plains", vec![]);
    let err = CardPool::from_inputs(&[p.clone(), p])
        .err()
        .map(|e| e.reason)
        .unwrap_or_default();
    assert!(err.contains("duplicate card name"));
}
