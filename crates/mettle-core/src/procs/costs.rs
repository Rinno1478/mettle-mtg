//! Whether a cost can be paid (decided 3): the non-mana parts (J7, the old
//! engine's `can_pay`, `effects.rs:4010-4091`), a whole shape with its open
//! symbols (J5, `shape_payable`, `cast.rs:332-394`) and the largest X
//! (J4, `max_x`, `cast.rs:396-422`). Nothing here changes the game.

use smallvec::SmallVec;

use crate::card::effect::{DiscardSel, Eff, ObjSet, Qty};
use crate::card::{AbilityRef, AbilitySlot};
use crate::cost::{
    CostPart, CostReq, CostShape, ManaSym, SymbolPay, payable, requirement, symbol_options,
    with_any_color,
};
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::effect::EffectCtx;
use crate::state::{CastCost, GameObject, ZoneId};

impl Game {
    /// The context a cost's numbers and filters are read in: `payer`
    /// controls the cost of `source`'s spell or ability, and X is `x`.
    pub(crate) fn cost_ctx(&self, payer: PlayerId, source: ObjectId, x: u32) -> EffectCtx {
        let card = self
            .state()
            .object(source)
            .map_or(DefId(0), GameObject::card);
        // The spell ability's slot, or `Printed(0)` for a permanent. An
        // activation's cost judge reads this spell context, while the payment
        // builds the ability's own (`procs/cast.rs`). No E3b cost quantity
        // reads an ability-scoped store, so nothing differs; E4 gives this
        // the ability's `AbilityRef` (Q55).
        let slot = self
            .chars(source)
            .and_then(|c| c.spell())
            .map_or(AbilitySlot::Printed(0), |s| s.slot);
        let ability = AbilityRef {
            card,
            face: 0,
            slot,
        };
        let mut ctx = EffectCtx::new(source, payer, ability);
        ctx.x = x;
        ctx
    }

    /// J2: the costs `p` can complete to cast `card` now (CR 601.2b, CR
    /// 118.9): the mana cost, then each alternative cost, without those whose
    /// condition is false and those whose shape can't be paid with X = 0 and
    /// the open symbols chosen freely. A spell needs a legal target for each
    /// slot of a non-modal spell (E3b has no overload, which needs none). The
    /// card may be in hand or already on the stack.
    pub(crate) fn cost_options(&self, p: PlayerId, card: ObjectId) -> Vec<CastCost> {
        let chars = self.chars(card);
        let spell = chars.and_then(|c| c.spell());
        let targets_ok = chars.zip(spell).is_none_or(|(c, s)| {
            matches!(s.effect, Eff::Modal { .. })
                || s.targets
                    .iter()
                    .all(|spec| self.slot_ok(spec, p, None, c.def_id()))
        });
        if !targets_ok {
            return Vec::new();
        }
        let ctx = self.cost_ctx(p, card, 0);
        let alternatives = spell.map_or(&[][..], |s| s.alternatives.as_slice());
        let candidates = std::iter::once(CastCost::Normal).chain(
            (0..alternatives.len())
                .filter_map(|i| u8::try_from(i).ok())
                .map(CastCost::Alternative),
        );
        candidates
            .filter(|c| match *c {
                CastCost::Alternative(i) => alternatives
                    .get(usize::from(i))
                    .and_then(|a| a.condition.as_ref())
                    .is_none_or(|cond| self.condition(&ctx, cond)),
                CastCost::Normal | CastCost::WithoutPaying => true,
            })
            .filter(|c| {
                self.spell_shape(card, *c, false)
                    .is_some_and(|shape| self.shape_payable(p, card, Some(card), &shape, 0, &[]))
            })
            .collect()
    }

