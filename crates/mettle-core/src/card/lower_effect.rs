//! Compiles an ability's IR (`mettle_cards::ir`) into an effect tree,
//! filters and target slots with no strings left (decided 3, design §5.3):
//! spell, activated, mana and triggered abilities. Only the IR the cards of
//! the plans so far use lowers; anything else is refused with the plan that
//! brings it.

use std::borrow::Cow;

use mettle_cards::ir::{
    self, Ability, ActivatedAbility, ChoiceSpec, Condition, CostPart, Destination, DiscardSpec,
    Effect, ManaSpec, ObjectFilter, ObjectRef, ObjectSet, PlayerRef, PlayerRel, Quantity,
    QuantityExpr, SpellAbility, TakeSpec, Timing, Trigger, TriggeredAbility, ZoneName,
};
use mettle_types::{CardType, Color, Colors, ManaCost, ManaSymbol, Supertype};
use smallvec::SmallVec;

use super::effect::{
    Cond, CopyExcept, Dest, DiscardSel, DynMana, Eff, ManaCount, ObjRef, ObjSet, PlayerSel, Qty,
    Recipient, RestOrder, Take,
};
use super::filter::{Filter, FilterZone, Rel, TargetKind, TargetSpec};
use super::lower::{Plan, cost_req, keyword_bit, lower, mana_shape, words};
use super::tokens::{army_token, token_def_input};
use super::{
    ANY_COLOR, AbilitySlot, AbilityZone, ActivatedDef, AltCostDef, Keywords, ManaAbilityDef,
    ManaBag, ManaRestriction, ManaType, Names, OpeningHandDef, SpellDef, StepName, TriggerWhen,
    TriggeredDef, expand_bags, supertype_bit, type_bit,
};
use crate::cost::{CostPart as Part, CostShape, ManaSym, symbol_options};
use crate::counters::CounterKind;
use crate::procs::escapes;
use crate::state::PlayerRule;

/// Compiles spell ability `ability` (its index on the face), or says why it
/// can't yet. The triggered abilities its token copies grant go to `grants`.
pub(super) fn spell_def(
    ability: usize,
    s: &SpellAbility,
    grants: Grants<'_>,
    names: &mut Names,
) -> Result<SpellDef, String> {
    Lowering::granting(ability, grants, names).spell(s)
}

/// Compiles activated ability `ability` (its index on the face) that uses
/// the stack, or says why it can't yet. The triggered abilities its token
/// copies grant go to `grants`.
pub(super) fn activated_def(
    ability: usize,
    a: &ActivatedAbility,
    grants: Grants<'_>,
    names: &mut Names,
) -> Result<ActivatedDef, String> {
    Lowering::granting(ability, grants, names).activated(a)
}

/// Compiles mana ability `ability` (its index on the face), or says why it
/// can't yet (J12).
pub(super) fn mana_ability_def(
    ability: usize,
    a: &ActivatedAbility,
    names: &mut Names,
) -> Result<ManaAbilityDef, String> {
    Lowering::new(ability, names).mana_ability(a)
}

/// Compiles triggered ability `ability` (its index on the face), or says why
/// it can't yet (decided 4). The triggered abilities its token copies grant
/// go to `grants`; with none (a keyword's ability, or one a copy grants), a
/// token copy may grant none.
pub(super) fn triggered_def(
    ability: usize,
    t: &TriggeredAbility,
    grants: Option<Grants<'_>>,
    names: &mut Names,
) -> Result<TriggeredDef, String> {
    let lowering = match grants {
        Some(grants) => Lowering::granting(ability, grants, names),
        None => Lowering::new(ability, names),
    };
    Lowering {
        trigger: true,
        ..lowering
    }
    .triggered(t)
}

/// Where the triggered abilities a copy's exception grants go (CR 707.9a;
/// decided 12 of plan E4h): the face's `granted`, each in slot `Granted(n)`
/// for the next number `n`. Every ability an exception grants takes a
/// number, a keyword too though it is kept as a mark, as the old engine
/// numbers its hidden abilities (`card.rs` 1025-1056).
#[derive(Debug)]
pub(super) struct Grants<'g> {
    next: usize,
    granted: &'g mut Vec<TriggeredDef>,
}

impl<'g> Grants<'g> {
    /// The grants of an ability whose copy effects' first granted ability
    /// takes number `first`.
    pub(super) fn new(first: usize, granted: &'g mut Vec<TriggeredDef>) -> Grants<'g> {
        Grants {
            next: first,
            granted,
        }
    }

    /// A keyword ability granted takes the next number.
    fn keyword(&mut self) {
        self.next += 1;
    }

    /// Compiles triggered ability `t` that ability `ability`'s copy effect
    /// grants into the face's `granted`, in the slot of the next number.
    pub(super) fn trigger(
        &mut self,
        ability: usize,
        t: &TriggeredAbility,
        names: &mut Names,
    ) -> Result<AbilitySlot, String> {
        let mut def = triggered_def(ability, t, None, names)?;
        let slot = u16::try_from(self.next)
            .map(AbilitySlot::Granted)
            .map_err(|_| format!("ability {ability}: too many abilities"))?;
        self.next += 1;
        def.slot = slot;
        self.granted.push(def);
        Ok(slot)
    }
}

/// Compiles the action from an opening hand of ability `ability` (its index
/// on the face; CR 103.6, decided 8 of plan E4g), or says why it can't yet.
pub(super) fn opening_hand_def(
    ability: usize,
    o: &ir::OpeningHand,
    names: &mut Names,
) -> Result<OpeningHandDef, String> {
    Lowering::new(ability, names).opening_hand(o)
}

/// Compiles the filter of a protection keyword (CR 702.16a) of ability
/// `ability` (its index on the face).
pub(super) fn protection_filter(
    ability: usize,
    f: &ObjectFilter,
    names: &mut Names,
) -> Result<Filter, String> {
    Lowering::new(ability, names).filter(f)
}

/// Compiles the filter of a static ability or replacement effect (decided 4)
/// of ability `ability` (its index on the face): one that can't name the
/// source.
pub(super) fn static_filter(
    ability: usize,
    f: &ObjectFilter,
    names: &mut Names,
) -> Result<Filter, String> {
    let mut lowering = Lowering::new(ability, names);
    // "This" alone is the rule's own source filter (`enter_filter`); with
    // other fields it is judged as the old engine does not.
    if f.this {
        return lowering.refuse("filter this", Plan::E4);
    }
    // Plan E4d: "other" names the source, as in an object set.
    lowering.source_filter(f)
}

/// Compiles the filter of a part of a layer static ability (plan E4d,
/// decided 7) of ability `ability`: the old engine's layers look at "this",
/// "other", the controller, types, supertypes, "attached", subtypes and
/// colors, and not at the owner, the zone, a name or a mana value range
/// (N3; the last of them is refused by the filter lowering).
pub(super) fn layer_filter(
    ability: usize,
    f: &ObjectFilter,
    names: &mut Names,
) -> Result<Filter, String> {
    let mut lowering = Lowering::new(ability, names);
    for (unread, what) in [
        (f.owner != PlayerRel::Any, "owner"),
        (f.zone.is_some(), "zone"),
        (f.named.is_some(), "named"),
    ] {
        if unread {
            return lowering.refuse(&format!("a layer filter on {what}"), Plan::E4);
        }
    }
    lowering.source_filter(f)
}

/// The card types `words` name, as type bits (an add-types layer's, plan
/// E4d), for ability `ability`.
pub(super) fn card_type_bits(
    ability: usize,
    words: &[String],
    names: &mut Names,
) -> Result<u16, String> {
    Lowering::new(ability, names).card_types(words)
}

/// Compiles what an Aura can enchant (CR 702.5a, CR 303.4a), the target of
/// the keyword of ability `ability`: an object, as a spell's target is.
pub(super) fn enchant_kind(
    ability: usize,
    what: &ir::TargetKind,
    names: &mut Names,
) -> Result<TargetKind, String> {
    let spec = ir::TargetSpec {
        what: what.clone(),
        up_to: None,
    };
    let mut lowering = Lowering::new(ability, names);
    let kind = lowering.target(0, &spec)?.kind;
    // An Aura enchants a permanent (CR 303.4a); one put onto the
    // battlefield attached to a card in a graveyard is plan E4's (Animate
    // Dead, plan E4i).
    if matches!(&kind, TargetKind::Object(f) if f.zone.is_some()) {
        return lowering.refuse("a target card outside the battlefield", Plan::E4);
    }
    Ok(kind)
}

/// Compiles the equip keyword of ability `ability` (CR 702.6a, N12): "[cost]:
/// attach to target creature you control. Activate only as a sorcery." The
/// caller gives it its place (L1); the old engine's equip has one cost.
pub(super) fn equip_def(
    ability: usize,
    cost: &[CostPart],
    names: &mut Names,
) -> Result<ActivatedDef, String> {
    let mut lowering = Lowering::new(ability, names);
    if cost.len() != 1 {
        return lowering.refuse("equip with other than one cost part", Plan::E4);
    }
    Ok(ActivatedDef {
        slot: lowering.slot(),
        cost: lowering.cost(cost)?,
        targets: vec![TargetSpec {
            kind: TargetKind::Object(Filter {
                types: type_bit(CardType::Creature),
                controller: Some(Rel::You),
                ..Filter::default()
            }),
            up_to: None,
        }],
        effect: Eff::Attach,
        mode_masks: Vec::new(),
        sorcery: true,
        once_per_turn: false,
        condition: None,
        zone: AbilityZone::Battlefield,
        reduction: None,
    })
}

/// Compiles the condition of a replacement effect of ability `ability` (its
/// index on the face), as an effect's condition (decided 4).
pub(super) fn replacement_cond(
    ability: usize,
    c: &Condition,
    names: &mut Names,
) -> Result<Cond, String> {
    Lowering::new(ability, names).cond(c)
}

/// Compiles the number a replacement effect uses (CR 107.3m: X) of ability
/// `ability` (its index on the face).
pub(super) fn replacement_qty(
    ability: usize,
    q: &Quantity,
    names: &mut Names,
) -> Result<Qty, String> {
    Lowering::new(ability, names).qty(q)
}

/// Compiles what a replacement effect does instead (CR 614.1a) of ability
/// `ability` (its index on the face). It has no target (CR 614.1: it isn't
/// put on the stack), so a reference to a target slot is invalid.
pub(super) fn replacement_effect(
    ability: usize,
    e: &Effect,
    names: &mut Names,
) -> Result<Eff, String> {
    let mut lowering = Lowering {
        replacement: true,
        ..Lowering::new(ability, names)
    };
    if matches!(e, Effect::Modal { .. }) {
        return lowering.refuse("a modal replacement effect", Plan::E4);
    }
    lowering.body(&[], e).map(|(_, e, _)| e)
}

/// Compiles the cost `parts` of ability `ability` (its index on the face):
/// the mana symbols, then the other parts in printed order (J6). What is
/// refused names its plan (decided 1).
pub(super) fn lower_cost(
    ability: usize,
    parts: &[CostPart],
    names: &mut Names,
) -> Result<CostShape, String> {
    Lowering::new(ability, names).cost(parts)
}

type Lowered<T> = Result<T, String>;

/// The lowering of one ability: its index names it in refusals, and its name
/// stores are numbered in the order they first appear (decided 3).
struct Lowering<'a> {
    ability: usize,
    names: &'a mut Names,
    stores: Vec<String>,
    /// A triggered ability's: it may refer to the event that triggered it
    /// (CR 603.2), and it has no X (L5).
    trigger: bool,
    /// A replacement effect's "instead": the replaced event isn't kept for
    /// it (Minor 5).
    replacement: bool,
    /// Where the triggered abilities its token copies grant go; `None` where
    /// a token copy may grant none.
    grants: Option<Grants<'a>>,
}

