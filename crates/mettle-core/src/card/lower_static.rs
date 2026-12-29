//! Compiles static abilities and replacement effects (decided 4): the kinds
//! the E4c cards use, and the layer static abilities of plan E4d (decided 7).
//! What else the IR can say is refused, naming the plan that brings it (E4,
//! until its last part). `lower` routes `Ability::Static` and
//! `Ability::Replacement` here.

use mettle_cards::ir::{
    Ability, BasePt as IrBasePt, Condition, CopyExcept as IrCopyExcept, Effect, ObjectFilter,
    ObjectRef, ObjectSet, PlayerRel, ReplaceEvent, ReplacementAbility, RuleMod, StaticAbility,
    StaticEffect,
};
use mettle_types::types::BASIC_LAND_TYPES;

use super::effect::{CopyExcept, Eff};
use super::lower::{Plan, words};
use super::lower_effect::{
    Grants, card_type_bits, layer_filter, player_rule, rel, replacement_cond, replacement_effect,
    replacement_qty, static_filter,
};
use super::{
    AbilitySlot, BasePt, EnterFilter, LAND_TYPES, LayerChange, LayerPart, LayerStaticDef, ManaType,
    Names, Replacement, ReplacementDef, RuleStatic, StaticDef,
};
use crate::counters::CounterKind;

fn slot(ability: usize) -> AbilitySlot {
    AbilitySlot::Printed(u16::try_from(ability).unwrap_or(u16::MAX))
}

/// Something a later plan brings, in the shape of every refusal of ability
/// `ability` (its index on the face).
fn refuse<T>(ability: usize, what: &str) -> Result<T, String> {
    Err(format!("ability {ability}: {what} (plan {})", Plan::E4))
}

/// "This" alone, or the objects of a filter. A filter that names this and
/// more is judged as the old engine does not.
fn enter_filter(
    ability: usize,
    f: &ObjectFilter,
    names: &mut Names,
) -> Result<EnterFilter, String> {
    if f.this {
        let only_this = ObjectFilter {
            this: true,
            ..ObjectFilter::default()
        };
        if *f != only_this {
            return refuse(ability, "a filter that names this with other fields");
        }
        return Ok(EnterFilter::This);
    }
    Ok(EnterFilter::Other(static_filter(ability, f, names)?))
}

/// A static ability, compiled: one that changes the rules, or one that
/// changes characteristics (CR 613, plan E4d).
#[derive(Debug)]
pub(super) enum StaticLowered {
    Rule(StaticDef),
    Layer(LayerStaticDef),
}

/// Whether `e` changes characteristics rather than the rules (CR 613.1), the
/// ones E4d doesn't run included, so they are refused as layers.
fn is_layer(e: &StaticEffect) -> bool {
    matches!(
        e,
        StaticEffect::Pump { .. }
            | StaticEffect::Grant { .. }
            | StaticEffect::AddTypes { .. }
            | StaticEffect::RemoveTypes { .. }
            | StaticEffect::LoseAllAbilities { .. }
            | StaticEffect::SetBasePt { .. }
            | StaticEffect::Multi(_)
            | StaticEffect::LandType { .. }
    )
}

/// Compiles static ability `ability` (its index on the face), or says why it
/// can't yet (CR 604.1, CR 613, decided 4).
pub(super) fn static_def(
    ability: usize,
    s: &StaticAbility,
    names: &mut Names,
) -> Result<StaticLowered, String> {
    if is_layer(&s.effect) {
        return layer_def(ability, s, names).map(StaticLowered::Layer);
    }
    rule_def(ability, s, names).map(StaticLowered::Rule)
}

/// A layer static ability (plan E4d, decided 7): its parts in the order
/// written. It has no condition: a condition is judged against the printed
/// characteristics by the old engine (N3), which the layers don't repeat.
fn layer_def(
    ability: usize,
    s: &StaticAbility,
    names: &mut Names,
) -> Result<LayerStaticDef, String> {
    if s.condition.is_some() {
        return refuse(ability, "a layer static ability with a condition");
    }
    let parts = match &s.effect {
        StaticEffect::Multi(parts) => parts
            .iter()
            .map(|p| layer_part(ability, p, names))
            .collect::<Result<Vec<_>, _>>()?,
        one => vec![layer_part(ability, one, names)?],
    };
    // Ruling R-k: the layers fix one affected set per static ability and
    // reuse it (plan N3), so parts that affect different sets can't be run.
    if parts.windows(2).any(|w| w[0].affected != w[1].affected) {
        return refuse(
            ability,
            "a layer static ability whose parts affect different objects",
        );
    }
    Ok(LayerStaticDef {
        slot: slot(ability),
        parts,
    })
}

/// One part of a layer static ability: what it affects and what it changes
/// there (CR 613.1d, CR 613.1f, CR 613.4b, CR 613.4c).
fn layer_part(ability: usize, e: &StaticEffect, names: &mut Names) -> Result<LayerPart, String> {
    let base = |b: &IrBasePt| match b {
        IrBasePt::Fixed(n) => BasePt::Fixed(*n),
        IrBasePt::ManaValue => BasePt::ManaValue,
    };
    let (affected, change) = match e {
        StaticEffect::Pump {
            affected,
            power,
            toughness,
        } => (
            affected,
            LayerChange::Pump {
                power: *power,
                toughness: *toughness,
            },
        ),
        StaticEffect::AddTypes {
            affected,
            types,
            subtypes,
        } if subtypes.is_empty() => (
            affected,
            LayerChange::AddTypes(card_type_bits(ability, types, names)?),
        ),
        StaticEffect::AddTypes { .. } => {
            return refuse(ability, "a layer static ability adding subtypes");
        }
        StaticEffect::LoseAllAbilities { affected } => (affected, LayerChange::LoseAllAbilities),
        StaticEffect::SetBasePt {
            affected,
            power,
            toughness,
        } => (
            affected,
            LayerChange::SetBasePt {
                power: base(power),
                toughness: base(toughness),
            },
        ),
        StaticEffect::LandType {
            affected,
            land_type,
            replace,
        } => {
            if !LAND_TYPES.contains(&land_type.as_str()) {
                return refuse(
                    ability,
                    "a layer static ability with a land type that isn't one",
                );
            }
            // CR 305.6: a basic land type carries its mana ability.
            let mana = BASIC_LAND_TYPES
                .iter()
                .find(|(name, _)| *name == land_type)
                .map(|(_, color)| ManaType::of_color(*color));
            (
                affected,
                LayerChange::LandType {
                    subtype: names.subtype(land_type),
                    mana,
                    replace: *replace,
                },
            )
        }
        other => return refuse(ability, &format!("static ability {}", words(other))),
    };
    Ok(LayerPart {
        affected: layer_filter(ability, affected, names)?,
        change,
    })
}

