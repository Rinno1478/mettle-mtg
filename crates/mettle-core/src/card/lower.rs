//! Compiles a [`CardInput`] into a [`CardDef`]. E1 supports lands whose
//! printed abilities are all "{T}: Add one mana".

use mettle_cards::ir::{Ability, ActivatedAbility, CostPart, Effect, ManaSpec, Timing};
use mettle_types::{CardType, Color};
use smallvec::smallvec;

use super::{
    AbilitySlot, CardDef, CardInput, EngineAbility, FaceDef, Layout, ManaAbilityDef, ManaBag,
    ManaType, Names, Unsupported, supertype_bit, type_bit,
};

pub(crate) fn lower(input: &CardInput, names: &mut Names) -> Result<CardDef, Unsupported> {
    let name = input.faces.first().map_or("", |f| f.name.as_str());
    let unsupported = |reason: String| Unsupported {
        name: name.to_owned(),
        reason,
    };
    let [face] = input.faces.as_slice() else {
        return Err(unsupported("only single-face cards before plan E3".into()));
    };
    if input.layout != Layout::Normal {
        return Err(unsupported("only single-face cards before plan E3".into()));
    }
    if !face.type_line.has_type(CardType::Land) {
        return Err(unsupported("only lands before plan E2".into()));
    }
    let mut mana_abilities = Vec::new();
    for (i, ability) in face.abilities.iter().enumerate() {
        let slot = AbilitySlot::Printed(u16::try_from(i).unwrap_or(u16::MAX));
        match tap_for_one_mana(ability) {
            Some(t) => mana_abilities.push(mana_ability(slot, t)),
            None => {
                return Err(unsupported(format!(
                    "ability {i}: only \"{{T}}: Add one mana\" before plan E3"
                )));
            }
        }
    }
    // CR 305.6: each basic land type carries its own mana ability.
    for (_, color) in face.type_line.basic_land_types() {
        let t = mana_type_of(color);
        mana_abilities.push(mana_ability(
            AbilitySlot::Engine(EngineAbility::BasicLandMana(t)),
            t,
        ));
    }
    let types = face
        .type_line
        .card_types
        .iter()
        .fold(0, |m, t| m | type_bit(*t));
    let supertypes = face
        .type_line
        .supertypes
        .iter()
        .fold(0, |m, t| m | supertype_bit(*t));
    let mut subtypes: Vec<u32> = face
        .type_line
        .subtypes
        .iter()
        .map(|s| names.subtype(s.as_str()))
        .collect();
    subtypes.sort_unstable();
    subtypes.dedup();
    Ok(CardDef {
        layout: input.layout,
        faces: vec![FaceDef {
            name: names.name(&face.name),
            mana_cost: face.mana_cost.clone(),
            types,
            supertypes,
            subtypes,
            colors: face.colors,
            power: face.power,
            toughness: face.toughness,
            loyalty: face.loyalty,
            mana_abilities,
        }],
    })
}

fn mana_ability(slot: AbilitySlot, t: ManaType) -> ManaAbilityDef {
    let mut bag: ManaBag = [0; 6];
    bag[t.index()] = 1;
    ManaAbilityDef {
        slot,
        bags: smallvec![bag],
        tap_only: true,
    }
}

fn mana_type_of(c: Color) -> ManaType {
    match c {
        Color::White => ManaType::White,
        Color::Blue => ManaType::Blue,
        Color::Black => ManaType::Black,
        Color::Red => ManaType::Red,
        Color::Green => ManaType::Green,
    }
}

/// The mana type of "{T}: Add {X}" (one fixed symbol, nothing else), if the
/// ability is exactly that.
fn tap_for_one_mana(ability: &Ability) -> Option<ManaType> {
    let Ability::Activated(ActivatedAbility {
        cost,
        targets,
        effect,
        timing,
        once_per_turn,
        condition,
        zone,
        cost_reduction,
    }) = ability
    else {
        return None;
    };
    let Effect::AddMana {
        mana: ManaSpec::Fixed(symbol),
        spend_only_on: None,
        uncounterable: false,
        to: None,
    } = effect
    else {
        return None;
    };
    let plain = matches!(cost.as_slice(), [CostPart::Tap])
        && targets.is_empty()
        && *timing == Timing::Any
        && !once_per_turn
        && condition.is_none()
        && zone.is_none()
        && cost_reduction.is_none();
    if !plain {
        return None;
    }
    ManaType::ALL.into_iter().find(|t| t.symbol() == symbol)
}