impl<'a> Lowering<'a> {
    fn new(ability: usize, names: &'a mut Names) -> Lowering<'a> {
        Lowering {
            ability,
            names,
            stores: Vec::new(),
            trigger: false,
            replacement: false,
            grants: None,
        }
    }

    /// The lowering of an ability whose token copies may grant triggered
    /// abilities, to `grants`.
    fn granting(ability: usize, grants: Grants<'a>, names: &'a mut Names) -> Lowering<'a> {
        Lowering {
            grants: Some(grants),
            ..Lowering::new(ability, names)
        }
    }

    /// Something a later plan brings.
    fn refuse<T>(&self, what: &str, plan: Plan) -> Lowered<T> {
        Err(format!("ability {}: {what} (plan {plan})", self.ability))
    }

    /// Something no plan brings: the IR itself is wrong.
    fn invalid<T>(&self, what: &str) -> Lowered<T> {
        Err(format!("ability {}: {what}", self.ability))
    }

    fn spell(&mut self, s: &SpellAbility) -> Lowered<SpellDef> {
        let SpellAbility {
            targets,
            effect,
            alternative_costs,
            additional_costs,
            per_extra_target,
            cost_reduction,
        } = s;
        // An alternative cost with an effect of its own is overload.
        if alternative_costs.iter().any(|a| a.effect.is_some()) {
            return self.refuse("overload", Plan::E4);
        }
        if !per_extra_target.is_empty() {
            return self.refuse("a cost for each target beyond the first", Plan::E4);
        }
        if cost_reduction.is_some() {
            return self.refuse("cost reduction", Plan::E4);
        }
        if targets.len() > 32 {
            return self.invalid("more than 32 target slots");
        }
        if alternative_costs.len() > 255 {
            return self.invalid("more than 255 alternative costs");
        }
        // The costs lower with the effect's name stores, so one numbering
        // serves the whole card (J6).
        let alternatives = alternative_costs
            .iter()
            .map(|a| {
                Ok(AltCostDef {
                    cost: self.cost(&a.cost)?,
                    condition: a.condition.as_ref().map(|c| self.cond(c)).transpose()?,
                })
            })
            .collect::<Lowered<Vec<_>>>()?;
        let additional = self.cost(additional_costs)?;
        let (targets, effect, mode_masks) = self.body(targets, effect)?;
        Ok(SpellDef {
            slot: self.slot(),
            targets: targets.into_iter().collect(),
            effect,
            mode_masks: mode_masks.into_iter().collect(),
            alternatives,
            additional,
            kicker: None,
        })
    }

    fn slot(&self) -> AbilitySlot {
        AbilitySlot::Printed(u16::try_from(self.ability).unwrap_or(u16::MAX))
    }

    /// An activated ability that uses the stack (CR 602.2) (J10): the cost
    /// lowers first, as a spell's costs do, so one numbering of name stores
    /// serves it.
    fn activated(&mut self, a: &ActivatedAbility) -> Lowered<ActivatedDef> {
        let ActivatedAbility {
            cost,
            targets,
            effect,
            timing,
            once_per_turn,
            condition,
            zone,
            cost_reduction,
        } = a;
        // CR 113.6b, 113.6m: an ability that works from another zone, as in
        // the old engine's `ability_works_in`: the hand (decided 3 of plan
        // E4g).
        let Some(zone) = ability_zone(*zone) else {
            return self.refuse("an ability that works outside the battlefield", Plan::E4);
        };
        if targets.len() > 32 {
            return self.invalid("more than 32 target slots");
        }
        let cost = self.cost(cost)?;
        // CR 601.2f via CR 602.2b (decided 4 of plan E4g).
        let reduction = cost_reduction.as_ref().map(|q| self.qty(q)).transpose()?;
        let (targets, effect, mode_masks) = self.body(targets, effect)?;
        Ok(ActivatedDef {
            slot: self.slot(),
            cost,
            targets,
            effect,
            mode_masks,
            sorcery: *timing == Timing::Sorcery,
            once_per_turn: *once_per_turn,
            condition: condition.as_ref().map(|c| self.cond(c)).transpose()?,
            zone,
            reduction,
        })
    }

    /// A mana ability (CR 605.1a) (J12): the old engine's `ManaAbility`. It
    /// has no target. It may work from the hand (decided 3 of plan E4g) and
    /// have a condition (decided 5); "activate only as an instant" limits
    /// nothing a mana ability offered only with priority isn't already
    /// limited by (CR 602.5e). "Only as a sorcery", "only once each turn"
    /// and a cost reduction are plan E4's. Its cost is paid before its
    /// effect runs, by the effect task's payment frames, which size X and
    /// the open symbols as nothing: a cost with either is plan E4's.
    fn mana_ability(&mut self, a: &ActivatedAbility) -> Lowered<ManaAbilityDef> {
        let ActivatedAbility {
            cost,
            targets: _,
            effect,
            timing,
            once_per_turn,
            condition,
            zone,
            cost_reduction,
        } = a;
        let Some(zone) = ability_zone(*zone) else {
            return self.refuse(
                "a mana ability that works outside the battlefield",
                Plan::E4,
            );
        };
        if cost_reduction.is_some() {
            return self.refuse("cost reduction", Plan::E4);
        }
        if *timing == Timing::Sorcery || *once_per_turn {
            return self.refuse(
                "a mana ability with a limit on when it is activated",
                Plan::E4,
            );
        }
        let cost = self.cost(cost)?;
        if cost
            .mana
            .iter()
            .any(|s| *s == ManaSym::X || !symbol_options(*s).is_empty())
        {
            return self.refuse(
                "a mana ability's cost with X, hybrid or Phyrexian symbols",
                Plan::E4,
            );
        }
        // CR 106.6 (decided 7 of plan E4g): what the mana may be spent on,
        // when adding it is the whole effect. The ability keeps it and the
        // effect adds the mana as any other; anywhere else "spend this mana
        // only" is refused, as `effect` refuses it.
        let (effect, restriction) = match effect {
            Effect::AddMana {
                mana,
                spend_only_on: Some(spells),
                uncounterable,
                to,
            } => (
                Cow::Owned(Effect::AddMana {
                    mana: mana.clone(),
                    spend_only_on: None,
                    uncounterable: false,
                    to: to.clone(),
                }),
                Some(ManaRestriction {
                    spells: self.filter(spells)?,
                    uncounterable: *uncounterable,
                }),
            ),
            other => (Cow::Borrowed(other), None),
        };
        let effect = self.effect(&effect)?;
        let Some(bags) = mana_outcomes(&effect) else {
            return self.refuse(
                "a mana ability that doesn't add mana exactly once",
                Plan::E4,
            );
        };
        // CR 602.5, CR 602.1b (decided 5 of plan E4g).
        let condition = condition.as_ref().map(|c| self.cond(c)).transpose()?;
        // CR 605.1a: the old engine's `tap_only`: its cost is exactly {T},
        // and its mana pays for anything (a payment knows no spell to judge
        // restricted mana by).
        let tap_only = cost.mana.is_empty()
            && cost.parts.as_slice() == [Part::Tap]
            && choice_free(&effect)
            && restriction.is_none();
        Ok(ManaAbilityDef {
            slot: self.slot(),
            bags,
            tap_only,
            cost,
            effect,
            zone,
            condition,
            restriction,
        })
    }

    /// An action from an opening hand (CR 103.6): no target and no mode,
    /// since it is neither cast nor activated.
    fn opening_hand(&mut self, o: &ir::OpeningHand) -> Lowered<OpeningHandDef> {
        if matches!(o.effect, Effect::Modal { .. }) {
            return self.refuse("a modal action from an opening hand", Plan::E4);
        }
        let (_, effect, _) = self.body(&[], &o.effect)?;
        Ok(OpeningHandDef {
            slot: self.slot(),
            not_starting_player: o.not_starting_player,
            effect,
        })
    }

    /// A triggered ability (CR 603.1) (decided 4): what it triggers on, its
    /// intervening "if" (CR 603.4), its target slots and its effect, with
    /// the slots each mode uses when it is modal (CR 700.2b, decided 10 of
    /// plan E4h). The trigger kinds the E4b cards don't use and X (L14 (8))
    /// are plan E4's.
    fn triggered(&mut self, t: &TriggeredAbility) -> Lowered<TriggeredDef> {
        let TriggeredAbility {
            trigger,
            condition,
            targets,
            effect,
            resolves_anyway,
        } = t;
        let when = self.when(trigger)?;
        if targets.len() > 32 {
            return self.invalid("more than 32 target slots");
        }
        let cond = condition.as_ref().map(|c| self.cond(c)).transpose()?;
        // Decided 3 of plan E4h: the old engine judges an attack trigger in
        // the middle of the declaration, before the attackers tap and
        // attack together (CR 508.1f, CR 508.1k, CR 508.1m).
        if matches!(when, TriggerWhen::Attacks(_)) && cond.as_ref().is_some_and(Cond::reads_tapped)
        {
            return self.refuse("an attack trigger reading tapped", Plan::E4);
        }
        // CR 603.3c: a modal one's modes are chosen as it is put on the
        // stack; each mode keeps the target slots it uses.
        let (targets, effect, mode_masks) = self.body(targets, effect)?;
        Ok(TriggeredDef {
            slot: self.slot(),
            when,
            cond,
            targets,
            effect,
            mode_masks,
            resolves_anyway: *resolves_anyway,
        })
    }

