//! Effects on cards a player chooses from their own hand: discarding
//! (CR 701.9) and moving cards from hand, as the old engine does (H10,
//! H11), and whether an "if they do" action can be taken (H7). The chosen
//! cards come from the player's own zone, which the effect reads itself
//! (R6). Sacrificing is in `objects.rs`. Drawing cards into the hand, one at
//! a time, is here too.

use smallvec::SmallVec;

use super::pick::{AfterPick, Pick, purpose_for};
use super::{EffectCtx, EffectTask, Flow, Frame};
use crate::card::effect::{Dest, DiscardSel, Eff, PlayerSel, Qty};
use crate::card::filter::FilterZone;
use crate::decision::Purpose;
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::procs::replace::DrawTask;
use crate::state::ZoneId;

impl Game {
    /// CR 121.2: `p` draws `n` cards, one at a time. A card a replacement
    /// effect would change, or one of a commander (CR 903.9b), is handed to
    /// a draw task above this effect, with the replacements this effect
    /// carries, and the cards left are drawn once that draw is done, the
    /// replacement's effect included (CR 614.11a; decided 9, M7).
    pub(super) fn draws(&mut self, t: &mut EffectTask, p: PlayerId, n: u32) -> Flow {
        for i in 0..n {
            if self.draw_replacements(p, &t.ctx.applied).is_empty()
                && self.draw_question(p).is_none()
            {
                self.draw(p);
                continue;
            }
            let left = n - i - 1;
            // `Frame::Draws` resumes even for a drawer who has left, as the
            // old engine does: a replaced draw stops at `draw_task_step`'s
            // `in_game` check, and an unreplaced one only flags an empty draw.
            if left > 0 {
                t.frames.push(Frame::Draws { who: p, left });
            }
            if !t.frames.is_empty() {
                let rest = EffectTask {
                    ctx: t.ctx.clone(),
                    frames: std::mem::take(&mut t.frames),
                };
                self.push_task(Task::Effect(Box::new(rest)));
            }
            self.push_task(Task::Draw(DrawTask {
                player: p,
                applied: t.ctx.applied.clone(),
            }));
            return Flow::Yielded;
        }
        Flow::Continue
    }

    /// H10: `who` discards their whole hand, in hand order; or cards they
    /// choose among those matching the filter, one per decision with no
    /// `Stop` (H5, CR 701.9b); or cards at random, one index from the
    /// game's random stream per card until the hand is empty.
    pub(super) fn discard(&mut self, t: &mut EffectTask, who: &PlayerSel, what: &DiscardSel) {
        if let Some(p) = self.player_ref(&t.ctx, who) {
            self.discard_by(t, p, what);
        }
    }

    /// [`Game::discard`] by the player `p` themselves (a cost pays it, J7).
    pub(super) fn discard_by(&mut self, t: &mut EffectTask, p: PlayerId, what: &DiscardSel) {
        let mut hand = self.state().zone(ZoneId::Hand(p)).to_vec();
        match what {
            DiscardSel::Hand => self.discard_all(&mut t.ctx, p, &hand),
            DiscardSel::Chosen { count, filter } => {
                let n = self.amount(&t.ctx, count);
                let candidates = self.matching(&t.ctx, &hand, filter).collect();
                t.frames.push(Frame::Pick(Pick::exact(
                    p,
                    Purpose::Discard,
                    candidates,
                    n,
                    AfterPick::Discard,
                )));
            }
            DiscardSel::Random(q) => {
                let n = self.amount(&t.ctx, q);
                let mut chosen = Vec::new();
                for _ in 0..n {
                    if hand.is_empty() {
                        break;
                    }
                    let i = self.state_mut().procedure_mut().rng_mut().index(hand.len());
                    chosen.push(hand.remove(i));
                }
                self.discard_all(&mut t.ctx, p, &chosen);
            }
        }
    }

