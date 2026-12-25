//! Casting a spell (CR 601.2): whether a card can be cast (G2), the casting
//! procedure, a task of stages (modes, cost, kicker, X, symbols, targets,
//! mana, the other costs, cast; G3, H13, J1), paying by hand, and reversing
//! a cast that can't be completed (KD-2, decided 12, CR 733.1). The order of
//! the decisions and of their options is the old engine's (`cast.rs`).

use std::borrow::Cow;

use mettle_types::CardType;
use smallvec::SmallVec;

use crate::card::effect::{Eff, Qty};
use crate::card::filter::TargetSpec;
use crate::card::{Keywords, TriggerKinds};
use crate::cost::{
    CostPart, CostReq, CostShape, ManaShape, SymbolPay, enumerate_plans, requirement,
    symbol_options,
};
use crate::cr;
use crate::decision::{DecisionKind, ManaStep, OptionalKind, PendingDecision};
use crate::engine::{CastStage, CastTask, ManualPayTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, EffectTask};
use crate::procs::priority::Refusal;
use crate::procs::targets::uses_slot;
use crate::procs::{MoveCause, MoveRequest};
use crate::state::{CastCost, GameObject, StackItem, StackItemKind, Target, ZoneId};

/// When a card is being cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CastWhen {
    /// By a player with priority, from their hand (CR 117.1a).
    Priority,
    /// As an effect resolves, which says what to cast without paying its mana
    /// cost: no timing or zone check (CR 608.2g).
    Resolution,
}

/// What the target and mode stages read of a spell ability, an activated
/// ability or a triggered ability.
struct Casting<'g> {
    targets: Cow<'g, [TargetSpec]>,
    /// None for an Aura spell, which has no spell ability (CR 303.4a).
    effect: Option<&'g Eff>,
    mode_masks: &'g [u32],
}

impl Game {
    /// G2: why `p` may not cast `card` with face `face` up now (`when`).
    pub(crate) fn cast_refusals(
        &self,
        p: PlayerId,
        card: ObjectId,
        face: u8,
        when: CastWhen,
        refusals: &mut Vec<Refusal>,
    ) {
        let priority = when == CastWhen::Priority;
        let c = match self.chars(card) {
            // CR 903.8: or their commander in the command zone.
            Some(c)
                if !priority
                    || self.may_play_from_here(p, card)
                    || self.is_own_commander_in_command_zone(p, card) =>
            {
                c
            }
            _ => {
                refusals.push(Refusal::NotInHand);
                return;
            }
        };
        if c.is_land() {
            refusals.push(Refusal::IsALand);
            return;
        }
        // CR 118.6: a card with no mana cost can be cast only for an
        // alternative cost (CR 118.9); the old engine's `cost_options` finds
        // none, and so would this one. Without paying is an alternative cost
        // too (CR 118.6a).
        let alternatives = c.spell().is_some_and(|s| !s.alternatives.is_empty());
        if priority && c.cost().is_none() && !alternatives {
            refusals.push(Refusal::NoManaCost);
            return;
        }
        if face != 0 {
            refusals.push(Refusal::Face);
        }
        // CR 117.1a, CR 702.8a: an instant, or a spell with flash (read from
        // its printed keywords, K6), any time the player has priority.
        if priority
            && !(c.has_type(CardType::Instant) || c.keywords().has(Keywords::FLASH))
            && !self.sorcery_timing(p)
        {
            refusals.push(Refusal::SorceryTiming);
        }
        // CR 101.2, CR 601.3: a static ability says the spell can't be cast.
        if let Some(source) = self.cast_blocker(p, card) {
            refusals.push(Refusal::CantCast { source });
        }
        // The card is not on the stack yet, so it isn't a spell that could
        // target itself (CR 115.5). Its definition is the source of its
        // targets' checks.
        let source = c.def_id();
        let targets = c.spell_targets();
        match c.spell().map(|s| &s.effect) {
            Some(&Eff::Modal { min, .. }) => {
                // H13, CR 700.2a: enough usable modes; the slots count only
                // through the modes that use them (CR 601.2c).
                let masks = c.spell().map_or(&[][..], |s| &s.mode_masks[..]);
                if self.usable_modes(&targets, masks, p, None, source).len() < usize::from(min) {
                    refusals.push(Refusal::NotEnoughModes);
                }
            }
            // CR 303.4a: an Aura spell targets what it will enchant, so it
            // can be cast only with something to enchant.
            _ => {
                for (slot, spec) in targets.iter().enumerate() {
                    if !self.slot_ok(spec, p, None, source) {
                        let slot = u8::try_from(slot).unwrap_or(u8::MAX);
                        refusals.push(Refusal::NoLegalTarget { slot });
                    }
                }
            }
        }
        // The costly check last, and only if nothing else refused the cast:
        // some cost the player can choose has a total cost they can pay (J2).
        // Without paying, that is the one cost, with its additions (CR
        // 118.9d).
        let payable = || match when {
            CastWhen::Priority => !self.cost_options(p, card).is_empty(),
            CastWhen::Resolution => self
                .spell_shape(card, CastCost::WithoutPaying, false)
                .is_some_and(|shape| self.shape_payable(p, card, &shape, 0, &[])),
        };
        if refusals.is_empty() && !payable() {
            refusals.push(Refusal::CannotPay);
        }
    }

    /// CR 903.8: whether `card` is a commander `p` owns, in the command zone.
    pub(crate) fn is_own_commander_in_command_zone(&self, p: PlayerId, card: ObjectId) -> bool {
        self.state().zone_of(card) == Some(ZoneId::Command)
            && self.state().commanders().is_commander(card)
            && self.state().object(card).map(GameObject::owner) == Some(p)
    }

    /// G3: priority to the caster (CR 117.3c), the card to the stack (CR 601.2a), the procedure.
    pub(crate) fn begin_cast(&mut self, p: PlayerId, card: ObjectId, face: u8) {
        self.state_mut().turn_mut().set_priority(Some(p));
        // The permission is read where the card is, before it moves (P12).
        let any_color = self.exile_permission(card).is_some_and(|(_, any)| any);
        let exiled = self.state().zone_of(card) == Some(ZoneId::Exile);
        let Some(spell) = self.cast_to_stack(p, card, face) else {
            return;
        };
        if let Some(item) = self.state_mut().stack_item_mut(spell) {
            if any_color {
                item.cast_mut().set_any_color();
            }
            if exiled {
                item.cast_mut().set_exiled_as(card);
            }
        }
        self.push_cast(spell, p);
    }

    /// CR 608.2g, 118.9: starts casting `card` now without paying its mana
    /// cost, priority untouched; false if it can't be cast.
    pub(crate) fn begin_cast_during_resolution(&mut self, p: PlayerId, card: ObjectId) -> bool {
        let mut refusals = Vec::new();
        self.cast_refusals(p, card, 0, CastWhen::Resolution, &mut refusals);
        if !refusals.is_empty() {
            return false;
        }
        let Some(spell) = self.cast_to_stack(p, card, 0) else {
            return false;
        };
        if let Some(item) = self.state_mut().stack_item_mut(spell) {
            item.cast_mut().set_cost(CastCost::WithoutPaying);
        }
        self.push_cast(spell, p);
        true
    }

    /// CR 601.2a: the card becomes the topmost object on the stack, under
    /// its caster's control; the cast move makes its stack item.
    fn cast_to_stack(&mut self, p: PlayerId, card: ObjectId, face: u8) -> Option<ObjectId> {
        let cast = MoveCause::Cast { caster: p, face };
        // CR 903.8: the tax is read where the card is, before it moves.
        let tax = (self.state().zone_of(card) == Some(ZoneId::Command))
            .then(|| self.state().commanders().command_zone_tax(card))
            .flatten();
        let moved = self.move_object(
            MoveRequest::new(card, ZoneId::Stack)
                .controller(p)
                .cause(cast),
        );
        let moved = moved.moved();
        debug_assert!(moved.is_some(), "a castable card moves to the stack");
        if let (Some(spell), Some(tax)) = (moved, tax) {
            self.state_mut().commanders_mut().cast(spell, tax);
        }
        moved
    }

    /// The casting procedure of `spell`, from its first stage.
    fn push_cast(&mut self, spell: ObjectId, p: PlayerId) {
        self.push_task(Task::Cast(CastTask {
            spell,
            caster: p,
            stage: CastStage::Modes,
        }));
    }