/// Compiles the rule-changing static ability `ability` (its index on the
/// face), or says why it can't yet (CR 604.1, decided 4).
fn rule_def(ability: usize, s: &StaticAbility, names: &mut Names) -> Result<StaticDef, String> {
    let StaticAbility { effect, condition } = s;
    // Only a rule about casting or activating works on "your turn" alone;
    // the others are unconditional (plan E4c, decided 4).
    let (rule, may_be_your_turn) = match effect {
        StaticEffect::Rule(RuleMod::CantBeCountered) => (RuleStatic::CantBeCountered, false),
        StaticEffect::Rule(RuleMod::CreaturesEnteringDontTrigger) => {
            (RuleStatic::CreaturesEnteringDontTrigger, false)
        }
        // CR 723.2
        StaticEffect::Rule(RuleMod::ControlOpponentsWhileSearching) => {
            (RuleStatic::ControlSearches, false)
        }
        // CR 607.2a, CR 609.4b
        StaticEffect::Rule(RuleMod::MayPlayExiledWithThis { any_color_mana }) => (
            RuleStatic::PlayExiled {
                any_color: *any_color_mana,
            },
            false,
        ),
        StaticEffect::Rule(other) => {
            return refuse(ability, &format!("static ability {}", words(other)));
        }
        StaticEffect::PlayerRule { who, rule } => {
            let Some(rule) = player_rule(rule) else {
                return refuse(ability, &format!("player rule {}", words(rule)));
            };
            (
                RuleStatic::Player {
                    who: rel(*who),
                    rule,
                },
                false,
            )
        }
        // CR 614.10: only the draw step is skipped, as in the old engine.
        StaticEffect::SkipStep {
            who,
            step: mettle_cards::ir::StepName::Draw,
        } => (RuleStatic::SkipDraw { who: rel(*who) }, false),
        StaticEffect::SkipStep { .. } => {
            return refuse(ability, "skipping a step other than the draw step");
        }
        // CR 502.3
        StaticEffect::DoesntUntap(f) => (
            RuleStatic::DoesntUntap(enter_filter(ability, f, names)?),
            false,
        ),
        StaticEffect::CantCast { who, spells } => (
            RuleStatic::CantCast {
                who: rel(*who),
                spells: static_filter(ability, spells, names)?,
            },
            true,
        ),
        StaticEffect::CantActivate { who, sources } => {
            // `activation_blocker` judges permanents, so neither is read.
            for (unread, what) in [
                (sources.zone.is_some(), "zone"),
                (sources.named.is_some(), "named"),
            ] {
                if unread {
                    return refuse(ability, &format!("a CantActivate filter on {what}"));
                }
            }
            (
                RuleStatic::CantActivate {
                    who: rel(*who),
                    sources: static_filter(ability, sources, names)?,
                },
                true,
            )
        }
        other => {
            return refuse(ability, &format!("static ability {}", words(other)));
        }
    };
    let your_turn = match condition {
        None => false,
        Some(Condition::YourTurn) if may_be_your_turn => true,
        Some(c) => {
            return refuse(ability, &format!("static ability condition {}", words(c)));
        }
    };
    Ok(StaticDef {
        slot: slot(ability),
        rule,
        your_turn,
    })
}

/// A replacement ability, compiled: a replacement effect, or what the face
/// does with the cards a search finds (plan E4e, decided 7).
#[derive(Debug)]
pub(super) enum ReplacementLowered {
    Replacement(Box<ReplacementDef>),
    /// The name the found cards are exiled and linked under.
    SearchExile(u8),
}

/// Compiles replacement effect `ability` (its index on the face) of a land
/// or not, whose abilities are `face`, or says why it can't yet (CR 614.1,
/// decided 4). The abilities a copy effect grants go to `grants`.
pub(super) fn replacement_def(
    ability: usize,
    r: &ReplacementAbility,
    is_land: bool,
    face: &[Ability],
    grants: Grants<'_>,
    names: &mut Names,
) -> Result<ReplacementLowered, String> {
    let ReplacementAbility {
        event,
        instead,
        condition,
    } = r;
    let kind = match event {
        // CR 614.11: any condition lowers, as an effect's does.
        ReplaceEvent::WouldDraw {
            by,
            except_first_in_draw_step,
        } => Replacement::Draw {
            by: rel(*by),
            except_first_in_draw_step: *except_first_in_draw_step,
            condition: condition
                .as_ref()
                .map(|c| replacement_cond(ability, c, names))
                .transpose()?,
            instead: replacement_effect(ability, instead, names)?,
        },
        ReplaceEvent::WouldEnter(f) => match instead {
            // CR 707.5, CR 614.1c, on the entering object alone.
            Effect::EnterAsCopy { of, except } if f.this && !is_land && condition.is_none() => {
                enter_filter(ability, f, names)?;
                Replacement::EnterInstead(Eff::EnterAsCopy {
                    of: static_filter(ability, of, names)?,
                    except: copy_except(ability, except, grants, names)?,
                })
            }
            _ => enter_replacement(ability, f, instead, condition.as_ref(), names)?,
        },
        ReplaceEvent::WouldGoToGraveyard(_) => {
            return refuse(ability, "replacing a move to a graveyard");
        }
        ReplaceEvent::WouldFindWhileSearching(who) => {
            return search_exile(ability, *who, instead, condition.as_ref(), face, names)
                .map(ReplacementLowered::SearchExile);
        }
    };
    Ok(ReplacementLowered::Replacement(Box::new(ReplacementDef {
        slot: slot(ability),
        kind,
    })))
}

/// "If an opponent would find a card while searching, exile it" beside "you
/// control your opponents while they're searching" (CR 723.2, CR 607.2a):
/// only that shape lowers, to the name the found cards are linked under
/// (decided 7).
fn search_exile(
    ability: usize,
    who: PlayerRel,
    instead: &Effect,
    condition: Option<&Condition>,
    face: &[Ability],
    names: &mut Names,
) -> Result<u8, String> {
    let controls = face.iter().any(|a| {
        matches!(
            a,
            Ability::Static(StaticAbility {
                effect: StaticEffect::Rule(RuleMod::ControlOpponentsWhileSearching),
                condition: None,
            })
        )
    });
    match instead {
        Effect::Exile {
            what: ObjectSet::One(ObjectRef::Triggering),
            face_down: false,
            remember: Some(name),
        } if controls && who == PlayerRel::Opponent && condition.is_none() => names
            .remember(name)
            .ok_or_else(|| format!("ability {ability}: more than 256 remembered names")),
        _ => refuse(ability, "replacing what a search finds"),
    }
}