    /// J6: the total cost of `spell` cast for `cost` (CR 601.2f): the mana
    /// cost or the alternative cost, then the additional costs, then the
    /// kicker cost if `kicked`, then the commander tax (CR 903.8). `None` for
    /// a card with no such cost (no mana cost, CR 118.6; no such alternative
    /// cost). The Phyrexian life is added by the stage that pays it.
    pub(crate) fn spell_shape(
        &self,
        spell: ObjectId,
        cost: CastCost,
        kicked: bool,
    ) -> Option<CostShape> {
        let c = self.chars(spell)?;
        let def = c.spell();
        let mut shape = match cost {
            CastCost::Normal => CostShape {
                mana: c.cost()?.clone(),
                mana_times: None,
                parts: SmallVec::new(),
            },
            CastCost::Alternative(i) => def?.alternatives.get(usize::from(i))?.cost.clone(),
            // CR 118.9: no mana cost; the additional costs still apply.
            CastCost::WithoutPaying => CostShape {
                mana: Default::default(),
                mana_times: None,
                parts: SmallVec::new(),
            },
        };
        if let Some(s) = def {
            shape.append(&s.additional);
            if kicked && let Some(k) = &s.kicker {
                shape.append(k);
            }
        }
        // CR 903.8, CR 601.2f: the tax is an additional cost, whatever cost is
        // paid; after the cost increases, before the reductions (plan E4i).
        let tax = self.commander_tax(spell);
        if tax > 0 {
            shape.mana.push(ManaSym::Generic(tax));
        }
        // CR 609.4b: the permission changes only how the cost is paid, so it
        // covers the whole total cost, additions and kicker too (as the old
        // engine does). On the stack the item says so; before it is cast, the
        // permission to play it does.
        if self
            .state()
            .stack_item(spell)
            .is_some_and(|i| i.cast().any_color())
            || self.exile_permission(spell).is_some_and(|(_, any)| any)
        {
            shape.mana = with_any_color(&shape.mana);
        }
        Some(shape)
    }

    /// CR 903.8: the tax `spell` pays: that of the casts so far while the
    /// card is in the command zone, else what was fixed as it left it.
    pub(crate) fn commander_tax(&self, spell: ObjectId) -> u32 {
        let commanders = self.state().commanders();
        if self.state().zone_of(spell) == Some(ZoneId::Command) {
            commanders.command_zone_tax(spell).unwrap_or(0)
        } else {
            commanders.tax(spell)
        }
    }

    /// J6: the total cost of activating `ability` of `source` (CR 602.2b,
    /// CR 601.2f): its activation cost, less its own reduction (S2, decided
    /// 4 of plan E4g; the old engine's `spell_shape`). The reduction is
    /// worked out for `source`'s controller now, whenever the cost is asked
    /// for (each stage of the activation asks again, as in the old engine),
    /// and takes generic mana only, from the left, never below nothing;
    /// a `{0}` it leaves is dropped. A source that no longer exists reduces
    /// nothing. `None` for an ability that isn't an activated ability of its
    /// face.
    pub(crate) fn ability_shape(&self, ability: AbilityRef, source: ObjectId) -> Option<CostShape> {
        let def = self.activated_def(ability)?;
        let mut shape = def.cost.clone();
        if let Some(q) = &def.reduction
            && let Some(o) = self.state().object(source)
        {
            let mut left = self.amount(&EffectCtx::new(source, o.controller(), ability), q);
            for s in &mut shape.mana {
                if let ManaSym::Generic(n) = s {
                    let cut = (*n).min(left);
                    *n -= cut;
                    left -= cut;
                }
            }
            shape.mana.retain(|s| *s != ManaSym::Generic(0));
        }
        Some(shape)
    }

    /// J7: whether `payer` can pay each of `parts` for `source` with X = `x`;
    /// each part is judged on its own. CR 119.4 for life, CR 602.2b through
    /// CR 601.2h for the rest.
    pub(crate) fn can_pay_parts(
        &self,
        payer: PlayerId,
        source: ObjectId,
        parts: &[CostPart],
        x: u32,
    ) -> bool {
        if parts.is_empty() {
            return true;
        }
        self.can_pay_parts_in(&self.cost_ctx(payer, source, x), payer, parts)
    }

