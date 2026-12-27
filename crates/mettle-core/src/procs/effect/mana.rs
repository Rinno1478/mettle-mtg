//! Mana from spells and "unless" payments in effects, as the old engine does
//! them (H7, H12): adding mana (CR 106.3, CR 106.4), with a choice when the
//! effect can add more than one outcome, and a cost the payer chooses
//! whether to pay (CR 118.12a), paid with a plan or by hand as a spell's
//! cost is (CR 601.2g, CR 601.2h).

use std::sync::Arc;

use smallvec::SmallVec;

use super::{EffectCtx, EffectTask, Flow, Frame, child, node};
use crate::card::effect::{Cond, Eff, ManaCount, Path, PlayerSel};
use crate::card::{ANY_COLOR, ManaBag, ManaType, TriggerKinds, expand_bags};
use crate::cost::{CostPart, CostShape};
use crate::cr;
use crate::decision::{DecisionKind, OptionalKind};
use crate::events::Event;
use crate::game::Game;
use crate::ids::PlayerId;
use crate::state::{ManaPool, RestrictedMana};

/// The outcomes of adding `n` mana of `kind` (CR 106.3), as the old engine's
/// `dynamic_mana_bags`: in W U B R G order; none for 0 mana.
pub(super) fn x_mana_bags(kind: ManaCount, n: u8) -> SmallVec<[ManaBag; 1]> {
    if n == 0 {
        return SmallVec::new();
    }
    match kind {
        ManaCount::Colorless => SmallVec::from_buf([[0, 0, 0, 0, 0, n]]),
        ManaCount::AnyOneColor => ManaType::ALL[..5]
            .iter()
            .map(|t| {
                let mut bag = [0; 6];
                bag[t.index()] = n;
                bag
            })
            .collect(),
        ManaCount::AnyColor => expand_bags(&[vec![ANY_COLOR; usize::from(n)]]),
    }
}

/// CR 605.1b, L9: the outcomes of adding one mana of a type the triggering
/// mana ability produced, as the old engine's "type produced by trigger"
/// (`effects.rs` 1446-1461): one per type it produced, in W U B R G C
/// order; none if it produced nothing.
pub(super) fn produced_bags(ctx: &EffectCtx) -> SmallVec<[ManaBag; 1]> {
    let produced = ctx
        .trigger
        .as_ref()
        .and_then(|i| i.mana)
        .unwrap_or_default();
    ManaType::ALL
        .iter()
        .filter(|t| produced.get(**t) > 0)
        .map(|t| {
            let mut bag = [0; 6];
            bag[t.index()] = 1;
            bag
        })
        .collect()
}

impl Game {
    /// H12, CR 106.3: the mana goes to `to`, else to the player "each
    /// player" is at, else to the controller. No outcome adds nothing, one
    /// is added, and from more the player chooses one (CR 106.4).
    pub(super) fn add_mana(
        &mut self,
        t: &mut EffectTask,
        to: Option<&PlayerSel>,
        bags: &[ManaBag],
    ) {
        let who = match to {
            Some(p) => match self.player_ref(&t.ctx, p) {
                Some(p) => p,
                None => return,
            },
            None => t.ctx.each.unwrap_or(t.ctx.controller),
        };
        // J12: a payment fixed the outcome of a mana ability.
        let forced = t.ctx.forced_mana;
        let bags = forced.as_ref().map_or(bags, std::slice::from_ref);
        match bags {
            [] => {}
            [only] => self.mana_added(&t.ctx, who, only),
            _ => t.frames.push(Frame::Mana {
                who,
                options: bags.iter().copied().collect(),
            }),
        }
    }

    /// Asks `who` which outcome to add (H12, CR 106.4).
    pub(super) fn ask_mana(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        options: SmallVec<[ManaBag; 5]>,
    ) -> Flow {
        // S4 of plan E4g: a source its cost moved asks from where it went.
        let kind = DecisionKind::ChooseMana {
            source: t.ctx.source_now(),
            options: options.to_vec(),
        };
        self.effect_ask(t, Frame::Mana { who, options }, who, kind, cr::ADD_MANA)
    }