/// The exceptions of an entering copy (CR 707.9): subtypes and triggered
/// abilities, the latter compiled into the face's granted slots (the old
/// engine's hidden indexes).
fn copy_except(
    ability: usize,
    except: &IrCopyExcept,
    mut grants: Grants<'_>,
    names: &mut Names,
) -> Result<CopyExcept, String> {
    const OTHER: &str = "entering as a copy with other exceptions";
    let IrCopyExcept {
        types,
        subtypes,
        abilities,
        not_legendary,
        counters,
    } = except;
    if !types.is_empty() || *not_legendary || !counters.is_empty() {
        return refuse(ability, OTHER);
    }
    let mut out = CopyExcept {
        subtypes: subtypes.iter().map(|s| names.subtype(s)).collect(),
        ..CopyExcept::default()
    };
    for a in abilities {
        let Ability::Triggered(t) = a else {
            return refuse(ability, OTHER);
        };
        out.granted.push(grants.trigger(ability, t, names)?);
    }
    Ok(out)
}

/// "If [objects] would enter" (CR 614.1c, CR 614.12): it enters tapped, or
/// with counters, or something else happens instead.
fn enter_replacement(
    ability: usize,
    f: &ObjectFilter,
    instead: &Effect,
    condition: Option<&Condition>,
    names: &mut Names,
) -> Result<Replacement, String> {
    let filter = enter_filter(ability, f, names)?;
    let this = filter == EnterFilter::This;
    match instead {
        // CR 614.1d: the checkland's condition is plan E4's.
        Effect::EntersTapped if condition.is_some() => {
            refuse(ability, "a conditional \"enters tapped\"")
        }
        Effect::EntersTapped => Ok(Replacement::EntersTapped(filter)),
        Effect::EntersWithCounters { .. } if !this => {
            refuse(ability, "replacing other permanents entering")
        }
        Effect::EntersWithCounters { .. } if condition.is_some() => {
            refuse(ability, "a conditional \"enters with counters\"")
        }
        // CR 614.1c, CR 122.6, CR 107.3m
        Effect::EntersWithCounters { counter, amount } => Ok(Replacement::EntersWithCounters {
            counter: CounterKind::of_ir(*counter),
            amount: replacement_qty(ability, amount, names)?,
        }),
        _ if !this => refuse(ability, "replacing other permanents entering"),
        _ if condition.is_some() => refuse(ability, "a conditional \"instead\""),
        // CR 614.1a, CR 614.12
        instead => Ok(Replacement::EnterInstead(replacement_effect(
            ability, instead, names,
        )?)),
    }
}

#[cfg(test)]
mod tests {
    use mettle_cards::ir::{self, Ability, Condition, Effect, ObjectFilter, ReplaceEvent};
    use mettle_types::{CardType, Color, Supertype};

    use crate::card::effect::{Cond, CopyExcept, Dest, Eff, ObjRef, ObjSet, PlayerSel, Qty};
    use crate::card::filter::{Filter, Rel, TargetKind, TargetSpec};
    use crate::card::{
        AbilitySlot, CardInput, CardPool, EnterFilter, Keywords, Replacement, RuleStatic,
        StaticDef, StaticKinds, supertype_bit, type_bit,
    };
    use crate::counters::CounterKind;
    use crate::ids::DefId;
    use crate::testing::{card, e4b, e4c, shockland, synthetic};

    /// The pool of the one card `name`, lowered alone (decided 2).
    fn alone(name: &str) -> crate::card::FaceDef {
        let pool =
            CardPool::from_inputs(&[synthetic(name)]).unwrap_or_else(|e| panic!("{name}: {e}"));
        pool.get(DefId(0)).front().clone()
    }

    fn static_of(name: &str) -> Vec<StaticDef> {
        alone(name).statics().to_vec()
    }

    fn replacements_of(name: &str) -> Vec<Replacement> {
        alone(name)
            .replacements()
            .iter()
            .map(|r| r.kind.clone())
            .collect()
    }

    fn only_static(name: &str) -> StaticDef {
        let statics = static_of(name);
        let [s] = statics
            .try_into()
            .unwrap_or_else(|s: Vec<_>| panic!("{name} has {} statics", s.len()));
        s
    }

    #[test] // decided 2, decided 4
    fn the_twelve_e4c_cards_lower() {
        // The static abilities, each with its printed place.
        let decay = only_static("Test Decay");
        assert_eq!(
            decay,
            StaticDef {
                slot: AbilitySlot::Printed(0),
                rule: RuleStatic::CantBeCountered,
                your_turn: false,
            }
        );
        // Its spell ability is ability 1, a static ability and nothing else.
        let face = alone("Test Decay");
        assert!(face.replacements().is_empty());
        assert_eq!(
            face.spell.as_ref().map(|s| s.slot),
            Some(AbilitySlot::Printed(1))
        );
        let abstainer = only_static("Test Abstainer");
        assert_eq!(abstainer.rule, RuleStatic::SkipDraw { who: Rel::You });
        assert!(!abstainer.your_turn);
        // CR 502.3: "this" alone, and its other ability still lowers.
        let vault = alone("Test Vault");
        assert_eq!(
            vault.statics()[0].rule,
            RuleStatic::DoesntUntap(EnterFilter::This)
        );
        assert_eq!(vault.mana_abilities()[0].slot, AbilitySlot::Printed(1));
        assert_eq!(
            only_static("Test Orb").rule,
            RuleStatic::CreaturesEnteringDontTrigger
        );
        let abolisher = static_of("Test Abolisher");
        let [cast, activate] = abolisher.as_slice() else {
            panic!("Test Abolisher has {} statics", abolisher.len());
        };
        assert_eq!((cast.slot, cast.your_turn), (AbilitySlot::Printed(0), true));
        assert_eq!(
            cast.rule,
            RuleStatic::CantCast {
                who: Rel::Opponent,
                spells: Filter::default()
            }
        );
        assert_eq!(
            (activate.slot, activate.your_turn),
            (AbilitySlot::Printed(1), true)
        );
        let machines = type_bit(CardType::Artifact)
            | type_bit(CardType::Creature)
            | type_bit(CardType::Enchantment);
        assert_eq!(
            activate.rule,
            RuleStatic::CantActivate {
                who: Rel::Opponent,
                sources: Filter {
                    types: machines,
                    ..Filter::default()
                }
            }
        );
        // The replacement effects.
        assert_eq!(
            replacements_of("Test Tapland"),
            [Replacement::EntersTapped(EnterFilter::This)]
        );
        let tapland = alone("Test Tapland");
        assert_eq!(tapland.replacements()[0].slot, AbilitySlot::Printed(0));
        assert_eq!(tapland.mana_abilities().len(), 1);
        assert_eq!(
            replacements_of("Test Frost Orb"),
            [Replacement::EntersTapped(EnterFilter::Other(Filter {
                types: type_bit(CardType::Creature),
                controller: Some(Rel::Opponent),
                ..Filter::default()
            }))]
        );
        assert_eq!(
            replacements_of("Test Thief"),
            [Replacement::Draw {
                by: Rel::Opponent,
                except_first_in_draw_step: true,
                condition: None,
                instead: Eff::Draw {
                    who: PlayerSel::You,
                    amount: Qty::Fixed(1)
                },
            }]
        );
        // CR 614.11: "if you would draw a card and have none to draw, win".
        assert_eq!(
            replacements_of("Test Maniac"),
            [Replacement::Draw {
                by: Rel::You,
                except_first_in_draw_step: false,
                condition: Some(Cond::Not(Box::new(Cond::AtLeast(
                    Qty::CardsInLibrary(PlayerSel::You),
                    Qty::Fixed(1)
                )))),
                instead: Eff::WinGame(PlayerSel::You),
            }]
        );
        // CR 614.12: "instead", an effect with a choice and a move.
        let diamond = replacements_of("Test Diamond");
        let [
            Replacement::EnterInstead(Eff::IfDoes {
                then, otherwise, ..
            }),
        ] = diamond.as_slice()
        else {
            panic!("Test Diamond's replacement");
        };
        assert!(matches!(
            &**then,
            Eff::Move {
                what: ObjSet::One(ObjRef::This),
                ..
            }
        ));
        assert!(otherwise.is_some());
        // CR 107.3m: X is the spell's.
        assert_eq!(
            replacements_of("Test Ballista"),
            [Replacement::EntersWithCounters {
                counter: CounterKind::PLUS_ONE,
                amount: Qty::X
            }]
        );
        // CR 406.3: face down, not remembered.
        let seer = alone("Test Hoard Seer");
        assert!(matches!(
            seer.spell.map(|s| s.effect),
            Some(Eff::Exile {
                face_down: true,
                ..
            })
        ));
    }