    /// [`Game::can_pay_parts`] in the context of an effect: its source, its X,
    /// the names and targets it knows.
    pub(crate) fn can_pay_parts_in(
        &self,
        ctx: &EffectCtx,
        payer: PlayerId,
        parts: &[CostPart],
    ) -> bool {
        let source = ctx.source;
        // The source's own {T} or {Q} keeps it from being tapped for another part.
        let except = parts
            .iter()
            .any(|p| matches!(p, CostPart::Tap | CostPart::Untap))
            .then_some(source);
        let hand = self.state().zone(ZoneId::Hand(payer));
        // Not the source, unless the filter is "this card" (a channel
        // ability's, a Spirit Guide's; decided 3 of plan E4g).
        let in_hand = |f: &crate::card::filter::Filter| {
            hand.iter()
                .filter(|id| (f.this || **id != source) && self.matches(f, **id, payer, Some(ctx)))
                .count()
        };
        // In the battlefield zone, phased out or not.
        let in_zone = |id: &ObjectId| self.state().zone_of(*id) == Some(ZoneId::Battlefield);
        let untapped = |id: &ObjectId| self.state().object(*id).is_some_and(|o| !o.tapped());
        parts.iter().all(|part| match part {
            // CR 119.4: life can be paid only if the life total is at least
            // the amount; CR 119.4b: paying 0 life always can be. CR 119.8:
            // not while the life total can't change.
            CostPart::PayLife(q) => self.can_pay_life(payer, self.quantity(ctx, q)),
            // Q54 (i): the old `can_pay` checks only tapped or untapped.
            // CR 302.6, CR 702.10c: and a creature that is summoning sick
            // can't pay {T} or {Q}; what taps another creature (`TapUntapped`)
            // is not so limited (K5). A phased-out source can still pay them,
            // as in the old engine (Q55).
            CostPart::Tap => in_zone(&source) && untapped(&source) && !self.tap_sick(source),
            CostPart::Untap => in_zone(&source) && !untapped(&source) && !self.tap_sick(source),
            CostPart::Sacrifice(set) => match set {
                ObjSet::ChosenFrom { filter, count, .. } => {
                    self.own_permanents(ctx, payer, filter).len() >= usize::from(*count)
                }
                // CR 702.26b: not a phased-out one, as the old `can_pay`.
                other => self
                    .set_now(ctx, other)
                    .iter()
                    .any(|id| self.on_battlefield(*id)),
            },
            // A spell can't discard itself for its own cost: it is on the
            // stack by then (CR 601.2a); "discard this card" names a card
            // whose ability works from the hand (CR 113.6m).
            CostPart::Discard(sel) => match sel {
                DiscardSel::Chosen { count, filter } => {
                    in_hand(filter) >= to_usize(self.amount(ctx, count))
                }
                DiscardSel::Hand => true,
                DiscardSel::Random(q) => {
                    hand.iter().filter(|id| **id != source).count() >= to_usize(self.amount(ctx, q))
                }
            },
            CostPart::ExileFromHand(f) => in_hand(f) > 0,
            CostPart::ExileFromGraveyard { count, other } => {
                self.state()
                    .zone(ZoneId::Graveyard(payer))
                    .iter()
                    .filter(|id| !*other || **id != source)
                    .count()
                    >= to_usize(*count)
            }
            // K7: the source must have that many.
            CostPart::RemoveCounters { counter, amount } => self
                .state()
                .object(source)
                .is_some_and(|o| o.counter(*counter) >= *amount),
            CostPart::TapUntapped { what, count } => {
                self.own_permanents(ctx, payer, what)
                    .iter()
                    .filter(|id| Some(**id) != except && untapped(id))
                    .count()
                    >= to_usize(*count)
            }
        })
    }

    /// J7, the old engine's effect `can_pay`: whether `payer` can pay the
    /// mana of `shape` (with the pool, which has no spell to spend restricted
    /// mana on, CR 106.6, and the sources not kept for its {T}), and each
    /// other part on its own, in the context of the effect that asks.
    /// Each life part is judged on its own (copied from the old `can_pay`),
    /// while `shape_payable` sums them (CR 119.4); the two judges merge at the
    /// switch (Q54 (i)).
    pub(crate) fn can_pay_in(&self, ctx: &EffectCtx, payer: PlayerId, shape: &CostShape) -> bool {
        let req = self.effect_mana(ctx, shape);
        // No mana to pay is always payable, so the sources are looked at only
        // for some mana, as the old engine's `can_pay` looks at them only for
        // a mana part: a land's {T} is judged without a battlefield scan.
        let mana = req.is_paid() || {
            let except = shape.taps_source().then_some(ctx.source);
            payable(
                &req,
                &self.usable_pool(payer, None),
                &self.mana_sources_except(payer, except),
            )
        };
        mana && self.can_pay_parts_in(ctx, payer, &shape.parts)
    }

    /// The mana an effect's cost `shape` asks for now (CR 202.1a): its
    /// symbols with the effect's X, as many times over as its repeat says,
    /// read in the effect's context (CR 702.24a; the old engine's
    /// `part_req`). The open symbols ask for nothing: an effect's cost has
    /// none (lowering turns them away).
    pub(crate) fn effect_mana(&self, ctx: &EffectCtx, shape: &CostShape) -> CostReq {
        let (req, _) = requirement(&shape.mana, ctx.x, &[]);
        match &shape.mana_times {
            Some(q) => req.times(self.amount(ctx, q)),
            None => req,
        }
    }