    /// CR 106.4: `bag` goes into `p`'s mana pool one mana at a time, in
    /// W U B R G C order, with one `ManaAdded` each (H12). A triggered
    /// ability that works only if unused this turn is used once it adds
    /// mana (decided 17, L9). Each unit a mana ability with a restriction
    /// adds is marked, in the same order (CR 106.6; decided 7 of plan E4g).
    pub(super) fn mana_added(&mut self, ctx: &EffectCtx, p: PlayerId, bag: &ManaBag) {
        if bag.iter().any(|n| *n > 0)
            && self
                .triggered_def(ctx.ability)
                .is_some_and(|d| d.cond == Some(Cond::UnusedThisTurn))
        {
            self.state_mut()
                .turn_mut()
                .mark_activated(ctx.source, ctx.ability.slot);
        }
        for m in ManaType::ALL {
            for _ in 0..bag[m.index()] {
                let mut one = [0; 6];
                one[m.index()] = 1;
                self.state_mut().player_mut(p).add_mana(one);
                self.log(Event::ManaAdded {
                    player: p,
                    mana: one,
                });
            }
        }
        let uncounterable = self
            .mana_ability_def(ctx.ability)
            .and_then(|m| m.restriction.as_ref())
            .map(|r| r.uncounterable);
        if let Some(uncounterable) = uncounterable {
            for mana in ManaType::ALL {
                for _ in 0..bag[mana.index()] {
                    self.state_mut()
                        .player_mut(p)
                        .add_restricted(RestrictedMana {
                            mana,
                            ability: ctx.ability,
                            uncounterable,
                        });
                }
            }
        }
        // CR 106.12a, L9: a mana ability with {T} in its cost tapped its
        // source for mana. Logged only in a game whose cards can trigger on
        // it (decided 5); the old engine logs it whenever its pool has any
        // triggered ability or ward (`effects.rs` 3527, Q54 (k)).
        if self
            .runtime()
            .cards()
            .trigger_kinds()
            .has(TriggerKinds::TAPS_FOR_MANA)
            && self
                .mana_ability_def(ctx.ability)
                .is_some_and(|m| m.cost.parts.contains(&CostPart::Tap))
        {
            let e = Event::TappedForMana {
                player: p,
                source: ctx.source,
                produced: ManaPool(bag.map(u32::from)),
            };
            // CR 113.7a, CR 608.2h: a source its cost sacrificed (a Petal, a
            // Treasure) was tapped for mana as the permanent it last was,
            // which its cost recorded (plan E4c, Task 9).
            let left = self
                .state()
                .object(ctx.source)
                .is_none()
                .then(|| ctx.lki.iter().find(|(id, _)| *id == ctx.source))
                .flatten()
                .map(|(_, k)| *k);
            match left {
                Some(k) => self.log_left(e, k),
                None => self.log(e),
            }
        }
    }

    /// H7, CR 118.12a: the payer chooses whether to pay, if they can (CR
    /// 118.3). With no payer (an illegal target) or a cost they can't pay,
    /// the effect (child 0) happens unasked.
    pub(super) fn unless(
        &mut self,
        t: &mut EffectTask,
        path: &Path,
        payer: &PlayerSel,
        cost: &CostShape,
    ) {
        let frame = match self.player_ref(&t.ctx, payer) {
            Some(who) if self.can_pay_in(&t.ctx, who, cost) => Frame::Ask {
                path: path.clone(),
                who,
                kind: OptionalKind::PayUnless,
            },
            _ => Frame::Run(child(path, 0)),
        };
        t.frames.push(frame);
    }

