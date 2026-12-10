//! Casting a spell (CR 601.2): whether a card can be cast (G2), the casting
//! procedure, a task of stages (targets, payment, cast; G3), paying by hand,
//! and reversing a cast that can't be completed (KD-2, CR 733.1). The order
//! of the decisions and of their options is the old engine's (`cast.rs`).

use mettle_types::CardType;

use crate::cost::{CostReq, enumerate_plans, payable};
use crate::cr;
use crate::decision::{DecisionKind, ManaStep, PendingDecision};
use crate::engine::{CastStage, CastTask, ManualPayTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::priority::Refusal;
use crate::procs::{MoveCause, MoveRequest};
use crate::state::{GameObject, ManaPool, PlayerState, ZoneId};

impl Game {
    /// G2: why `p` may not cast `card` with face `face` up now.
    pub(crate) fn cast_refusals(
        &self,
        p: PlayerId,
        card: ObjectId,
        face: u8,
        refusals: &mut Vec<Refusal>,
    ) {
        let c = match self.chars(card) {
            Some(c) if self.state().zone_of(card) == Some(ZoneId::Hand(p)) => c,
            _ => {
                refusals.push(Refusal::NotInHand);
                return;
            }
        };
        if c.is_land() {
            refusals.push(Refusal::IsALand);
            return;
        }
        let Some(cost) = c.cost() else {
            refusals.push(Refusal::NoManaCost);
            return;
        };
        if face != 0 {
            refusals.push(Refusal::Face);
        }
        // CR 117.1a: an instant any time the player has priority.
        if !c.has_type(CardType::Instant) && !self.sorcery_timing(p) {
            refusals.push(Refusal::SorceryTiming);
        }
        for (slot, spec) in c
            .spell()
            .map_or(&[][..], |s| &s.targets[..])
            .iter()
            .enumerate()
        {
            // The card is in hand, so it isn't a spell that could target
            // itself (CR 115.5).
            if self.legal_targets(spec, p, None).is_empty() {
                let slot = u8::try_from(slot).unwrap_or(u8::MAX);
                refusals.push(Refusal::NoLegalTarget { slot });
            }
        }
        // The costly check last, and only if nothing else refused the cast.
        if refusals.is_empty() && !payable(&cost, &self.pool_of(p), &self.mana_sources(p)) {
            refusals.push(Refusal::CannotPay);
        }
    }

    /// G3: priority to the caster (CR 117.3c), the card to the stack (CR 601.2a), the procedure.
    pub(crate) fn begin_cast(&mut self, p: PlayerId, card: ObjectId, face: u8) {
        self.state_mut().turn_mut().set_priority(Some(p));
        // CR 601.2a: the card becomes the topmost object on the stack, under
        // its caster's control; the cast move makes its stack item.
        let cast = MoveCause::Cast { caster: p, face };
        let moved = self.move_object(
            MoveRequest::new(card, ZoneId::Stack)
                .controller(p)
                .cause(cast),
        );
        debug_assert!(moved.is_some(), "a castable card moves to the stack");
        let Some(spell) = moved else {
            return;
        };
        self.push_task(Task::Cast(CastTask {
            spell,
            caster: p,
            stage: CastStage::Targets { slot: 0 },
        }));
    }

    /// The next stage of a cast. A stage asks before it changes anything, so
    /// running it again (after a concession) asks the same decision.
    pub(crate) fn cast_step(&mut self, t: CastTask) {
        // The spell left the stack: its caster left the game (CR 800.4a).
        let Some(item) = self.state().stack().iter().find(|i| i.object() == t.spell) else {
            return;
        };
        match t.stage {
            CastStage::Targets { slot } => {
                let spec = self
                    .chars(t.spell)
                    .and_then(|c| c.spell())
                    .and_then(|s| s.targets.get(usize::from(slot)).cloned());
                let Some(spec) = spec else {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::Pay,
                        ..t
                    }));
                };
                // Each slot takes exactly one target in E2 ("up to" is plan E3).
                if item.cast().slots().contains(&slot) {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::Targets { slot: slot + 1 },
                        ..t
                    }));
                }
                let targets: Vec<_> = self
                    .legal_targets(&spec, t.caster, Some(t.spell))
                    .into_iter()
                    .map(Some)
                    .collect();
                if targets.is_empty() {
                    // Only a concession leaves a required slot with no
                    // candidate (castability guaranteed one).
                    return self.rewind_cast(t.spell, t.caster);
                }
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
                // CR 601.2f: the total cost is the mana cost. A spell with none
                // can't be cast (CR 118.6): castability refuses it, so this is
                // out of reach; the cast is reversed all the same.
                let Some(req) = self.mana_cost(t.spell) else {
                    return self.rewind_cast(t.spell, t.caster);
                };
                if req.is_paid() {
                    return self.push_task(Task::Cast(CastTask {
                        stage: CastStage::Done,
                        ..t
                    }));
                }
                let pool = self.pool_of(t.caster);
                let plans = enumerate_plans(&req, &pool, &self.mana_sources(t.caster));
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
            CastStage::Done => {
                // CR 601.2i: the spell becomes cast.
                let card = self.state().object(t.spell).map(GameObject::card);
                if let Some(card) = card {
                    self.log(Event::SpellCast {
                        player: t.caster,
                        object: t.spell,
                        card,
                    });
                }
            }
        }
    }

    /// The caster's answer to a target or payment decision.
    pub(crate) fn cast_answer(&mut self, t: CastTask, decision: PendingDecision, option: usize) {
        match decision.kind {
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
                    stage: CastStage::Done,
                    ..t
                }));
                match plans.get(option) {
                    Some(plan) => self.pay_with_plan(t.caster, plan),
                    // The last option: pay by hand (CR 601.2g).
                    None => {
                        // The plans were made from this spell's mana cost.
                        let Some(remaining) = self.mana_cost(t.spell) else {
                            return self.rewind_cast(t.spell, t.caster);
                        };
                        self.push_task(Task::ManualPay(ManualPayTask {
                            spell: t.spell,
                            payer: t.caster,
                            remaining,
                        }));
                    }
                }
            }
            other => unreachable!("the cast procedure asked {other:?}"),
        }
    }

    /// The next step of paying by hand, until nothing remains (CR 601.2g).
    ///
    /// A player in the game who has no step left can't pay what remains: the
    /// cast is reversed (KD-2, CR 733.1). The mana already spent does not come
    /// back. Out of reach: "Pay manually" is offered only when the cost is
    /// payable, and every step taken keeps it so.
    pub(crate) fn manual_pay_step(&mut self, t: ManualPayTask) {
        if t.remaining.is_paid() {
            return;
        }
        // No check that the spell is still on the stack: when the payer
        // conceded, the old engine's `manual_pay_step` (kiln `cast.rs`) asks
        // the departed payer an empty ManaStep and `concede` discards the ask.
        // Asking too keeps decision ids equal (CR 800.4a).
        let steps = self.manual_steps(t.payer, &t.remaining);
        if steps.is_empty() && self.in_game(t.payer) {
            return self.rewind_cast(t.spell, t.payer);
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

    /// KD-2, CR 733.1: a cast that can't be completed is reversed: the spell
    /// returns to the top of the zone it was cast from, and the procedure
    /// ends. Mana already spent stays spent (it is paid in the last stage, so
    /// only a manual payment under way has spent any).
    fn rewind_cast(&mut self, spell: ObjectId, caster: PlayerId) {
        // The spell left the stack: its caster left the game (CR 800.4a).
        let Some(from) = self
            .state()
            .stack()
            .iter()
            .find(|i| i.object() == spell)
            .map(|i| i.cast().from())
        else {
            return;
        };
        self.move_object(MoveRequest::new(spell, from));
        self.log(Event::CastRewound {
            player: caster,
            object: spell,
        });
    }

    /// The total cost of `spell`, which in E2 is its mana cost (CR 601.2f,
    /// CR 202.1a); `None` when it has none (CR 118.6).
    fn mana_cost(&self, spell: ObjectId) -> Option<CostReq> {
        self.chars(spell).and_then(|c| c.cost())
    }

    fn pool_of(&self, p: PlayerId) -> ManaPool {
        self.state()
            .player(p)
            .map(PlayerState::mana_pool)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use crate::cost::CostReq;
    use crate::decision::Action;
    use crate::engine::{ManualPayTask, Task};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, PlayerId};
    use crate::procs::priority::Refusal;
    use crate::state::{GameObject, Target, ZoneId};
    use crate::testing::{
        BLAST, BOLT, INSIGHT, ISLAND, MOUNTAIN, MURDER, PLAINS, RENEWAL, STUDY, SWAMP, WALL, card,
        choose, destroy_creature, draw, land, main_phase, main_phase_in, pass_until, put,
        spells_with, zone_names,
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
}
