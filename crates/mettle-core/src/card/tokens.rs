//! Token definitions as card inputs (decided 7, K8): the predefined tokens
//! (CR 111.10a, CR 111.10b, CR 111.10f) and creature tokens (CR 111.4). The
//! pool lowers them like any card and puts them after the inputs.

use mettle_cards::ir::{
    self, Ability, ActivatedAbility, CostPart, Effect, ManaSpec, ObjectRef, ObjectSet, PlayerRef,
    Quantity, Timing,
};
use mettle_types::{Colors, ManaCost};

use super::{CardInput, FaceInput, Layout};

/// "{cost}, Sacrifice this: {effect}" as an ability.
fn sacrificing(mut cost: Vec<CostPart>, effect: Effect) -> Ability {
    cost.push(CostPart::Sacrifice(ObjectSet::One(ObjectRef::This)));
    Ability::Activated(ActivatedAbility {
        cost,
        targets: Vec::new(),
        effect,
        timing: Timing::Any,
        once_per_turn: false,
        condition: None,
        zone: None,
        cost_reduction: None,
    })
}

/// A token's face: no mana cost (CR 111.4), so no loyalty and no Oracle id.
fn token_input(
    name: &str,
    type_line: &str,
    colors: Colors,
    pt: Option<(i32, i32)>,
    abilities: Vec<Ability>,
) -> CardInput {
    CardInput {
        oracle_id: None,
        layout: Layout::Normal,
        color_identity: Colors::COLORLESS,
        faces: vec![FaceInput {
            name: name.to_owned(),
            mana_cost: None::<ManaCost>,
            type_line: type_line.parse().unwrap_or_default(),
            colors,
            power: pt.map(|(p, _)| p),
            toughness: pt.map(|(_, t)| t),
            loyalty: None,
            abilities,
        }],
    }
}

/// K8: the predefined tokens (CR 111.10a, b, f) as inputs; `None` for any
/// other name. Each is a colorless artifact (CR 111.10).
pub(crate) fn predefined(name: &str) -> Option<CardInput> {
    let ability = match name {
        // CR 111.10a
        "Treasure" => sacrificing(
            vec![CostPart::Tap],
            Effect::AddMana {
                mana: ManaSpec::AnyColor(Quantity::Fixed(1)),
                spend_only_on: None,
                uncounterable: false,
                to: None,
            },
        ),
        // CR 111.10b
        "Food" => sacrificing(
            vec![CostPart::Mana("{2}".into()), CostPart::Tap],
            Effect::GainLife {
                who: PlayerRef::You,
                amount: Quantity::Fixed(3),
            },
        ),
        // CR 111.10f
        "Clue" => sacrificing(
            vec![CostPart::Mana("{2}".into())],
            Effect::Draw {
                who: PlayerRef::You,
                amount: Quantity::Fixed(1),
            },
        ),
        _ => return None,
    };
    Some(token_input(
        name,
        &format!("Artifact — {name}"),
        Colors::COLORLESS,
        None,
        vec![ability],
    ))
}

/// K8, CR 111.4: a creature token's input; `None` for a predefined token's
/// spec. Its name is `name`, else its subtypes and "Token"; its abilities
/// are its keywords.
pub(crate) fn creature_token(spec: &ir::TokenSpec) -> Option<CardInput> {
    let ir::TokenSpec::Creature {
        power,
        toughness,
        colors,
        subtypes,
        keywords,
        name,
    } = spec
    else {
        return None;
    };
    let subtypes = subtypes.join(" ");
    let name = name.clone().unwrap_or_else(|| format!("{subtypes} Token"));
    Some(token_input(
        &name,
        &format!("Creature — {subtypes}"),
        colors.parse().unwrap_or(Colors::COLORLESS),
        Some((*power, *toughness)),
        keywords.iter().cloned().map(Ability::Keyword).collect(),
    ))
}

/// CR 701.47a: the token amassing `subtype` makes, a 0/0 black [subtype]
/// Army creature token, as the old engine's `amass_token` (`card.rs`
/// 1108-1117, L10); named by decided 7's rule ("Zombie Army Token").
pub(crate) fn army_token(subtype: &str) -> ir::TokenSpec {
    ir::TokenSpec::Creature {
        power: 0,
        toughness: 0,
        colors: "B".into(),
        subtypes: vec![subtype.to_owned(), "Army".into()],
        keywords: Vec::new(),
        name: None,
    }
}

/// CR 707.2, CR 111.2, N14: the pool's one container for the tokens that are
/// copies: a colorless 0/0 creature token with no abilities, "Copy token",
/// whose characteristics a copy effect then replaces (plan E4d, decided 7).
pub(crate) fn copy_token_input() -> CardInput {
    token_input(
        "Copy token",
        "Creature",
        Colors::COLORLESS,
        Some((0, 0)),
        Vec::new(),
    )
}

