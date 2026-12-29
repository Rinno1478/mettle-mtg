//! Paying whole costs inside an effect (J7, CR 118.12, CR 601.2g, CR
//! 601.2h): the mana first, then each other part in printed order, one
//! frame per part. A payment that asks (how to pay, which permanent to
//! sacrifice or tap, which card to discard or exile) pushes its frame back
//! and changes nothing, so another player's concession asks it again.

use std::sync::Arc;

use super::pick::{AfterPick, Pick};
use super::{EffectTask, Flow, Frame};
use crate::card::effect::{ObjSet, PlayerSel};
use crate::cost::{CostPart, CostReq, CostShape, enumerate_plans};
use crate::cr;
use crate::decision::{DecisionKind, Purpose};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{GameObject, ZoneId};

impl Game {
    /// An effect's `who` pays `cost` if they can (CR 118.12): an "if they do"
    /// action, or the action of nobody who can't (J7).
    pub(super) fn pay_effect(&mut self, t: &mut EffectTask, who: &PlayerSel, cost: &CostShape) {
        if let Some(who) = self.player_ref(&t.ctx, who)
            && self.can_pay_in(&t.ctx, who, cost)
        {
            t.frames.push(Frame::Pay {
                who,
                shape: Arc::new(cost.clone()),
                next: 0,
            });
        }
    }

    /// J7: pays part `next` of `shape` for `who`: 0 is the mana, i + 1 the
    /// part i. The frame of the part after goes back first, so a part that
    /// asks is asked from the top and asked again after a concession
    /// (decided 7, KD-3). Each part is paid as the old engine's `pay_step`
    /// does, with no check that `who` is still in the game: a player who
    /// left pays no mana (Q54 e), their life changes as any player's, and
    /// the permanents and cards they would choose among left with them.
    pub(super) fn pay_step(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        shape: &Arc<CostShape>,
        next: u8,
    ) -> Flow {
        let i = usize::from(next);
        if i > shape.parts.len() {
            return Flow::Continue;
        }
        if i < shape.parts.len() {
            t.frames.push(Frame::Pay {
                who,
                shape: Arc::clone(shape),
                next: next.saturating_add(1),
            });
        }
        // CR 601.2g: mana first.
        let Some(part) = i.checked_sub(1).and_then(|k| shape.parts.get(k)) else {
            // An open symbol would be paid as nothing: the shapes of effect
            // costs and mana abilities have none (lowering turns them away).
            debug_assert!(
                shape.open_symbols().next().is_none(),
                "a payment frame's mana has a hybrid or Phyrexian symbol"
            );
            // CR 702.24a: a repeated mana cost is sized now.
            let req = self.effect_mana(&t.ctx, shape);
            let except = shape.taps_source().then_some(t.ctx.source);
            return self.ask_payment(t, who, req, except);
        };
        let source = t.ctx.source;
        // The source's own {T} or {Q} keeps it from being tapped for another part.
        let except = shape.taps_source().then_some(source);
        match part {
            // CR 119.4
            CostPart::PayLife(q) => {
                let n = self.amount(&t.ctx, q);
                self.lose_life(who, n);
            }
            CostPart::Tap => self.tap_all(&[source]),
            CostPart::Untap => self.untap_object(source),
            // CR 701.21a
            CostPart::Sacrifice(ObjSet::ChosenFrom { filter, count, .. }) => {
                let candidates = self.own_permanents(&t.ctx, who, filter);
                let pick = Pick::exact(
                    who,
                    Purpose::Sacrifice,
                    candidates,
                    u32::from(*count),
                    AfterPick::Sacrifice,
                );
                t.frames.push(Frame::Pick(pick));
            }
            CostPart::Sacrifice(set) => {
                let ids = self.set_now(&t.ctx, set);
                self.sacrifice_all(&mut t.ctx, &ids);
            }
            // CR 701.9a
            CostPart::Discard(sel) => self.discard_by(t, who, sel),
            // K7: paid from the source, with no decision.
            CostPart::RemoveCounters { counter, amount } => {
                self.take_counters(source, *counter, *amount);
            }
            // CR 701.26a: not the source, if the cost taps it too.
            CostPart::TapUntapped { what, count } => {
                let candidates = self
                    .own_permanents(&t.ctx, who, what)
                    .into_iter()
                    .filter(|id| Some(*id) != except)
                    .filter(|id| self.state().object(*id).is_some_and(|o| !o.tapped()))
                    .collect();
                let pick = Pick::exact(who, Purpose::Tap, candidates, *count, AfterPick::Tap);
                t.frames.push(Frame::Pick(pick));
            }
            // CR 608.2d: the card is chosen, not the spell itself, unless
            // the filter names the source, a card in the hand whose ability
            // this is (CR 113.6m; decided 3 of plan E4g).
            CostPart::ExileFromHand(f) => {
                let candidates = self
                    .state()
                    .zone(ZoneId::Hand(who))
                    .iter()
                    .copied()
                    .filter(|id| {
                        (f.this || *id != source) && self.matches(f, *id, who, Some(&t.ctx))
                    })
                    .collect();
                let pick = Pick::exact(
                    who,
                    Purpose::Exile,
                    candidates,
                    1,
                    AfterPick::Exile {
                        face_down: false,
                        remember: None,
                    },
                );
                t.frames.push(Frame::Pick(pick));
            }
            CostPart::ExileFromGraveyard { count, other } => {
                let candidates = self
                    .state()
                    .zone(ZoneId::Graveyard(who))
                    .iter()
                    .copied()
                    .filter(|id| !*other || *id != source)
                    .collect();
                let pick = Pick::exact(
                    who,
                    Purpose::Exile,
                    candidates,
                    *count,
                    AfterPick::Exile {
                        face_down: false,
                        remember: None,
                    },
                );
                t.frames.push(Frame::Pick(pick));
            }
        }
        Flow::Continue
    }