    /// What a triggered ability triggers on (CR 603.2), for the kinds the
    /// E4b cards use (decided 4); the others are plan E4's.
    fn when(&mut self, t: &Trigger) -> Lowered<TriggerWhen> {
        let unused = match t {
            Trigger::Enters(f) => return Ok(TriggerWhen::Enters(self.this_alone(f)?)),
            Trigger::Dies(f) => {
                self.dies_filter(f)?;
                return Ok(TriggerWhen::Dies(self.this_alone(f)?));
            }
            Trigger::Cast {
                second_each_turn: true,
                ..
            } => "trigger on the second spell each turn",
            // CR 702.40a: storm works on the stack.
            Trigger::Cast { spell, .. } if spell.this => "trigger on casting this spell",
            Trigger::Cast {
                by,
                spell,
                first_each_turn,
                second_each_turn: false,
            } => {
                return Ok(TriggerWhen::Cast {
                    by: rel(*by),
                    spell: self.source_filter(spell)?,
                    first_each_turn: *first_each_turn,
                });
            }
            // Decided 13 of plan E4h (S11): "their second card each turn".
            Trigger::Draws {
                by,
                except_first_in_draw_step,
                second_each_turn,
            } => {
                return Ok(TriggerWhen::Draws {
                    by: rel(*by),
                    except_first_in_draw_step: *except_first_in_draw_step,
                    second_each_turn: *second_each_turn,
                });
            }
            Trigger::GainsLife { by } => return Ok(TriggerWhen::GainsLife(rel(*by))),
            Trigger::LosesLife { by } => return Ok(TriggerWhen::LosesLife(rel(*by))),
            Trigger::TapsForMana { by, what } => {
                return Ok(TriggerWhen::TapsForMana {
                    by: rel(*by),
                    what: self.source_filter(what)?,
                });
            }
            Trigger::BeginningOf { step, whose } => {
                return Ok(TriggerWhen::BeginningOf {
                    step: step_name(*step),
                    whose: rel(*whose),
                });
            }
            Trigger::BecomesTarget { by, what } => {
                return Ok(TriggerWhen::BecomesTarget {
                    by: rel(*by),
                    what: self.this_alone(what)?,
                });
            }
            Trigger::LeavesBattlefield(_) => "trigger leaves the battlefield",
            Trigger::Discards { .. } => "trigger discards",
            // CR 508.3a, decided 3 of plan E4h: "this" alone, as the old
            // engine reads it.
            Trigger::Attacks(f) => return Ok(TriggerWhen::Attacks(self.this_alone(f)?)),
            // CR 603.2e, decided 9 of plan E4g: "this" alone.
            Trigger::BecomesTapped(f) if f.this => {
                return Ok(TriggerWhen::BecomesTapped(self.this_alone(f)?));
            }
            Trigger::BecomesTapped(_) => "trigger another permanent becomes tapped",
            Trigger::Searches { .. } => "trigger searches",
            // CR 510.3a, decided 6 of plan E4h: "this" alone; another
            // source's combat damage stays refused (moved to plan E5).
            Trigger::DealsCombatDamageToPlayer(f) if f.this => {
                return Ok(TriggerWhen::DealsCombatDamageToPlayer(self.this_alone(f)?));
            }
            Trigger::DealsCombatDamageToPlayer(_) => "trigger deals combat damage to a player",
            Trigger::Activates { .. } => "trigger activates an ability",
            Trigger::AnyOf(_) => "trigger on any of several events",
        };
        self.refuse(unused, Plan::E4)
    }

    /// The filter of an enters, dies or becomes-the-target trigger. There
    /// the old engine reads "this" alone, as "the object is the source", and
    /// skips the rest of the filter, while `Game::matches` judges every
    /// field, so "this" with other fields is plan E4's. (A tapped-for-mana
    /// filter the old engine judges whole, as `Game::matches` does.)
    fn this_alone(&mut self, f: &ObjectFilter) -> Lowered<Filter> {
        let only_this = ObjectFilter {
            this: true,
            ..ObjectFilter::default()
        };
        if f.this && *f != only_this {
            return self.refuse("trigger filter this with other fields", Plan::E4);
        }
        self.source_filter(f)
    }

    /// Decided 6, L3: a dies trigger looks back at an object that has left
    /// (CR 603.10a), judged as the old `def_matches` judges it: its printed
    /// types, subtypes, supertypes and colors, its last controller, whether
    /// it is a token, and "this" and "other". What else a filter can say is
    /// plan E4's there.
    fn dies_filter(&self, f: &ObjectFilter) -> Lowered<()> {
        let ObjectFilter {
            this: _,
            attached,
            other: _,
            types: _,
            not_types: _,
            subtypes: _,
            not_subtypes: _,
            supertypes: _,
            not_supertypes: _,
            color: _,
            controller: _,
            zone,
            token: _,
            named,
            owner,
            not_color,
            number_is,
            same_name,
            min_mana_value,
            max_mana_value,
            attacking,
        } = f;
        for (unread, what) in [
            (*attached, "attached"),
            (zone.is_some(), "zone"),
            (named.is_some(), "named"),
            (*owner != PlayerRel::Any, "owner"),
            (not_color.is_some(), "not_color"),
            (number_is.is_some(), "number_is"),
            (*same_name, "same_name"),
            (min_mana_value.is_some(), "min_mana_value"),
            (max_mana_value.is_some(), "max_mana_value"),
            (*attacking, "attacking"),
        ] {
            if unread {
                return self.refuse(&format!("filter {what} in a dies trigger"), Plan::E4);
            }
        }
        Ok(())
    }

    /// The target slots, the effect and, for a modal effect, the slots each
    /// mode uses (CR 601.2c). The caller has checked there are at most 32 slots.
    fn body(
        &mut self,
        targets: &[ir::TargetSpec],
        effect: &Effect,
    ) -> Lowered<(Vec<TargetSpec>, Eff, Vec<u32>)> {
        let targets = targets
            .iter()
            .enumerate()
            .map(|(i, t)| self.target(i, t))
            .collect::<Lowered<Vec<TargetSpec>>>()?;
        // CR 700.2a: a spell's or ability's modes are chosen as it is cast, so
        // a modal effect is the whole effect.
        let (effect, mode_masks) = match effect {
            Effect::Modal { min, max, modes } => {
                let (Ok(min), Ok(max)) = (u8::try_from(*min), u8::try_from(*max)) else {
                    return self.invalid("modal spell with impossible mode counts");
                };
                if min > max || usize::from(max) > modes.len() {
                    return self.invalid("modal spell with impossible mode counts");
                }
                let modes = self.effects(modes)?;
                let masks = modes.iter().map(Eff::target_mask).collect();
                (Eff::Modal { min, max, modes }, masks)
            }
            e => (self.effect(e)?, Vec::new()),
        };
        // At most 32 slots, so the mask of declared slots fits.
        let declared = (1u64 << targets.len()) - 1;
        let undeclared = u64::from(effect.target_mask()) & !declared;
        if undeclared != 0 {
            let n = undeclared.trailing_zeros();
            return self.invalid(&format!(
                "refers to target slot {n} but declares {} target slot(s)",
                targets.len()
            ));
        }
        Ok((targets, effect, mode_masks))
    }

    fn cost(&mut self, parts: &[CostPart]) -> Lowered<CostShape> {
        let mut shape = CostShape::default();
        for part in parts {
            let lowered = match part {
                CostPart::Mana(s) => {
                    let cost: ManaCost = s
                        .parse()
                        .or_else(|e| self.invalid(&format!("mana cost {s:?}: {e}")))?;
                    let symbols = mana_shape(&cost)
                        .map_err(|why| format!("ability {}: {why}", self.ability))?;
                    shape.mana.extend(symbols);
                    continue;
                }
                CostPart::Tap => Part::Tap,
                CostPart::Untap => Part::Untap,
                CostPart::PayLife(q) => Part::PayLife(self.qty(q)?),
                CostPart::Sacrifice(set) => Part::Sacrifice(self.set(set)?),
                // "Discard this card" (channel, CR 207.2c) names the source.
                CostPart::Discard(DiscardSpec::Chosen { count, filter }) => {
                    Part::Discard(DiscardSel::Chosen {
                        count: self.qty(count)?,
                        filter: self.cost_card_filter(filter)?,
                    })
                }
                CostPart::Discard(d) => Part::Discard(self.discard(d)?),
                CostPart::ExileFromHand(f) => Part::ExileFromHand(self.cost_card_filter(f)?),
                CostPart::ExileFromGraveyard { count, other } => Part::ExileFromGraveyard {
                    count: *count,
                    other: *other,
                },
                CostPart::TapUntapped { what, count } => Part::TapUntapped {
                    what: self.filter(what)?,
                    count: *count,
                },
                // CR 606.4
                CostPart::Loyalty(_) => return self.refuse("a loyalty cost", Plan::E4),
                // CR 118.1, CR 122.1
                CostPart::RemoveCounters { counter, amount } => Part::RemoveCounters {
                    counter: CounterKind::of_ir(*counter),
                    amount: *amount,
                },
                // CR 702.24a
                CostPart::ManaRepeated { .. } => {
                    return self.refuse("a repeated mana cost", Plan::E4);
                }
                // The exiled object is remembered for the effect.
                CostPart::Exile { .. } => {
                    return self.refuse("exiling a permanent as a cost", Plan::E4);
                }
            };
            shape.parts.push(lowered);
        }
        Ok(shape)
    }

