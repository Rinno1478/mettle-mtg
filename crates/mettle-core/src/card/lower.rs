//! Compiles a [`CardInput`] into a [`CardDef`]. E1 supports lands whose
//! printed abilities are all "{T}: Add one mana"; E2 adds creatures,
//! instants and sorceries with plain mana costs.

use mettle_cards::ir::{
    self, Ability, ActivatedAbility, CostPart, Effect, Keyword, ManaSpec, ObjectFilter, ObjectRef,
    ObjectSet, PlayerRef, Quantity, Recipient, SpellAbility, TargetKind, Timing,
};
use mettle_types::CardType;
use smallvec::{SmallVec, smallvec};

use super::{
    AbilitySlot, CardDef, CardInput, EngineAbility, FaceDef, Filter, Keywords, Layout,
    ManaAbilityDef, ManaBag, ManaType, Names, SpellDef, SpellEffect, TargetSpec, Unsupported,
    supertype_bit, type_bit,
};
use crate::cost::CostReq;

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
    let ty = &face.type_line;
    let is_land = ty.has_type(CardType::Land);
    let is_creature = ty.has_type(CardType::Creature);
    let is_spell = ty.has_type(CardType::Instant) || ty.has_type(CardType::Sorcery);
    let runnable = |t: &CardType| {
        matches!(
            t,
            CardType::Land | CardType::Creature | CardType::Instant | CardType::Sorcery
        )
    };
    if !ty.card_types.iter().all(runnable) {
        return Err(unsupported(
            "only lands, creatures, instants and sorceries before plan E3".into(),
        ));
    }
    let cost = match (&face.mana_cost, is_land) {
        (Some(c), false) => Some(CostReq::from_cost(c).ok_or_else(|| {
            unsupported("mana cost: only generic, colored and {C} symbols before plan E3".into())
        })?),
        _ => None,
    };
    if is_creature && (face.power.is_none() || face.toughness.is_none()) {
        return Err(unsupported(
            "creature needs a fixed power and toughness before plan E4".into(),
        ));
    }
    let mut keywords = Keywords::default();
    for (i, ability) in face.abilities.iter().enumerate() {
        if let Ability::Keyword(k) = ability {
            match k {
                Keyword::Defender => keywords = keywords.with(Keywords::DEFENDER),
                _ => {
                    return Err(unsupported(format!(
                        "ability {i}: keyword {k:?}: only defender before plan E4"
                    )));
                }
            }
        }
    }
    let mut mana_abilities = Vec::new();
    let mut spell = None;
    for (i, ability) in face.abilities.iter().enumerate() {
        let slot = AbilitySlot::Printed(u16::try_from(i).unwrap_or(u16::MAX));
        if matches!(ability, Ability::Keyword(_)) {
            continue;
        }
        if let Some(t) = tap_for_one_mana(ability) {
            if is_creature {
                return Err(unsupported(format!(
                    "ability {i}: a creature's mana ability needs summoning sickness (plan E4)"
                )));
            }
            if is_spell {
                return Err(not_yet(&unsupported, i));
            }
            mana_abilities.push(mana_ability(slot, t));
        } else if is_spell && spell.is_none() {
            spell = Some(spell_def(ability).ok_or_else(|| not_yet(&unsupported, i))?);
        } else if is_land {
            return Err(unsupported(format!(
                "ability {i}: only \"{{T}}: Add one mana\" before plan E3"
            )));
        } else {
            return Err(not_yet(&unsupported, i));
        }
    }
    if is_spell && spell.is_none() {
        return Err(unsupported(
            "an instant or a sorcery needs one spell ability".into(),
        ));
    }
    // CR 305.6: each basic land type carries its own mana ability.
    for (_, color) in face.type_line.basic_land_types() {
        let t = ManaType::of_color(color);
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
            cost,
            keywords,
            spell,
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

fn not_yet(unsupported: &dyn Fn(String) -> Unsupported, i: usize) -> Unsupported {
    unsupported(format!("ability {i}: not supported before plan E3"))
}

/// The spell ability, if it is one of E2's four shapes with nothing extra.
fn spell_def(ability: &Ability) -> Option<SpellDef> {
    let Ability::Spell(SpellAbility {
        targets,
        effect,
        alternative_costs,
        additional_costs,
        per_extra_target,
        cost_reduction,
    }) = ability
    else {
        return None;
    };
    if !(alternative_costs.is_empty()
        && additional_costs.is_empty()
        && per_extra_target.is_empty()
        && cost_reduction.is_none())
    {
        return None;
    }
    let specs: SmallVec<[TargetSpec; 1]> =
        targets.iter().map(target_spec).collect::<Option<_>>()?;
    let fixed = |q: &Quantity| match q {
        Quantity::Fixed(n) => u32::try_from(*n).ok(),
        Quantity::Expr(_) => None,
    };
    let (want_targets, effect) = match effect {
        Effect::DealDamage {
            to: Recipient::Target(0),
            amount,
        } => (1, SpellEffect::DamageTarget(fixed(amount)?)),
        Effect::Destroy(ObjectSet::One(ObjectRef::Target(0))) => (1, SpellEffect::DestroyTarget),
        Effect::Draw {
            who: PlayerRef::You,
            amount,
        } => (0, SpellEffect::Draw(fixed(amount)?)),
        Effect::GainLife {
            who: PlayerRef::You,
            amount,
        } => (0, SpellEffect::GainLife(fixed(amount)?)),
        _ => return None,
    };
    (specs.len() == want_targets).then_some(SpellDef {
        targets: specs,
        effect,
    })
}

/// Exactly one "any target" or "target creature".
fn target_spec(t: &ir::TargetSpec) -> Option<TargetSpec> {
    if t.up_to.is_some() {
        return None;
    }
    let creature = ObjectFilter {
        types: vec!["creature".into()],
        ..ObjectFilter::default()
    };
    let filter = match &t.what {
        TargetKind::Any => Filter::ANY,
        TargetKind::Object(f) if *f == creature => Filter::CREATURE,
        _ => return None,
    };
    Some(TargetSpec { filter })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardPool;
    use crate::testing::{
        BLAST, BOLT, INSIGHT, MURDER, RENEWAL, STUDY, WALL, card, damage_any, keyword, spells,
        tap_for,
    };

    #[test]
    fn the_e2_cards_lower() {
        let pool = spells();
        assert_eq!(pool.len(), 13);
        let face = |d| &pool.get(d).faces()[0];
        assert_eq!(face(WALL).spell, None);
        assert!(face(WALL).keywords.has(Keywords::DEFENDER));
        assert_eq!((face(WALL).power, face(WALL).toughness), (Some(0), Some(4)));
        let bolt = face(BOLT)
            .spell
            .as_ref()
            .unwrap_or_else(|| panic!("a spell"));
        assert_eq!(
            (bolt.targets[0].filter, bolt.effect),
            (Filter::ANY, SpellEffect::DamageTarget(3))
        );
        let murder = face(MURDER)
            .spell
            .as_ref()
            .unwrap_or_else(|| panic!("a spell"));
        assert_eq!(
            (murder.targets[0].filter, murder.effect),
            (Filter::CREATURE, SpellEffect::DestroyTarget)
        );
        assert_eq!(
            face(STUDY)
                .spell
                .as_ref()
                .map(|s| (s.targets.len(), s.effect)),
            Some((0, SpellEffect::Draw(3)))
        );
        assert_eq!(
            (
                face(BLAST).cost.map(|c| c.total()),
                face(INSIGHT).spell.as_ref().map(|s| s.effect)
            ),
            (Some(3), Some(SpellEffect::Draw(2)))
        );
        assert_eq!(face(RENEWAL).cost.map(|c| c.colored), Some([1, 0, 0, 0, 0]));
    }

    #[test]
    fn lower_names_what_it_cannot_run_yet() {
        // An artifact; a flier; an X spell; a creature that taps for mana.
        for (input, reason) in [
            (
                card(
                    "Test Golem",
                    "{3}",
                    "Artifact Creature — Golem",
                    Some((2, 2)),
                    vec![],
                ),
                "only lands, creatures, instants and sorceries",
            ),
            (
                card(
                    "Test Bird",
                    "{1}{U}",
                    "Creature — Bird",
                    Some((1, 1)),
                    vec![keyword(Keyword::Flying)],
                ),
                "keyword Flying: only defender",
            ),
            (
                card(
                    "Test Fireball",
                    "{X}{R}",
                    "Sorcery",
                    None,
                    vec![damage_any(1)],
                ),
                "mana cost: only generic, colored and {C}",
            ),
            (
                card(
                    "Test Elf",
                    "{G}",
                    "Creature — Elf Druid",
                    Some((1, 1)),
                    vec![tap_for("{G}")],
                ),
                "needs summoning sickness",
            ),
            (
                card("Test Blob", "{1}", "Creature — Blob", None, vec![]),
                "creature needs a fixed power and toughness",
            ),
            (
                card("Test Dud", "{1}", "Instant", None, vec![]),
                "an instant or a sorcery needs one spell ability",
            ),
            (
                card(
                    "Test Twin",
                    "{1}",
                    "Instant",
                    None,
                    vec![damage_any(1), damage_any(2)],
                ),
                "ability 1: not supported before plan E3",
            ),
        ] {
            let e = CardPool::from_inputs(&[input])
                .err()
                .unwrap_or_else(|| panic!("{reason}"));
            assert!(e.reason.contains(reason), "{e}");
        }
    }
}