    /// `who` chose to pay the cost of the "unless" node at `path`: the
    /// payment, then the frame that sees whether it was paid.
    pub(super) fn will_pay(&self, t: &mut EffectTask, path: Path, who: PlayerId) {
        let pool = self.runtime().shared_pool();
        let Some(Eff::Unless { cost, .. }) = node(&pool, t.ctx.ability, &path) else {
            unreachable!("PayUnless asked at {path:?}, which is no Unless node");
        };
        t.frames.push(Frame::UnlessPaid { path, payer: who });
        t.frames.push(Frame::Pay {
            who,
            shape: Arc::new(cost.clone()),
            next: 0,
        });
    }

    /// CR 800.4f: a payer who left the game before paying in full didn't
    /// pay, so the effect (child 0) happens (CR 118.12a). A payer still in
    /// the game paid.
    pub(super) fn unless_paid(&self, t: &mut EffectTask, path: &Path, payer: PlayerId) {
        if !self.in_game(payer) {
            t.frames.push(Frame::Run(child(path, 0)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{answer, from_resolved, hand, life, pending_tag};
    use super::x_mana_bags;
    use crate::card::effect::ManaCount;
    use crate::decision::{DecisionKind, OptionalKind};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::state::{GameObject, ZoneId};
    use crate::testing::{
        INSIGHT, ISLAND, MURDER, SWAMP, cast, def, extra, extra_def, main_phase_in,
        pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// `p`'s mana pool by ManaType index.
    fn pool(g: &Game, p: PlayerId) -> [u32; 6] {
        g.state().player(p).map_or([0; 6], |s| s.mana_pool().0)
    }

    /// The card of object `id`, if it exists.
    fn card_of(g: &Game, id: ObjectId) -> Option<DefId> {
        g.state().object(id).map(GameObject::card)
    }

    /// `p`'s permanents in battlefield order, each with whether it is tapped.
    fn permanents(g: &Game, p: PlayerId) -> Vec<(ObjectId, bool)> {
        g.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|id| g.state().object(*id).map(|o| (*id, o)))
            .filter(|(_, o)| o.controller() == p)
            .map(|(id, o)| (id, o.tapped()))
            .collect()
    }

    /// Two players with 20 Murders each; P1 casts `card` with `land` in
    /// play, and everyone passes until it resolves.
    fn cast_resolve(card: &str, land: DefId) -> Game {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        put(&mut g, extra_def(card), P1, ZoneId::Hand(P1));
        put(&mut g, land, P1, ZoneId::Battlefield);
        cast(&mut g, card, &[]);
        pass_until_resolved(&mut g);
        g
    }

    /// `players` players with 20 Murders each; P2 has `p2_lands` in play,
    /// P1 casts `card` at P2 with two Islands, and everyone passes until it
    /// resolves or asks.
    fn cast_at_p2(players: usize, card: &str, p2_lands: &[DefId]) -> Game {
        let mut g = main_phase_in(extra(), players, vec![MURDER; 20]);
        for land in p2_lands {
            put(&mut g, *land, P2, ZoneId::Battlefield);
        }
        put(&mut g, extra_def(card), P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        }
        cast(&mut g, card, &["Target P2"]);
        pass_until_resolved(&mut g);
        g
    }

    #[test] // H12, CR 106.3, CR 106.4
    fn ritual_adds_three_black() {
        let ritual = def("Test Ritual");
        let g = cast_resolve("Test Ritual", SWAMP);
        assert_eq!(pool(&g, P1), [0, 0, 3, 0, 0, 0]);
        let one_black = Event::ManaAdded {
            player: P1,
            mana: [0, 0, 1, 0, 0, 0],
        };
        let added: Vec<&Event> = from_resolved(&g, ritual)
            .iter()
            .filter(|e| matches!(e, Event::ManaAdded { .. }))
            .collect();
        assert_eq!(added, [&one_black; 3]);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Ritual"]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
    }

    #[test] // H12, H16, CR 106.4
    fn prism_asks_a_color_in_wubrg_order() {
        let prism = def("Test Prism");
        let mut g = cast_resolve("Test Prism", ISLAND);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("ChooseMana", P1, "106.4".to_owned())
        );
        let DecisionKind::ChooseMana { source, .. } = &d.kind else {
            panic!("{d:?}");
        };
        assert_eq!(card_of(&g, *source), Some(prism));
        assert_eq!(
            g.option_labels(),
            ["Add {W}", "Add {U}", "Add {B}", "Add {R}", "Add {G}"]
        );
        answer(&mut g, "Add {G}");
        assert_eq!(pool(&g, P1), [0, 0, 0, 0, 1, 0]);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Prism"]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
    }

    #[test] // H7, H12, H16, CR 118.12a, CR 608.2d, CR 601.2h
    fn tax_asks_the_target_whether_to_pay_then_how() {
        let tax = def("Test Tax");
        let mut g = cast_at_p2(2, "Test Tax", &[SWAMP, SWAMP]);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P2, "608.2d".to_owned()));
        let DecisionKind::Optional { source, kind } = d.kind else {
            panic!("{d:?}");
        };
        assert_eq!(
            (card_of(&g, source), kind),
            (Some(tax), OptionalKind::PayUnless)
        );
        assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
        answer(&mut g, "Pay");
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P2, "601.2h".to_owned()));
        let DecisionKind::PayMana { spell, .. } = d.kind else {
            panic!("{d:?}");
        };
        assert_eq!(card_of(&g, spell), Some(tax));
        assert_eq!(
            g.option_labels(),
            ["Pay with Test Swamp, Test Swamp", "Pay manually"]
        );
        answer(&mut g, "Pay with Test Swamp, Test Swamp");
        assert_eq!(life(&g, P2), 20);
        assert!(permanents(&g, P2).iter().all(|(_, tapped)| *tapped));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Tax"]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));