    fn target(&mut self, slot: usize, t: &ir::TargetSpec) -> Lowered<TargetSpec> {
        // The old engine's `support.rs` turns away a slot that takes no target.
        let up_to = match t.up_to {
            None => None,
            Some(0) => return self.invalid(&format!("target slot {slot} allows zero targets")),
            Some(n) => {
                Some(u8::try_from(n).or_else(|_| self.invalid(&format!("up to {n} targets")))?)
            }
        };
        let kind = match &t.what {
            ir::TargetKind::Any => TargetKind::Any,
            ir::TargetKind::Player(r) => TargetKind::Player(rel(*r)),
            // E4b decided 10, L14 (19): the old engine judges a target with
            // no source, so "other" excludes nothing and "this" matches
            // nothing there; plan E4e brings them.
            ir::TargetKind::Object(f) | ir::TargetKind::Spell(f) if f.this || f.other => {
                let what = if f.this { "this" } else { "other" };
                return self.refuse(&format!("filter {what} in a target"), Plan::E4);
            }
            ir::TargetKind::Object(f) => {
                let f = self.attacking_filter(f, false)?;
                // Decided 7 of plan E4h: a card in a graveyard (CR 115.1);
                // a card in another zone is plan E4's.
                if f.zone.is_some_and(|z| z != FilterZone::Graveyard) {
                    return self.refuse("a target card outside the battlefield", Plan::E4);
                }
                TargetKind::Object(f)
            }
            // H14: a spell is on the stack; the old engine ignores the
            // filter's zone (`targets.rs` `is_spell_matching`).
            ir::TargetKind::Spell(f) => TargetKind::Spell(Filter {
                zone: None,
                ..self.filter(f)?
            }),
            ir::TargetKind::Ability | ir::TargetKind::SpellOrAbility(_) => {
                return self.refuse("a target ability on the stack", Plan::E4);
            }
        };
        Ok(TargetSpec { kind, up_to })
    }

    /// A sequence or the modes: a child number is a u8 (decided 3).
    fn effects(&mut self, v: &[Effect]) -> Lowered<Box<[Eff]>> {
        if v.len() > 256 {
            return self.invalid("more than 256 effects in one sequence");
        }
        v.iter().map(|e| self.effect(e)).collect()
    }

    fn boxed(&mut self, e: &Effect) -> Lowered<Box<Eff>> {
        self.effect(e).map(Box::new)
    }

    fn effect(&mut self, e: &Effect) -> Lowered<Eff> {
        Ok(match e {
            Effect::Seq(v) => Eff::Seq(self.effects(v)?),
            Effect::Modal { .. } => return self.invalid("a modal effect inside another effect"),
            Effect::May(x) => Eff::May(self.boxed(x)?),
            Effect::IfDoes {
                who,
                action,
                then,
                otherwise,
            } => Eff::IfDoes {
                who: self.player(who)?,
                action: self.boxed(action)?,
                then: self.boxed(then)?,
                otherwise: otherwise.as_deref().map(|x| self.boxed(x)).transpose()?,
            },
            Effect::If {
                condition,
                then,
                otherwise,
            } => Eff::If {
                cond: self.cond(condition)?,
                then: self.boxed(then)?,
                otherwise: otherwise.as_deref().map(|x| self.boxed(x)).transpose()?,
            },
            Effect::Unless {
                payer,
                cost,
                effect,
            } => Eff::Unless {
                payer: self.player(payer)?,
                cost: self.effect_cost(cost)?,
                effect: self.boxed(effect)?,
            },
            Effect::ForEachPlayer { players, effect } => Eff::ForEachPlayer {
                players: rel(*players),
                effect: self.boxed(effect)?,
            },
            Effect::DealDamage { to, amount } => Eff::DealDamage {
                to: self.recipient(to)?,
                amount: self.qty(amount)?,
            },
            // As in the old engine (`support.rs`): no destroying chosen objects.
            Effect::Destroy(ObjectSet::ChosenFrom { .. }) => {
                return self.refuse("destroying chosen objects", Plan::E4);
            }
            Effect::Destroy(s) => Eff::Destroy(self.set(s)?),
            // CR 406.3: face down or not; CR 607.2a: maybe remembered.
            Effect::Exile {
                what,
                face_down,
                remember,
            } => Eff::Exile {
                what: self.set(what)?,
                face_down: *face_down,
                remember: remember.as_deref().map(|n| self.remember(n)).transpose()?,
            },
            // CR 702.26
            Effect::PhaseOut {
                what: ObjectSet::ChosenFrom { .. },
            } => return self.refuse("phasing out chosen objects", Plan::E4),
            Effect::PhaseOut { what } => Eff::PhaseOut(self.set(what)?),
            // CR 611.2a
            Effect::PlayerRule {
                who,
                rule,
                until_end_of_turn,
            } => {
                let Some(rule) = player_rule(rule) else {
                    return self.refuse(&format!("player rule {}", words(rule)), Plan::E4);
                };
                Eff::PlayerRule {
                    who: self.player(who)?,
                    rule,
                    until_end_of_turn: *until_end_of_turn,
                }
            }
            // A chosen set is picked (H5), which neither effect asks for.
            Effect::CopyCard {
                what: ObjectSet::ChosenFrom { .. },
                ..
            } => return self.refuse("copying chosen cards", Plan::E4),
            Effect::Cast {
                what: ObjectSet::ChosenFrom { .. },
                ..
            } => return self.refuse("casting a chosen card", Plan::E4),
            // CR 707.12
            Effect::CopyCard { what, remember } => Eff::CopyCard {
                what: self.set(what)?,
                remember: self.remember(remember)?,
            },
            // CR 608.2g, CR 118.9
            Effect::Cast {
                what,
                without_paying: true,
            } => Eff::Cast(self.set(what)?),
            Effect::Cast { .. } => {
                return self.refuse(
                    "casting a spell during resolution and paying for it",
                    Plan::E4,
                );
            }
            Effect::Untap(s) => Eff::Untap(self.set(s)?),
            // Decided 8, 9 and 11 of plan E4h: none of these picks what it
            // acts on (a chosen set is picked, H5).
            Effect::Reveal(ObjectSet::ChosenFrom { .. }) => {
                return self.refuse("revealing chosen objects", Plan::E4);
            }
            Effect::Tap(ObjectSet::ChosenFrom { .. }) => {
                return self.refuse("tapping chosen objects", Plan::E4);
            }
            Effect::TapOrUntap(ObjectSet::ChosenFrom { .. }) => {
                return self.refuse("tapping or untapping chosen objects", Plan::E4);
            }
            Effect::Flicker(ObjectSet::ChosenFrom { .. }) => {
                return self.refuse("flickering chosen objects", Plan::E4);
            }
            // CR 701.20a (decided 8 of plan E4h, S7)
            Effect::Reveal(s) => Eff::Reveal(self.set(s)?),
            // CR 701.26a (decided 9 of plan E4h, S8)
            Effect::Tap(s) => Eff::Tap(self.set(s)?),
            // CR 608.2d, CR 701.26a (decided 9 of plan E4h, S8)
            Effect::TapOrUntap(s) => Eff::TapOrUntap(self.set(s)?),
            // CR 400.7, CR 111.8 (decided 11 of plan E4h, S9)
            Effect::Flicker(s) => Eff::Flicker(self.set(s)?),
            // CR 111.2: the token's definition is the pool's (decided 7).
            // CR 508.4: maybe tapped and attacking (decided 4 of plan E4h).
            Effect::CreateToken {
                token,
                count,
                controller,
                attacking,
            } => {
                self.check_token(token)?;
                Eff::CreateToken {
                    token: self.names.token(token),
                    count: self.qty(count)?,
                    controller: self.player(controller)?,
                    attacking: *attacking,
                }
            }
            // CR 500.8 (decided 5 of plan E4h).
            Effect::AdditionalCombatPhase => Eff::AdditionalCombatPhase,
            // CR 601.3, decided 7 of plan E4h: a target card, which only a
            // graveyard slot can name. A remembered card (Ragavan's, in
            // exile) is plan E4's.
            Effect::MayCastThisTurn(what @ ObjectSet::One(ObjectRef::Target(_))) => {
                Eff::MayCastThisTurn(self.set(what)?)
            }
            Effect::MayCastThisTurn(_) => {
                return self.refuse("permission to cast a card that is not a target", Plan::E4);
            }
            // CR 701.47a, L10: its Army token is a token form of the pool
            // like any other (decided 7).
            Effect::Amass { subtype, amount } => {
                self.check_token(&army_token(subtype))?;
                let (subtype, _) = self.names.amass(subtype);
                Eff::Amass {
                    subtype,
                    count: self.qty(amount)?,
                }
            }
            // CR 122.1: counters on objects chosen as the effect runs would
            // be a pick the engine doesn't ask for yet.
            Effect::PutCounters {
                what: ObjectSet::ChosenFrom { .. },
                ..
            }
            | Effect::RemoveCounters {
                what: ObjectSet::ChosenFrom { .. },
                ..
            } => return self.refuse("counters on chosen objects", Plan::E4),
            Effect::PutCounters {
                what,
                counter,
                amount,
            } => Eff::PutCounters {
                what: self.set(what)?,
                counter: CounterKind::of_ir(*counter),
                amount: self.qty(amount)?,
            },
            Effect::RemoveCounters {
                what,
                counter,
                amount,
            } => Eff::RemoveCounters {
                what: self.set(what)?,
                counter: CounterKind::of_ir(*counter),
                amount: self.qty(amount)?,
            },
            // CR 701.6a: a target spell, or the spell or ability a trigger
            // saw ("counter that spell or ability", ward's, L10), as in the
            // old engine.
            Effect::Counter(s @ ObjectSet::One(ObjectRef::Target(_) | ObjectRef::Triggering)) => {
                Eff::Counter(self.set(s)?)
            }
            Effect::Counter(_) => {
                return self.refuse(
                    "countering anything but a target spell or the triggering spell or ability",
                    Plan::E4,
                );
            }
            Effect::Move {
                what,
                to,
                under_owners: false,
            } => Eff::Move {
                what: self.set(what)?,
                to: self.dest(*to)?,
            },
            Effect::Move { .. } => {
                return self.refuse("moving under the owners' control", Plan::E4);
            }
            Effect::Sacrifice { who, what } => Eff::Sacrifice {
                who: self.player(who)?,
                what: self.set(what)?,
            },
            Effect::Draw { who, amount } => Eff::Draw {
                who: self.player(who)?,
                amount: self.qty(amount)?,
            },
            Effect::Discard { who, what } => Eff::Discard {
                who: self.player(who)?,
                what: self.discard(what)?,
            },
            Effect::GainLife { who, amount } => Eff::GainLife {
                who: self.player(who)?,
                amount: self.qty(amount)?,
            },
            Effect::LoseLife { who, amount } => Eff::LoseLife {
                who: self.player(who)?,
                amount: self.qty(amount)?,
            },
            // CR 107.3: "add X mana", or as much as a number the game works
            // out as the effect runs, such as a mana value (J4; the old
            // engine's dynamic mana).
            Effect::AddMana {
                mana:
                    mana @ (ManaSpec::AnyColor(q @ Quantity::Expr(_))
                    | ManaSpec::AnyOneColor(q @ Quantity::Expr(_))
                    | ManaSpec::Colorless(q @ Quantity::Expr(_))),
                spend_only_on: None,
                uncounterable: false,
                to,
            } => Eff::AddManaX {
                to: to.as_ref().map(|p| self.player(p)).transpose()?,
                kind: match mana {
                    ManaSpec::AnyColor(_) => ManaCount::AnyColor,
                    ManaSpec::AnyOneColor(_) => ManaCount::AnyOneColor,
                    _ => ManaCount::Colorless,
                },
                amount: self.qty(q)?,
            },
            // CR 605.1b: one mana of a type the triggering mana ability
            // produced (L9), only in a triggered ability.
            Effect::AddMana {
                mana: ManaSpec::TypeProducedByTrigger,
                spend_only_on: None,
                uncounterable: false,
                to,
            } => {
                self.triggering()?;
                Eff::AddManaProduced {
                    to: to.as_ref().map(|p| self.player(p)).transpose()?,
                }
            }
            // S5, decided 6 of plan E4g: mana whose outcomes depend on the
            // game (CR 106.7, CR 607.2a, CR 903.4f), so none is precomputed.
            Effect::AddMana {
                mana:
                    mana @ (ManaSpec::CommanderIdentity
                    | ManaSpec::OpponentLandColors
                    | ManaSpec::Times { .. }
                    | ManaSpec::ColorOf(_)
                    | ManaSpec::ColorsAmong(_)),
                spend_only_on: None,
                uncounterable: false,
                to,
            } => Eff::AddManaDynamic {
                to: to.as_ref().map(|p| self.player(p)).transpose()?,
                spec: self.dynamic_mana(mana)?,
            },
            Effect::AddMana {
                mana,
                spend_only_on: None,
                uncounterable: false,
                to,
            } => Eff::AddMana {
                to: to.as_ref().map(|p| self.player(p)).transpose()?,
                bags: self.bags(mana)?,
            },
            // CR 106.6: what the mana may pay for.
            Effect::AddMana { .. } => return self.refuse("restricted mana", Plan::E4),
            Effect::Search {
                who,
                filter,
                count,
                to,
                reveal,
                max_mana_value: None,
                graveyard: false,
                rest_to: None,
                remember: None,
                up_to: false,
                different_names: false,
                split: None,
            } => Eff::Search {
                who: self.player(who)?,
                filter: self.filter(filter)?,
                count: self.count(count)?,
                to: self.dest(*to)?,
                reveal: *reveal,
            },
            Effect::Search { .. } => return self.refuse("a search with extra terms", Plan::E4),
            Effect::Shuffle(p) => Eff::Shuffle(self.player(p)?),
            Effect::Scry { who, amount } => Eff::Scry {
                who: self.player(who)?,
                amount: self.qty(amount)?,
            },
            Effect::LookAtTop {
                who,
                count,
                take,
                rest,
            } => Eff::LookAtTop {
                who: self.player(who)?,
                count: self.qty(count)?,
                take: take.as_ref().map(|t| self.take(t)).transpose()?,
                rest: match rest {
                    ir::RestOrder::TopAnyOrder => RestOrder::TopAnyOrder,
                    ir::RestOrder::BottomAnyOrder => RestOrder::BottomAnyOrder,
                    ir::RestOrder::BottomRandom => RestOrder::BottomRandom,
                },
            },
            Effect::MoveCards {
                who,
                from,
                count,
                to,
            } => Eff::MoveCards {
                who: self.player(who)?,
                from: self.zone(*from)?,
                count: self.qty(count)?,
                to: self.dest(*to)?,
            },
            Effect::RevealUntil {
                who,
                filter,
                found_to,
                rest_to,
            } => Eff::RevealUntil {
                who: self.player(who)?,
                filter: self.filter(filter)?,
                found_to: self.dest(*found_to)?,
                rest_to: self.dest(*rest_to)?,
            },
            Effect::Choose {
                what: ChoiceSpec::CardName,
                store,
            } => Eff::ChooseName {
                store: self.store(store)?,
            },
            Effect::Choose { what, .. } => {
                return self.refuse(&format!("choosing a {}", words(what)), Plan::E4);
            }
            Effect::WinGame(p) => Eff::WinGame(self.player(p)?),
            // CR 104.3e
            Effect::LoseGame(p) => Eff::LoseGame(self.player(p)?),
            // CR 603.7a: it triggers on one of decided 4's kinds. The IR
            // gives it no target slot of its own (L14 (15)): a target its
            // effect refers to is one of this ability's, which `body` checks
            // is declared. Its effect is a triggered ability's, so it sees
            // what triggered it, and X there is plan E4's (L14 (8)).
            Effect::Delayed { at, effect } => {
                let when = self.when(at)?;
                let outer = std::mem::replace(&mut self.trigger, true);
                let effect = self.boxed(effect);
                self.trigger = outer;
                Eff::Delayed {
                    when,
                    effect: effect?,
                }
            }
            // Decided 13: the name is looked up once, here.
            Effect::Escape(x) => match escapes::lookup(&x.function) {
                Some(id) => Eff::Escape(id),
                None if escapes::PLAN_E4.contains(&x.function.as_str()) => {
                    return self.refuse(&format!("escape {}", x.function), Plan::E4);
                }
                None => {
                    return self.invalid(&format!("escape {} (not registered)", x.function));
                }
            },
            Effect::Pay { who, cost } => Eff::Pay {
                who: self.player(who)?,
                cost: self.effect_cost(cost)?,
            },
            // CR 611.2c, CR 611.2d, CR 613.4c: plan E4d.
            Effect::Pump {
                what,
                power,
                toughness,
            } => Eff::Pump {
                what: self.set(what)?,
                power: self.qty(power)?,
                toughness: self.qty(toughness)?,
            },
            // CR 613.1f: only a keyword the engine marks.
            Effect::GainKeyword { what, keyword } => Eff::GainKeywords {
                what: self.set(what)?,
                keywords: self.marked(keyword, "gaining keyword")?,
            },
            Effect::GainControl { to: Some(_), .. } => {
                return self.refuse("gaining control for another player", Plan::E4);
            }
            // CR 613.1b
            Effect::GainControl {
                what,
                until_end_of_turn,
                to: None,
            } => Eff::GainControl {
                what: self.set(what)?,
                until_end_of_turn: *until_end_of_turn,
            },
            // CR 707.2, CR 707.9a; decided 12 of plan E4h (S10): the tokens
            // may be remembered.
            Effect::CreateTokenCopy {
                of,
                except,
                remember,
            } => Eff::CreateTokenCopy {
                of: self.set(of)?,
                except: self.copy_exception(except)?,
                remember: remember.as_deref().map(|n| self.remember(n)).transpose()?,
            },
            Effect::CopySpell { count: Some(_), .. } => {
                return self.refuse("a spell copy with a count", Plan::E4);
            }
            Effect::CopySpell {
                controller: Some(_),
                ..
            } => return self.refuse("a spell copy under another player", Plan::E4),
            // CR 707.10, CR 707.10c. A copy of a permanent spell is not yet
            // made a token as it resolves (CR 707.10a, CR 111.13); no E4d card
            // copies a permanent spell.
            Effect::CopySpell {
                what,
                new_targets,
                count: None,
                controller: None,
            } => Eff::CopySpell {
                what: self.set(what)?,
                new_targets: *new_targets,
            },
            other => return self.refuse(&format!("effect {}", words(other)), Plan::E4),
        })
    }