    /// CR 701.9a: each card goes from `p`'s hand to their graveyard, in
    /// this order, with `Discarded` (its new id) after its move (H10). The
    /// count, even 0, is added to `p`'s seat for "the most cards discarded
    /// this way".
    pub(super) fn discard_all(&mut self, ctx: &mut EffectCtx, p: PlayerId, ids: &[ObjectId]) {
        let mut n = 0u32;
        for &id in ids {
            self.record_known(ctx, id);
            if let Some(new) = self
                .move_object_with(MoveRequest::new(id, ZoneId::Graveyard(p)), &ctx.applied)
                .moved()
            {
                ctx.follow_source(id, new, ZoneId::Graveyard(p));
                n += 1;
                self.log(Event::Discarded {
                    player: p,
                    object: new,
                });
            }
        }
        let seat = usize::from(p.0);
        if ctx.discarded.len() <= seat {
            ctx.discarded.resize(seat + 1, 0);
        }
        if let Some(c) = ctx.discarded.get_mut(seat) {
            *c = c.saturating_add(n);
        }
    }

    /// H11: `who` puts `count` cards from their hand (or graveyard) at
    /// `to`, one per decision, each as it is chosen: the last one chosen
    /// for the top of the library ends up on top (CR 608.2d).
    pub(super) fn move_cards(
        &mut self,
        t: &mut EffectTask,
        who: &PlayerSel,
        from: FilterZone,
        count: &Qty,
        to: Dest,
    ) {
        let Some(p) = self.player_ref(&t.ctx, who) else {
            return;
        };
        let n = self.amount(&t.ctx, count);
        let candidates = match from {
            FilterZone::Hand => SmallVec::from_slice(self.state().zone(ZoneId::Hand(p))),
            FilterZone::Graveyard => SmallVec::from_slice(self.state().zone(ZoneId::Graveyard(p))),
            FilterZone::Library | FilterZone::Battlefield => SmallVec::new(),
        };
        t.frames.push(Frame::Pick(Pick::exact(
            p,
            purpose_for(to),
            candidates,
            n,
            AfterPick::Place(to),
        )));
    }