        let mut g = cast_at_p2(2, "Test Tax", &[SWAMP, SWAMP]);
        answer(&mut g, "Don't pay");
        assert_eq!(life(&g, P2), 17);
        assert!(permanents(&g, P2).iter().all(|(_, tapped)| !*tapped));
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
    }

    #[test] // H7, CR 118.3, CR 118.12a
    fn tax_against_a_player_who_cannot_pay_does_not_ask() {
        // No mana at all, then one land for a cost of {2}.
        for lands in [&[][..], &[SWAMP][..]] {
            let g = cast_at_p2(2, "Test Tax", lands);
            assert_eq!(life(&g, P2), 17, "{lands:?}");
            assert!(g.state().stack().is_empty());
            assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        }
    }

    #[test] // H7, CR 118.12a, CR 701.6a
    fn pierce_asks_the_controller_of_the_target_spell() {
        for pays in [false, true] {
            let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
            for _ in 0..2 {
                put(&mut g, ISLAND, P2, ZoneId::Battlefield);
            }
            let insight = put(&mut g, INSIGHT, P2, ZoneId::Stack);
            put(&mut g, def("Test Pierce"), P1, ZoneId::Hand(P1));
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
            cast(&mut g, "Test Pierce", &["Target Test Insight"]);
            pass_until_resolved(&mut g);
            assert_eq!(pending_tag(&g), Some(("Optional", P2)));
            assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
            let countered = |g: &Game| {
                g.events()
                    .iter()
                    .any(|e| matches!(e, Event::Countered { object } if *object == insight))
            };
            if pays {
                answer(&mut g, "Pay");
                answer(&mut g, "Pay with Test Island, Test Island");
                assert!(!countered(&g));
                assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Insight"]);
            } else {
                answer(&mut g, "Don't pay");
                assert!(countered(&g));
                assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Insight"]);
                assert!(g.state().stack().is_empty());
            }
            assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Pierce"]);
        }
    }

    #[test] // CR 601.2g, CR 608.2n
    fn paying_by_hand_in_an_effect_finishes_the_effect() {
        let tax = def("Test Tax");
        let mut g = cast_at_p2(2, "Test Tax", &[SWAMP, SWAMP]);
        answer(&mut g, "Pay");
        answer(&mut g, "Pay manually");
        for step in [
            "Tap Test Swamp for {B}",
            "Spend {B}",
            "Tap Test Swamp for {B}",
            "Spend {B}",
        ] {
            let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            assert_eq!((d.kind.tag(), d.player), ("ManaStep", P2), "{step}");
            let DecisionKind::ManaStep { spell, .. } = d.kind else {
                panic!("{d:?}");
            };
            assert_eq!(card_of(&g, spell), Some(tax));
            answer(&mut g, step);
        }
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Tax"]);
        assert_eq!((life(&g, P2), pool(&g, P2)), (20, [0; 6]));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 6, CR 800.4f, CR 118.12a
    fn a_payer_who_leaves_does_not_pay_so_the_effect_happens() {
        // `then` takes P2 to the decision they concede at.
        let leaves_at = |then: &[&str], tag: &str, ids_after: u64| {
            let mut g = cast_at_p2(3, "Test Toll", &[SWAMP]);
            for label in then {
                answer(&mut g, label);
            }
            let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            assert_eq!((d.kind.tag(), d.player), (tag, P2));
            let cards = hand(&g, P1);
            assert!(g.concede(P2));
            assert_eq!(hand(&g, P1), cards + 2, "{tag}");
            assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Toll"]);
            let next = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            assert_eq!((next.kind.tag(), next.player), ("Priority", P1));
            // As in the old engine: a departed player's question or manual
            // step is asked once and dropped; their payment isn't asked.
            assert_eq!(next.id.0, d.id.0 + ids_after, "{tag}");
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        };
        leaves_at(&[], "Optional", 2);
        leaves_at(&["Pay"], "PayMana", 1);
        leaves_at(&["Pay", "Pay manually"], "ManaStep", 2);
    }

    #[test] // Review Focus, decided 7 (KD-3), CR 601.2h, CR 118.12a
    fn another_players_concession_asks_the_effect_payment_again() {
        let tax = def("Test Tax");
        let mut g = cast_at_p2(3, "Test Tax", &[SWAMP, SWAMP]);
        answer(&mut g, "Pay");
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let asked = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert!(matches!(
            asked.kind,
            DecisionKind::PayMana { spell, .. } if card_of(&g, spell) == Some(tax)
        ));
        let (mana, lands) = (pool(&g, P2), permanents(&g, P2));
        assert!(g.concede(P3));
        let again = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (again.player, &again.kind, again.cr),
            (asked.player, &asked.kind, asked.cr)
        );
        assert_eq!(again.id.0, asked.id.0 + 1);
        assert_eq!((pool(&g, P2), permanents(&g, P2)), (mana, lands));
        answer(&mut g, "Pay with Test Swamp, Test Swamp");
        assert_eq!(life(&g, P2), 20);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 106.3, CR 107.3: X mana is worked out as the old engine does
    fn x_mana_comes_out_in_the_old_engines_order() {
        assert!(x_mana_bags(ManaCount::Colorless, 0).is_empty());
        assert_eq!(
            x_mana_bags(ManaCount::Colorless, 3).to_vec(),
            [[0, 0, 0, 0, 0, 3]]
        );
        assert_eq!(
            x_mana_bags(ManaCount::AnyOneColor, 2).to_vec(),
            [
                [2, 0, 0, 0, 0, 0],
                [0, 2, 0, 0, 0, 0],
                [0, 0, 2, 0, 0, 0],
                [0, 0, 0, 2, 0, 0],
                [0, 0, 0, 0, 2, 0]
            ]
        );
        // Two of any colors: the 15 multisets, W W first.
        let any = x_mana_bags(ManaCount::AnyColor, 2);
        assert_eq!(any.len(), 15);
        assert_eq!(any[0], [2, 0, 0, 0, 0, 0]);
        assert_eq!(any[14], [0, 0, 0, 0, 2, 0]);
    }
}