    /// The mark of keyword `k` (CR 702), or the refusal `what` names: only a
    /// keyword the engine runs as a mark can be given.
    fn marked(&self, k: &ir::Keyword, what: &str) -> Lowered<Keywords> {
        match keyword_bit(k) {
            Some(bit) => Ok(bit),
            None => self.refuse(&format!("{what} {}", words(k)), Plan::E4),
        }
    }

    /// What a token copy's exception gives it (CR 707.9a): keyword abilities
    /// the engine marks, and triggered abilities, compiled into the face's
    /// granted slots (decided 12 of plan E4h). Another kind of ability (a
    /// static one), a card type, a subtype, "isn't legendary" or counters
    /// are plan E4's.
    fn copy_exception(&mut self, except: &ir::CopyExcept) -> Lowered<CopyExcept> {
        let ir::CopyExcept {
            types,
            subtypes,
            abilities,
            not_legendary,
            counters,
        } = except;
        for (given, what) in [
            (!types.is_empty(), "a token copy exception with types"),
            (!subtypes.is_empty(), "a token copy exception with subtypes"),
            (*not_legendary, "a token copy that isn't legendary"),
            (!counters.is_empty(), "a token copy exception with counters"),
        ] {
            if given {
                return self.refuse(what, Plan::E4);
            }
        }
        let mut out = CopyExcept::default();
        for a in abilities {
            match a {
                Ability::Keyword(keyword) => {
                    let mark = self.marked(keyword, "a token copy exception with keyword")?;
                    out.keywords = out.keywords.with(mark);
                    if let Some(grants) = self.grants.as_mut() {
                        grants.keyword();
                    }
                }
                Ability::Triggered(t) => {
                    let Some(grants) = self.grants.as_mut() else {
                        return self.refuse(
                            "a token copy exception with a triggered ability in this kind of ability",
                            Plan::E4,
                        );
                    };
                    out.granted
                        .push(grants.trigger(self.ability, t, self.names)?);
                }
                _ => {
                    return self.refuse(
                        "a token copy exception that isn't a keyword or a triggered ability",
                        Plan::E4,
                    );
                }
            }
        }
        Ok(out)
    }