    /// A card whose only ability is `ability`.
    fn only(types: &str, ability: Ability) -> CardInput {
        card("Test Made Up", "{1}", types, None, vec![ability])
    }

    fn refusal(input: CardInput) -> String {
        CardPool::from_inputs(&[input])
            .err()
            .map(|e| e.reason)
            .unwrap_or_else(|| panic!("it lowered"))
    }

    fn replacement(event: ReplaceEvent, instead: Effect, condition: Option<Condition>) -> Ability {
        Ability::Replacement(ir::ReplacementAbility {
            event,
            instead,
            condition,
        })
    }

    fn ir_this() -> ObjectFilter {
        ObjectFilter {
            this: true,
            ..ObjectFilter::default()
        }
    }

    fn static_with(effect: ir::StaticEffect, condition: Option<Condition>) -> Ability {
        Ability::Static(ir::StaticAbility { effect, condition })
    }

    fn exile_found() -> Effect {
        Effect::Exile {
            what: ir::ObjectSet::One(ir::ObjectRef::Triggering),
            face_down: false,
            remember: Some("found".into()),
        }
    }

    /// A card that controls searches and replaces what `who`'s search finds.
    fn searcher(who: ir::PlayerRel, instead: Effect, condition: Option<Condition>) -> CardInput {
        card(
            "Test Made Up",
            "{1}",
            "Enchantment",
            None,
            vec![
                static_with(
                    ir::StaticEffect::Rule(ir::RuleMod::ControlOpponentsWhileSearching),
                    None,
                ),
                replacement(
                    ReplaceEvent::WouldFindWhileSearching(who),
                    instead,
                    condition,
                ),
            ],
        )
    }

    fn enter_as_copy(except: ir::CopyExcept) -> Effect {
        Effect::EnterAsCopy {
            of: ObjectFilter::default(),
            except,
        }
    }

    #[test] // Minor 5: a replacement effect doesn't see the replaced event yet
    fn a_triggering_reference_in_an_instead_is_refused_for_plan_e4() {
        let draws = || ReplaceEvent::WouldDraw {
            by: ir::PlayerRel::Opponent,
            except_first_in_draw_step: false,
        };
        for instead in [
            Effect::Draw {
                who: ir::PlayerRef::Triggering,
                amount: ir::Quantity::Fixed(1),
            },
            Effect::Exile {
                what: ir::ObjectSet::One(ir::ObjectRef::Triggering),
                face_down: false,
                remember: None,
            },
        ] {
            assert_eq!(
                refusal(only("Enchantment", replacement(draws(), instead, None))),
                "ability 0: a reference to the replaced event in a replacement effect (plan E4)"
            );
        }
    }

    #[test] // CR 614.1c, CR 614.12, decided 11 of plan E4f
    fn a_land_with_its_own_instead_lowers() {
        let input = shockland("Test Shockland", Color::Red);
        let pool = CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
        let face = pool.get(DefId(0)).front();
        let [r] = face.replacements() else {
            panic!("one replacement: {:?}", face.replacements());
        };
        let Replacement::EnterInstead(Eff::IfDoes {
            then, otherwise, ..
        }) = &r.kind
        else {
            panic!("an own \"instead\": {:?}", r.kind);
        };
        assert!(matches!(
            &**then,
            Eff::Move {
                to: Dest::Battlefield,
                ..
            }
        ));
        assert!(matches!(
            otherwise.as_deref(),
            Some(Eff::Move {
                to: Dest::BattlefieldTapped,
                ..
            })
        ));
        // CR 305.6: the basic land type still gives its mana.
        assert_eq!(face.mana_abilities().len(), 1);
    }

    #[test]
    fn a_conditional_instead_is_still_refused() {
        let this = ReplaceEvent::WouldEnter(ir_this());
        let draw = Effect::Draw {
            who: ir::PlayerRef::You,
            amount: ir::Quantity::Fixed(1),
        };
        assert_eq!(
            refusal(only(
                "Land",
                replacement(this, draw, Some(Condition::YourTurn))
            )),
            "ability 0: a conditional \"instead\" (plan E4)"
        );
        // Entering as a copy is for nonlands only, as before.
        let copy = replacement(
            ReplaceEvent::WouldEnter(ir_this()),
            enter_as_copy(ir::CopyExcept::default()),
            None,
        );
        let why = refusal(only("Land", copy));
        assert!(why.ends_with("(plan E4)"), "{why}");
    }