    /// H7: whether `who` can take an "if they do" action now (CR 118.12):
    /// discarding chosen cards needs that many matching cards in hand,
    /// discarding the hand or at random a card in hand, and sacrificing
    /// chosen permanents that many of theirs, and paying a cost needs it to
    /// be payable (J7); every other action can be taken.
    pub(super) fn can_do(&self, ctx: &EffectCtx, who: PlayerId, action: &Eff) -> bool {
        let hand = self.state().zone(ZoneId::Hand(who));
        match action {
            Eff::Discard {
                what: DiscardSel::Chosen { count, filter },
                ..
            } => {
                let n = usize::try_from(self.amount(ctx, count)).unwrap_or(usize::MAX);
                self.matching(ctx, hand, filter).count() >= n
            }
            Eff::Discard { .. } => !hand.is_empty(),
            Eff::Sacrifice { what, .. } => self.can_sacrifice(ctx, who, what),
            Eff::Pay { cost, .. } => self.can_pay_in(ctx, who, cost),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use mettle_types::CardType;

    use super::super::EffectCtx;
    use super::super::tests::{answer, from_resolved, hand, library, pending_tag, set_hand};
    use crate::card::effect::{DiscardSel, Eff, ObjSet, PlayerSel, Qty};
    use crate::card::filter::{Filter, FilterZone};
    use crate::card::{AbilityRef, AbilitySlot, type_bit};
    use crate::decision::{DecisionKind, OptionalKind, Purpose};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, PlayerId};
    use crate::state::ZoneId;
    use crate::testing::{
        BOLT, ISLAND, MURDER, SWAMP, WALL, cast, def, e3, extra, extra_def, main_phase_in,
        pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// Puts `land` onto P1's battlefield `n` times, then P1 casts `name`.
    fn cast_with(g: &mut Game, name: &str, land: DefId, n: usize) {
        for _ in 0..n {
            put(g, land, P1, ZoneId::Battlefield);
        }
        cast(g, name, &[]);
    }

    /// The players of the events matching `f`, in order.
    fn players(events: &[Event], f: impl Fn(&Event) -> Option<PlayerId>) -> Vec<PlayerId> {
        events.iter().filter_map(f).collect()
    }

    fn drew(e: &Event) -> Option<PlayerId> {
        match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        }
    }

    fn discarded(e: &Event) -> Option<PlayerId> {
        match e {
            Event::Discarded { player, .. } => Some(*player),
            _ => None,
        }
    }

    /// Whether every discard comes before the first draw.
    fn discards_first(events: &[Event]) -> bool {
        let first_draw = events.iter().position(|e| drew(e).is_some());
        let last_discard = events.iter().rposition(|e| discarded(e).is_some());
        last_discard < first_draw
    }

    #[test] // H8, H10, CR 101.4, CR 701.9a, CR 121.2
    fn windfall_discards_every_hand_then_draws_the_most_discarded() {
        let windfall = def("Test Windfall");
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 20]);
        set_hand(&mut g, P1, &[windfall, BOLT, ISLAND, WALL]);
        set_hand(&mut g, P2, &[BOLT]);
        cast_with(&mut g, "Test Windfall", ISLAND, 3);
        pass_until_resolved(&mut g);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!((hand(&g, P1), hand(&g, P2)), (3, 3));
        let events = from_resolved(&g, windfall);
        assert_eq!(players(events, discarded), [P1, P1, P1, P2]);
        assert_eq!(players(events, drew), [P1, P1, P1, P2, P2, P2]);
        assert!(discards_first(events), "{events:?}");
    }

    #[test] // H7, CR 118.12
    fn bargain_with_an_empty_hand_does_not_ask() {
        let bargain = def("Test Bargain");
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 20]);
        set_hand(&mut g, P1, &[bargain]);
        cast_with(&mut g, "Test Bargain", SWAMP, 1);
        pass_until_resolved(&mut g);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(hand(&g, P1), 0);
        assert!(
            !from_resolved(&g, bargain)
                .iter()
                .any(|e| drew(e).is_some() || discarded(e).is_some())
        );
    }

    #[test] // H5, H7, CR 118.12, CR 701.9a
    fn bargain_yes_discards_then_draws_two() {
        let bargain = def("Test Bargain");
        let start = |cards: &[DefId]| {
            let mut g = main_phase_in(e3(), 2, vec![MURDER; 20]);
            let mut hand = vec![bargain];
            hand.extend_from_slice(cards);
            set_hand(&mut g, P1, &hand);
            cast_with(&mut g, "Test Bargain", SWAMP, 1);
            pass_until_resolved(&mut g);
            g
        };
        let mut g = start(&[BOLT, ISLAND]);
        assert!(matches!(
            g.pending().map(|d| (&d.kind, d.player)),
            Some((
                DecisionKind::Optional {
                    kind: OptionalKind::IfDoes,
                    ..
                },
                P1
            ))
        ));
        answer(&mut g, "Yes");
        assert!(matches!(
            g.pending().map(|d| &d.kind),
            Some(DecisionKind::ChooseCard {
                purpose: Purpose::Discard,
                ..
            })
        ));
        assert_eq!(
            g.option_labels(),
            ["Discard Test Bolt", "Discard Test Island"]
        );
        answer(&mut g, "Discard Test Bolt");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(hand(&g, P1), 3);
        assert_eq!(zone_names(&g, ZoneId::Hand(P1))[0], "Test Island");
        let events = from_resolved(&g, bargain);
        assert_eq!(players(events, discarded), [P1]);
        assert_eq!(players(events, drew), [P1, P1]);
        assert!(discards_first(events), "{events:?}");

        // One card in hand: discarded unasked, then two draws.
        let mut g = start(&[BOLT]);
        answer(&mut g, "Yes");
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(hand(&g, P1), 2);
        let events = from_resolved(&g, bargain);
        assert_eq!(players(events, discarded), [P1]);
        assert_eq!(players(events, drew), [P1, P1]);
        assert!(discards_first(events), "{events:?}");
    }

    /// The names of the top `n` cards of `p`'s library, top first.
    fn top_names(g: &Game, p: PlayerId, n: usize) -> Vec<String> {
        let mut names = zone_names(g, ZoneId::Library(p));
        names.reverse();
        names.truncate(n);
        names
    }

    #[test] // H5, H11, CR 608.2d
    fn brainstorm_puts_the_last_chosen_card_on_top() {
        let brainstorm = def("Test Brainstorm");
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 20]);
        set_hand(&mut g, P1, &[brainstorm]);
        // Test Wall on top.
        for c in [BOLT, ISLAND, WALL] {
            put(&mut g, c, P1, ZoneId::Library(P1));
        }
        cast_with(&mut g, "Test Brainstorm", ISLAND, 1);
        pass_until_resolved(&mut g);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert!(matches!(
            d.kind,
            DecisionKind::ChooseCard {
                purpose: Purpose::PutOnTop,
                ..
            }
        ));
        assert_eq!((d.player, d.cr.to_string()), (P1, "608.2d".to_owned()));
        assert_eq!(
            g.option_labels(),
            [
                "Put on top Test Wall",
                "Put on top Test Island",
                "Put on top Test Bolt"
            ]
        );
        answer(&mut g, "Put on top Test Bolt");
        // Placed as it is chosen.
        assert_eq!(top_names(&g, P1, 1), ["Test Bolt"]);
        assert_eq!(
            g.option_labels(),
            ["Put on top Test Wall", "Put on top Test Island"]
        );
        answer(&mut g, "Put on top Test Island");
        assert_eq!(top_names(&g, P1, 2), ["Test Island", "Test Bolt"]);
        assert_eq!(zone_names(&g, ZoneId::Hand(P1)), ["Test Wall"]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));

        // Two cards in hand after drawing (the library had two): one question.
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 7]);
        set_hand(&mut g, P1, &[brainstorm]);
        for c in [BOLT, ISLAND] {
            put(&mut g, c, P1, ZoneId::Library(P1));
        }
        cast_with(&mut g, "Test Brainstorm", ISLAND, 1);
        pass_until_resolved(&mut g);
        assert_eq!(
            g.option_labels(),
            ["Put on top Test Island", "Put on top Test Bolt"]
        );
        answer(&mut g, "Put on top Test Bolt");
        assert_ne!(pending_tag(&g).map(|(tag, _)| tag), Some("ChooseCard"));
        let put_back: Vec<DefId> = from_resolved(&g, brainstorm)
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    card,
                    from: ZoneId::Hand(P1),
                    to: ZoneId::Library(P1),
                    ..
                } => Some(*card),
                _ => None,
            })
            .collect();
        assert_eq!(put_back, [BOLT, ISLAND]);
    }

    #[test] // Q55, decided 4, CR 800.4a
    fn a_rerun_after_drawing_does_not_draw_again() {
        let mut g = main_phase_in(e3(), 3, vec![MURDER; 20]);
        put(&mut g, def("Test Brainstorm"), P1, ZoneId::Hand(P1));
        cast_with(&mut g, "Test Brainstorm", ISLAND, 1);
        pass_until_resolved(&mut g);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let asked = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(asked.kind.tag(), "ChooseCard");
        let (cards, deck) = (hand(&g, P1), library(&g, P1).len());
        assert!(g.concede(P3));
        let again = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (again.player, &again.kind, again.cr),
            (asked.player, &asked.kind, asked.cr)
        );
        assert!(again.id.0 > asked.id.0);
        assert_eq!((hand(&g, P1), library(&g, P1).len()), (cards, deck));
        for _ in 0..2 {
            answer(&mut g, "Put on top Test Murder");
        }
        assert_eq!((hand(&g, P1), library(&g, P1).len()), (cards - 2, deck + 2));
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // H7, CR 118.12
    fn an_if_does_action_needs_the_cards_to_discard_or_the_permanents_to_sacrifice() {
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 20]);
        set_hand(&mut g, P1, &[]);
        let source = g.state().zone(ZoneId::Library(P1))[0];
        let ability = AbilityRef {
            card: BOLT,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let ctx = EffectCtx::new(source, P1, ability);
        let creatures = Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        };
        let discard = |what| Eff::Discard {
            who: PlayerSel::You,
            what,
        };
        let chosen = |n, filter: &Filter| {
            discard(DiscardSel::Chosen {
                count: Qty::Fixed(n),
                filter: filter.clone(),
            })
        };
        let sacrifice = |count| Eff::Sacrifice {
            who: PlayerSel::You,
            what: ObjSet::ChosenFrom {
                who: PlayerSel::You,
                filter: Filter {
                    zone: Some(FilterZone::Battlefield),
                    ..creatures.clone()
                },
                count,
            },
        };
        let can = |g: &Game, e: &Eff| g.can_do(&ctx, P1, e);
        // An empty hand: nothing to discard, but discarding none can be done.
        assert!(!can(&g, &discard(DiscardSel::Hand)));
        assert!(!can(&g, &discard(DiscardSel::Random(Qty::Fixed(1)))));
        assert!(!can(&g, &chosen(1, &Filter::default())));
        assert!(can(&g, &chosen(0, &Filter::default())));
        put(&mut g, WALL, P1, ZoneId::Hand(P1));
        assert!(can(&g, &discard(DiscardSel::Hand)));
        assert!(can(&g, &discard(DiscardSel::Random(Qty::Fixed(3)))));
        assert!(can(&g, &chosen(1, &creatures)));
        assert!(!can(&g, &chosen(2, &creatures)));
        let lands = Filter {
            types: type_bit(CardType::Land),
            ..Filter::default()
        };
        assert!(!can(&g, &chosen(1, &lands)));
        // Only permanents of theirs count.
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        assert!(!can(&g, &sacrifice(1)));
        put(&mut g, WALL, P1, ZoneId::Battlefield);
        assert!(can(&g, &sacrifice(1)));
        assert!(!can(&g, &sacrifice(2)));
        let draw = Eff::Draw {
            who: PlayerSel::You,
            amount: Qty::Fixed(1),
        };
        assert!(can(&g, &draw));
    }

    #[test] // H10, CR 701.9b
    fn random_discards_take_one_index_from_the_game_rng_per_card() {
        let ransack = extra_def("Test Ransack");
        let cases: [(&[DefId], usize); 3] = [(&[BOLT, ISLAND, WALL], 2), (&[BOLT], 1), (&[], 0)];
        for (cards, n) in cases {
            let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
            let mut in_hand = vec![ransack];
            in_hand.extend_from_slice(cards);
            set_hand(&mut g, P1, &in_hand);
            cast_with(&mut g, "Test Ransack", SWAMP, 1);
            let draws = |g: &mut Game| g.state_mut().procedure_mut().rng_mut().draws();
            let before = draws(&mut g);
            pass_until_resolved(&mut g);
            assert_eq!(pending_tag(&g), Some(("Priority", P1)), "{cards:?}");
            let events = from_resolved(&g, ransack);
            assert_eq!(players(events, discarded).len(), n, "{cards:?}");
            assert_eq!(hand(&g, P1), cards.len() - n, "{cards:?}");
            assert_eq!(draws(&mut g) - before, u64::try_from(n).unwrap_or(0));
        }
    }
}