    /// Whether the pool can define the token `spec` makes: a predefined token
    /// the engine doesn't define, or a creature token with something it can't
    /// run yet (a keyword), is refused by the card that makes it (decided 7).
    fn check_token(&self, spec: &ir::TokenSpec) -> Lowered<()> {
        let Some(input) = token_def_input(spec) else {
            let ir::TokenSpec::Predefined(name) = spec else {
                return self.invalid("a token with no definition");
            };
            return self.refuse(&format!("predefined token {name}"), Plan::E4);
        };
        lower(&input, &mut Names::default())
            .map(drop)
            .map_err(|e| format!("ability {}: token {}: {}", self.ability, e.name, e.reason))
    }

    fn cond(&mut self, c: &Condition) -> Lowered<Cond> {
        match c {
            Condition::AtLeast(a, b) => Ok(Cond::AtLeast(self.qty(a)?, self.qty(b)?)),
            // CR 702.33d
            Condition::Kicked => Ok(Cond::Kicked),
            // CR 903.3d
            Condition::ControlCommander => Ok(Cond::ControlCommander),
            // Decided 17, L9
            Condition::UnusedThisTurn => Ok(Cond::UnusedThisTurn),
            // CR 603.4, decided 10 of plan E4g
            Condition::ThisTapped => Ok(Cond::ThisTapped),
            // CR 506.1, decided 5 of plan E4h
            Condition::InCombat => Ok(Cond::InCombat),
            // Decided 8 of plan E4h: the old engine's `matches_card` reads
            // no zone, so the filter keeps none.
            Condition::TopOfLibraryMatches { who, filter } => {
                let mut filter = self.filter(filter)?;
                filter.zone = None;
                Ok(Cond::TopOfLibraryMatches {
                    who: self.player(who)?,
                    filter,
                })
            }
            Condition::Not(c) => Ok(Cond::Not(Box::new(self.cond(c)?))),
            other => self.refuse(&format!("condition {}", words(other)), Plan::E4),
        }
    }

    /// The cost an "unless" or an effect's payment asks for (CR 118.12a):
    /// lowered by `cost`, so a name store a part refers to is numbered with
    /// the rest of the effect's. A mana cost with X or a hybrid or Phyrexian
    /// symbol is plan E4's (the payment frame sizes them as nothing, and the
    /// reason names the plan): those are chosen as a
    /// spell is cast, which an effect's payment is not. A repeated mana cost
    /// (CR 702.24a) is the shape's mana paid as many times over as its
    /// number says; with other mana beside it, which the old engine pays
    /// part by part, it is plan E4's.
    fn effect_cost(&mut self, parts: &[CostPart]) -> Lowered<CostShape> {
        let mut times = None;
        let mut mana_parts = 0;
        let mut plain = Vec::with_capacity(parts.len());
        for part in parts {
            let (CostPart::Mana(s) | CostPart::ManaRepeated { mana: s, .. }) = part else {
                plain.push(part.clone());
                continue;
            };
            let cost: ManaCost = s
                .parse()
                .or_else(|e| self.invalid(&format!("mana cost {s:?}: {e}")))?;
            cost_req(&cost).map_err(|why| format!("ability {}: {why}", self.ability))?;
            mana_parts += 1;
            if let CostPart::ManaRepeated { times: q, .. } = part {
                times = Some(self.qty(q)?);
            }
            plain.push(CostPart::Mana(s.clone()));
        }
        if times.is_some() && mana_parts > 1 {
            return self.refuse("a repeated mana cost with other mana", Plan::E4);
        }
        let mut shape = self.cost(&plain)?;
        shape.mana_times = times;
        Ok(shape)
    }

    fn qty(&mut self, q: &Quantity) -> Lowered<Qty> {
        let e = match q {
            Quantity::Fixed(n) => return Ok(Qty::Fixed(*n)),
            Quantity::Expr(e) => e,
        };
        Ok(match e {
            QuantityExpr::X => self.x()?,
            QuantityExpr::PowerOf(r) => Qty::PowerOf(self.obj(r)?),
            QuantityExpr::ManaValueOf(r) => Qty::ManaValueOf(self.obj(r)?),
            QuantityExpr::Count(f) => Qty::Count(self.filter(f)?),
            QuantityExpr::MostDiscardedThisWay => Qty::MostDiscarded,
            QuantityExpr::LifeOf(p) => Qty::LifeOf(self.player(p)?),
            QuantityExpr::CardsInLibrary(p) => Qty::CardsInLibrary(self.player(p)?),
            QuantityExpr::HalfRoundedUp(q) => Qty::HalfRoundedUp(Box::new(self.qty(q)?)),
            QuantityExpr::TriggeringAmount => {
                self.triggering()?;
                Qty::TriggeringAmount
            }
            // CR 122.1
            QuantityExpr::CountersOn { what, counter } => {
                Qty::CountersOn(self.obj(what)?, CounterKind::of_ir(*counter))
            }
            // S11: the filter's own controller is not looked at, as in the
            // old engine's `CountOf`; the player says whose they are.
            QuantityExpr::CountOf { filter, controller } => Qty::CountOf {
                filter: Filter {
                    controller: None,
                    ..self.filter(filter)?
                },
                controller: self.player(controller)?,
            },
            // CR 510.2, decided 6 of plan E4h.
            QuantityExpr::OpponentsDealtCombatDamageThisTurn => {
                Qty::OpponentsDealtCombatDamageThisTurn
            }
            other => return self.refuse(&format!("quantity {}", words(other)), Plan::E4),
        })
    }

    /// The announced X (CR 107.3). The old engine announces none for a
    /// triggered ability (CR 107.3m, L14 (8)), so there it is plan E4's.
    fn x(&self) -> Lowered<Qty> {
        if self.trigger {
            return self.refuse("X in a triggered ability", Plan::E4);
        }
        Ok(Qty::X)
    }

    /// "That player", "that card", "that much": what the event that
    /// triggered the ability saw (CR 603.2), so only a triggered ability has
    /// it. Elsewhere the IR is wrong, as the old `support.rs` says.
    fn triggering(&self) -> Lowered<()> {
        // Minor 5: in a replacement effect it names the replaced event.
        if self.replacement && !self.trigger {
            return self.refuse(
                "a reference to the replaced event in a replacement effect",
                Plan::E4,
            );
        }
        if !self.trigger {
            return self.invalid("a reference to a trigger event outside a triggered ability");
        }
        Ok(())
    }

    /// Target slot `n`, as an effect refers to it: a target mask has bits
    /// for slots 0 to 31 only, so a higher slot would escape the check for
    /// undeclared slots (Q55, CF3).
    fn slot_ref(&self, n: u8) -> Lowered<u8> {
        if n >= 32 {
            return self.invalid(&format!(
                "refers to target slot {n} (slots run from 0 to 31)"
            ));
        }
        Ok(n)
    }

    /// A fixed number of cards or objects (CR 107.1b: never below 0).
    fn count(&self, q: &Quantity) -> Lowered<u8> {
        match q {
            Quantity::Fixed(n) => {
                u8::try_from((*n).max(0)).or_else(|_| self.invalid(&format!("a count of {n}")))
            }
            Quantity::Expr(_) => self.refuse("a count that varies", Plan::E4),
        }
    }

    /// The number of the remembered name `name`, one table for the pool
    /// (CR 607.2a).
    fn remember(&mut self, name: &str) -> Lowered<u8> {
        match self.names.remember(name) {
            Some(n) => Ok(n),
            None => self.invalid("more than 256 remembered names"),
        }
    }

    fn player(&mut self, p: &PlayerRef) -> Lowered<PlayerSel> {
        Ok(match p {
            PlayerRef::You => PlayerSel::You,
            PlayerRef::Each => PlayerSel::Each,
            PlayerRef::Target(n) => PlayerSel::Target(self.slot_ref(*n)?),
            PlayerRef::ControllerOf(r) => PlayerSel::ControllerOf(self.obj(r)?),
            PlayerRef::Triggering => {
                self.triggering()?;
                PlayerSel::Triggering
            }
            other => return self.refuse(&format!("player {}", words(other)), Plan::E4),
        })
    }

    fn obj(&mut self, r: &ObjectRef) -> Lowered<ObjRef> {
        match r {
            ObjectRef::This => Ok(ObjRef::This),
            ObjectRef::Target(n) => Ok(ObjRef::Target(self.slot_ref(*n)?)),
            ObjectRef::Triggering => self.triggering().map(|()| ObjRef::Triggering),
            ObjectRef::Remembered(name) => self.remember(name).map(ObjRef::Remembered),
            other => self.refuse(&format!("object {}", words(other)), Plan::E4),
        }
    }

    fn recipient(&mut self, r: &ir::Recipient) -> Lowered<Recipient> {
        Ok(match r {
            ir::Recipient::Target(n) => Recipient::Target(self.slot_ref(*n)?),
            ir::Recipient::Player(p) => Recipient::Player(self.player(p)?),
            ir::Recipient::Object(o) => Recipient::Object(self.obj(o)?),
            ir::Recipient::Each(_) => return self.refuse("damage to each object", Plan::E4),
        })
    }

    fn set(&mut self, s: &ObjectSet) -> Lowered<ObjSet> {
        Ok(match s {
            ObjectSet::One(r) => ObjSet::One(self.obj(r)?),
            // E4b decided 10: "each other creature" names the source.
            // Decided 5 of plan E4h: "attacking creatures".
            ObjectSet::All(f) => ObjSet::All(self.attacking_filter(f, true)?),
            ObjectSet::TopOfLibrary { owner, count } => ObjSet::TopOfLibrary {
                owner: self.player(owner)?,
                count: self.qty(count)?,
            },
            ObjectSet::ChosenFrom {
                who,
                zone,
                filter,
                count,
            } => {
                // The zone chosen from becomes the filter's.
                let zone = self.filter_zone(*zone)?;
                // CR 202.3: a mana value limit on what is chosen; only
                // `Game::matches` judges one, so it lowers only here.
                let max_mana_value = filter.max_mana_value;
                let mut filter = self.attacking_filter(
                    &ObjectFilter {
                        max_mana_value: None,
                        ..filter.clone()
                    },
                    false,
                )?;
                filter.max_mana_value = max_mana_value;
                if filter.zone.is_some() && filter.zone != zone {
                    return self.invalid("a choice from one zone with a filter of another");
                }
                filter.zone = zone;
                ObjSet::ChosenFrom {
                    who: self.player(who)?,
                    filter,
                    count: self.count(count)?,
                }
            }
            ObjectSet::Zone { .. } => return self.refuse("every card in a zone", Plan::E4),
        })
    }