    #[test] // decided 4: what the E4c cards don't use is refused, naming plan E4
    fn refusals_name_the_missing_feature() {
        let this_enters = || ReplaceEvent::WouldEnter(ir_this());
        let other_enters = || {
            ReplaceEvent::WouldEnter(ObjectFilter {
                types: vec!["creature".into()],
                ..ObjectFilter::default()
            })
        };
        let draw = || Effect::Draw {
            who: ir::PlayerRef::You,
            amount: ir::Quantity::Fixed(1),
        };
        let tapped = || Effect::EntersTapped;
        let checked = || Some(Condition::YourTurn);
        for (what, input, reason) in [
            (
                "a conditional enters tapped",
                only("Land", replacement(this_enters(), tapped(), checked())),
                "ability 0: a conditional \"enters tapped\" (plan E4)",
            ),
            (
                "another permanent's, conditional",
                only("Artifact", replacement(other_enters(), tapped(), checked())),
                "ability 0: a conditional \"enters tapped\" (plan E4)",
            ),
            (
                "instead, for another permanent",
                only(
                    "Artifact",
                    replacement(
                        other_enters(),
                        Effect::Exile {
                            what: ir::ObjectSet::One(ir::ObjectRef::Triggering),
                            face_down: false,
                            remember: None,
                        },
                        None,
                    ),
                ),
                "ability 0: replacing other permanents entering (plan E4)",
            ),
            (
                "would go to a graveyard",
                only(
                    "Enchantment",
                    replacement(
                        ReplaceEvent::WouldGoToGraveyard(ObjectFilter::default()),
                        Effect::Exile {
                            what: ir::ObjectSet::One(ir::ObjectRef::Triggering),
                            face_down: false,
                            remember: None,
                        },
                        None,
                    ),
                ),
                "ability 0: replacing a move to a graveyard (plan E4)",
            ),
            (
                "would find while searching, controlling no search",
                only(
                    "Enchantment",
                    replacement(
                        ReplaceEvent::WouldFindWhileSearching(ir::PlayerRel::Opponent),
                        exile_found(),
                        None,
                    ),
                ),
                "ability 0: replacing what a search finds (plan E4)",
            ),
            (
                "another \"instead\" for what a search finds",
                searcher(ir::PlayerRel::Opponent, draw(), None),
                "ability 1: replacing what a search finds (plan E4)",
            ),
            (
                "what your own search finds",
                searcher(ir::PlayerRel::You, exile_found(), None),
                "ability 1: replacing what a search finds (plan E4)",
            ),
            (
                "a conditional replacement of what a search finds",
                searcher(ir::PlayerRel::Opponent, exile_found(), checked()),
                "ability 1: replacing what a search finds (plan E4)",
            ),
            (
                "a copy that is also an artifact",
                only(
                    "Artifact",
                    replacement(
                        this_enters(),
                        enter_as_copy(ir::CopyExcept {
                            types: vec!["artifact".into()],
                            ..ir::CopyExcept::default()
                        }),
                        None,
                    ),
                ),
                "ability 0: entering as a copy with other exceptions (plan E4)",
            ),
            (
                "a copy granted a keyword",
                only(
                    "Artifact",
                    replacement(
                        this_enters(),
                        enter_as_copy(ir::CopyExcept {
                            abilities: vec![Ability::Keyword(ir::Keyword::Haste)],
                            ..ir::CopyExcept::default()
                        }),
                        None,
                    ),
                ),
                "ability 0: entering as a copy with other exceptions (plan E4)",
            ),
            (
                "a copy that isn't legendary",
                only(
                    "Artifact",
                    replacement(
                        this_enters(),
                        enter_as_copy(ir::CopyExcept {
                            not_legendary: true,
                            ..ir::CopyExcept::default()
                        }),
                        None,
                    ),
                ),
                "ability 0: entering as a copy with other exceptions (plan E4)",
            ),
            (
                "a conditional instead",
                only("Artifact", replacement(this_enters(), draw(), checked())),
                "ability 0: a conditional \"instead\" (plan E4)",
            ),
            (
                "cant_cast while this is tapped",
                only(
                    "Artifact",
                    static_with(
                        ir::StaticEffect::CantCast {
                            who: ir::PlayerRel::Opponent,
                            spells: ObjectFilter::default(),
                        },
                        Some(Condition::ThisTapped),
                    ),
                ),
                "ability 0: static ability condition this tapped (plan E4)",
            ),
            (
                "an unconditional rule on your turn",
                only(
                    "Artifact",
                    static_with(
                        ir::StaticEffect::Rule(ir::RuleMod::CreaturesEnteringDontTrigger),
                        Some(Condition::YourTurn),
                    ),
                ),
                "ability 0: static ability condition your turn (plan E4)",
            ),
            (
                "a player rule",
                only(
                    "Enchantment",
                    static_with(
                        ir::StaticEffect::PlayerRule {
                            who: ir::PlayerRel::You,
                            rule: ir::PlayerRuleKind::CantLose,
                        },
                        None,
                    ),
                ),
                "ability 0: player rule cant lose (plan E4)",
            ),
            (
                "a player rule as an effect",
                effect_card(Effect::PlayerRule {
                    who: ir::PlayerRef::You,
                    rule: ir::PlayerRuleKind::CantLose,
                    until_end_of_turn: false,
                }),
                "ability 0: player rule cant lose (plan E4)",
            ),
            (
                "another rule",
                only(
                    "Enchantment",
                    static_with(ir::StaticEffect::Rule(ir::RuleMod::NoLegendRule), None),
                ),
                "ability 0: static ability no legend rule (plan E4)",
            ),
            (
                "skipping another step",
                only(
                    "Enchantment",
                    static_with(
                        ir::StaticEffect::SkipStep {
                            who: ir::PlayerRel::You,
                            step: ir::StepName::Upkeep,
                        },
                        None,
                    ),
                ),
                "ability 0: skipping a step other than the draw step (plan E4)",
            ),
            (
                "a layer E4d doesn't run",
                only(
                    "Enchantment",
                    static_with(
                        ir::StaticEffect::Grant {
                            affected: ObjectFilter::default(),
                            keyword: ir::Keyword::Flying,
                        },
                        None,
                    ),
                ),
                "ability 0: static ability grant (plan E4)",
            ),
            (
                "as this enters, choose",
                only(
                    "Artifact",
                    Ability::AsEnters {
                        choose: ir::ChoiceSpec::CardName,
                        store: "named".into(),
                    },
                ),
                "ability 0: \"as this enters, choose\" (plan E4)",
            ),
            (
                "phasing out chosen objects",
                effect_card(Effect::PhaseOut {
                    what: ir::ObjectSet::ChosenFrom {
                        who: ir::PlayerRef::You,
                        zone: ir::ZoneName::Battlefield,
                        filter: ObjectFilter::default(),
                        count: ir::Quantity::Fixed(1),
                    },
                }),
                "ability 0: phasing out chosen objects (plan E4)",
            ),
            (
                "casting and paying as it resolves",
                effect_card(Effect::Cast {
                    what: this_set(),
                    without_paying: false,
                }),
                "ability 0: casting a spell during resolution and paying for it (plan E4)",
            ),
        ] {
            assert_eq!(refusal(input), reason, "{what}");
        }
    }