    /// J5: whether `payer` can pay `shape` for `source` with X = `x` and the
    /// open symbols paid as `pays` so far, the rest chosen freely: the other
    /// parts can be paid, and some way to pay the rest of the symbols has
    /// mana that can be paid (CR 601.2g, CR 601.2h) and life that can be
    /// (CR 119.4, CR 119.4b). `spell` is `source` when `shape` is the cost
    /// of casting it, whose restricted mana may pay (CR 106.6); an
    /// ability's cost has none.
    pub(crate) fn shape_payable(
        &self,
        payer: PlayerId,
        source: ObjectId,
        spell: Option<ObjectId>,
        shape: &CostShape,
        x: u32,
        pays: &[SymbolPay],
    ) -> bool {
        if !self.can_pay_parts(payer, source, &shape.parts, x) {
            return false;
        }
        let fixed_life: i64 = if shape.parts.is_empty() {
            0
        } else {
            let ctx = self.cost_ctx(payer, source, x);
            shape
                .parts
                .iter()
                .filter_map(|p| match p {
                    CostPart::PayLife(q) => Some(self.quantity(&ctx, q).max(0)),
                    _ => None,
                })
                .sum()
        };
        let open: SmallVec<[_; 2]> = shape
            .open_symbols()
            .skip(pays.len())
            .map(symbol_options)
            .collect();
        let pool = self.usable_pool(payer, spell);
        let except = shape.taps_source().then_some(source);
        let sources = self.mana_sources_except(payer, except);
        // Try every completion of the open symbols (a spell has only a few).
        let mut choice: SmallVec<[usize; 2]> = SmallVec::from_elem(0, open.len());
        loop {
            let mut all: SmallVec<[SymbolPay; 4]> = pays.iter().copied().collect();
            all.extend(choice.iter().zip(&open).map(|(i, o)| o[*i]));
            let (req, paid_life) = requirement(&shape.mana, x, &all);
            let total_life = fixed_life + i64::from(paid_life);
            if self.can_pay_life(payer, total_life) && payable(&req, &pool, &sources) {
                return true;
            }
            let mut i = 0;
            loop {
                if i == open.len() {
                    return false;
                }
                choice[i] += 1;
                if choice[i] < open[i].len() {
                    break;
                }
                choice[i] = 0;
                i += 1;
            }
        }
    }

    /// J4: the largest X `payer` could pay for `shape` (CR 107.3a);
    /// payability is monotonic in X, so it counts up from 0 to a cap: 1000,
    /// or what the pool `spell` may use (see [`Game::shape_payable`]) and 16
    /// mana from each source could come to.
    pub(crate) fn max_x(
        &self,
        payer: PlayerId,
        source: ObjectId,
        spell: Option<ObjectId>,
        shape: &CostShape,
    ) -> u32 {
        let except = shape.taps_source().then_some(source);
        let pool: u32 = self.usable_pool(payer, spell).0.iter().sum();
        let sources =
            u32::try_from(self.mana_sources_except(payer, except).len()).unwrap_or(u32::MAX);
        let cap = if shape.parts.contains(&CostPart::PayLife(Qty::X)) {
            1_000
        } else {
            pool.saturating_add(sources.saturating_mul(16)).min(1_000)
        };
        let mut x = 0;
        while x < cap && self.shape_payable(payer, source, spell, shape, x + 1, &[]) {
            x += 1;
        }
        x
    }
}