    fn discard(&mut self, d: &DiscardSpec) -> Lowered<DiscardSel> {
        Ok(match d {
            DiscardSpec::Hand => DiscardSel::Hand,
            DiscardSpec::Chosen { count, filter } => DiscardSel::Chosen {
                count: self.qty(count)?,
                filter: self.filter(filter)?,
            },
            DiscardSpec::Random(q) => DiscardSel::Random(self.qty(q)?),
        })
    }

    fn take(&mut self, t: &TakeSpec) -> Lowered<Take> {
        // The old engine puts cards taken for the top of the library there
        // after the rest (H11 places them first); no E3a card does it.
        if t.to == Destination::TopOfLibrary {
            return self.refuse("taking cards to the top of the library", Plan::E4);
        }
        Ok(Take {
            filter: self.filter(&t.filter)?,
            up_to: u8::try_from(t.up_to)
                .or_else(|_| self.invalid(&format!("taking up to {}", t.up_to)))?,
            to: self.dest(t.to)?,
        })
    }

    fn dest(&self, d: Destination) -> Lowered<Dest> {
        Ok(match d {
            Destination::Hand => Dest::Hand,
            Destination::Battlefield => Dest::Battlefield,
            Destination::Graveyard => Dest::Graveyard,
            Destination::Exile => Dest::Exile,
            Destination::TopOfLibrary => Dest::LibraryTop,
            Destination::BottomOfLibrary => Dest::LibraryBottom,
            Destination::BattlefieldTapped => Dest::BattlefieldTapped,
        })
    }

    fn zone(&self, z: ZoneName) -> Lowered<FilterZone> {
        Ok(match z {
            ZoneName::Battlefield => FilterZone::Battlefield,
            ZoneName::Library => FilterZone::Library,
            ZoneName::Graveyard => FilterZone::Graveyard,
            ZoneName::Hand => FilterZone::Hand,
            other => return self.refuse(&format!("the {} zone", words(&other)), Plan::E4),
        })
    }

    /// A filter's zone: None for the battlefield, its default.
    fn filter_zone(&self, z: ZoneName) -> Lowered<Option<FilterZone>> {
        Ok(Some(self.zone(z)?).filter(|z| *z != FilterZone::Battlefield))
    }

    /// A filter that can't name the source.
    fn filter(&mut self, f: &ObjectFilter) -> Lowered<Filter> {
        self.lower_filter(f, false)
    }

    /// A filter that can name the source ("this", "other"): a trigger's or
    /// an object set's (E4b decided 10). `Game::matches` judges them against
    /// the context's source.
    fn source_filter(&mut self, f: &ObjectFilter) -> Lowered<Filter> {
        self.lower_filter(f, true)
    }

    /// The filter of the card a cost discards or exiles from a hand: "this
    /// card" names the source (a channel ability's, a Spirit Guide's;
    /// decided 3 of plan E4g), which the cost judges as the old engine's
    /// `(filter.this || id != source)` does. "Another" is still plan E4's.
    fn cost_card_filter(&mut self, f: &ObjectFilter) -> Lowered<Filter> {
        if f.other {
            return self.refuse("filter other", Plan::E4);
        }
        self.source_filter(f)
    }

    /// The filter of an effect's object set or target, which may say
    /// "attacking" (CR 506.4; decided 5 of plan E4h): only `Game::matches`
    /// reads it, so it lowers only there. `source` as in [`Self::source_filter`].
    fn attacking_filter(&mut self, f: &ObjectFilter, source: bool) -> Lowered<Filter> {
        let without = ObjectFilter {
            attacking: false,
            ..f.clone()
        };
        let mut lowered = self.lower_filter(&without, source)?;
        lowered.attacking = f.attacking;
        Ok(lowered)
    }

    fn lower_filter(&mut self, f: &ObjectFilter, source: bool) -> Lowered<Filter> {
        let ObjectFilter {
            this,
            attached,
            other,
            types,
            not_types,
            subtypes,
            not_subtypes,
            supertypes,
            not_supertypes,
            color,
            controller,
            zone,
            token,
            named,
            owner,
            not_color,
            number_is,
            same_name,
            min_mana_value,
            max_mana_value,
            attacking,
        } = f;
        for (unused, what) in [
            (*this && !source, "this"),
            (*other && !source, "other"),
            (token.is_some(), "token"),
            (not_color.is_some(), "not_color"),
            (number_is.is_some(), "number_is"),
            (*same_name, "same_name"),
            (min_mana_value.is_some(), "min_mana_value"),
            (max_mana_value.is_some(), "max_mana_value"),
            (*attacking, "attacking"),
        ] {
            if unused {
                return self.refuse(&format!("filter {what}"), Plan::E4);
            }
        }
        // Interned as written: IR subtypes are spelled as on type lines.
        let mut subtypes: SmallVec<[u32; 2]> =
            subtypes.iter().map(|s| self.names.subtype(s)).collect();
        subtypes.sort_unstable();
        subtypes.dedup();
        let mut not_subtypes: SmallVec<[u32; 2]> =
            not_subtypes.iter().map(|s| self.names.subtype(s)).collect();
        not_subtypes.sort_unstable();
        not_subtypes.dedup();
        Ok(Filter {
            types: self.card_types(types)?,
            not_types: self.card_types(not_types)?,
            supertypes: self.supertypes(supertypes)?,
            not_supertypes: self.supertypes(not_supertypes)?,
            subtypes,
            not_subtypes,
            attached: *attached,
            color: color.as_deref().map(colors_of),
            controller: filter_rel(*controller),
            owner: filter_rel(*owner),
            zone: zone.map(|z| self.filter_zone(z)).transpose()?.flatten(),
            named: named.as_deref().map(|n| self.store(n)).transpose()?,
            this: *this,
            other: *other,
            max_mana_value: None,
            attacking: false,
        })
    }

    /// Card type words, any case (as the old `matches_filter` compares them).
    fn card_types(&self, words: &[String]) -> Lowered<u16> {
        words.iter().try_fold(0, |m, w| {
            match CardType::ALL
                .iter()
                .find(|t| t.word().eq_ignore_ascii_case(w))
            {
                Some(t) => Ok(m | type_bit(*t)),
                None => self.invalid(&format!("unknown card type {w:?}")),
            }
        })
    }

    fn supertypes(&self, words: &[String]) -> Lowered<u8> {
        words.iter().try_fold(0, |m, w| {
            match Supertype::ALL
                .iter()
                .find(|t| t.word().eq_ignore_ascii_case(w))
            {
                Some(t) => Ok(m | supertype_bit(*t)),
                None => self.invalid(&format!("unknown supertype {w:?}")),
            }
        })
    }

    /// The number of name store `name` in this ability (decided 3).
    fn store(&mut self, name: &str) -> Lowered<u8> {
        let i = match self.stores.iter().position(|s| s == name) {
            Some(i) => i,
            None => {
                self.stores.push(name.to_owned());
                self.stores.len() - 1
            }
        };
        u8::try_from(i).or_else(|_| self.invalid("more than 256 name stores"))
    }

    /// H12: every outcome of adding the mana, in descending [W, U, B, R, G, C]
    /// order (so one mana of any color comes out W, U, B, R, G), as the old
    /// engine's `mana_output` and `expand_bags`.
    fn bags(&self, mana: &ManaSpec) -> Lowered<SmallVec<[ManaBag; 1]>> {
        let amount = |q: &Quantity| match q {
            Quantity::Fixed(n) if (1..=16).contains(n) => {
                usize::try_from(*n).or_else(|_| self.invalid(&format!("{n} mana")))
            }
            _ => self.refuse("an amount of mana that varies", Plan::E4),
        };
        let alternatives: Vec<Vec<u8>> = match mana {
            ManaSpec::Fixed(s) => vec![self.units(s)?],
            ManaSpec::OneOf(v) => v.iter().map(|s| self.units(s)).collect::<Lowered<_>>()?,
            ManaSpec::AnyColor(q) => vec![vec![ANY_COLOR; amount(q)?]],
            ManaSpec::AnyOneColor(q) => {
                let n = amount(q)?;
                (0..5).map(|i| vec![1 << i; n]).collect()
            }
            ManaSpec::Colorless(q) => vec![vec![1 << ManaType::Colorless.index(); amount(q)?]],
            // `TypeProducedByTrigger` lowers to `Eff::AddManaProduced`.
            other => return self.refuse(&format!("mana {}", words(other)), Plan::E4),
        };
        Ok(expand_bags(&alternatives))
    }

    /// The kind of mana an [`Eff::AddManaDynamic`] adds (S5, decided 6 of
    /// plan E4g). `Times`' mana is counted by type, as the old engine's
    /// (`dynamic_mana_bags`).
    fn dynamic_mana(&mut self, mana: &ManaSpec) -> Lowered<DynMana> {
        Ok(match mana {
            ManaSpec::CommanderIdentity => DynMana::CommanderIdentity,
            ManaSpec::OpponentLandColors => DynMana::OpponentLandColors,
            ManaSpec::Times { mana, times } => {
                let units = self.units(mana)?;
                let mut per: ManaBag = [0; 6];
                for t in ManaType::ALL {
                    let n = units.iter().filter(|u| **u == 1 << t.index()).count();
                    let Ok(n) = u8::try_from(n) else {
                        return self.refuse("mana times more than 255 of one type", Plan::E4);
                    };
                    per[t.index()] = n;
                }
                DynMana::Times {
                    per,
                    times: self.qty(times)?,
                }
            }
            ManaSpec::ColorOf(r) => DynMana::ColorOf(self.obj(r)?),
            ManaSpec::ColorsAmong(f) => DynMana::ColorsAmong(self.filter(f)?),
            other => return self.refuse(&format!("mana {}", words(other)), Plan::E4),
        })
    }

    /// One unit per symbol of mana such as `{B}{B}{B}`: bit i is `ManaType::ALL[i]`.
    fn units(&self, s: &str) -> Lowered<Vec<u8>> {
        let cost: ManaCost = s
            .parse()
            .or_else(|e| self.invalid(&format!("mana {s:?}: {e}")))?;
        cost.symbols()
            .iter()
            .map(|sym| match sym {
                ManaSymbol::Colored(c) => Ok(1 << ManaType::of_color(*c).index()),
                ManaSymbol::Colorless => Ok(1 << ManaType::Colorless.index()),
                other => self.invalid(&format!("mana {s:?}: an effect can't add {other:?}")),
            })
            .collect()
    }
}