    #[test] // decided 5: the kinds a game's cards hold
    fn static_kinds_collect_the_games_cards() {
        use crate::testing::def_e4c;
        let pool = e4c();
        let cards = |names: &[&str]| -> Vec<DefId> { names.iter().map(|n| def_e4c(n)).collect() };
        let kinds = |defs: Vec<DefId>| {
            let pool = e4c();
            crate::card::GameCards::from_decks(&pool, &[defs]).static_kinds()
        };
        let all = kinds(cards(&[
            "Test Frost Orb",
            "Test Thief",
            "Test Abstainer",
            "Test Vault",
            "Test Orb",
            "Test Abolisher",
        ]));
        for k in [
            StaticKinds::ENTERS_TAPPED_OTHER,
            StaticKinds::DRAW,
            StaticKinds::SKIP_DRAW,
            StaticKinds::DOESNT_UNTAP,
            StaticKinds::NO_ENTER_TRIGGERS,
            StaticKinds::CANT_CAST,
            StaticKinds::CANT_ACTIVATE,
        ] {
            assert!(all.has(k), "{k:?}");
        }
        // One card, one kind, and what only the entering card's definition
        // says has no bit.
        assert_eq!(kinds(cards(&["Test Abstainer"])), StaticKinds::SKIP_DRAW);
        for name in [
            "Test Decay",
            "Test Tapland",
            "Test Diamond",
            "Test Ballista",
        ] {
            assert_eq!(kinds(cards(&[name])), StaticKinds::default(), "{name}");
        }
        assert!(
            !pool
                .get(def_e4c("Test Orb"))
                .static_kinds()
                .has(StaticKinds::DRAW)
        );
        // No E4b card has one.
        let b = e4b();
        let deck: Vec<DefId> = b.nameable().collect();
        assert_eq!(
            crate::card::GameCards::from_decks(&b, &[deck]).static_kinds(),
            StaticKinds::default()
        );
    }
    use crate::card::effect::ObjSet as Set;
    use crate::card::{BasePt, LayerChange, LayerPart, LayerStaticDef, ManaType};
    use crate::cost::{CostShape, ManaShape, ManaSym};
    use crate::testing::{def_e4d, e4d, e4d_with};

    /// The pool of the one card `name`, lowered alone, with its definition.
    fn alone_pool(name: &str) -> CardPool {
        CardPool::from_inputs(&[synthetic(name)]).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn creatures() -> Filter {
        Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        }
    }

    fn layer_def(pool: &CardPool) -> LayerStaticDef {
        let layers = pool.get(DefId(0)).front().layers().to_vec();
        let [only] = layers
            .try_into()
            .unwrap_or_else(|l: Vec<_>| panic!("{} layer static abilities", l.len()));
        only
    }

    #[test] // decided 2, decided 7: the twelve E4d cards, each lowered alone
    fn the_twelve_e4d_cards_lower() {
        // CR 305.7, CR 613.1d: Blood Moon's land type, in layer 4.
        let moon = alone_pool("Test Moon");
        let mountain = moon
            .subtype_id("Mountain")
            .unwrap_or_else(|| panic!("Mountain is interned"));
        assert_eq!(
            layer_def(&moon),
            LayerStaticDef {
                slot: AbilitySlot::Printed(0),
                parts: vec![LayerPart {
                    affected: Filter {
                        types: type_bit(CardType::Land),
                        not_supertypes: supertype_bit(Supertype::Basic),
                        ..Filter::default()
                    },
                    change: LayerChange::LandType {
                        subtype: mountain,
                        mana: Some(ManaType::Red),
                        replace: true,
                    },
                }],
            }
        );
        // CR 305.6: Test Crypt adds a Swamp and its mana ability.
        let crypt = alone_pool("Test Crypt");
        let swamp = crypt
            .subtype_id("Swamp")
            .unwrap_or_else(|| panic!("Swamp is interned"));
        assert_eq!(
            layer_def(&crypt).parts,
            [LayerPart {
                affected: Filter {
                    types: type_bit(CardType::Land),
                    ..Filter::default()
                },
                change: LayerChange::LandType {
                    subtype: swamp,
                    mana: Some(ManaType::Black),
                    replace: false,
                },
            }]
        );
        // CR 613.1f, CR 613.4b: abilities lost and a base 1/1, one ability.
        let humbler = layer_def(&alone_pool("Test Humbler"));
        assert_eq!(humbler.slot, AbilitySlot::Printed(0));
        assert_eq!(
            humbler.parts,
            [
                LayerPart {
                    affected: creatures(),
                    change: LayerChange::LoseAllAbilities,
                },
                LayerPart {
                    affected: creatures(),
                    change: LayerChange::SetBasePt {
                        power: BasePt::Fixed(1),
                        toughness: BasePt::Fixed(1),
                    },
                },
            ]
        );
        // CR 613.1d, CR 613.4b: Opalescence's "other", not-Aura filter.
        let opal = alone_pool("Test Opal");
        let aura = opal
            .subtype_id("Aura")
            .unwrap_or_else(|| panic!("Aura is interned"));
        let enchantments = Filter {
            types: type_bit(CardType::Enchantment),
            not_subtypes: [aura].into_iter().collect(),
            other: true,
            ..Filter::default()
        };
        assert_eq!(
            layer_def(&opal).parts,
            [
                LayerPart {
                    affected: enchantments.clone(),
                    change: LayerChange::AddTypes(type_bit(CardType::Creature)),
                },
                LayerPart {
                    affected: enchantments,
                    change: LayerChange::SetBasePt {
                        power: BasePt::ManaValue,
                        toughness: BasePt::ManaValue,
                    },
                },
            ]
        );
        // CR 613.4c
        let anthem = layer_def(&alone_pool("Test Anthem"));
        assert_eq!(
            anthem.parts,
            [LayerPart {
                affected: Filter {
                    controller: Some(Rel::You),
                    ..creatures()
                },
                change: LayerChange::Pump {
                    power: 1,
                    toughness: 1,
                },
            }]
        );
        // CR 702.5a, CR 303.4a, CR 303.4b: the Aura's target and its bonus.
        let blessing = alone_pool("Test Blessing");
        let face = blessing.get(DefId(0)).front();
        assert_eq!(face.enchant(), Some(&TargetKind::Object(creatures())));
        assert_eq!(
            layer_def(&blessing).parts,
            [LayerPart {
                affected: Filter {
                    attached: true,
                    ..Filter::default()
                },
                change: LayerChange::Pump {
                    power: 1,
                    toughness: 1,
                },
            }]
        );
        assert!(face.activated.is_empty() && face.spell.is_none());
        // CR 301.5a, CR 702.6a: the Equipment's bonus is ability 0, its equip
        // the third ability number (a keyword ability, after the printed).
        let sword = alone_pool("Test Sword");
        let face = sword.get(DefId(0)).front();
        assert_eq!(face.enchant(), None);
        assert_eq!(
            layer_def(&sword).parts[0].change,
            LayerChange::Pump {
                power: 2,
                toughness: 0,
            }
        );
        let [equip] = face.activated.as_slice() else {
            panic!(
                "Test Sword has {} activated abilities",
                face.activated.len()
            );
        };
        assert_eq!(equip.slot, AbilitySlot::Keyword(2));
        assert_eq!(
            equip.cost,
            CostShape {
                mana: ManaShape::from_slice(&[ManaSym::Generic(1)]),
                mana_times: None,
                parts: Default::default(),
            }
        );
        assert!(equip.sorcery && !equip.once_per_turn && equip.condition.is_none());
        assert_eq!(
            equip.targets,
            [TargetSpec {
                kind: TargetKind::Object(Filter {
                    controller: Some(Rel::You),
                    ..creatures()
                }),
                up_to: None,
            }]
        );
        assert_eq!(equip.effect, Eff::Attach);
        // CR 611.2c: the effects that make continuous effects.
        let target = || Set::One(ObjRef::Target(0));
        let spell = |name: &str| {
            alone_pool(name)
                .get(DefId(0))
                .front()
                .spell
                .clone()
                .map(|s| s.effect)
        };
        assert_eq!(
            spell("Test Growth"),
            Some(Eff::Pump {
                what: target(),
                power: Qty::Fixed(3),
                toughness: Qty::Fixed(3),
            })
        );
        assert_eq!(
            spell("Test Rally"),
            Some(Eff::GainKeywords {
                what: Set::All(Filter {
                    controller: Some(Rel::You),
                    ..creatures()
                }),
                keywords: Keywords::HASTE,
            })
        );
        // CR 707.2, CR 707.9a: the copy's exception is a keyword.
        assert_eq!(
            spell("Test Reflection"),
            Some(Eff::CreateTokenCopy {
                of: target(),
                except: CopyExcept {
                    keywords: Keywords::HASTE,
                    ..CopyExcept::default()
                },
                remember: None,
            })
        );
        let triggers = |name: &str| alone_pool(name).get(DefId(0)).front().triggered.clone();
        // CR 707.10, CR 707.10c
        let [echo] = triggers("Test Echo Mage")
            .try_into()
            .unwrap_or_else(|t: Vec<_>| panic!("{} triggers", t.len()));
        assert_eq!(
            echo.effect,
            Eff::CopySpell {
                what: target(),
                new_targets: true,
            }
        );
        // CR 613.1b: control until end of turn, untap, haste.
        let [usurper] = triggers("Test Usurper")
            .try_into()
            .unwrap_or_else(|t: Vec<_>| panic!("{} triggers", t.len()));
        assert_eq!(
            usurper.effect,
            Eff::Seq(Box::new([
                Eff::GainControl {
                    what: target(),
                    until_end_of_turn: true,
                },
                Eff::Untap(target()),
                Eff::GainKeywords {
                    what: target(),
                    keywords: Keywords::HASTE,
                },
            ]))
        );
    }

