//! Compiles static abilities and replacement effects (decided 4): the kinds
//! the E4c cards use. What else the IR can say is refused, naming the plan
//! that brings it (E4, until its last part). `lower` routes `Ability::Static`
//! and `Ability::Replacement` here.

use mettle_cards::ir::{
    Condition, Effect, ObjectFilter, ReplaceEvent, ReplacementAbility, RuleMod, StaticAbility,
    StaticEffect,
};

use super::lower::{Plan, words};
use super::lower_effect::{
    rel, replacement_cond, replacement_effect, replacement_qty, static_filter,
};
use super::{AbilitySlot, EnterFilter, Names, Replacement, ReplacementDef, RuleStatic, StaticDef};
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

/// Compiles static ability `ability` (its index on the face), or says why it
/// can't yet (CR 604.1, decided 4).
pub(super) fn static_def(
    ability: usize,
    s: &StaticAbility,
    names: &mut Names,
) -> Result<StaticDef, String> {
    let StaticAbility { effect, condition } = s;
    // Only a rule about casting or activating works on "your turn" alone;
    // the others are unconditional (plan E4c, decided 4).
    let (rule, may_be_your_turn) = match effect {
        StaticEffect::Rule(RuleMod::CantBeCountered) => (RuleStatic::CantBeCountered, false),
        StaticEffect::Rule(RuleMod::CreaturesEnteringDontTrigger) => {
            (RuleStatic::CreaturesEnteringDontTrigger, false)
        }
        StaticEffect::Rule(other) => {
            return refuse(ability, &format!("static ability {}", words(other)));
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
        StaticEffect::CantActivate { who, sources } => (
            RuleStatic::CantActivate {
                who: rel(*who),
                sources: static_filter(ability, sources, names)?,
            },
            true,
        ),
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

/// Compiles replacement effect `ability` (its index on the face) of a land
/// or not, or says why it can't yet (CR 614.1, decided 4).
pub(super) fn replacement_def(
    ability: usize,
    r: &ReplacementAbility,
    is_land: bool,
    names: &mut Names,
) -> Result<ReplacementDef, String> {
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
        ReplaceEvent::WouldEnter(f) => {
            enter_replacement(ability, f, instead, condition.as_ref(), is_land, names)?
        }
        ReplaceEvent::WouldGoToGraveyard(_) => {
            return refuse(ability, "replacing a move to a graveyard");
        }
        ReplaceEvent::WouldFindWhileSearching(_) => {
            return refuse(ability, "replacing what a search finds");
        }
    };
    Ok(ReplacementDef {
        slot: slot(ability),
        kind,
    })
}

/// "If [objects] would enter" (CR 614.1c, CR 614.12): it enters tapped, or
/// with counters, or something else happens instead.
fn enter_replacement(
    ability: usize,
    f: &ObjectFilter,
    instead: &Effect,
    condition: Option<&Condition>,
    is_land: bool,
    names: &mut Names,
) -> Result<Replacement, String> {
    let filter = enter_filter(ability, f, names)?;
    let this = filter == EnterFilter::This;
    match instead {
        // CR 707.9, CR 614.1c
        Effect::EnterAsCopy { .. } => refuse(ability, "entering as a copy"),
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
        // CR 305.1: a land isn't cast, and the old engine's shock land
        // asks a choice as the land is played.
        _ if is_land => refuse(ability, "\"instead\" as a land enters"),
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
    use mettle_types::CardType;

    use crate::card::effect::{Cond, Eff, ObjRef, ObjSet, PlayerSel, Qty};
    use crate::card::filter::{Filter, Rel};
    use crate::card::{
        AbilitySlot, CardInput, CardPool, EnterFilter, Replacement, RuleStatic, StaticDef,
        StaticKinds, type_bit,
    };
    use crate::counters::CounterKind;
    use crate::ids::DefId;
    use crate::testing::{card, e4b, e4c, synthetic};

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
                "instead, as a land",
                only("Land", replacement(this_enters(), draw(), None)),
                "ability 0: \"instead\" as a land enters (plan E4)",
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
                "would find while searching",
                only(
                    "Enchantment",
                    replacement(
                        ReplaceEvent::WouldFindWhileSearching(ir::PlayerRel::Opponent),
                        draw(),
                        None,
                    ),
                ),
                "ability 0: replacing what a search finds (plan E4)",
            ),
            (
                "enter as a copy",
                only(
                    "Artifact",
                    replacement(
                        this_enters(),
                        Effect::EnterAsCopy {
                            of: ObjectFilter::default(),
                            except: ir::CopyExcept::default(),
                        },
                        None,
                    ),
                ),
                "ability 0: entering as a copy (plan E4)",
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
                "ability 0: static ability player rule (plan E4)",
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
                "a layer",
                only(
                    "Enchantment",
                    static_with(
                        ir::StaticEffect::Pump {
                            affected: ObjectFilter::default(),
                            power: 1,
                            toughness: 1,
                        },
                        None,
                    ),
                ),
                "ability 0: static ability pump (plan E4)",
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
                "remembering what it exiles",
                only(
                    "Sorcery",
                    Ability::Spell(ir::SpellAbility {
                        targets: Vec::new(),
                        effect: Effect::Exile {
                            what: ir::ObjectSet::One(ir::ObjectRef::This),
                            face_down: true,
                            remember: Some("exiled".into()),
                        },
                        alternative_costs: Vec::new(),
                        additional_costs: Vec::new(),
                        per_extra_target: Vec::new(),
                        cost_reduction: None,
                    }),
                ),
                "ability 0: remembering exiled cards (plan E4)",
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
}