/// The outcomes of a mana ability's effect (J12, the old engine's
/// `ability_mana_output`): those of the one mana step of the effect (see
/// [`Eff::mana_steps`]); none if it adds mana otherwise. Mana that depends
/// on the game, or that a condition picks, has none here: its outcomes are
/// the game's to work out (S5, decided 6 of plan E4g).
fn mana_outcomes(e: &Eff) -> Option<SmallVec<[ManaBag; 1]>> {
    let mut adds = e.mana_steps();
    let only = adds.next()?;
    if adds.next().is_some() {
        return None;
    }
    match only {
        Eff::AddMana { bags, .. } => Some(bags.clone()),
        _ => Some(SmallVec::new()),
    }
}

/// Whether a mana ability's effect needs no choice besides its mana (the
/// old engine's `choice_free`): mana and, at most, damage, life gained or
/// life lost for its controller (CR 605.1a; Ancient Tomb, the Talismans).
fn choice_free(e: &Eff) -> bool {
    match e {
        Eff::AddMana { .. } | Eff::AddManaDynamic { .. } => true,
        Eff::Seq(steps) => steps.iter().all(choice_free),
        Eff::If {
            then, otherwise, ..
        } => choice_free(then) && otherwise.as_deref().is_none_or(choice_free),
        Eff::DealDamage {
            to: Recipient::Player(PlayerSel::You),
            ..
        }
        | Eff::LoseLife {
            who: PlayerSel::You,
            ..
        }
        | Eff::GainLife {
            who: PlayerSel::You,
            ..
        } => true,
        _ => false,
    }
}

/// The colors a filter's WUBRG letters name; a letter that is none is
/// skipped, as the old engine's `matches_filter` does.
fn colors_of(letters: &str) -> Colors {
    letters
        .chars()
        .filter_map(Color::from_letter)
        .fold(Colors::COLORLESS, |all, c| all.union(Colors::single(c)))
}

/// The player rule of the kinds the E4e cards use (decided 3); the others
/// are plan E4's.
pub(super) fn player_rule(k: &ir::PlayerRuleKind) -> Option<PlayerRule> {
    match k {
        ir::PlayerRuleKind::LifeCantChange => Some(PlayerRule::LifeCantChange),
        ir::PlayerRuleKind::ProtectionFromEverything => Some(PlayerRule::ProtectionFromEverything),
        _ => None,
    }
}

/// CR 113.6b, 113.6m: the zone an activated ability works from: the battlefield
/// unless it names one, or its owner's hand (the old engine's
/// `ability_works_in`; decided 3 of plan E4g). `None` for any other zone,
/// which is plan E4's.
fn ability_zone(z: Option<ZoneName>) -> Option<AbilityZone> {
    match z {
        None => Some(AbilityZone::Battlefield),
        Some(ZoneName::Hand) => Some(AbilityZone::Hand),
        Some(_) => None,
    }
}

pub(super) fn rel(r: PlayerRel) -> Rel {
    match r {
        PlayerRel::Any => Rel::Any,
        PlayerRel::You => Rel::You,
        PlayerRel::Opponent => Rel::Opponent,
    }
}

/// A filter's relation: None when any player will do.
fn filter_rel(r: PlayerRel) -> Option<Rel> {
    Some(rel(r)).filter(|r| *r != Rel::Any)
}

fn step_name(s: ir::StepName) -> StepName {
    match s {
        ir::StepName::Upkeep => StepName::Upkeep,
        ir::StepName::Draw => StepName::Draw,
        ir::StepName::PrecombatMain => StepName::PrecombatMain,
        ir::StepName::PostcombatMain => StepName::PostcombatMain,
        ir::StepName::Main => StepName::Main,
        ir::StepName::BeginningOfCombat => StepName::BeginningOfCombat,
        ir::StepName::End => StepName::End,
    }
}

#[cfg(test)]
mod tests {
    use mettle_cards::ir::{self, Ability, ObjectRef, ObjectSet};

    use crate::card::effect::{CopyExcept, Eff, ObjRef, ObjSet, PlayerSel, Qty};
    use crate::card::{CardInput, CardPool};
    use crate::cost::ManaSym;
    use crate::counters::CounterKind;
    use crate::ids::DefId;
    use crate::testing::{def_a, e4a, synthetic};

    fn reason(input: CardInput) -> String {
        CardPool::from_inputs(&[input])
            .err()
            .map(|e| e.reason)
            .unwrap_or_else(|| panic!("it lowered"))
    }

    /// "Test Treasure Maker" with its effect replaced.
    fn maker_of(effect: ir::Effect) -> CardInput {
        let mut input = synthetic("Test Treasure Maker");
        let Some(Ability::Spell(s)) = input.faces[0].abilities.get_mut(0) else {
            panic!("no spell");
        };
        s.effect = effect;
        input
    }

    fn create(token: ir::TokenSpec, attacking: bool) -> ir::Effect {
        ir::Effect::CreateToken {
            token,
            count: ir::Quantity::Fixed(1),
            controller: ir::PlayerRef::You,
            attacking,
        }
    }

    #[test] // CR 111.2, K8: the token is a definition of the pool, named by its DefId
    fn token_makers_lower() {
        let pool = e4a();
        let effect = |name: &str| {
            pool.get(def_a(name))
                .front()
                .spell
                .clone()
                .unwrap_or_else(|| panic!("{name} has no spell"))
                .effect
        };
        assert_eq!(
            effect("Test Treasure Maker"),
            Eff::CreateToken {
                token: DefId(89),
                count: Qty::Fixed(2),
                controller: PlayerSel::You,
                attacking: false,
            }
        );
        assert_eq!(
            effect("Test Clue Maker"),
            Eff::CreateToken {
                token: DefId(90),
                count: Qty::Fixed(1),
                controller: PlayerSel::You,
                attacking: false,
            }
        );
        let Eff::Seq(steps) = effect("Test Beast Gift") else {
            panic!("not a sequence");
        };
        assert_eq!(
            steps[1],
            Eff::CreateToken {
                token: DefId(91),
                count: Qty::Fixed(1),
                controller: PlayerSel::ControllerOf(ObjRef::Target(0)),
                attacking: false,
            }
        );
        assert_eq!(
            steps[0],
            Eff::Destroy(ObjSet::One(ObjRef::Target(0))),
            "the destroy comes first"
        );
    }

    #[test] // CR 111.10: a token the engine doesn't define is refused by the card that makes it
    fn an_undefined_predefined_token_is_refused() {
        let blood = create(ir::TokenSpec::Predefined("Blood".into()), false);
        assert_eq!(
            reason(maker_of(blood)),
            "ability 0: predefined token Blood (plan E4)"
        );
    }

    #[test] // CR 508.4, CR 707.9, decided 7; decided 4 and 12 of plan E4h
    fn attacking_tokens_and_remembered_copies_lower() {
        let beast = ir::TokenSpec::Creature {
            power: 1,
            toughness: 1,
            colors: "G".into(),
            subtypes: vec!["Beast".into()],
            keywords: Vec::new(),
            name: None,
        };
        let pool = CardPool::from_inputs(&[maker_of(create(beast, true))])
            .unwrap_or_else(|e| panic!("{e}"));
        let effect = pool.get(DefId(0)).front().spell.clone().map(|s| s.effect);
        assert_eq!(
            effect,
            Some(Eff::CreateToken {
                token: DefId(1),
                count: Qty::Fixed(1),
                controller: PlayerSel::You,
                attacking: true,
            })
        );
        // A copy lowers (plan E4d), and one whose tokens are remembered
        // (decided 12 of plan E4h).
        let pool = CardPool::from_inputs(&[maker_of(ir::Effect::CreateTokenCopy {
            of: ObjectSet::One(ObjectRef::This),
            except: ir::CopyExcept::default(),
            remember: Some("copy".into()),
        })])
        .unwrap_or_else(|e| panic!("{e}"));
        let copy = pool
            .remember_name("copy")
            .unwrap_or_else(|| panic!("no remembered name copy"));
        let effect = pool.get(DefId(0)).front().spell.clone().map(|s| s.effect);
        assert_eq!(
            effect,
            Some(Eff::CreateTokenCopy {
                of: ObjSet::One(ObjRef::This),
                except: CopyExcept::default(),
                remember: Some(copy),
            })
        );
    }

    #[test] // CR 702.24a, CR 118.12a: the old engine pays each mana part on its own
    fn a_repeated_mana_cost_lowers_alone_in_an_effects_cost() {
        let unless = |cost: Vec<ir::CostPart>| ir::Effect::Unless {
            payer: ir::PlayerRef::You,
            cost,
            effect: Box::new(ir::Effect::Draw {
                who: ir::PlayerRef::You,
                amount: ir::Quantity::Fixed(1),
            }),
        };
        let repeated = || ir::CostPart::ManaRepeated {
            mana: "{1}".into(),
            times: ir::Quantity::Expr(ir::QuantityExpr::CountersOn {
                what: ObjectRef::This,
                counter: ir::CounterKind::Age,
            }),
        };
        let pool = CardPool::from_inputs(&[maker_of(unless(vec![repeated()]))])
            .unwrap_or_else(|e| panic!("{e}"));
        let effect = pool.get(DefId(0)).front().spell.clone().map(|s| s.effect);
        let Some(Eff::Unless { cost, .. }) = effect else {
            panic!("{effect:?}");
        };
        assert_eq!(cost.mana.as_slice(), [ManaSym::Generic(1)]);
        assert_eq!(
            cost.mana_times,
            Some(Qty::CountersOn(
                ObjRef::This,
                CounterKind::of_ir(ir::CounterKind::Age)
            ))
        );
        for other in [ir::CostPart::Mana("{U}".into()), repeated()] {
            assert_eq!(
                reason(maker_of(unless(vec![other, repeated()]))),
                "ability 0: a repeated mana cost with other mana (plan E4)"
            );
        }
    }

    #[test] // K8: the same token form is one definition
    fn a_token_form_is_defined_once() {
        let mut twin = synthetic("Test Treasure Maker");
        twin.faces[0].name = "Test Treasure Twin".into();
        let pool = CardPool::from_inputs(&[synthetic("Test Treasure Maker"), twin])
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pool.len(), 3);
        for i in 0..2 {
            assert_eq!(pool.get(DefId(i)).creates(), [DefId(2)]);
        }
    }
}