    /// A sorcery whose one ability is the effect `effect`, aimed at nothing.
    fn effect_card(effect: Effect) -> CardInput {
        only(
            "Sorcery",
            Ability::Spell(ir::SpellAbility {
                targets: Vec::new(),
                effect,
                alternative_costs: Vec::new(),
                additional_costs: Vec::new(),
                per_extra_target: Vec::new(),
                cost_reduction: None,
            }),
        )
    }

    fn this_set() -> ir::ObjectSet {
        ir::ObjectSet::One(ir::ObjectRef::This)
    }

    fn chosen_creature() -> ir::ObjectSet {
        ir::ObjectSet::ChosenFrom {
            who: ir::PlayerRef::You,
            zone: ir::ZoneName::Battlefield,
            filter: ObjectFilter::default(),
            count: ir::Quantity::Fixed(1),
        }
    }

    fn copy_of(except: ir::CopyExcept, remember: Option<String>) -> Effect {
        Effect::CreateTokenCopy {
            of: this_set(),
            except,
            remember,
        }
    }

    #[test] // decided 7: what the layers don't run yet is refused, naming plan E4
    fn layer_refusals_name_the_missing_feature() {
        let layer = |effect| only("Enchantment", static_with(effect, None));
        let pump = |affected| ir::StaticEffect::Pump {
            affected,
            power: 1,
            toughness: 1,
        };
        let filter_on = |f: ObjectFilter| layer(pump(f));
        let opponents = ObjectFilter {
            owner: ir::PlayerRel::Opponent,
            ..ObjectFilter::default()
        };
        let in_graveyards = ObjectFilter {
            zone: Some(ir::ZoneName::Graveyard),
            ..ObjectFilter::default()
        };
        let named = ObjectFilter {
            named: Some("chosen".into()),
            ..ObjectFilter::default()
        };
        for (what, input, reason) in [
            (
                "a layer with a condition",
                only(
                    "Enchantment",
                    static_with(pump(ObjectFilter::default()), Some(Condition::YourTurn)),
                ),
                "ability 0: a layer static ability with a condition (plan E4)",
            ),
            (
                "a layer filter on owner",
                filter_on(opponents),
                "ability 0: a layer filter on owner (plan E4)",
            ),
            (
                "a layer filter on zone",
                filter_on(in_graveyards),
                "ability 0: a layer filter on zone (plan E4)",
            ),
            (
                "a layer filter on named",
                filter_on(named),
                "ability 0: a layer filter on named (plan E4)",
            ),
            (
                "grant",
                layer(ir::StaticEffect::Grant {
                    affected: ObjectFilter::default(),
                    keyword: ir::Keyword::Flying,
                }),
                "ability 0: static ability grant (plan E4)",
            ),
            (
                "remove types",
                layer(ir::StaticEffect::RemoveTypes {
                    affected: ObjectFilter::default(),
                    types: vec!["creature".into()],
                }),
                "ability 0: static ability remove types (plan E4)",
            ),
            (
                "add types with subtypes",
                layer(ir::StaticEffect::AddTypes {
                    affected: ObjectFilter::default(),
                    types: Vec::new(),
                    subtypes: vec!["Zombie".into()],
                }),
                "ability 0: a layer static ability adding subtypes (plan E4)",
            ),
            (
                "something that isn't a land type",
                layer(ir::StaticEffect::LandType {
                    affected: ObjectFilter::default(),
                    land_type: "Elf".into(),
                    replace: true,
                }),
                "ability 0: a layer static ability with a land type that isn't one (plan E4)",
            ),
            (
                "a multi whose parts affect different sets",
                layer(ir::StaticEffect::Multi(vec![
                    pump(ObjectFilter::default()),
                    pump(ObjectFilter {
                        types: vec!["creature".into()],
                        ..ObjectFilter::default()
                    }),
                ])),
                "ability 0: a layer static ability whose parts affect different objects (plan E4)",
            ),
            (
                "a multi with a rule inside",
                layer(ir::StaticEffect::Multi(vec![
                    pump(ObjectFilter::default()),
                    ir::StaticEffect::Rule(ir::RuleMod::CantBeCountered),
                ])),
                "ability 0: static ability rule (plan E4)",
            ),
            (
                "a copy exception with types",
                effect_card(copy_of(
                    ir::CopyExcept {
                        types: vec!["artifact".into()],
                        ..ir::CopyExcept::default()
                    },
                    None,
                )),
                "ability 0: a token copy exception with types (plan E4)",
            ),
            (
                "a copy exception with subtypes",
                effect_card(copy_of(
                    ir::CopyExcept {
                        subtypes: vec!["Illusion".into()],
                        ..ir::CopyExcept::default()
                    },
                    None,
                )),
                "ability 0: a token copy exception with subtypes (plan E4)",
            ),
            (
                "a copy that isn't legendary",
                effect_card(copy_of(
                    ir::CopyExcept {
                        not_legendary: true,
                        ..ir::CopyExcept::default()
                    },
                    None,
                )),
                "ability 0: a token copy that isn't legendary (plan E4)",
            ),
            (
                "a copy exception with counters",
                effect_card(copy_of(
                    ir::CopyExcept {
                        counters: vec![ir::TypedCounter {
                            if_type: "creature".into(),
                            counter: ir::CounterKind::Charge,
                        }],
                        ..ir::CopyExcept::default()
                    },
                    None,
                )),
                "ability 0: a token copy exception with counters (plan E4)",
            ),
            (
                "gain control for another player",
                effect_card(Effect::GainControl {
                    what: this_set(),
                    until_end_of_turn: true,
                    to: Some(ir::PlayerRef::You),
                }),
                "ability 0: gaining control for another player (plan E4)",
            ),
            (
                "several copies of a spell",
                effect_card(Effect::CopySpell {
                    what: this_set(),
                    new_targets: false,
                    count: Some(ir::Quantity::Fixed(2)),
                    controller: None,
                }),
                "ability 0: a spell copy with a count (plan E4)",
            ),
            (
                "copies under another player",
                effect_card(Effect::CopySpell {
                    what: this_set(),
                    new_targets: false,
                    count: None,
                    controller: Some(ir::PlayerRef::You),
                }),
                "ability 0: a spell copy under another player (plan E4)",
            ),
            (
                "a copy of chosen cards",
                effect_card(Effect::CopyCard {
                    what: chosen_creature(),
                    remember: "copy".into(),
                }),
                "ability 0: copying chosen cards (plan E4)",
            ),
            (
                "casting a chosen card",
                effect_card(Effect::Cast {
                    what: chosen_creature(),
                    without_paying: true,
                }),
                "ability 0: casting a chosen card (plan E4)",
            ),
            (
                "exchange control",
                effect_card(Effect::ExchangeControl {
                    a: ir::ObjectRef::This,
                    b: ir::ObjectRef::This,
                    otherwise: None,
                }),
                "ability 0: effect exchange control (plan E4)",
            ),
        ] {
            assert_eq!(refusal(input), reason, "{what}");
        }
    }