    /// Asks `who` how to pay the mana `req` (H12, CR 601.2h): a plan from
    /// their pool (no restricted mana pays for an effect, CR 106.6) and
    /// sources not kept for a {T} of `except`, or "Pay manually". The frame goes back before asking, so another player's
    /// concession asks the same payment again (decided 7, KD-3). A payer who
    /// left is not asked: they pay nothing (CR 800.4f), and an "unless" is
    /// then not paid (decided 6). The old engine asks nothing there either,
    /// so the decision ids stay the same. A cost of nothing is paid at once,
    /// as in the old engine.
    pub(super) fn ask_payment(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        req: CostReq,
        except: Option<ObjectId>,
    ) -> Flow {
        if !self.in_game(who) || req.is_paid() {
            return Flow::Continue;
        }
        let sources = self.mana_sources_except(who, except);
        let plans = enumerate_plans(&req, &self.usable_pool(who, None), &sources);
        let kind = DecisionKind::PayMana {
            spell: t.ctx.source,
            plans,
        };
        self.effect_ask(
            t,
            Frame::PayMana { who, req, except },
            who,
            kind,
            cr::PAY_MANA,
        )
    }

    /// CR 701.26a: each of `ids` that is untapped taps, in this order, with `Tapped`.
    pub(super) fn tap_all(&mut self, ids: &[ObjectId]) {
        for &id in ids {
            if self.state().object(id).is_some_and(|o| !o.tapped()) {
                self.state_mut().set_tapped(id, true);
                self.log(Event::Tapped { object: id });
            }
        }
    }

    /// CR 701.26b: `id` untaps if it is tapped, with `Untapped`.
    pub(super) fn untap_object(&mut self, id: ObjectId) {
        if self.state().object(id).is_some_and(GameObject::tapped) {
            self.state_mut().set_tapped(id, false);
            self.log(Event::Untapped { object: id });
        }
    }
}

#[cfg(test)]
mod tests {
    use smallvec::smallvec;

    use super::super::tests::{answer, from_resolved, hand, life, pending_tag, set_hand};
    use super::super::{EffectCtx, EffectTask};
    use crate::card::effect::{DiscardSel, ObjSet, PlayerSel, Qty};
    use crate::card::filter::Filter;
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::cost::{CostPart, CostShape, ManaShape};
    use crate::counters::CounterKind;
    use crate::decision::{DecisionKind, OptionalKind, Purpose};
    use crate::engine::Task;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{GameObject, PlayerState, StackItemKind, Step, ZoneId};
    use crate::testing::{
        BOLT, INSIGHT, ISLAND, MOUNTAIN, MURDER, PLAINS, SWAMP, WALL, cast, choose, def_e4b, e4b,
        extra, extra_def, main_phase_in, pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);
    const P4: PlayerId = PlayerId(3);