    /// The next stage of a cast. A stage asks before it changes anything, so
    /// running it again (after a concession) asks the same decision.
    pub(crate) fn cast_step(&mut self, t: CastTask) {
        // The spell left the stack: its caster left the game (CR 800.4a).
        let Some(item) = self.state().stack_item(t.spell) else {
            return;
        };
        // The definition of the spell, or of the permanent whose ability it
        // is: the source of its targets' checks (K6). A spell's item goes
        // with its object (Q50); an ability's item stands alone and names
        // its definition, whether or not the source is still there (it may
        // have paid itself, or died, CR 113.7a).
        let source = match item.kind() {
            StackItemKind::Ability { ability } | StackItemKind::Triggered { ability } => {
                ability.card
            }
            StackItemKind::Spell => {
                let Some(o) = self.state().object(t.spell) else {
                    return;
                };
                o.card()
            }
        };
        match t.stage {
            // H13, CR 601.2b, CR 700.2a: one mode per decision, asked again
            // after each.
            CastStage::Modes => {
                let casting = self.casting(item);
                let modal = casting.as_ref().and_then(|c| match c.effect {
                    Some(Eff::Modal { min, max, .. }) => Some((*min, *max)),
                    _ => None,
                });
                let Some((min, max)) = modal else {
                    return self.push_task(Task::Cast(CastTask {
                        stage: self.after_modes(t),
                        ..t
                    }));
                };
                // "No more modes" first once enough are chosen; then, below
                // the most, the usable modes not chosen yet (CR 700.2d).
                let chosen = item.cast().modes();
                let mut modes: Vec<Option<u8>> = Vec::new();
                if chosen.len() >= usize::from(min) {
                    modes.push(None);
                }
                if chosen.len() < usize::from(max) {
                    let usable = casting.as_ref().map_or_else(Vec::new, |c| {
                        self.usable_modes(&c.targets, c.mode_masks, t.caster, Some(t.spell), source)
                    });
                    modes.extend(usable.into_iter().filter(|m| !chosen.contains(m)).map(Some));
                }
                if modes.is_empty() {
                    // Decided 12: too few modes can be chosen. Castability
                    // guaranteed enough, so only a concession (a mode's
                    // targets left with the player) gets here; the old
                    // engine goes on with too few, mettle-core reverses the
                    // cast (CR 733.1).
                    return self.rewind_cast(t.spell, t.caster);
                }
                if modes.iter().all(Option::is_none) {
                    // Nothing to choose but "No more modes": not asked.
                    return self.push_task(Task::Cast(CastTask {
                        stage: self.after_modes(t),
                        ..t
                    }));
                }
                self.decide(
                    t.caster,
                    DecisionKind::ChooseMode {
                        spell: t.spell,
                        modes,
                    },
                    cr::MODES,
                    Task::Cast(t),
                );
            }
            // J2, CR 601.2b, CR 118.9: the cost the spell is cast for.
            CastStage::Cost => {
                // CR 118.9: an effect that casts a spell without paying its
                // mana cost fixed the cost already.
                if item.cast().cost() == CastCost::WithoutPaying {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::Kicker,
                        ..t
                    }));
                }
                let options = self.cost_options(t.caster, t.spell);
                match options.as_slice() {
                    // Castability guaranteed a cost; a cast begun without
                    // that check (or a concession that took the last
                    // target) can't be completed: reversed (KD-2).
                    [] => self.rewind_cast(t.spell, t.caster),
                    // The only cost is not asked.
                    [only] => {
                        if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                            item.cast_mut().set_cost(*only);
                        }
                        self.push_task(Task::Cast(CastTask {
                            stage: CastStage::Kicker,
                            ..t
                        }));
                    }
                    _ => self.decide(
                        t.caster,
                        DecisionKind::ChooseCost {
                            spell: t.spell,
                            options,
                        },
                        cr::COST,
                        Task::Cast(t),
                    ),
                }
            }
            // J3, CR 702.33a: kicker is asked only if the total cost with it
            // can be paid.
            CastStage::Kicker => {
                let cost = item.cast().cost();
                let has_kicker = self
                    .chars(t.spell)
                    .and_then(|c| c.spell())
                    .is_some_and(|s| s.kicker.is_some());
                let kickable = has_kicker
                    && self
                        .spell_shape(t.spell, cost, true)
                        .is_some_and(|shape| self.shape_payable(t.caster, t.spell, &shape, 0, &[]));
                if !kickable {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::X,
                        ..t
                    }));
                }
                self.decide(
                    t.caster,
                    DecisionKind::Optional {
                        source: t.spell,
                        kind: OptionalKind::Kicker,
                    },
                    cr::KICKER,
                    Task::Cast(t),
                );
            }
            // J4, CR 107.3a: X, in the mana cost or an additional cost ("pay
            // X life"), is announced; with no X, nothing is asked.
            CastStage::X => {
                let Some(shape) = self.total_shape(item) else {
                    return self.rewind_cast(t.spell, t.caster);
                };
                if !shape.has_x() {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::Symbols,
                        ..t
                    }));
                }
                // Always asked, even when only 0 can be paid.
                let max = self.max_x(t.caster, t.spell, &shape);
                self.decide(
                    t.caster,
                    DecisionKind::ChooseNumber {
                        source: t.spell,
                        min: 0,
                        max,
                    },
                    cr::X_VALUE,
                    Task::Cast(t),
                );
            }
            // J5, CR 601.2b: each hybrid or Phyrexian symbol, one at a time,
            // paid a way that leaves the whole cost payable; asked only with
            // a choice.
            CastStage::Symbols => {
                let x = item.cast().x();
                let pays = item.cast().pays();
                let Some(shape) = self.total_shape(item) else {
                    return self.rewind_cast(t.spell, t.caster);
                };
                let Some(symbol) = shape.open_symbols().nth(pays.len()) else {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::Targets { slot: 0 },
                        ..t
                    }));
                };
                let options: Vec<SymbolPay> = symbol_options(symbol)
                    .into_iter()
                    .filter(|&o| {
                        let mut with = pays.to_vec();
                        with.push(o);
                        self.shape_payable(t.caster, t.spell, &shape, x, &with)
                    })
                    .collect();
                match options.as_slice() {
                    // The cost was payable, so some way pays the symbol.
                    [] => self.rewind_cast(t.spell, t.caster),
                    // The only way is not asked.
                    [only] => {
                        if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                            item.cast_mut().add_pay(*only);
                        }
                        self.push_task(Task::Cast(t));
                    }
                    _ => self.decide(
                        t.caster,
                        DecisionKind::ChooseSymbolPay {
                            spell: t.spell,
                            symbol: symbol.symbol(),
                            options,
                        },
                        cr::COST,
                        Task::Cast(t),
                    ),
                }
            }
            CastStage::Targets { slot } => {
                let modes = item.cast().modes();
                let spec = self.casting(item).and_then(|s| {
                    let spec = s.targets.get(usize::from(slot))?;
                    // CR 601.2c: a modal spell requires only the targets of
                    // its chosen modes (H13).
                    let required = s.mode_masks.is_empty()
                        || modes.iter().any(|&m| {
                            s.mode_masks
                                .get(usize::from(m))
                                .is_some_and(|&mask| uses_slot(mask, usize::from(slot)))
                        });
                    Some((spec.clone(), required))
                });
                let Some((spec, required)) = spec else {
                    // CR 603.3d: a triggered ability has no cost to pay; once
                    // its targets are chosen, it is on the stack (decided 8).
                    let stage = if matches!(item.kind(), StackItemKind::Triggered { .. }) {
                        CastStage::Done
                    } else {
                        CastStage::Pay
                    };
                    return self.push_task(Task::Cast(CastTask { stage, ..t }));
                };
                let next = CastTask {
                    stage: CastStage::Targets { slot: slot + 1 },
                    ..t
                };
                if !required {
                    return self.push_task(Task::Cast(next));
                }
                // J8: a slot takes from `min` to `max` targets: one, or up to
                // N (none at all is a choice, CR 601.2c).
                let chosen: Vec<Target> = item
                    .cast()
                    .targets()
                    .iter()
                    .zip(item.cast().slots())
                    .filter(|&(_, &s)| s == slot)
                    .map(|(&target, _)| target)
                    .collect();
                let max = usize::from(spec.up_to.unwrap_or(1));
                let min = usize::from(spec.up_to.is_none());
                // CR 115.3: the same target can't be chosen twice for one
                // "target".
                let candidates: Vec<Target> = self
                    .legal_targets(&spec, t.caster, Some(t.spell), source)
                    .into_iter()
                    .filter(|c| !chosen.contains(c))
                    .collect();
                // The slot is full, or has enough and nothing more to take:
                // not asked.
                if chosen.len() >= max || (chosen.len() >= min && candidates.is_empty()) {
                    return self.push_task(Task::Cast(next));
                }
                // Only a concession leaves a slot that needs a target with no
                // candidate (castability guaranteed one, and so did putting a
                // trigger, L5), and so with a choice of nothing: reversed
                // (KD-2); a triggered ability is removed (CR 603.3d).
                if candidates.is_empty() {
                    return self.rewind_cast(t.spell, t.caster);
                }
                let mut targets: Vec<Option<Target>> = Vec::new();
                if chosen.len() >= min {
                    targets.push(None);
                }
                targets.extend(candidates.into_iter().map(Some));
                self.decide(
                    t.caster,
                    DecisionKind::ChooseTarget {
                        spell: t.spell,
                        slot,
                        targets,
                    },
                    cr::TARGETS,
                    Task::Cast(t),
                );
            }
            CastStage::Pay => {
                // CR 601.2f: the total cost, its mana now. A spell with no
                // cost to pay can't be cast (CR 118.6): castability refuses
                // it, so this is out of reach; the cast is reversed all the
                // same.
                let Some((req, except)) = self.mana_cost(t.spell) else {
                    return self.rewind_cast(t.spell, t.caster);
                };
                if req.is_paid() {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::PayOther,
                        ..t
                    }));
                }
                let pool = self.pool_of(t.caster);
                // The source's own {T} or {Q} keeps it from paying (J7).
                let plans =
                    enumerate_plans(&req, &pool, &self.mana_sources_except(t.caster, except));
                self.decide(
                    t.caster,
                    DecisionKind::PayMana {
                        spell: t.spell,
                        plans,
                    },
                    cr::PAY_MANA,
                    Task::Cast(t),
                );
            }
            // J7, CR 601.2h: the other parts of the total cost, then the
            // Phyrexian life, part by part in the effect's payment frames
            // (decided 5); what asks goes under `Done`, which comes after.
            CastStage::PayOther => {
                let x = item.cast().x();
                let pays = item.cast().pays();
                let ctx = match item.kind() {
                    StackItemKind::Spell => self.cost_ctx(t.caster, t.spell, x),
                    // A triggered ability has no cost and never gets here
                    // (CR 603.3d); it would pay nothing.
                    StackItemKind::Ability { ability } | StackItemKind::Triggered { ability } => {
                        let mut ctx = EffectCtx::new(t.spell, t.caster, ability);
                        ctx.x = x;
                        ctx
                    }
                };
                let Some(shape) = self.total_shape(item) else {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::Done,
                        ..t
                    }));
                };
                let (_, life) = requirement(&shape.mana, x, pays);
                let mut parts = shape.parts;
                if life > 0 {
                    parts.push(CostPart::PayLife(Qty::Fixed(i64::from(life))));
                }
                self.push_task(Task::Cast(CastTask {
                    stage: CastStage::Done,
                    ..t
                }));
                if !parts.is_empty() {
                    let rest = CostShape {
                        mana: ManaShape::new(),
                        mana_times: None,
                        parts,
                    };
                    self.push_task(Task::Effect(Box::new(EffectTask::paying(
                        ctx, t.caster, &rest,
                    ))));
                }
            }
            CastStage::Done => {
                self.cast_done(t, item.kind());
                // L5: then each permanent it targets becomes a target.
                self.became_targets(t.spell, t.caster);
            }
        }
    }

    /// CR 601.2i, CR 602.2b: the spell becomes cast, or the ability
    /// activated; a triggered ability is put on the stack (CR 603.3).
    fn cast_done(&mut self, t: CastTask, kind: StackItemKind) {
        match kind {
            StackItemKind::Spell => {
                // CR 601.2i: the spell becomes cast.
                let card = self.state().object(t.spell).map(GameObject::card);
                if let Some(card) = card {
                    // Decided 9: this turn's spells, one cast during a
                    // resolution and a cast copy of a card included (CR
                    // 707.12); a copy of a spell isn't cast (CR 707.10).
                    // Only a game whose cards have triggered abilities of
                    // their own keeps them (`GameCards::records_casts`).
                    if self.runtime().cards().records_casts() {
                        self.state_mut().turn_mut().record_cast(t.caster, card);
                    }
                    self.log(Event::SpellCast {
                        player: t.caster,
                        object: t.spell,
                        card,
                    });
                }
            }
            // CR 602.2b (applying CR 601.2i): the ability becomes
            // activated. The source may be gone (it paid itself, CR
            // 113.7a), so only the ability is read. The once-a-turn
            // record is made here, as in the old engine (J1).
            StackItemKind::Ability { ability } => {
                if self.activated_def(ability).is_some_and(|d| d.once_per_turn) {
                    self.state_mut()
                        .turn_mut()
                        .mark_activated(t.spell, ability.slot);
                }
                self.log(Event::AbilityActivated {
                    player: t.caster,
                    source: t.spell,
                    ability,
                });
            }
            // CR 603.3: the triggered ability is on the stack with its
            // targets. It is neither cast nor activated: nothing is
            // logged, and no once-a-turn record is made (L5).
            StackItemKind::Triggered { .. } => {}
        }
    }

    /// CR 115.1, L5 (the old engine's `became_targets`, `cast.rs`
    /// 1158-1177): each permanent the spell or ability `spell` targets
    /// becomes the target of it once, in the order of its targets. A player
    /// or a spell is no permanent. Logged only in a game whose cards can
    /// trigger on it (decided 5); the old engine logs it whenever its pool
    /// has any triggered ability or ward (Q54 (k)).
    fn became_targets(&mut self, spell: ObjectId, controller: PlayerId) {
        if !self
            .runtime()
            .cards()
            .trigger_kinds()
            .has(TriggerKinds::BECOMES_TARGET)
        {
            return;
        }
        let Some(item) = self.state().stack_item(spell) else {
            return;
        };
        let ability = match item.kind() {
            StackItemKind::Spell => None,
            StackItemKind::Ability { ability } | StackItemKind::Triggered { ability } => {
                Some(ability)
            }
        };
        let mut targets: SmallVec<[ObjectId; 4]> = SmallVec::new();
        for target in item.cast().targets() {
            if let Target::Object(id) = *target
                && !targets.contains(&id)
                && self.state().zone_of(id) == Some(ZoneId::Battlefield)
            {
                targets.push(id);
            }
        }
        for target in targets {
            self.log(Event::BecameTarget {
                target,
                source: spell,
                ability,
                controller,
            });
        }
    }

    /// The caster's answer to a mode, target or payment decision.
    pub(crate) fn cast_answer(&mut self, t: CastTask, decision: PendingDecision, option: usize) {
        match decision.kind {
            DecisionKind::ChooseMode { modes, .. } => match modes[option] {
                None => self.push_task(Task::Cast(CastTask {
                    stage: self.after_modes(t),
                    ..t
                })),
                Some(m) => {
                    if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                        item.cast_mut().add_mode(m);
                    }
                    // The same stage again: another mode, or no more.
                    self.push_task(Task::Cast(t));
                }
            },
            DecisionKind::ChooseCost { options, .. } => {
                if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                    item.cast_mut().set_cost(options[option]);
                }
                self.push_task(Task::Cast(CastTask {
                    stage: CastStage::Kicker,
                    ..t
                }));
            }
            // CR 107.3a: the number is the least plus the option's index.
            DecisionKind::ChooseNumber { min, .. } => {
                let x = min.saturating_add(u32::try_from(option).unwrap_or(u32::MAX));
                if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                    item.cast_mut().set_x(x);
                }
                self.push_task(Task::Cast(CastTask {
                    stage: CastStage::Symbols,
                    ..t
                }));
            }
            // CR 601.2b: the same stage again, for the next symbol.
            DecisionKind::ChooseSymbolPay { options, .. } => {
                if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                    item.cast_mut().add_pay(options[option]);
                }
                self.push_task(Task::Cast(t));
            }
            // CR 702.33a: option 1 pays the kicker cost; either way X is next.
            DecisionKind::Optional {
                kind: OptionalKind::Kicker,
                ..
            } => {
                if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                    item.cast_mut().set_kicked(option == 1);
                }
                self.push_task(Task::Cast(CastTask {
                    stage: CastStage::X,
                    ..t
                }));
            }
            DecisionKind::ChooseTarget { slot, targets, .. } => match targets[option] {
                None => self.push_task(Task::Cast(CastTask {
                    stage: CastStage::Targets { slot: slot + 1 },
                    ..t
                })),
                Some(target) => {
                    if let Some(item) = self.state_mut().stack_item_mut(t.spell) {
                        item.cast_mut().add_target(target, slot);
                    }
                    // The same stage again: the slot is full and moves on.
                    self.push_task(Task::Cast(t));
                }
            },
            DecisionKind::PayMana { plans, .. } => {
                // The stage after paying runs once the payment is done.
                self.push_task(Task::Cast(CastTask {
                    stage: CastStage::PayOther,
                    ..t
                }));
                // The plans were made from this spell's total mana cost,
                // which "Pay manually" pays by hand.
                let Some((remaining, except)) = self.mana_cost(t.spell) else {
                    return self.rewind_cast(t.spell, t.caster);
                };
                let pay = ManualPayTask {
                    spell: t.spell,
                    payer: t.caster,
                    remaining,
                    for_cast: true,
                    except,
                };
                self.pay_mana_answer(&plans, option, pay);
            }
            other => unreachable!("the cast procedure asked {other:?}"),
        }
    }

    /// The next step of paying by hand, until nothing remains (CR 601.2g).
    ///
    /// A player in the game who has no step left can't pay what remains: the
    /// cast is reversed (KD-2, CR 733.1). The mana already spent does not come
    /// back. Out of reach, for a spell's cost and for one its effect asks for
    /// alike (H12): "Pay manually" is offered only when the cost is payable,
    /// and every step taken keeps it so.
    pub(crate) fn manual_pay_step(&mut self, t: ManualPayTask) {
        if t.remaining.is_paid() {
            return;
        }
        // No check that the spell is still on the stack: when the payer
        // conceded, the old engine's `manual_pay_step` (kiln `cast.rs`) asks
        // the departed payer an empty ManaStep and `concede` discards the ask.
        // Asking too keeps decision ids equal (CR 800.4a).
        let steps = self.manual_steps(t.payer, &t.remaining, t.except);
        if steps.is_empty() && self.in_game(t.payer) {
            // Only a cast's payment may rewind (CR 601.2); an effect's or a
            // mana ability's has no cast to rewind and is out of reach, as
            // "Pay manually" is offered only for a payable cost (decided 10,
            // CF10, Q55).
            debug_assert!(
                t.for_cast,
                "an effect's manual payment has no next step; it must not rewind"
            );
            if t.for_cast {
                self.rewind_cast(t.spell, t.payer);
            }
            return;
        }
        self.decide(
            t.payer,
            DecisionKind::ManaStep {
                spell: t.spell,
                steps,
            },
            cr::MANA_STEP,
            Task::ManualPay(t),
        );
    }

    /// The payer's step: activate a mana ability, or spend one mana.
    pub(crate) fn manual_pay_answer(
        &mut self,
        mut t: ManualPayTask,
        decision: PendingDecision,
        option: usize,
    ) {
        let DecisionKind::ManaStep { steps, .. } = decision.kind else {
            unreachable!("manual payment asked {:?}", decision.kind);
        };
        match steps[option] {
            ManaStep::Activate {
                source,
                ability,
                bag,
            } => {
                self.push_task(Task::ManualPay(t));
                self.activate_mana(source, ability, Some(bag));
            }
            ManaStep::Spend(m) => {
                if t.remaining.pay_one(m) {
                    let mut spend = [0; 6];
                    spend[m.index()] = 1;
                    self.state_mut().player_mut(t.payer).spend_mana(spend);
                }
                self.push_task(Task::ManualPay(t));
            }
        }
    }

    /// KD-2, decided 12, CR 733.1: a cast that can't be completed is
    /// reversed: the spell returns to the top of the zone it was cast from,
    /// and the procedure ends. Mana already spent stays spent (it is paid in
    /// the last stage, so only a manual payment under way has spent any).
    /// A triggered ability is not reversed: with no legal target left for a
    /// slot, it is removed from the stack (CR 603.3d).
    fn rewind_cast(&mut self, spell: ObjectId, caster: PlayerId) {
        // The item left the stack: its caster left the game (CR 800.4a).
        let Some((kind, from, exiled_as)) = self
            .state()
            .stack_item(spell)
            .map(|i| (i.kind(), i.cast().from(), i.cast().exiled_as()))
        else {
            return;
        };
        match kind {
            StackItemKind::Spell => {
                self.state_mut().commanders_mut().uncast(spell);
                let back = self.move_object(MoveRequest::new(spell, from)).moved();
                // CR 733.1: the reversal keeps it the same card despite its
                // new id, so what remembered it in exile still does, and the
                // permission it was cast by still holds (otherwise CR 400.7
                // makes a new object that nothing remembers).
                if let (Some(old), Some(new)) = (exiled_as, back) {
                    self.state_mut().links_mut().replace(old, new);
                }
            }
            // An ability only ceases to exist; its costs paid stay paid (J11).
            StackItemKind::Ability { ability } => {
                self.state_mut().remove_ability_item(spell, ability);
            }
            StackItemKind::Triggered { ability } => {
                self.state_mut().remove_ability_item(spell, ability);
                return self.log(Event::TriggerRemoved {
                    source: spell,
                    ability,
                });
            }
        }
        self.log(Event::CastRewound {
            player: caster,
            object: spell,
        });
    }

    /// The mana still to pay of `spell`'s total cost (CR 601.2f): the mana
    /// of the cost chosen, the additional costs and the kicker, with X and the
    /// symbols as announced; `None` when it has no such cost (CR 118.6).
    fn mana_cost(&self, spell: ObjectId) -> Option<(CostReq, Option<ObjectId>)> {
        let item = self.state().stack_item(spell)?;
        let shape = self.total_shape(item)?;
        // The source whose own {T} or {Q} is in the cost can't pay for it.
        let except = shape.taps_source().then_some(spell);
        let cast = item.cast();
        Some((requirement(&shape.mana, cast.x(), cast.pays()).0, except))
    }

    /// The total cost of the item being cast or activated (J6): a spell's
    /// chosen cost with its additions, or an ability's activation cost.
    fn total_shape(&self, item: &StackItem) -> Option<CostShape> {
        match item.kind() {
            StackItemKind::Spell => {
                self.spell_shape(item.object(), item.cast().cost(), item.cast().kicked())
            }
            StackItemKind::Ability { ability } => self.ability_shape(ability),
            // CR 603.3d: a triggered ability has no cost.
            StackItemKind::Triggered { .. } => None,
        }
    }

    /// The targets, effect and mode masks of the spell ability, activated
    /// ability or triggered ability the item is: what the target and mode
    /// stages ask about.
    fn casting(&self, item: &StackItem) -> Option<Casting<'_>> {
        match item.kind() {
            StackItemKind::Spell => {
                let c = self.chars(item.object())?;
                let targets = c.spell_targets();
                match c.spell() {
                    Some(s) => Some(Casting {
                        targets,
                        effect: Some(&s.effect),
                        mode_masks: &s.mode_masks,
                    }),
                    // CR 303.4a: an Aura spell's only target is what it
                    // will enchant.
                    None if c.enchant().is_some() => Some(Casting {
                        targets,
                        effect: None,
                        mode_masks: &[],
                    }),
                    None => None,
                }
            }
            StackItemKind::Ability { ability } => {
                let a = self.activated_def(ability)?;
                Some(Casting {
                    targets: Cow::Borrowed(&a.targets),
                    effect: Some(&a.effect),
                    mode_masks: &a.mode_masks,
                })
            }
            // A modal triggered ability is not lowered yet (plan E4), so it
            // has no mode masks.
            StackItemKind::Triggered { ability } => {
                let a = self.triggered_def(ability)?;
                Some(Casting {
                    targets: Cow::Borrowed(&a.targets),
                    effect: Some(&a.effect),
                    mode_masks: &[],
                })
            }
        }
    }

    /// The stage after the modes (CR 601.2b): the cost choice of a spell
    /// (J1); an activated ability has no cost or kicker to choose and goes to
    /// X (CR 602.2b). A triggered ability, which has no costs, goes to its
    /// targets (CR 603.3c, 603.3d); all of the exits of the modes come here.
    fn after_modes(&self, t: CastTask) -> CastStage {
        let item = self.state().stack_item(t.spell);
        debug_assert!(
            item.is_some(),
            "the cast's spell is on the stack, or its caster left"
        );
        match item.map(StackItem::kind) {
            Some(StackItemKind::Ability { .. }) => CastStage::X,
            Some(StackItemKind::Triggered { .. }) => CastStage::Targets { slot: 0 },
            _ => CastStage::Cost,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::card::ManaType;
    use crate::cost::ManaSym;
    use crate::cost::{CostReq, SymbolPay};
    use crate::decision::{Action, DecisionKind, PendingDecision, Purpose};
    use crate::engine::{ManualPayTask, Task};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::procs::cast::CastWhen;
    use crate::procs::priority::Refusal;
    use crate::state::{CastCost, Commander, GameObject, PlayerState, Target, ZoneId};
    use crate::testing::{
        BLAST, BOLT, FOREST, INSIGHT, ISLAND, MOUNTAIN, MURDER, PLAINS, RENEWAL, STUDY, SWAMP,
        WALL, card, cast, choose, commander_main, def, def_cmd, def_e4e, destroy_creature, draw,
        e3, e4e, e4e_with, extra, extra_def, land, main_phase, main_phase_in, pass_until,
        pass_until_resolved, put, spells_with, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // G1, CR 305.2, CR 601.2
    fn hand_order_mixes_land_plays_and_casts() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, MOUNTAIN, P1, ZoneId::Hand(P1));
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        assert_eq!(
            g.option_labels(),
            [
                "Pass",
                "Play Test Mountain",
                "Cast Test Bolt",
                "Tap Test Mountain for {R}"
            ]
        );
    }

    #[test] // CR 117.1a, CR 302.1, CR 307.1
    fn sorcery_speed_needs_your_main_phase_and_an_empty_stack() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        for card in [BLAST, WALL, STUDY, BOLT, INSIGHT, RENEWAL] {
            put(&mut g, card, P1, ZoneId::Hand(P1));
        }
        for _ in 0..4 {
            put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        }
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        let casts = |g: &Game| {
            g.option_labels()
                .into_iter()
                .filter(|l| l.starts_with("Cast"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            casts(&g),
            [
                "Cast Test Blast",
                "Cast Test Wall",
                "Cast Test Study",
                "Cast Test Bolt",
                "Cast Test Insight",
                "Cast Test Renewal"
            ]
        );
        put(&mut g, RENEWAL, P2, ZoneId::Stack);
        assert_eq!(
            casts(&g),
            ["Cast Test Bolt", "Cast Test Insight", "Cast Test Renewal"]
        );
    }

    #[test] // CR 601.2c, CR 202.1a
    fn spells_without_a_legal_target_or_the_mana_are_not_offered() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        assert!(!g.option_labels().iter().any(|l| l == "Cast Test Murder")); // no creature
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        assert!(!g.option_labels().iter().any(|l| l == "Cast Test Murder")); // {1}{B}{B} from two Swamps
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        assert!(g.option_labels().iter().any(|l| l == "Cast Test Murder"));
    }

    #[test] // design §5.4; CR 117.1, CR 601.2c, CR 601.2h, CR 117.1a, CR 307.1, CR 305.2
    fn check_action_names_why_an_action_is_refused() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let murder = g.state().zone(ZoneId::Hand(P1))[0];
        let blast = put(&mut g, BLAST, P1, ZoneId::Hand(P1));
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Hand(P1));
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        let cast = |card| Action::Cast { card, face: 0 };
        // No creature to target: payability is not even looked at.
        assert_eq!(
            g.check_action(P1, &cast(murder)),
            [Refusal::NoLegalTarget { slot: 0 }]
        );
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        assert_eq!(g.check_action(P1, &cast(murder)), [Refusal::CannotPay]);
        assert_eq!(g.check_action(P2, &Action::Pass), [Refusal::NoPriority]);
        assert_eq!(g.check_action(P1, &cast(mountain)), [Refusal::IsALand]);
        assert_eq!(
            g.check_action(P1, &Action::PlayLand(blast)),
            [Refusal::NotALand]
        );
        choose(&mut g, "Play Test Mountain");
        let land = put(&mut g, SWAMP, P1, ZoneId::Hand(P1));
        assert_eq!(
            g.check_action(P1, &Action::PlayLand(land)),
            [Refusal::NoLandPlayLeft]
        );
        assert!(g.check_action(P1, &cast(blast)).is_empty());
        put(&mut g, RENEWAL, P2, ZoneId::Stack);
        assert_eq!(g.check_action(P1, &cast(blast)), [Refusal::SorceryTiming]);
    }

    #[test] // CR 601.2a, 601.2c, 601.2h, 601.2i, CR 117.3c
    fn casting_bolt_asks_its_target_then_its_payment() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let m = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        choose(&mut g, "Cast Test Bolt");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        assert_eq!(
            g.option_labels(),
            ["Target P1", "Target P2", "Target Test Wall (P2)"]
        );
        choose(&mut g, "Target P2");
        assert_eq!(
            g.option_labels(),
            ["Pay with Test Mountain", "Pay manually"]
        );
        choose(&mut g, "Pay with Test Mountain");
        let item = &g.state().stack()[0];
        assert_eq!(
            (item.controller(), item.cast().targets()),
            (P1, &[Target::Player(P2)][..])
        );
        assert!(g.state().object(m).is_some_and(GameObject::tapped));
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.kind.tag(), d.player), ("Priority", P1));
        assert!(g.events().iter().any(|e| matches!(
            e,
            Event::SpellCast {
                player: P1,
                card: BOLT,
                ..
            }
        )));
    }

    #[test] // G4, G10
    fn floating_mana_is_a_plan_after_the_land() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        g.state_mut().player_mut(P1).add_mana([0, 0, 0, 1, 0, 0]);
        choose(&mut g, "Cast Test Bolt");
        choose(&mut g, "Target P2");
        assert_eq!(
            g.option_labels(),
            [
                "Pay with Test Mountain",
                "Pay with 1 from pool",
                "Pay manually"
            ]
        );
    }

    #[test] // CR 601.2g
    fn paying_by_hand_ends_when_the_cost_is_paid() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        choose(&mut g, "Cast Test Bolt");
        choose(&mut g, "Target P2");
        choose(&mut g, "Pay manually");
        assert_eq!(g.option_labels(), ["Tap Test Mountain for {R}"]);
        choose(&mut g, "Tap Test Mountain for {R}");
        assert_eq!(g.option_labels(), ["Spend {R}"]);
        choose(&mut g, "Spend {R}");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(g.state().player(P1).map(|p| p.mana_pool().0), Some([0; 6]));
    }

    #[test] // Q48, CR 800.4a
    fn conceding_while_choosing_payment_asks_the_same_payment_again() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        choose(&mut g, "Cast Test Bolt");
        choose(&mut g, "Target P2");
        let before = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert!(g.concede(P3));
        let after = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((after.player, &after.kind), (before.player, &before.kind));
        assert_ne!(after.id, before.id);
    }

    #[test] // CR 733.1, KD-2
    fn a_cast_whose_only_target_left_is_rewound() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        for card in [SWAMP, SWAMP, MOUNTAIN] {
            put(&mut g, card, P1, ZoneId::Battlefield);
        }
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        let hand_before = g.state().zone(ZoneId::Hand(P1)).len();
        choose(&mut g, "Cast Test Murder");
        assert_eq!(g.option_labels(), ["Target Test Wall (P2)"]);
        assert!(g.concede(P2));
        assert!(g.state().stack().is_empty());
        assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), hand_before);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::CastRewound { player: P1, .. }))
        );
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 733.1, CR 400.7, CR 607.2a
    fn a_cast_from_exile_that_is_reversed_keeps_its_permission() {
        let pool = e4e_with(
            "- name: Test Snipe\n  cost: \"{U}\"\n  types: Instant\n  abilities:\n    - spell:\n        targets: [{ what: { object: { types: [creature], controller: opponent } } }]\n        effect: { exile: { what: { one: { target: 0 } } } }\n",
        );
        let snipe = pool
            .by_name("Test Snipe")
            .unwrap_or_else(|| panic!("no card"));
        let mut g = main_phase_in(pool, 3, vec![MURDER; 20]);
        let overseer = put(&mut g, def_e4e("Test Overseer"), P1, ZoneId::Battlefield);
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P3, ZoneId::Battlefield);
        let found = put(&mut g, snipe, P2, ZoneId::Exile);
        let name = g
            .chars(overseer)
            .and_then(|c| c.search_exile())
            .unwrap_or_else(|| panic!("no search_exile"));
        g.state_mut().links_mut().extend(overseer, name, &[found]);
        g.ask_again();

        choose(&mut g, "Cast Test Snipe");
        assert_eq!(g.option_labels(), ["Target Test Wall (P3)"]);
        assert!(g.concede(P3));
        assert!(g.state().stack().is_empty());
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Snipe"]);
        let card = g.state().zone(ZoneId::Exile)[0];
        assert_ne!(card, found, "a new object (CR 400.7)");
        assert!(g.state().links().holds(overseer, card));
        assert!(!g.state().links().holds(overseer, found));
        // With something to target again, the card is offered again.
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
        assert!(
            g.option_labels().iter().any(|l| l == "Cast Test Snipe"),
            "{:?}",
            g.option_labels()
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, CR 800.4j
    fn a_caster_who_concedes_while_paying_takes_the_spell_along() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        choose(&mut g, "Cast Test Bolt");
        choose(&mut g, "Target P2");
        choose(&mut g, "Pay manually");
        assert!(g.concede(P1));
        assert!(g.state().stack().is_empty());
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::SpellCast { .. }))
        );
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P2))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// The old engine asks the departed payer a ManaStep that `concede`
    /// discards (kiln `cast.rs` `manual_pay_step`), which spends a decision
    /// id; mettle-core asks it too, so the ids stay equal (CR 800.4a).
    #[test]
    fn a_payer_who_concedes_is_still_asked_so_decision_ids_match_the_old_engine() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        choose(&mut g, "Cast Test Bolt");
        choose(&mut g, "Target P2");
        choose(&mut g, "Pay manually");
        let step = g.pending().unwrap_or_else(|| panic!("a ManaStep"));
        assert_eq!(step.kind.tag(), "ManaStep");
        let id = step.id.0;
        assert!(g.concede(P1));
        assert!(g.state().stack().is_empty());
        let next = g.pending().unwrap_or_else(|| panic!("a decision"));
        assert_eq!((next.kind.tag(), next.player), ("Priority", P2));
        assert_eq!(next.id.0, id + 2);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // Q48
    fn every_casting_decision_can_be_asked_again() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        for label in [
            "Cast Test Bolt",
            "Target P2",
            "Pay manually",
            "Tap Test Mountain for {R}",
        ] {
            choose(&mut g, label);
            g.check_rerun()
                .unwrap_or_else(|e| panic!("after {label}: {e}"));
        }
    }

    #[test] // CR 800.4a, CR 601.2c
    fn a_target_choice_is_asked_again_without_the_departed_player() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        choose(&mut g, "Cast Test Bolt");
        let before = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((before.kind.tag(), before.player), ("ChooseTarget", P1));
        assert!(g.option_labels().iter().any(|l| l == "Target P3"));
        assert!(g.concede(P3));
        let after = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((after.kind.tag(), after.player), ("ChooseTarget", P1));
        assert_eq!(after.id.0, before.id.0 + 1);
        let labels = g.option_labels();
        assert!(!labels.iter().any(|l| l == "Target P3"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "Target P1"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "Target P2"), "{labels:?}");
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// The first card after the E2 set (DefId 13) in the tests below.
    const EXTRA: DefId = DefId(13);

    fn rewound(g: &Game) -> bool {
        g.events()
            .iter()
            .any(|e| matches!(e, Event::CastRewound { player: P1, .. }))
    }

    #[test] // CR 118.6, CR 733.1: a cost that can't be paid reverses the cast
    fn a_cast_without_a_mana_cost_is_rewound() {
        // An instant with no mana cost (test-only input).
        let free = land("Test Free", "Instant", vec![draw(1)]);
        let mut g = main_phase_in(spells_with(vec![free]), 2, vec![MURDER; 20]);
        let spell = put(&mut g, EXTRA, P1, ZoneId::Hand(P1));
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let hand = g.state().zone(ZoneId::Hand(P1)).len();
        g.state_mut().procedure_mut().take_pending();
        g.begin_cast(P1, spell, 0);
        g.run();
        assert!(rewound(&g));
        assert!(g.state().stack().is_empty());
        let names = zone_names(&g, ZoneId::Hand(P1));
        assert_eq!(names.len(), hand);
        assert_eq!(names.last().map(String::as_str), Some("Test Free"));
        // Only the priority that was waiting before the cast is asked again.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    }

    #[test] // CR 601.2g, CR 733.1: nothing is left to tap or spend
    fn an_unpayable_manual_payment_is_rewound() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let spell = put(&mut g, BLAST, P1, ZoneId::Stack);
        g.state_mut().procedure_mut().take_pending();
        g.push_task(Task::ManualPay(ManualPayTask {
            spell,
            payer: P1,
            remaining: CostReq {
                generic: 5,
                ..CostReq::default()
            },
            for_cast: true,
            except: None,
        }));
        g.run();
        assert!(rewound(&g));
        assert!(g.state().stack().is_empty());
        assert_eq!(
            zone_names(&g, ZoneId::Hand(P1)).last().map(String::as_str),
            Some("Test Blast")
        );
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    }

    #[test] // design §5.4; CR 307.1, CR 601.2c
    fn check_action_reports_independent_reasons_together() {
        // `{R}` Sorcery, "Destroy target creature" (test-only input).
        let smite = card(
            "Test Smite",
            "{R}",
            "Sorcery",
            None,
            vec![destroy_creature()],
        );
        let mut g = main_phase_in(spells_with(vec![smite]), 2, vec![MURDER; 20]);
        pass_until(&mut g, |g| {
            g.state().turn().number() == 2 && g.state().turn().priority() == Some(P1)
        });
        assert_eq!(g.state().turn().active(), P2);
        let spell = put(&mut g, EXTRA, P1, ZoneId::Hand(P1));
        assert_eq!(
            g.check_action(
                P1,
                &Action::Cast {
                    card: spell,
                    face: 0
                }
            ),
            [Refusal::SorceryTiming, Refusal::NoLegalTarget { slot: 0 }]
        );
    }

    fn hand_size(g: &Game, p: PlayerId) -> usize {
        g.state().zone(ZoneId::Hand(p)).len()
    }

    /// Two players with 20 Murders each; P1 has `card` (of the E3a pool) in
    /// hand, `lands` in play, and P2 has `walls` Test Walls in play.
    fn modal_game(card: &str, lands: &[DefId], walls: usize) -> Game {
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 20]);
        put(&mut g, def(card), P1, ZoneId::Hand(P1));
        for &land in lands {
            put(&mut g, land, P1, ZoneId::Battlefield);
        }
        for _ in 0..walls {
            put(&mut g, WALL, P2, ZoneId::Battlefield);
        }
        g
    }

    #[test] // H13, CR 700.2a, CR 601.2b, CR 601.2c
    fn charm_asks_one_mode_and_skips_the_unused_target() {
        let mut g = modal_game("Test Charm", &[MOUNTAIN], 0);
        choose(&mut g, "Cast Test Charm");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("ChooseMode", P1, "700.2a".to_owned())
        );
        assert_eq!(g.option_labels(), ["Mode 1", "Mode 2"]);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        // One mode is the most; Mode 2 (draw a card) has no target.
        choose(&mut g, "Mode 2");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        let before = hand_size(&g, P1);
        pass_until_resolved(&mut g);
        assert_eq!(hand_size(&g, P1), before + 1);
        // Mode 1 (2 damage to any target) asks its target.
        let mut g = modal_game("Test Charm", &[MOUNTAIN], 0);
        choose(&mut g, "Cast Test Charm");
        choose(&mut g, "Mode 1");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        assert_eq!(g.option_labels(), ["Target P1", "Target P2"]);
    }

    #[test] // H13, CR 700.2a, CR 601.2c
    fn command_chooses_two_modes_in_any_order() {
        let mut g = modal_game("Test Command", &[SWAMP; 3], 1);
        choose(&mut g, "Cast Test Command");
        assert_eq!(g.option_labels(), ["Mode 1", "Mode 2", "Mode 3"]);
        choose(&mut g, "Mode 3");
        // One chosen of at least two: no "No more modes" yet.
        assert_eq!(g.option_labels(), ["Mode 1", "Mode 2"]);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Mode 1");
        // Two is the most, so nothing more is asked; Mode 1's target is next.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        assert_eq!(g.option_labels(), ["Target Test Wall (P2)"]);
        assert_eq!(g.state().stack()[0].cast().modes(), [0, 2]);
        choose(&mut g, "Target Test Wall (P2)");
        // Mode 2's player slot is not asked.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
    }

    #[test] // H13, CR 700.2a
    fn a_mode_without_a_legal_target_is_not_offered() {
        let mut g = modal_game("Test Command", &[SWAMP; 3], 0);
        choose(&mut g, "Cast Test Command");
        assert_eq!(g.option_labels(), ["Mode 2", "Mode 3"]);
    }

    #[test] // H13, CR 700.2a, design §5.4
    fn command_is_not_castable_with_too_few_usable_modes() {
        // Min 2; two of its three modes target a creature (test-only input).
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        let duo = put(&mut g, extra_def("Test Duo"), P1, ZoneId::Hand(P1));
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        let cast = Action::Cast { card: duo, face: 0 };
        assert_eq!(g.check_action(P1, &cast), [Refusal::NotEnoughModes]);
        assert!(!g.option_labels().iter().any(|l| l == "Cast Test Duo"));
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        assert!(g.check_action(P1, &cast).is_empty());
        assert!(g.option_labels().iter().any(|l| l == "Cast Test Duo"));
    }

    #[test] // CR 608.2b, CR 700.2a
    fn command_still_draws_when_its_creature_is_gone() {
        let command = def("Test Command");
        let mut g = modal_game("Test Command", &[SWAMP; 6], 1);
        // The Wall came into play after the Swamps.
        let wall = *g
            .state()
            .zone(ZoneId::Battlefield)
            .last()
            .unwrap_or_else(|| panic!("no Wall"));
        choose(&mut g, "Cast Test Command");
        choose(&mut g, "Mode 1");
        choose(&mut g, "Mode 2");
        choose(&mut g, "Target Test Wall (P2)");
        choose(&mut g, "Target P2");
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        // P1 keeps priority (CR 117.3c) and murders the Wall first.
        cast(&mut g, "Test Murder", &["Target Test Wall (P2)"]);
        let before = hand_size(&g, P2);
        pass_until_resolved(&mut g);
        assert_eq!(hand_size(&g, P2), before + 2);
        let destroyed = |e: &Event| matches!(e, Event::Destroyed { object } if *object == wall);
        assert_eq!(g.events().iter().filter(|e| destroyed(e)).count(), 1);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::Resolved { card, .. } if *card == command))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 12, CR 733.1, CR 800.4a
    fn a_modal_cast_that_can_no_longer_be_completed_is_rewound() {
        // Min 2 of two modes: destroy target creature, 1 damage to target
        // player (test-only input). The only creature is P3's Wall.
        let start = || {
            let mut g = main_phase_in(extra(), 3, vec![MURDER; 20]);
            put(&mut g, extra_def("Test Split"), P1, ZoneId::Hand(P1));
            put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
            put(&mut g, WALL, P3, ZoneId::Battlefield);
            choose(&mut g, "Cast Test Split");
            g
        };
        let rewound_to_hand = |g: &Game| {
            assert!(rewound(g));
            assert!(g.state().stack().is_empty());
            assert_eq!(
                zone_names(g, ZoneId::Hand(P1)).last().map(String::as_str),
                Some("Test Split")
            );
            assert_eq!(
                g.pending().map(|d| (d.kind.tag(), d.player)),
                Some(("Priority", P1))
            );
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        };
        // Mode 2 chosen, then the Wall leaves with P3: the mode decision
        // has no option left.
        let mut g = start();
        choose(&mut g, "Mode 2");
        assert_eq!(g.option_labels(), ["Mode 1"]);
        assert!(g.concede(P3));
        rewound_to_hand(&g);
        // Mode 1 chosen first: Mode 2 is still offered, and Mode 1's target
        // slot finds no candidate (KD-2).
        let mut g = start();
        choose(&mut g, "Mode 1");
        assert!(g.concede(P3));
        assert_eq!(g.option_labels(), ["Mode 2"]);
        choose(&mut g, "Mode 2");
        rewound_to_hand(&g);
    }

    #[test] // CR 700.2a, CR 608.2c
    fn modes_run_in_printed_order() {
        let command = def("Test Command");
        let mut g = modal_game("Test Command", &[SWAMP; 3], 1);
        choose(&mut g, "Cast Test Command");
        choose(&mut g, "Mode 3");
        choose(&mut g, "Mode 1");
        choose(&mut g, "Target Test Wall (P2)");
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        let events = g.events();
        let at = |f: &dyn Fn(&Event) -> bool| events.iter().position(f);
        let resolved = at(&|e| matches!(e, Event::Resolved { card, .. } if *card == command));
        let destroyed = at(&|e| matches!(e, Event::Destroyed { .. }));
        let gained = at(&|e| {
            matches!(
                e,
                Event::LifeGained {
                    player: P1,
                    amount: 3
                }
            )
        });
        assert!(
            resolved.is_some() && resolved < destroyed && destroyed < gained,
            "{events:?}"
        );
    }

    // ---- Task 4: the cost choice, kicker and the other costs (J1-J3, J6, J7)

    fn tags(g: &Game) -> Option<&'static str> {
        g.pending().map(|d| d.kind.tag())
    }

    /// P1 has `will` and, if asked, Test Insight (a blue card) in hand with
    /// `islands` untapped Islands; P2's Test Bolt is on the stack (a target
    /// for Test Will, J2).
    fn will_game(islands: usize, insight: bool) -> Game {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        put(&mut g, BOLT, P2, ZoneId::Stack);
        put(&mut g, extra_def("Test Will"), P1, ZoneId::Hand(P1));
        if insight {
            put(&mut g, INSIGHT, P1, ZoneId::Hand(P1));
        }
        for _ in 0..islands {
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        }
        g
    }

    fn top_cost(g: &Game) -> CastCost {
        g.state()
            .stack()
            .last()
            .unwrap_or_else(|| panic!("an empty stack"))
            .cast()
            .cost()
    }

    #[test] // J2, CR 601.2b, CR 118.9a
    fn will_offers_its_alternative_cost_only_with_another_blue_card() {
        // Both costs can be paid: asked, the mana cost first.
        let mut g = will_game(5, true);
        choose(&mut g, "Cast Test Will");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("ChooseCost", P1, "601.2b".to_owned())
        );
        assert_eq!(
            g.option_labels(),
            ["Pay the mana cost", "Pay alternative cost 1"]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        // Only the mana cost can be paid: not asked.
        let mut g = will_game(5, false);
        choose(&mut g, "Cast Test Will");
        assert_eq!(tags(&g), Some("ChooseTarget"));
        assert_eq!(g.option_labels(), ["Target Test Bolt"]);
        choose(&mut g, "Target Test Bolt");
        assert_eq!(top_cost(&g), CastCost::Normal);
        // Only the alternative cost can be paid: not asked.
        let mut g = will_game(2, true);
        choose(&mut g, "Cast Test Will");
        assert_eq!(tags(&g), Some("ChooseTarget"));
        choose(&mut g, "Target Test Bolt");
        assert_eq!(top_cost(&g), CastCost::Alternative(0));
        // Neither: it can't be cast.
        let g = will_game(2, false);
        assert!(!g.option_labels().iter().any(|l| l == "Cast Test Will"));
        let will = g.state().zone(ZoneId::Hand(P1))[g.state().zone(ZoneId::Hand(P1)).len() - 1];
        assert_eq!(
            g.check_action(
                P1,
                &Action::Cast {
                    card: will,
                    face: 0
                }
            ),
            [Refusal::CannotPay]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // J7, CR 601.2b, CR 601.2c, CR 601.2h, CR 119.4
    fn will_pays_life_and_exiles_a_blue_card_after_its_target() {
        let mut g = will_game(5, true);
        let mut asked = Vec::new();
        for label in [
            "Cast Test Will",
            "Pay alternative cost 1",
            "Target Test Bolt",
        ] {
            asked.push(tags(&g));
            choose(&mut g, label);
        }
        // No mana is asked (the alternative cost has none), and the one blue
        // card in hand is exiled without asking (H5).
        assert_eq!(
            asked,
            [Some("Priority"), Some("ChooseCost"), Some("ChooseTarget")]
        );
        assert_eq!(tags(&g), Some("Priority"));
        assert_eq!(g.state().player(P1).map(PlayerState::life), Some(19));
        assert!(g.events().iter().any(|e| matches!(
            e,
            Event::LifeLost {
                player: P1,
                amount: 1
            }
        )));
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Insight"]);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::SpellCast { player: P1, .. }))
        );
        assert_eq!(top_cost(&g), CastCost::Alternative(0));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1 has Test Offering in hand and two Swamps; `walls` Walls are in play.
    fn offering_game(players: usize, walls: usize) -> Game {
        let mut g = main_phase_in(extra(), players, vec![MURDER; 20]);
        put(&mut g, extra_def("Test Offering"), P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        }
        for _ in 0..walls {
            put(&mut g, WALL, P1, ZoneId::Battlefield);
        }
        g
    }

    #[test] // J7, CR 601.2h, CR 701.21a
    fn offering_sacrifices_a_creature_after_paying_mana() {
        let mut g = offering_game(2, 2);
        choose(&mut g, "Cast Test Offering");
        // No target: the mana, then the other cost.
        assert_eq!(tags(&g), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert!(matches!(
            &d.kind,
            DecisionKind::ChooseCard { purpose: Purpose::Sacrifice, cards, .. } if cards.len() == 2
        ));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let hand = hand_size(&g, P1);
        choose(&mut g, "Sacrifice Test Wall (P1)");
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Wall"]);
        assert_eq!(tags(&g), Some("Priority"));
        pass_until_resolved(&mut g);
        assert_eq!(hand_size(&g, P1), hand + 3);
        // A creature to sacrifice is needed to cast it at all.
        let g = offering_game(2, 0);
        let offering = g.state().zone(ZoneId::Hand(P1))[g.state().zone(ZoneId::Hand(P1)).len() - 1];
        assert_eq!(
            g.check_action(
                P1,
                &Action::Cast {
                    card: offering,
                    face: 0
                }
            ),
            [Refusal::CannotPay]
        );
        assert!(!g.option_labels().iter().any(|l| l == "Cast Test Offering"));
    }

    /// P1 has Test Kicker Bolt in hand and `mountains` Mountains in play.
    fn kicker_game(mountains: usize) -> Game {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        put(&mut g, extra_def("Test Kicker Bolt"), P1, ZoneId::Hand(P1));
        for _ in 0..mountains {
            put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        }
        g
    }

    fn plan_sources(g: &Game) -> usize {
        match g.pending().map(|d| &d.kind) {
            Some(DecisionKind::PayMana { plans, .. }) => plans[0].activations.len(),
            other => panic!("not a payment: {other:?}"),
        }
    }

    #[test] // J3, CR 702.33a, CR 702.33d
    fn kicker_is_asked_only_when_it_can_be_paid() {
        let mut g = kicker_game(1);
        choose(&mut g, "Cast Test Kicker Bolt");
        assert_eq!(tags(&g), Some("ChooseTarget"));
        let mut g = kicker_game(3);
        choose(&mut g, "Cast Test Kicker Bolt");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.cr.to_string()),
            ("Optional", "702.33a".to_owned())
        );
        assert_eq!(g.option_labels(), ["Don't kick", "Kick"]);
        assert!(g.pending().is_some_and(PendingDecision::has_decline));
        choose(&mut g, "Kick");
        choose(&mut g, "Target P2");
        // {2}{R}: all three Mountains.
        assert_eq!(plan_sources(&g), 3);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert!(g.state().stack().last().is_some_and(|i| i.cast().kicked()));
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(16));
        // Not kicked: {R} only, 2 damage.
        let mut g = kicker_game(3);
        choose(&mut g, "Cast Test Kicker Bolt");
        choose(&mut g, "Don't kick");
        choose(&mut g, "Target P2");
        assert_eq!(plan_sources(&g), 1);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert!(g.state().stack().last().is_some_and(|i| !i.cast().kicked()));
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(18));
    }

    #[test] // KD-3, CR 800.4a
    fn conceding_while_choosing_the_sacrifice_asks_it_again() {
        let mut g = offering_game(3, 2);
        choose(&mut g, "Cast Test Offering");
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        let before = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(before.kind.tag(), "ChooseCard");
        assert!(g.concede(P3));
        let after = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((after.player, &after.kind), (before.player, &before.kind));
        assert_ne!(after.id, before.id);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // The caster leaving takes the spell off the stack (CR 800.4a).
        assert!(g.concede(P1));
        assert!(g.state().stack().is_empty());
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::SpellCast { .. }))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // Q48
    fn every_cost_decision_can_be_asked_again() {
        let mut g = will_game(5, true);
        choose(&mut g, "Cast Test Will");
        assert_eq!(tags(&g), Some("ChooseCost"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let mut g = kicker_game(3);
        choose(&mut g, "Cast Test Kicker Bolt");
        assert_eq!(tags(&g), Some("Optional"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let mut g = offering_game(2, 2);
        for label in ["Cast Test Offering", "Pay with Test Swamp, Test Swamp"] {
            choose(&mut g, label);
            g.check_rerun()
                .unwrap_or_else(|e| panic!("after {label}: {e}"));
        }
        assert_eq!(tags(&g), Some("ChooseCard"));
    }

    // ---- Task 5: X, hybrid and Phyrexian symbols, up to N targets (J4, J5, J8)

    /// P1 has `card` in hand and the lands `lands` in play; P2 has no permanents.
    fn game_with(card: &str, lands: &[crate::ids::DefId]) -> Game {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        put(&mut g, extra_def(card), P1, ZoneId::Hand(P1));
        for &l in lands {
            put(&mut g, l, P1, ZoneId::Battlefield);
        }
        g
    }

    fn damage_events(g: &Game) -> Vec<(Target, u32)> {
        g.events()
            .iter()
            .filter_map(|e| match e {
                Event::Damage { target, amount, .. } => Some((*target, *amount)),
                _ => None,
            })
            .collect()
    }

    #[test] // J4, CR 107.3a, CR 601.2b, CR 601.2c, CR 601.2f
    fn fireball_asks_x_before_its_target() {
        let mut g = game_with("Test Fireball", &[MOUNTAIN; 4]);
        choose(&mut g, "Cast Test Fireball");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("ChooseNumber", P1, "107.3a".to_owned())
        );
        assert_eq!(
            g.option_labels(),
            ["Choose 0", "Choose 1", "Choose 2", "Choose 3"]
        );
        assert!(!g.pending().is_some_and(PendingDecision::has_decline));
        choose(&mut g, "Choose 3");
        assert_eq!(tags(&g), Some("ChooseTarget"));
        choose(&mut g, "Target P2");
        // {3}{R}: all four Mountains.
        assert_eq!(tags(&g), Some("PayMana"));
        assert_eq!(plan_sources(&g), 4);
        assert_eq!(
            g.state().stack().last().map(|i| i.cast().x()),
            Some(3),
            "the announced X is kept"
        );
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(17));
        assert_eq!(damage_events(&g), [(Target::Player(P2), 3)]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // J4, CR 107.3a
    fn fireball_with_no_spare_mana_asks_for_x_0() {
        let mut g = game_with("Test Fireball", &[MOUNTAIN]);
        choose(&mut g, "Cast Test Fireball");
        // Asked all the same, with the one option.
        assert_eq!(tags(&g), Some("ChooseNumber"));
        assert_eq!(g.option_labels(), ["Choose 0"]);
        choose(&mut g, "Choose 0");
        choose(&mut g, "Target P2");
        assert_eq!(plan_sources(&g), 1);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(20));
        assert!(damage_events(&g).is_empty(), "{:?}", g.events());
    }

    #[test] // J5, CR 601.2b, CR 107.4f, CR 119.4
    fn phyrexian_and_hybrid_symbols_are_asked_only_with_a_choice() {
        // {U/P} with an Island and 20 life: asked.
        let mut g = game_with("Test Probe", &[ISLAND]);
        choose(&mut g, "Cast Test Probe");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("ChooseSymbolPay", P1, "601.2b".to_owned())
        );
        assert_eq!(
            g.option_labels(),
            ["Pay {U/P} with {U}", "Pay {U/P} with 2 life"]
        );
        assert!(!g.pending().is_some_and(PendingDecision::has_decline));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        // The life: no mana is asked, 2 life is lost.
        choose(&mut g, "Pay {U/P} with 2 life");
        assert_eq!(tags(&g), Some("Priority"));
        assert_eq!(g.state().player(P1).map(PlayerState::life), Some(18));
        assert!(g.events().iter().any(|e| matches!(
            e,
            Event::LifeLost {
                player: P1,
                amount: 2
            }
        )));
        assert_eq!(
            g.state().stack().last().map(|i| i.cast().pays().to_vec()),
            Some(vec![SymbolPay::TwoLife])
        );
        // With the mana: it is paid, no life.
        let mut g = game_with("Test Probe", &[ISLAND]);
        choose(&mut g, "Cast Test Probe");
        choose(&mut g, "Pay {U/P} with {U}");
        assert_eq!(tags(&g), Some("PayMana"));
        // No Island: not asked, the life is paid.
        let mut g = game_with("Test Probe", &[MOUNTAIN]);
        choose(&mut g, "Cast Test Probe");
        assert_eq!(tags(&g), Some("Priority"));
        assert_eq!(g.state().player(P1).map(PlayerState::life), Some(18));
        // {R/G} with only a Mountain: not asked.
        let mut g = game_with("Test Flare", &[MOUNTAIN]);
        choose(&mut g, "Cast Test Flare");
        assert_eq!(tags(&g), Some("ChooseTarget"));
        choose(&mut g, "Target P2");
        assert_eq!(tags(&g), Some("PayMana"));
        // With a Mountain and a Forest: asked, the first color first.
        let mut g = game_with("Test Flare", &[MOUNTAIN, FOREST]);
        choose(&mut g, "Cast Test Flare");
        assert_eq!(tags(&g), Some("ChooseSymbolPay"));
        assert_eq!(
            g.option_labels(),
            ["Pay {R/G} with {R}", "Pay {R/G} with {G}"]
        );
        choose(&mut g, "Pay {R/G} with {G}");
        choose(&mut g, "Target P2");
        assert_eq!(g.option_labels(), ["Pay with Test Forest", "Pay manually"]);
    }

    /// P1 has Test Volley and two Mountains; Test Walls are in play for `walls`
    /// (P2, P1, P2, ...).
    fn volley_game(walls: usize) -> (Game, Vec<crate::ids::ObjectId>) {
        let mut g = game_with("Test Volley", &[MOUNTAIN, MOUNTAIN]);
        let ids = (0..walls)
            .map(|i| {
                let owner = if i % 2 == 0 { P2 } else { P1 };
                put(&mut g, WALL, owner, ZoneId::Battlefield)
            })
            .collect();
        (g, ids)
    }

    #[test] // J8, CR 601.2c, CR 115.3
    fn volley_chooses_up_to_two_creatures() {
        let (mut g, walls) = volley_game(3);
        choose(&mut g, "Cast Test Volley");
        assert_eq!(tags(&g), Some("ChooseTarget"));
        assert_eq!(
            g.option_labels(),
            [
                "No more targets",
                "Target Test Wall (P2)",
                "Target Test Wall (P1)",
                "Target Test Wall (P2)"
            ]
        );
        assert!(g.pending().is_some_and(PendingDecision::has_decline));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Target Test Wall (P1)");
        // The second decision for the slot: stop, or one of the two left.
        assert_eq!(tags(&g), Some("ChooseTarget"));
        assert_eq!(
            g.option_labels(),
            [
                "No more targets",
                "Target Test Wall (P2)",
                "Target Test Wall (P2)"
            ]
        );
        choose(&mut g, "Target Test Wall (P2)");
        // The slot is full: the payment is next.
        assert_eq!(tags(&g), Some("PayMana"));
        assert_eq!(
            g.state()
                .stack()
                .last()
                .map(|i| i.cast().targets().to_vec()),
            Some(vec![Target::Object(walls[1]), Target::Object(walls[0])])
        );
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        // One damage to each.
        assert_eq!(
            damage_events(&g),
            [(Target::Object(walls[1]), 1), (Target::Object(walls[0]), 1)]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // J8: "No more targets" with none chosen is allowed (min 0)
    fn volley_can_stop_at_one_or_at_none() {
        let (mut g, walls) = volley_game(2);
        choose(&mut g, "Cast Test Volley");
        choose(&mut g, "Target Test Wall (P2)");
        choose(&mut g, "No more targets");
        assert_eq!(tags(&g), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(damage_events(&g), [(Target::Object(walls[0]), 1)]);
        // Not even one.
        let (mut g, _) = volley_game(2);
        choose(&mut g, "Cast Test Volley");
        choose(&mut g, "No more targets");
        assert_eq!(tags(&g), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert!(damage_events(&g).is_empty());
    }

    #[test] // J8, CR 608.2b
    fn volley_hits_the_creature_that_is_left() {
        let (mut g, walls) = volley_game(2);
        choose(&mut g, "Cast Test Volley");
        choose(&mut g, "Target Test Wall (P2)");
        choose(&mut g, "Target Test Wall (P1)");
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        // One of the two leaves the battlefield before it resolves.
        let gone = g.move_object(MoveRequest::new(walls[0], ZoneId::Graveyard(P2)));
        assert!(gone.moved().is_some());
        pass_until_resolved(&mut g);
        assert_eq!(damage_events(&g), [(Target::Object(walls[1]), 1)]);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::Resolved { .. })),
            "it resolved"
        );
    }

    #[test] // J8, CR 608.2b: only a spell with targets can fizzle
    fn volley_can_be_cast_without_a_creature() {
        let (mut g, _) = volley_game(0);
        assert!(g.option_labels().iter().any(|l| l == "Cast Test Volley"));
        choose(&mut g, "Cast Test Volley");
        // No target decision: straight to the payment.
        assert_eq!(tags(&g), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Volley"]);
        let events = g.events();
        assert!(events.iter().any(|e| matches!(e, Event::Resolved { .. })));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::DidNotResolve { .. }))
        );
    }

    #[test] // Q48
    fn every_x_and_symbol_decision_can_be_asked_again() {
        let mut g = game_with("Test Fireball", &[MOUNTAIN; 3]);
        choose(&mut g, "Cast Test Fireball");
        assert_eq!(tags(&g), Some("ChooseNumber"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let mut g = game_with("Test Probe", &[ISLAND]);
        choose(&mut g, "Cast Test Probe");
        assert_eq!(tags(&g), Some("ChooseSymbolPay"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let (mut g, _) = volley_game(3);
        choose(&mut g, "Cast Test Volley");
        choose(&mut g, "Target Test Wall (P1)");
        assert_eq!(tags(&g), Some("ChooseTarget"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 702.8a, CR 117.1a (K6)
    fn flash_creatures_cast_at_instant_speed() {
        use crate::testing::{FOREST, def_a, e4a};
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        // P2's turn, P1 with priority.
        pass_until(&mut g, |g| {
            g.state().turn().number() == 2 && g.pending().is_some_and(|d| d.player == P1)
        });
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
        let flash = put(&mut g, def_a("Test Flash Bear"), P1, ZoneId::Hand(P1));
        let bear = put(&mut g, def_a("Test Bear"), P1, ZoneId::Hand(P1));
        let cast = |card| Action::Cast { card, face: 0 };
        assert!(g.check_action(P1, &cast(flash)).is_empty());
        assert_eq!(g.check_action(P1, &cast(bear)), [Refusal::SorceryTiming]);
        let labels = g.option_labels();
        assert!(labels.contains(&"Cast Test Flash Bear".to_owned()));
        assert!(!labels.contains(&"Cast Test Bear".to_owned()));
    }

    #[test] // CR 608.2g, CR 707.12, CR 305.9
    fn casting_during_resolution_skips_timing_and_zone() {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        let study = put(&mut g, STUDY, P1, ZoneId::Exile);
        let forest = put(&mut g, FOREST, P1, ZoneId::Exile);
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        put(&mut g, BOLT, P2, ZoneId::Stack);
        let study = g.copy_card(study, P1).unwrap_or_else(|| panic!("no copy"));
        let forest = g.copy_card(forest, P1).unwrap_or_else(|| panic!("no copy"));
        let why = |g: &Game, card, when| {
            let mut refusals = Vec::new();
            g.cast_refusals(P1, card, 0, when, &mut refusals);
            refusals
        };
        assert_eq!(why(&g, study, CastWhen::Priority), [Refusal::NotInHand]);
        assert_eq!(why(&g, study, CastWhen::Resolution), []);
        assert!(!g.begin_cast_during_resolution(P1, forest));
        assert_eq!(g.state().zone_of(forest), Some(ZoneId::Exile));
        assert!(g.begin_cast_during_resolution(P1, study));
        assert_eq!(zone_names(&g, ZoneId::Stack).len(), 2);
    }

    /// The object of the first commander `p` owns.
    fn commander_of(g: &Game, p: PlayerId) -> ObjectId {
        g.state()
            .commanders()
            .list()
            .iter()
            .find(|c| c.owner() == p)
            .and_then(Commander::object)
            .unwrap_or_else(|| panic!("no commander"))
    }

    fn casts_of(g: &Game, p: PlayerId) -> u32 {
        g.state()
            .commanders()
            .list()
            .iter()
            .find(|c| c.owner() == p)
            .map_or(0, Commander::casts)
    }

    fn offered(g: &Game, label: &str) -> bool {
        g.option_labels().iter().any(|l| l == label)
    }

    /// Moves `p`'s commander to `zone` under `controller` and asks again.
    fn move_commander(g: &mut Game, p: PlayerId, zone: ZoneId, controller: PlayerId) {
        let id = commander_of(g, p);
        g.move_object(MoveRequest::new(id, zone).controller(controller))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.ask_again();
    }

    #[test] // CR 903.8, CR 601.2f
    fn the_tax_is_two_for_each_earlier_cast() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        g.state_mut().commanders_mut().set_casts(0, 1);
        for _ in 0..3 {
            put(&mut g, FOREST, P1, ZoneId::Battlefield);
        }
        assert!(
            !offered(&g, "Cast Test Commander"),
            "{:?}",
            g.option_labels()
        );
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
        // After the hand's cards (CR 903.8).
        put(&mut g, FOREST, P1, ZoneId::Hand(P1));
        assert_eq!(
            g.option_labels()[..3],
            ["Pass", "Play Test Forest", "Cast Test Commander"]
        );
        choose(&mut g, "Cast Test Commander");
        let spell = g.state().zone(ZoneId::Stack)[0];
        let shape = g
            .spell_shape(spell, CastCost::Normal, false)
            .unwrap_or_else(|| panic!("no cost"));
        assert_eq!(
            shape.mana.as_slice(),
            [
                ManaSym::Generic(1),
                ManaSym::Colored(ManaType::Green),
                ManaSym::Generic(2)
            ]
        );
        assert_eq!(casts_of(&g, P1), 2);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(
            g.state().zone_of(commander_of(&g, P1)),
            Some(ZoneId::Battlefield)
        );
        // The tax went with the spell.
        assert_eq!(g.state().commanders().tax(spell), 0);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 903.8: the cast counts, whatever becomes of the spell
    fn a_countered_commander_still_counts_its_cast() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        for _ in 0..2 {
            put(&mut g, FOREST, P1, ZoneId::Battlefield);
            put(&mut g, ISLAND, P2, ZoneId::Battlefield);
        }
        put(&mut g, def_cmd("Test Counterspell"), P2, ZoneId::Hand(P2));
        cast(&mut g, "Test Commander", &[]);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        cast(&mut g, "Test Counterspell", &["Target Test Commander"]);
        pass_until_resolved(&mut g);
        assert_eq!(
            g.state().zone_of(commander_of(&g, P1)),
            Some(ZoneId::Graveyard(P1))
        );
        assert_eq!(casts_of(&g, P1), 1);
    }

    #[test] // CR 903.8: only a cast from the command zone is taxed and counted
    fn a_commander_from_hand_pays_no_tax() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        g.state_mut().commanders_mut().set_casts(0, 1);
        move_commander(&mut g, P1, ZoneId::Hand(P1), P1);
        for _ in 0..2 {
            put(&mut g, FOREST, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Commander", &[]);
        let spell = g.state().zone(ZoneId::Stack)[0];
        assert_eq!(g.state().commanders().tax(spell), 0);
        assert_eq!(casts_of(&g, P1), 1);
    }

    #[test] // CR 733.1: a reversed cast is no cast
    fn a_reversed_cast_from_the_command_zone_is_not_counted() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        let card = commander_of(&g, P1);
        g.begin_cast(P1, card, 0);
        assert_eq!(casts_of(&g, P1), 1);
        let spell = g.state().zone(ZoneId::Stack)[0];
        g.rewind_cast(spell, P1);
        assert_eq!(casts_of(&g, P1), 0);
        assert_eq!(
            g.state().zone_of(commander_of(&g, P1)),
            Some(ZoneId::Command)
        );
        assert_eq!(g.state().commanders().tax(spell), 0);
    }

    /// P2 casts Test Flare at P2 during P1's turn and passes: P1 has priority
    /// with Test Guardianship in hand and no untapped land.
    fn flare_then_p1(g: &mut Game) {
        put(g, MOUNTAIN, P2, ZoneId::Battlefield);
        put(g, def_cmd("Test Flare"), P2, ZoneId::Hand(P2));
        put(g, def_cmd("Test Guardianship"), P1, ZoneId::Hand(P1));
        choose(g, "Pass");
        cast(g, "Test Flare", &["Target P2"]);
        choose(g, "Pass");
        assert_eq!(g.pending().map(|d| d.player), Some(P1));
    }

    #[test] // CR 903.3d, CR 118.9
    fn guardianship_is_free_while_you_control_a_commander() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        move_commander(&mut g, P1, ZoneId::Battlefield, P1);
        flare_then_p1(&mut g);
        choose(&mut g, "Cast Test Guardianship");
        // One payable cost: not asked, and there is nothing to pay.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        choose(&mut g, "Target Test Flare");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        pass_until_resolved(&mut g);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Flare"]);
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(20));
    }

    #[test] // CR 903.3d
    fn guardianship_needs_the_commander_on_the_battlefield() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        flare_then_p1(&mut g);
        assert!(
            !offered(&g, "Cast Test Guardianship"),
            "{:?}",
            g.option_labels()
        );
    }

    #[test] // CR 903.3d: anyone's commander
    fn control_of_an_opponents_commander_counts() {
        let mut g = commander_main([&[], &["Test Commander"]]);
        move_commander(&mut g, P2, ZoneId::Battlefield, P1);
        flare_then_p1(&mut g);
        assert!(
            offered(&g, "Cast Test Guardianship"),
            "{:?}",
            g.option_labels()
        );
    }

    #[test] // CR 702.26b
    fn a_phased_out_commander_is_not_controlled() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        move_commander(&mut g, P1, ZoneId::Battlefield, P1);
        assert!(g.controls_commander(P1));
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        put(&mut g, def_cmd("Test Shelter"), P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Shelter", &[]);
        pass_until_resolved(&mut g);
        let id = commander_of(&g, P1);
        assert_eq!(g.state().zone_of(id), Some(ZoneId::Battlefield));
        assert!(!g.on_battlefield(id) && !g.controls_commander(P1));
        flare_then_p1(&mut g);
        assert!(
            !offered(&g, "Cast Test Guardianship"),
            "{:?}",
            g.option_labels()
        );
    }

    #[test] // CR 903.4, CR 601.2g: the identity's mana pays costs
    fn the_tower_pays_with_a_color_of_the_identity() {
        let mut g = commander_main([&["Test Partner Red", "Test Partner Blue"], &[]]);
        let tower = put(&mut g, def_cmd("Test Tower"), P1, ZoneId::Battlefield);
        // Sorted and without repeats, as the old engine's: {R} before {U}.
        let sources = g.mana_sources(P1);
        assert_eq!(sources[0].object, tower);
        assert_eq!(
            sources[0].abilities[0].1.as_slice(),
            [[0, 0, 0, 1, 0, 0], [0, 1, 0, 0, 0, 0]]
        );
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Bolt", &["Target P2"]);
        assert!(g.state().object(tower).is_some_and(GameObject::tapped));
        assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Bolt"]);
    }

    #[test] // CR 903.4f
    fn a_tower_without_a_commander_is_no_payment_source() {
        let mut g = commander_main([&[], &[]]);
        put(&mut g, def_cmd("Test Tower"), P1, ZoneId::Battlefield);
        assert!(g.mana_sources(P1).is_empty());
        assert!(offered(&g, "Tap Test Tower for mana"));
    }
}