    #[test] // decided 12 of plan E4h, CR 707.9a: a token copy grants keywords and triggered abilities only
    fn a_static_copy_exception_is_still_refused() {
        let cant_be_countered = Ability::Static(ir::StaticAbility {
            effect: ir::StaticEffect::Rule(ir::RuleMod::CantBeCountered),
            condition: None,
        });
        let copy = copy_of(
            ir::CopyExcept {
                abilities: vec![Ability::Keyword(ir::Keyword::Haste), cant_be_countered],
                ..ir::CopyExcept::default()
            },
            Some("copy".into()),
        );
        assert_eq!(
            refusal(effect_card(copy)),
            "ability 0: a token copy exception that isn't a keyword or a triggered ability (plan E4)"
        );
        // A triggered one, where the ability has no granted slots to give
        // (a replacement effect's "instead"), is refused too.
        let exile_this = ir::TriggeredAbility {
            trigger: ir::Trigger::BeginningOf {
                step: ir::StepName::End,
                whose: ir::PlayerRel::Any,
            },
            condition: None,
            targets: Vec::new(),
            effect: Effect::Exile {
                what: this_set(),
                face_down: false,
                remember: None,
            },
            resolves_anyway: false,
        };
        let granting = copy_of(
            ir::CopyExcept {
                abilities: vec![Ability::Triggered(exile_this)],
                ..ir::CopyExcept::default()
            },
            None,
        );
        let instead = only(
            "Artifact",
            replacement(ReplaceEvent::WouldEnter(ir_this()), granting, None),
        );
        assert_eq!(
            refusal(instead),
            "ability 0: a token copy exception with a triggered ability in this kind of ability \
             (plan E4)"
        );
    }

    #[test] // ruling R-k: a multi layer static ability with equal filters still lowers
    fn a_multi_with_equal_filters_lowers() {
        let pump = |power| ir::StaticEffect::Pump {
            affected: ObjectFilter::default(),
            power,
            toughness: 0,
        };
        let input = only(
            "Enchantment",
            static_with(ir::StaticEffect::Multi(vec![pump(1), pump(2)]), None),
        );
        CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("it was refused: {}", e.reason));
    }

    #[test] // decided 7: the keyword a pump or a copy gives must be one the engine marks
    fn a_granted_keyword_needs_a_mark() {
        let gain = |keyword| {
            effect_card(Effect::GainKeyword {
                what: this_set(),
                keyword,
            })
        };
        assert_eq!(
            refusal(gain(ir::Keyword::Partner)),
            "ability 0: gaining keyword partner (plan E4)"
        );
        let copy = copy_of(
            ir::CopyExcept {
                abilities: vec![Ability::Keyword(ir::Keyword::Partner)],
                ..ir::CopyExcept::default()
            },
            None,
        );
        assert_eq!(
            refusal(effect_card(copy)),
            "ability 0: a token copy exception with keyword partner (plan E4)"
        );
    }

    #[test] // decided 7: LAYERS marks a game whose cards hold a layer static ability
    fn static_kinds_mark_layers() {
        let kinds = |pool: &CardPool, defs: Vec<DefId>| {
            crate::card::GameCards::from_decks(pool, &[defs]).static_kinds()
        };
        let pool = e4d();
        let names = |names: &[&str]| -> Vec<DefId> { names.iter().map(|n| def_e4d(n)).collect() };
        for name in [
            "Test Moon",
            "Test Crypt",
            "Test Humbler",
            "Test Opal",
            "Test Anthem",
            "Test Blessing",
            "Test Sword",
        ] {
            assert_eq!(kinds(&pool, names(&[name])), StaticKinds::LAYERS, "{name}");
        }
        // The other E4d cards hold none (their effects make the continuous
        // effects), and a layer is no E4c kind.
        let others = names(&[
            "Test Growth",
            "Test Reflection",
            "Test Echo Mage",
            "Test Usurper",
            "Test Rally",
        ]);
        assert_eq!(kinds(&pool, others), StaticKinds::default());
        let all: Vec<DefId> = pool.nameable().collect();
        assert!(kinds(&pool, all).has(StaticKinds::LAYERS));
        let c = e4c();
        let all_c: Vec<DefId> = c.nameable().collect();
        assert!(!kinds(&c, all_c).has(StaticKinds::LAYERS));
        // An extra card of the E4d pool lowers beside the twelve.
        let more = e4d_with("- name: Test Extra\n  cost: \"{1}\"\n  types: Artifact\n");
        assert_eq!(more.len(), pool.len() + 1);
    }
}