    fn game(players: usize) -> Game {
        main_phase_in(extra(), players, vec![MURDER; 20])
    }

    fn set_life(g: &mut Game, p: PlayerId, to: i64) {
        let now = g.state().player(p).map_or(0, PlayerState::life);
        g.state_mut().player_mut(p).add_life(to - now);
    }

    /// P1's hand is `cards` and `lands` are in play; P1 casts the test-only
    /// card `name` and everyone passes until it resolves or asks.
    fn cast_with(g: &mut Game, name: &str, cards: &[DefId], lands: &[DefId]) {
        let mut all = vec![extra_def(name)];
        all.extend_from_slice(cards);
        set_hand(g, P1, &all);
        for land in lands {
            put(g, *land, P1, ZoneId::Battlefield);
        }
        cast(g, name, &[]);
        pass_until_resolved(g);
    }

    /// `p`'s permanents of `card`, in battlefield order, each with whether
    /// it is tapped.
    fn permanents(g: &Game, p: PlayerId, card: DefId) -> Vec<(ObjectId, bool)> {
        g.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|id| g.state().object(*id).map(|o| (*id, o)))
            .filter(|(_, o)| o.controller() == p && o.card() == card)
            .map(|(id, o)| (id, o.tapped()))
            .collect()
    }

    fn index_of(events: &[Event], f: impl Fn(&Event) -> bool) -> usize {
        events
            .iter()
            .position(f)
            .unwrap_or_else(|| panic!("no such event in {events:?}"))
    }

    /// P1 casts Test Life Toll at P2's Test Insight on the stack, and
    /// everyone passes until the toll resolves or asks.
    fn life_toll(players: usize, p2_life: i64) -> (Game, ObjectId) {
        let mut g = game(players);
        set_life(&mut g, P2, p2_life);
        let insight = put(&mut g, INSIGHT, P2, ZoneId::Stack);
        put(&mut g, extra_def("Test Life Toll"), P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Life Toll", &["Target Test Insight"]);
        pass_until_resolved(&mut g);
        (g, insight)
    }

    fn countered(g: &Game, id: ObjectId) -> bool {
        g.events()
            .iter()
            .any(|e| matches!(e, Event::Countered { object } if *object == id))
    }

    #[test] // CR 118.12a, CR 119.4, CR 119.3
    fn an_unless_cost_of_life_is_paid_with_life() {
        let toll = extra_def("Test Life Toll");
        let (mut g, insight) = life_toll(2, 20);
        assert_eq!(pending_tag(&g), Some(("Optional", P2)));
        assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
        answer(&mut g, "Pay");
        // Nothing asks how to pay a cost of life alone.
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(life(&g, P2), 18);
        assert!(!countered(&g, insight));
        assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Insight"]);
        let lost = Event::LifeLost {
            player: P2,
            amount: 2,
        };
        assert_eq!(
            from_resolved(&g, toll)
                .iter()
                .filter(|e| **e == lost)
                .count(),
            1
        );
        // Not paying: the spell is countered.
        let (mut g, insight) = life_toll(2, 20);
        answer(&mut g, "Don't pay");
        assert!(countered(&g, insight));
        assert_eq!(life(&g, P2), 20);
        // CR 119.4: 1 life can't pay 2, so nothing is asked and the effect
        // happens (CR 118.12a).
        let (g, insight) = life_toll(2, 1);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert!(countered(&g, insight));
        assert_eq!(life(&g, P2), 1);
    }

    #[test] // CR 701.21a, CR 118.12, H5
    fn a_sacrifice_paid_in_an_effect_asks_which_creature() {
        let bargainer = extra_def("Test Bargainer");
        let mut g = game(2);
        for _ in 0..2 {
            put(&mut g, WALL, P1, ZoneId::Battlefield);
        }
        cast_with(&mut g, "Test Bargainer", &[], &[SWAMP]);
        assert!(matches!(
            g.pending().map(|d| &d.kind),
            Some(DecisionKind::Optional {
                kind: OptionalKind::IfDoes,
                ..
            })
        ));
        answer(&mut g, "Yes");
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "701.21a".to_owned()));
        assert!(matches!(
            d.kind,
            DecisionKind::ChooseCard {
                purpose: Purpose::Sacrifice,
                ..
            }
        ));
        assert_eq!(
            g.option_labels(),
            ["Sacrifice Test Wall (P1)", "Sacrifice Test Wall (P1)"]
        );
        let walls = permanents(&g, P1, WALL);
        answer(&mut g, "Sacrifice Test Wall (P1)");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(permanents(&g, P1, WALL), walls[1..]);
        let events = from_resolved(&g, bargainer);
        let sacrificed = Event::Sacrificed { object: walls[0].0 };
        assert!(events.contains(&sacrificed), "{events:?}");
        let drew = events
            .iter()
            .filter(|e| matches!(e, Event::Drew { player: P1, .. }))
            .count();
        assert_eq!(drew, 2);
        assert!(
            index_of(events, |e| *e == sacrificed)
                < index_of(events, |e| matches!(e, Event::Drew { .. }))
        );

        // One creature: sacrificed unasked (H5).
        let mut g = game(2);
        let wall = put(&mut g, WALL, P1, ZoneId::Battlefield);
        cast_with(&mut g, "Test Bargainer", &[], &[SWAMP]);
        answer(&mut g, "Yes");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert!(
            from_resolved(&g, bargainer).contains(&Event::Sacrificed { object: wall }),
            "{:?}",
            g.events()
        );
        assert_eq!(hand(&g, P1), 2);
        // No creature: not asked at all (CR 118.3).
        let mut g = game(2);
        cast_with(&mut g, "Test Bargainer", &[], &[SWAMP]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(hand(&g, P1), 0);
    }

    /// P1 casts Test Tithe with a Swamp and an Island in play and Test Bolt
    /// and a Test Island in hand, and says Yes.
    fn yes_to_tithe(players: usize) -> Game {
        let mut g = game(players);
        cast_with(&mut g, "Test Tithe", &[BOLT, ISLAND], &[SWAMP, ISLAND]);
        assert_eq!(pending_tag(&g), Some(("Optional", P1)));
        answer(&mut g, "Yes");
        g
    }

    #[test] // J7, CR 601.2h, CR 119.4, CR 701.9a
    fn parts_are_paid_mana_first_then_in_printed_order() {
        let tithe = extra_def("Test Tithe");
        let mut g = yes_to_tithe(2);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "601.2h".to_owned()));
        let DecisionKind::PayMana { spell, .. } = d.kind else {
            panic!("{d:?}");
        };
        assert_eq!(g.state().object(spell).map(GameObject::card), Some(tithe));
        assert_eq!(g.option_labels(), ["Pay with Test Island", "Pay manually"]);
        // The life is not lost before the mana is paid.
        assert_eq!(life(&g, P1), 20);
        answer(&mut g, "Pay with Test Island");
        assert_eq!(life(&g, P1), 19);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "701.9a".to_owned()));
        assert!(matches!(
            d.kind,
            DecisionKind::ChooseCard {
                purpose: Purpose::Discard,
                ..
            }
        ));
        assert_eq!(
            g.option_labels(),
            ["Discard Test Bolt", "Discard Test Island"]
        );
        answer(&mut g, "Discard Test Bolt");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(hand(&g, P1), 3);
        let events = from_resolved(&g, tithe);
        let tapped = index_of(events, |e| matches!(e, Event::Tapped { .. }));
        let lost = index_of(events, |e| {
            matches!(
                e,
                Event::LifeLost {
                    player: P1,
                    amount: 1
                }
            )
        });
        let discarded = index_of(events, |e| matches!(e, Event::Discarded { .. }));
        let drew = index_of(events, |e| matches!(e, Event::Drew { .. }));
        assert!(tapped < lost && lost < discarded && discarded < drew);
    }

    #[test] // CR 701.26a, CR 118.12
    fn tapping_untapped_creatures_asks_with_purpose_tap() {
        let tapper = extra_def("Test Tapper");
        let mut g = game(2);
        for _ in 0..2 {
            put(&mut g, WALL, P1, ZoneId::Battlefield);
        }
        cast_with(&mut g, "Test Tapper", &[], &[ISLAND]);
        answer(&mut g, "Yes");
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "701.26a".to_owned()));
        assert!(matches!(
            d.kind,
            DecisionKind::ChooseCard {
                purpose: Purpose::Tap,
                ..
            }
        ));
        assert_eq!(
            g.option_labels(),
            ["Tap Test Wall (P1)", "Tap Test Wall (P1)"]
        );
        let walls = permanents(&g, P1, WALL);
        answer(&mut g, "Tap Test Wall (P1)");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(
            permanents(&g, P1, WALL),
            [(walls[0].0, true), (walls[1].0, false)]
        );
        let events = from_resolved(&g, tapper);
        assert!(events.contains(&Event::Tapped { object: walls[0].0 }));
        assert_eq!(hand(&g, P1), 1);

        // One untapped creature is tapped unasked.
        let mut g = game(2);
        let first = put(&mut g, WALL, P1, ZoneId::Battlefield);
        let second = put(&mut g, WALL, P1, ZoneId::Battlefield);
        g.state_mut().set_tapped(first, true);
        cast_with(&mut g, "Test Tapper", &[], &[ISLAND]);
        answer(&mut g, "Yes");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(permanents(&g, P1, WALL), [(first, true), (second, true)]);
        // None untapped: not asked.
        let mut g = game(2);
        let only = put(&mut g, WALL, P1, ZoneId::Battlefield);
        g.state_mut().set_tapped(only, true);
        cast_with(&mut g, "Test Tapper", &[], &[ISLAND]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(hand(&g, P1), 0);
    }

    #[test] // CF10, decided 10, CR 601.2g
    fn an_effect_payment_is_not_for_a_cast() {
        let for_cast = |g: &mut Game| match g.state_mut().procedure_mut().top_task() {
            Some(Task::ManualPay(t)) => t.for_cast,
            other => panic!("expected a manual payment on top, found {other:?}"),
        };
        // An effect's payment: P2 pays Test Tax's {2} by hand.
        let mut g = game(2);
        for _ in 0..2 {
            put(&mut g, SWAMP, P2, ZoneId::Battlefield);
        }
        put(&mut g, extra_def("Test Tax"), P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Tax", &["Target P2"]);
        pass_until_resolved(&mut g);
        answer(&mut g, "Pay");
        answer(&mut g, "Pay manually");
        assert!(!for_cast(&mut g));
        // A spell's own payment.
        let mut g = game(2);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        choose(&mut g, "Cast Test Bolt");
        choose(&mut g, "Target P2");
        answer(&mut g, "Pay manually");
        assert!(for_cast(&mut g));
    }

    #[test] // Q55, decided 7 (KD-3), CR 800.4a
    fn every_payment_decision_can_be_asked_again() {
        let mut g = yes_to_tithe(4);
        // The how-to-pay decision comes back after another seat leaves.
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let asked = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert!(matches!(asked.kind, DecisionKind::PayMana { .. }));
        assert!(g.concede(P3));
        let again = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (again.player, &again.kind, again.cr),
            (asked.player, &asked.kind, asked.cr)
        );
        assert_eq!(life(&g, P1), 20);
        answer(&mut g, "Pay with Test Island");
        // The pick of the card to discard, too.
        let asked = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert!(matches!(asked.kind, DecisionKind::ChooseCard { .. }));
        assert!(g.concede(P4));
        let again = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (again.player, &again.kind, again.cr),
            (asked.player, &asked.kind, asked.cr)
        );
        assert_eq!(life(&g, P1), 19);
        answer(&mut g, "Discard Test Island");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(hand(&g, P1), 3);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1 pays `shape` for Test Wall's ability, as a cost of its own (a
    /// task that pays, run from priority).
    fn paying(g: &mut Game, source: ObjectId, shape: &CostShape) {
        let ability = AbilityRef {
            card: WALL,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let ctx = EffectCtx::new(source, P1, ability);
        g.state_mut().procedure_mut().take_pending();
        g.push_task(Task::Effect(Box::new(EffectTask::paying(ctx, P1, shape))));
        g.run();
    }

    #[test] // J7, CR 107.5, CR 701.13a, CR 608.2d
    fn a_paying_task_pays_every_kind_of_part_in_order() {
        let mut g = game(2);
        let source = put(&mut g, WALL, P1, ZoneId::Battlefield);
        set_hand(&mut g, P1, &[BOLT, ISLAND]);
        // The hand set above went to the graveyard; a Test Wall joins it.
        put(&mut g, WALL, P1, ZoneId::Graveyard(P1));
        put(&mut g, WALL, P1, ZoneId::Battlefield);
        let shape = CostShape {
            mana: ManaShape::new(),
            mana_times: None,
            parts: smallvec![
                CostPart::PayLife(Qty::Fixed(3)),
                CostPart::Tap,
                CostPart::ExileFromHand(Filter::default()),
                CostPart::ExileFromGraveyard {
                    count: 1,
                    other: false,
                },
                CostPart::TapUntapped {
                    what: Filter::default(),
                    count: 1,
                },
            ],
        };
        paying(&mut g, source, &shape);
        // {T} tapped the source, which is kept out of the next tap.
        assert_eq!(life(&g, P1), 17);
        assert_eq!(permanents(&g, P1, WALL)[0], (source, true));
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert!(matches!(
            d.kind,
            DecisionKind::ChooseCard {
                purpose: Purpose::Exile,
                ..
            }
        ));
        assert_eq!(g.option_labels(), ["Exile Test Bolt", "Exile Test Island"]);
        answer(&mut g, "Exile Test Island");
        assert_eq!(
            g.option_labels().last().map(String::as_str),
            Some("Exile Test Wall")
        );
        answer(&mut g, "Exile Test Wall");
        // Only the other Wall is left to tap: unasked.
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Island", "Test Wall"]);
        assert!(permanents(&g, P1, WALL).iter().all(|(_, tapped)| *tapped));
        // The parts that can't be paid are refused beforehand.
        let sacrifice = CostPart::Sacrifice(ObjSet::ChosenFrom {
            who: PlayerSel::You,
            filter: Filter::default(),
            count: 9,
        });
        let discard = CostPart::Discard(DiscardSel::Hand);
        assert!(!g.can_pay_parts(P1, source, &[sacrifice], 0));
        assert!(g.can_pay_parts(P1, source, &[discard], 0));
    }

    /// A two-player E4b game of decks of Plains in P1's first main phase,
    /// with a Test Hoarder and `islands` Test Islands of P1's on the
    /// battlefield.
    fn hoarder_game(islands: usize) -> (Game, ObjectId) {
        let mut g = main_phase_in(e4b(), 2, vec![PLAINS; 20]);
        let hoarder = put(&mut g, def_e4b("Test Hoarder"), P1, ZoneId::Battlefield);
        for _ in 0..islands {
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        }
        (g, hoarder)
    }

    /// The upkeep ability cumulative upkeep makes (L1): the Hoarder's one
    /// printed ability is the keyword, so it is the old engine's ability 1.
    fn upkeep() -> AbilityRef {
        AbilityRef {
            card: def_e4b("Test Hoarder"),
            face: 0,
            slot: AbilitySlot::Keyword(1),
        }
    }

    /// Option 0 until `stop` holds, asking each decision again on the way;
    /// returns the tags of the decisions answered.
    fn pass_to(g: &mut Game, stop: impl Fn(&Game) -> bool) -> Vec<&'static str> {
        let mut tags = Vec::new();
        while !stop(g) {
            let Some(d) = g.pending() else {
                panic!("the game ended");
            };
            tags.push(d.kind.tag());
            g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        tags
    }

    fn asked_to_pay(g: &Game) -> bool {
        pending_tag(g) == Some(("Optional", P1))
    }

    fn age(g: &Game, id: ObjectId) -> u32 {
        let age = CounterKind::of_ir(mettle_cards::ir::CounterKind::Age);
        g.state().object(id).map_or(0, |o| o.counter(age))
    }

    #[test] // CR 702.24a, CR 118.12a, CR 608.2d, CR 601.2h, decided 15, L1, L10
    fn hoarder_asks_for_one_then_two() {
        let (mut g, hoarder) = hoarder_game(2);
        for (turn, n) in [(3, 1), (5, 2)] {
            pass_to(&mut g, asked_to_pay);
            assert_eq!(
                (g.state().turn().number(), g.state().turn().step()),
                (turn, Step::Upkeep)
            );
            // An age counter, then the question.
            assert_eq!(age(&g, hoarder), n);
            let triggered = Event::Triggered {
                source: hoarder,
                ability: upkeep(),
                controller: P1,
            };
            let times = g.events().iter().filter(|e| **e == triggered).count();
            assert_eq!(times, usize::try_from(n).unwrap_or(0));
            let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            assert_eq!(d.cr.to_string(), "608.2d");
            assert_eq!(
                d.kind,
                DecisionKind::Optional {
                    source: hoarder,
                    kind: OptionalKind::PayUnless,
                }
            );
            assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
            answer(&mut g, "Pay");
            // {1} for each age counter.
            let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            let DecisionKind::PayMana { spell, plans } = &d.kind else {
                panic!("{d:?}");
            };
            assert_eq!((d.player, *spell), (P1, hoarder));
            assert!(!plans.is_empty());
            for plan in plans {
                assert_eq!(plan.spend.iter().sum::<u32>(), n, "{plan:?}");
            }
            g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(pending_tag(&g), Some(("Priority", P1)));
            assert_eq!(g.state().zone_of(hoarder), Some(ZoneId::Battlefield));
            assert!(!g.events().contains(&Event::Sacrificed { object: hoarder }));
        }
    }

    #[test] // CR 702.24a, CR 118.12a, CR 118.3, CR 701.21a
    fn hoarder_is_sacrificed_unless_paid() {
        // Not paid: sacrificed.
        let (mut g, hoarder) = hoarder_game(1);
        pass_to(&mut g, asked_to_pay);
        answer(&mut g, "Don't pay");
        assert!(g.events().contains(&Event::Sacrificed { object: hoarder }));
        assert_eq!(g.state().zone_of(hoarder), None);
        assert!(zone_names(&g, ZoneId::Graveyard(P1)).contains(&"Test Hoarder".to_owned()));
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        // P1 has no mana: sacrificed unasked, in P1's next upkeep.
        let (mut g, hoarder) = hoarder_game(0);
        let tags = pass_to(&mut g, |g| g.state().zone_of(hoarder).is_none());
        assert!(
            tags.iter().all(|t| !matches!(*t, "Optional" | "PayMana")),
            "{tags:?}"
        );
        assert_eq!(
            (g.state().turn().number(), g.state().turn().step()),
            (3, Step::Upkeep)
        );
        assert!(g.events().contains(&Event::Sacrificed { object: hoarder }));
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
    }

    #[test] // CR 702.24a, CR 603.4, CR 702.26b
    fn a_phased_out_hoarder_is_not_asked_for() {
        let (mut g, hoarder) = hoarder_game(1);
        pass_to(&mut g, |g| !g.state().stack().is_empty());
        g.phase_out_all(&[hoarder]);
        g.ask_again();
        let tags = pass_to(&mut g, |g| g.state().stack().is_empty());
        assert!(
            tags.iter().all(|t| !matches!(*t, "Optional" | "PayMana")),
            "{tags:?}"
        );
        // It is not on the battlefield: no age counter, and it stays.
        assert_eq!(age(&g, hoarder), 0);
        assert_eq!(g.state().zone_of(hoarder), Some(ZoneId::Battlefield));
        assert!(!g.events().contains(&Event::Sacrificed { object: hoarder }));
    }

    #[test] // CR 702.24a, CR 603.4, CR 400.7, decided 15, L14 (9b)
    fn a_hoarder_that_left_does_nothing() {
        let (mut g, hoarder) = hoarder_game(1);
        // P1's next upkeep: the ability is on the stack.
        pass_to(&mut g, |g| !g.state().stack().is_empty());
        assert_eq!(
            (g.state().turn().number(), g.state().turn().step()),
            (3, Step::Upkeep)
        );
        let items: Vec<(ObjectId, StackItemKind)> = g
            .state()
            .stack()
            .iter()
            .map(|i| (i.object(), i.kind()))
            .collect();
        assert_eq!(
            items,
            [(hoarder, StackItemKind::Triggered { ability: upkeep() })]
        );
        // Back to P1's hand: a new object (CR 400.7), so "this permanent"
        // is no longer on the battlefield.
        g.move_object(MoveRequest::new(hoarder, ZoneId::Hand(P1)));
        g.ask_again();
        let tags = pass_to(&mut g, |g| g.state().stack().is_empty());
        assert!(tags.iter().all(|t| *t == "Priority"), "{tags:?}");
        assert!(g.events().contains(&Event::TriggerRemoved {
            source: hoarder,
            ability: upkeep(),
        }));
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::CountersPut { .. } | Event::Sacrificed { .. }))
        );
        assert!(zone_names(&g, ZoneId::Hand(P1)).contains(&"Test Hoarder".to_owned()));
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
    }
}