/// The input of any token spec; `None` for a predefined token the engine
/// doesn't define.
pub(crate) fn token_def_input(spec: &ir::TokenSpec) -> Option<CardInput> {
    match spec {
        ir::TokenSpec::Predefined(name) => predefined(name),
        creature => creature_token(creature),
    }
}

#[cfg(test)]
mod tests {
    use mettle_cards::ir;
    use mettle_types::{CardType, Color, Colors};

    use super::*;
    use crate::card::{CardPool, Keywords};
    use crate::ids::DefId;
    use crate::testing::e4a;

    fn lowered(names: &[&str]) -> CardPool {
        let inputs: Vec<CardInput> = names
            .iter()
            .map(|n| predefined(n).unwrap_or_else(|| panic!("no predefined {n}")))
            .collect();
        CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test] // CR 111.10a, CR 111.10b, CR 111.10f
    fn predefined_tokens_lower() {
        for name in ["Treasure", "Food", "Clue"] {
            let input = predefined(name).unwrap_or_else(|| panic!("no {name}"));
            let face = &input.faces[0];
            assert_eq!(face.type_line.to_string(), format!("Artifact — {name}"));
            assert_eq!(face.colors, Colors::COLORLESS, "{name}");
            assert!(face.mana_cost.is_none(), "{name}");
        }
        assert!(predefined("Blood").is_none());
        let pool = lowered(&["Treasure", "Food", "Clue"]);
        let face = |i: u32| pool.get(DefId(i)).front();
        assert!(face(0).has_type(CardType::Artifact));
        // Treasure: a mana ability, but its cost is not only {T} (decided 7).
        assert_eq!(face(0).mana_abilities.len(), 1);
        assert!(!face(0).mana_abilities[0].tap_only);
        assert!(face(0).activated.is_empty());
        // Food and Clue use the stack.
        for i in [1, 2] {
            assert_eq!(face(i).activated.len(), 1, "{i}");
            assert!(face(i).mana_abilities.is_empty(), "{i}");
        }
        assert!(face(1).activated[0].cost.taps_source());
        assert!(!face(2).activated[0].cost.taps_source());
    }

    #[test] // CR 111.4
    fn a_creature_tokens_name_is_its_subtypes_plus_token() {
        let pool = e4a();
        let beast = pool.get(DefId(91));
        assert!(beast.is_token());
        assert_eq!(pool.card_name(DefId(91)), "Beast Token");
        let face = beast.front();
        assert!(face.has_type(CardType::Creature) && !face.has_type(CardType::Artifact));
        assert_eq!((face.power, face.toughness), (Some(3), Some(3)));
        assert_eq!(face.colors, Colors::single(Color::Green));
        assert_eq!(face.subtypes.len(), 1);
        assert!(face.mana_cost.is_none() && face.activated.is_empty());
        // The input says the same, with two subtypes, a name and a keyword.
        let spec = ir::TokenSpec::Creature {
            power: 1,
            toughness: 2,
            colors: "WU".into(),
            subtypes: vec!["Bird".into(), "Soldier".into()],
            keywords: vec![ir::Keyword::Flying],
            name: None,
        };
        let input = creature_token(&spec).unwrap_or_else(|| panic!("no input"));
        assert_eq!(input.faces[0].name, "Bird Soldier Token");
        assert_eq!(
            input.faces[0].type_line.to_string(),
            "Creature — Bird Soldier"
        );
        let named = ir::TokenSpec::Creature {
            power: 1,
            toughness: 2,
            colors: String::new(),
            subtypes: vec!["Bird".into(), "Soldier".into()],
            keywords: vec![ir::Keyword::Flying],
            name: Some("Servo".into()),
        };
        let input = creature_token(&named).unwrap_or_else(|| panic!("no input"));
        assert_eq!(input.faces[0].name, "Servo");
        assert_eq!(input.faces[0].colors, Colors::COLORLESS);
        let pool = CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
        assert!(pool.get(DefId(0)).front().keywords.has(Keywords::FLYING));
        assert!(creature_token(&ir::TokenSpec::Predefined("Treasure".into())).is_none());
    }

    #[test] // CR 701.47a, CR 111.4, decided 7
    fn an_army_token_is_a_black_zero_zero_army_of_the_subtype() {
        let input = creature_token(&army_token("Zombie")).unwrap_or_else(|| panic!("no input"));
        let face = &input.faces[0];
        assert_eq!(face.name, "Zombie Army Token");
        assert_eq!(face.type_line.to_string(), "Creature — Zombie Army");
        assert_eq!(face.colors, Colors::single(Color::Black));
        assert_eq!((face.power, face.toughness), (Some(0), Some(0)));
        assert!(face.abilities.is_empty() && face.mana_cost.is_none());
    }
}