fn to_usize(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use smallvec::SmallVec;

    use crate::card::ManaType;
    use crate::card::effect::{DiscardSel, ObjSet, Qty};
    use crate::card::filter::{Filter, FilterZone};
    use crate::card::type_bit;
    use crate::cost::{CostPart, CostShape, ManaShape};
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{PlayerState, ZoneId};
    use mettle_types::CardType;

    use crate::testing::{
        FOREST, ISLAND, MOUNTAIN, MURDER, WALL, extra, extra_def, main_phase_in, put,
    };

    const P1: PlayerId = PlayerId(0);

    fn game() -> Game {
        main_phase_in(extra(), 2, vec![MURDER; 20])
    }

    /// The mana cost of the test-only card `name`, as a shape without parts.
    fn shape_of(name: &str) -> CostShape {
        let mana: ManaShape = extra()
            .get(extra_def(name))
            .front()
            .cost
            .clone()
            .unwrap_or_else(|| panic!("{name} has no cost"));
        CostShape {
            mana,
            mana_times: None,
            parts: SmallVec::new(),
        }
    }

    fn set_life(g: &mut Game, p: PlayerId, life: i64) {
        let now = g.state().player(p).map_or(0, PlayerState::life);
        g.state_mut().player_mut(p).add_life(life - now);
    }

    fn payable_with(g: &mut Game, name: &str, lands: &[crate::ids::DefId]) -> bool {
        // A fresh table each time: tap and clear what earlier calls left.
        let source = put(g, extra_def(name), P1, ZoneId::Hand(P1));
        let made: Vec<ObjectId> = lands
            .iter()
            .map(|l| put(g, *l, P1, ZoneId::Battlefield))
            .collect();
        let ok = g.shape_payable(P1, source, Some(source), &shape_of(name), 0, &[]);
        for id in made {
            g.state_mut().set_tapped(id, true);
        }
        ok
    }

    #[test] // CR 107.4e: either half pays a hybrid symbol
    fn shape_payable_tries_every_way_to_pay_the_open_symbols() {
        let mut g = game();
        assert!(payable_with(&mut g, "Test Hybrid Bolt", &[FOREST]));
        assert!(payable_with(&mut g, "Test Hybrid Bolt", &[MOUNTAIN]));
        assert!(!payable_with(&mut g, "Test Hybrid Bolt", &[ISLAND]));
        // CR 107.4f, CR 119.4: {U/P} with no blue source takes 2 life, which
        // the life total must cover.
        let mut g = game();
        set_life(&mut g, P1, 2);
        assert!(payable_with(&mut g, "Test Mite", &[]));
        set_life(&mut g, P1, 1);
        assert!(!payable_with(&mut g, "Test Mite", &[]));
        // A blue source pays it without life.
        assert!(payable_with(&mut g, "Test Mite", &[ISLAND]));
        // CR 601.2b: a symbol already paid for with life leaves the rest.
        set_life(&mut g, P1, 2);
        let source = put(&mut g, extra_def("Test Mite"), P1, ZoneId::Hand(P1));
        let mite = shape_of("Test Mite");
        use crate::cost::SymbolPay;
        assert!(g.shape_payable(P1, source, Some(source), &mite, 0, &[SymbolPay::TwoLife]));
        set_life(&mut g, P1, 1);
        assert!(!g.shape_payable(P1, source, Some(source), &mite, 0, &[SymbolPay::TwoLife]));
        assert!(!g.shape_payable(
            P1,
            source,
            Some(source),
            &mite,
            0,
            &[SymbolPay::Mana(ManaType::Blue)]
        ));
    }

    #[test] // CR 107.3a: the largest X that can be paid
    fn max_x_is_the_largest_x_that_can_be_paid() {
        let mut g = game();
        let source = put(&mut g, extra_def("Test Burn"), P1, ZoneId::Hand(P1));
        let burn = shape_of("Test Burn");
        assert_eq!(g.max_x(P1, source, Some(source), &burn), 0);
        let mountains: Vec<ObjectId> = (0..4)
            .map(|_| put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield))
            .collect();
        assert_eq!(g.max_x(P1, source, Some(source), &burn), 3);
        for m in &mountains[1..] {
            g.state_mut().set_tapped(*m, true);
        }
        assert_eq!(g.max_x(P1, source, Some(source), &burn), 0);
        // {R}{R} floating with one Mountain: {R} for the symbol, X = 2.
        g.state_mut().player_mut(P1).add_mana([0, 0, 0, 2, 0, 0]);
        assert_eq!(g.max_x(P1, source, Some(source), &burn), 2);
    }

    #[test] // CR 119.4: "pay X life" caps X by the life total
    fn paying_x_life_makes_the_cap_the_life_total() {
        let mut g = game();
        set_life(&mut g, P1, 5);
        let source = put(&mut g, MURDER, P1, ZoneId::Hand(P1));
        let shape = CostShape {
            mana: ManaShape::new(),
            mana_times: None,
            parts: SmallVec::from_elem(CostPart::PayLife(Qty::X), 1),
        };
        assert_eq!(g.max_x(P1, source, Some(source), &shape), 5);
    }

    fn creature() -> Filter {
        Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        }
    }

    #[test] // J7, CR 119.4, CR 602.2b
    fn parts_are_judged_one_by_one() {
        let mut g = game();
        let source = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let can = |g: &Game, p: &[CostPart]| g.can_pay_parts(P1, source, p, 0);
        // Life: CR 119.4, CR 119.4b.
        set_life(&mut g, P1, 3);
        assert!(can(&g, &[CostPart::PayLife(Qty::Fixed(3))]));
        assert!(!can(&g, &[CostPart::PayLife(Qty::Fixed(4))]));
        assert!(can(&g, &[CostPart::PayLife(Qty::Fixed(0))]));
        assert!(can(&g, &[]));
        // {T} and {Q} read the source.
        assert!(can(&g, &[CostPart::Tap]) && !can(&g, &[CostPart::Untap]));
        g.state_mut().set_tapped(source, true);
        assert!(!can(&g, &[CostPart::Tap]) && can(&g, &[CostPart::Untap]));
        g.state_mut().set_tapped(source, false);
        // A sacrifice of the source, or of that many permanents.
        let this = CostPart::Sacrifice(ObjSet::One(crate::card::effect::ObjRef::This));
        assert!(can(&g, &[this]));
        let two = CostPart::Sacrifice(ObjSet::ChosenFrom {
            who: crate::card::effect::PlayerSel::You,
            filter: creature(),
            count: 2,
        });
        assert!(!can(&g, std::slice::from_ref(&two)));
        put(&mut g, WALL, P1, ZoneId::Battlefield);
        assert!(!can(&g, std::slice::from_ref(&two)));
        let wall = put(&mut g, WALL, P1, ZoneId::Battlefield);
        assert!(can(&g, std::slice::from_ref(&two)));
        // Tapping untapped permanents leaves out the source's own {T}.
        let tap_two = CostPart::TapUntapped {
            what: Filter::default(),
            count: 3,
        };
        assert!(can(&g, std::slice::from_ref(&tap_two))); // Mountain + 2 Walls
        assert!(!can(&g, &[CostPart::Tap, tap_two.clone()]));
        g.state_mut().set_tapped(wall, true);
        assert!(!can(&g, std::slice::from_ref(&tap_two)));
        // The graveyard and the hand never count the source itself.
        let exile = |other| CostPart::ExileFromGraveyard { count: 1, other };
        assert!(!can(&g, &[exile(false)]));
        put(&mut g, MURDER, P1, ZoneId::Graveyard(P1));
        assert!(can(&g, &[exile(false), exile(true)]));
        let hand = Filter {
            zone: Some(FilterZone::Hand),
            ..Filter::default()
        };
        let discard = CostPart::Discard(DiscardSel::Chosen {
            count: Qty::Fixed(1),
            filter: Filter::default(),
        });
        let held = g.state().zone(ZoneId::Hand(P1)).len();
        assert!(held > 0, "the opening hand");
        assert!(can(&g, &[discard, CostPart::ExileFromHand(hand)]));
    }

    #[test] // CR 702.26b, CR 701.21a: Task 6c, as the old engine's `can_pay`
    fn a_phased_out_source_cannot_be_sacrificed() {
        let mut g = game();
        let source = put(&mut g, WALL, P1, ZoneId::Battlefield);
        let this = [CostPart::Sacrifice(ObjSet::One(
            crate::card::effect::ObjRef::This,
        ))];
        assert!(g.can_pay_parts(P1, source, &this, 0));
        g.phase_out_all(&[source]);
        g.ask_again();
        assert!(!g.can_pay_parts(P1, source, &this, 0));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // K7, CR 122.1: removing counters needs that many on the source
    fn removing_counters_needs_enough_on_the_source() {
        use crate::counters::CounterKind;
        let mut g = game();
        let source = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let remove = |n| {
            [CostPart::RemoveCounters {
                counter: CounterKind::CHARGE,
                amount: n,
            }]
        };
        let can = |g: &Game, n| g.can_pay_parts(P1, source, &remove(n), 0);
        assert!(can(&g, 0) && !can(&g, 1));
        g.state_mut().add_counters(source, CounterKind::CHARGE, 2);
        g.state_mut().add_counters(source, CounterKind::PLUS_ONE, 5);
        assert!(can(&g, 2) && !can(&g, 3));
    }
}
