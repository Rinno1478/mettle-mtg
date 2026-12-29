//! Library effects, as the old engine does them (H11): searching
//! (CR 701.23), shuffling (CR 701.24), scrying (CR 701.22), looking at the
//! top of a library with or without taking cards (CR 701.20e), revealing
//! cards (CR 701.20a), until one is found or not, and naming a card
//! (CR 201.4).
//! The cards an effect looks at come from the library itself (R6). A
//! library's top is the last element of its list.

use smallvec::SmallVec;

use super::pick::{AfterPick, Pick};
use super::{EffectCtx, EffectTask, Flow, Frame};
use crate::card::effect::{Dest, ObjSet, PlayerSel, Qty, RestOrder, Take};
use crate::card::filter::Filter;
use crate::cr;
use crate::decision::{DecisionKind, Purpose};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{GameObject, ZoneId};

impl Game {
    /// The top `n` cards of `p`'s library (as many as there are), top first.
    fn top_cards(&self, p: PlayerId, n: u32) -> SmallVec<[ObjectId; 8]> {
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        let library = self.state().zone(ZoneId::Library(p));
        library.iter().rev().take(n).copied().collect()
    }

    /// H11, CR 701.23a: `who` searches their library, from the top, for
    /// `count` cards matching `filter`, one per decision (H5). A search for
    /// a stated quality may find fewer, so it may stop (CR 701.23b); one for
    /// a number of cards finds that many, or all there are (CR 701.23d). A
    /// player who controls the search makes the choices (CR 723.5).
    pub(super) fn search(
        &mut self,
        t: &mut EffectTask,
        who: &PlayerSel,
        filter: &Filter,
        count: u8,
        to: Dest,
        reveal: bool,
    ) {
        let Some(p) = self.player_ref(&t.ctx, who) else {
            return;
        };
        let you = t.ctx.controller;
        let candidates: SmallVec<[ObjectId; 8]> = self
            .state()
            .zone(ZoneId::Library(p))
            .iter()
            .rev()
            .copied()
            .filter(|id| self.matches(filter, *id, you, Some(&t.ctx)))
            .collect();
        let n = count.min(u8::try_from(candidates.len()).unwrap_or(u8::MAX));
        let quality = *filter != Filter::default();
        let control = self.search_controller(p);
        let found_by = control.and_then(|(source, _)| {
            let name = self.chars(source)?.search_exile()?;
            Some((source, name))
        });
        t.frames.push(Frame::Pick(Pick {
            who: control.map_or(p, |(_, controller)| controller),
            purpose: Purpose::Search,
            candidates,
            picked: SmallVec::new(),
            max: n,
            min: if quality { 0 } else { n },
            then: AfterPick::Search {
                to,
                reveal,
                searcher: p,
                found_by,
            },
        }));
    }

    /// H11: the end of `who`'s search. `Searched` is logged (even for 0),
    /// then the cards found, in the order chosen, are revealed if the
    /// effect says so (their ids before they move) and put at `to`, onto
    /// the battlefield under `who`'s control (CR 110.2). For the top of
    /// the library, the rest of it is shuffled and the cards found go on
    /// top, staying the same objects (CR 701.24b). With `found_by` they are
    /// instead exiled one at a time, neither revealed nor put anywhere else,
    /// and remembered by that permanent (CR 607.2a; P11).
    pub(super) fn found(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        picked: &[ObjectId],
        to: Dest,
        reveal: bool,
        found_by: Option<(ObjectId, u8)>,
    ) {
        let found = u32::try_from(picked.len()).unwrap_or(u32::MAX);
        self.log(Event::Searched { player: who, found });
        if let Some((source, name)) = found_by {
            let exiled: SmallVec<[ObjectId; 4]> = picked
                .iter()
                .filter_map(|&id| self.place(&mut t.ctx, id, Dest::Exile, who))
                .collect();
            self.state_mut().links_mut().extend(source, name, &exiled);
            return;
        }
        if reveal && !picked.is_empty() {
            self.log(Event::Revealed {
                player: who,
                objects: picked.to_vec(),
            });
        }
        if to == Dest::LibraryTop {
            self.state_mut().shuffle_library_under(who, picked);
            self.log(Event::Shuffled { player: who });
        } else {
            for &id in picked {
                self.place_or_defer(t, id, to, who);
            }
        }
    }

    /// H11, CR 701.22a: `who` looks at the top `amount` cards of their
    /// library (as many as there are, CR 609.3), chooses any of them for the
    /// bottom, one per decision, each going there as it is chosen, then
    /// puts the rest on top in any order. Scrying 0 logs nothing and asks
    /// nothing (CR 701.22b, decided 10).
    pub(super) fn scry(&mut self, t: &mut EffectTask, who: &PlayerSel, amount: &Qty) {
        let Some(p) = self.player_ref(&t.ctx, who) else {
            return;
        };
        let n = self.amount(&t.ctx, amount);
        let looked = self.top_cards(p, n);
        if looked.is_empty() {
            return;
        }
        let count = u32::try_from(looked.len()).unwrap_or(u32::MAX);
        self.log(Event::Scried { player: p, count });
        t.frames.push(Frame::Pick(Pick {
            who: p,
            purpose: Purpose::PutOnBottom,
            max: u8::try_from(looked.len()).unwrap_or(u8::MAX),
            candidates: looked,
            picked: SmallVec::new(),
            min: 0,
            then: AfterPick::ScryBottom,
        }));
    }

    /// H11: the cards scried and not put on the bottom go on top in any
    /// order (CR 701.22a), one per decision: the last one placed is on top.
    pub(super) fn scry_rest_on_top(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        rest: SmallVec<[ObjectId; 8]>,
    ) {
        let n = u32::try_from(rest.len()).unwrap_or(u32::MAX);
        let to = AfterPick::Place(Dest::LibraryTop);
        t.frames.push(Frame::Pick(Pick::exact(
            who,
            Purpose::PutOnTop,
            rest,
            n,
            to,
        )));
    }

    /// H11, CR 701.20e: `who` looks at the top `count` cards of their
    /// library. With `take`, they may take up to its number of those
    /// matching its filter, top first, one per decision with `Stop` first
    /// (CR 608.2d); the rest go back as `rest` says.
    pub(super) fn look_at_top(
        &mut self,
        t: &mut EffectTask,
        who: &PlayerSel,
        count: &Qty,
        take: Option<&Take>,
        rest: RestOrder,
    ) {
        let Some(p) = self.player_ref(&t.ctx, who) else {
            return;
        };
        let n = self.amount(&t.ctx, count);
        let looked = self.top_cards(p, n);
        let Some(take) = take else {
            self.order_rest(t, p, looked, rest);
            return;
        };
        let you = t.ctx.controller;
        let candidates: SmallVec<[ObjectId; 8]> = looked
            .iter()
            .copied()
            .filter(|id| self.matches(&take.filter, *id, you, Some(&t.ctx)))
            .collect();
        let max = take
            .up_to
            .min(u8::try_from(candidates.len()).unwrap_or(u8::MAX));
        t.frames.push(Frame::Pick(Pick {
            who: p,
            purpose: Purpose::Take,
            candidates,
            picked: SmallVec::new(),
            max,
            min: 0,
            then: AfterPick::Take {
                to: take.to,
                rest,
                looked,
            },
        }));
    }

    /// H11: the cards `who` took go to `to` in the order chosen; then the
    /// other cards `looked` at (top first) go back as `order` says.
    pub(super) fn took(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        picked: &[ObjectId],
        to: Dest,
        order: RestOrder,
        looked: SmallVec<[ObjectId; 8]>,
    ) {
        let rest = looked
            .into_iter()
            .filter(|id| !picked.contains(id))
            .collect();
        for &id in picked {
            self.place_or_defer(t, id, to, who);
        }
        self.order_rest(t, who, rest, order);
    }

    /// H11: cards looked at go back on top or on the bottom in any order,
    /// one per decision (CR 608.2d), or on the bottom in a random order:
    /// the list, top first, is shuffled (one index per card but the first,
    /// even when nothing was taken), then each card goes to the bottom in
    /// that order, so the last one ends up at the very bottom.
    fn order_rest(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        mut rest: SmallVec<[ObjectId; 8]>,
        order: RestOrder,
    ) {
        let (purpose, to) = match order {
            RestOrder::TopAnyOrder => (Purpose::PutOnTop, Dest::LibraryTop),
            RestOrder::BottomAnyOrder => (Purpose::PutOnBottom, Dest::LibraryBottom),
            RestOrder::BottomRandom => {
                self.state_mut()
                    .procedure_mut()
                    .rng_mut()
                    .shuffle(&mut rest);
                for id in rest {
                    self.place(&mut t.ctx, id, Dest::LibraryBottom, who);
                }
                return;
            }
        };
        let n = u32::try_from(rest.len()).unwrap_or(u32::MAX);
        let then = AfterPick::Place(to);
        t.frames
            .push(Frame::Pick(Pick::exact(who, purpose, rest, n, then)));
    }

    /// CR 701.20a: the objects of the set are revealed (decided 8 of plan
    /// E4h, S7), by the owner of the first (the controller if it has none
    /// now), in one `Revealed` event; nothing is logged if there are none.
    /// No card moves.
    pub(super) fn reveal(&mut self, ctx: &EffectCtx, set: &ObjSet) {
        let objects = self.set_now(ctx, set);
        let Some(&first) = objects.first() else {
            return;
        };
        let player = self
            .state()
            .object(first)
            .map_or(ctx.controller, GameObject::owner);
        self.log(Event::Revealed { player, objects });
    }

    /// H11, CR 701.20a: `who` reveals cards from the top of their library
    /// until one matches `filter` (the whole library if none does), and
    /// that is logged, top first, even when nothing is revealed. The card
    /// found goes to `found_to`; the rest go to `rest_to` in the order
    /// revealed, or in a random order when that is the bottom of the
    /// library. A name store holding a card not in this game matches
    /// nothing (decided 11).
    pub(super) fn reveal_until(
        &mut self,
        t: &mut EffectTask,
        who: &PlayerSel,
        filter: &Filter,
        found_to: Dest,
        rest_to: Dest,
    ) {
        let Some(p) = self.player_ref(&t.ctx, who) else {
            return;
        };
        let you = t.ctx.controller;
        let mut revealed = Vec::new();
        let mut found = None;
        for &id in self.state().zone(ZoneId::Library(p)).iter().rev() {
            revealed.push(id);
            if self.matches(filter, id, you, Some(&t.ctx)) {
                found = Some(id);
                break;
            }
        }
        let mut rest: Vec<ObjectId> = revealed
            .iter()
            .copied()
            .filter(|id| Some(*id) != found)
            .collect();
        self.log(Event::Revealed {
            player: p,
            objects: revealed,
        });
        if let Some(id) = found {
            self.place_or_defer(t, id, found_to, p);
        }
        if rest_to == Dest::LibraryBottom {
            self.state_mut()
                .procedure_mut()
                .rng_mut()
                .shuffle(&mut rest);
        }
        for id in rest {
            self.place_or_defer(t, id, rest_to, p);
        }
    }

    /// H11, CR 201.4: asks `who` to name a card (decided 11): each
    /// definition of the pool in DefId order, then a card not in this game.
    /// The source is the effect's, as the old engine's (E:1078-1082).
    pub(super) fn ask_name(&mut self, t: &mut EffectTask, who: PlayerId, store: u8) -> Flow {
        let names = self.pool().nameable().map(Some).chain([None]).collect();
        let kind = DecisionKind::ChooseName {
            source: t.ctx.source,
            names,
        };
        let frame = Frame::ChooseName { who, store };
        self.effect_ask(t, frame, who, kind, cr::RESOLUTION_CHOICE)
    }

    /// The name `who` chose goes into name store `store`, in place of any
    /// before it, and `Chose` is logged.
    pub(super) fn name_chosen(
        &mut self,
        t: &mut EffectTask,
        who: PlayerId,
        store: u8,
        name: Option<DefId>,
    ) {
        t.ctx.names.retain(|(s, _)| *s != store);
        t.ctx.names.push((store, name));
        self.log(Event::Chose { player: who, name });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{answer, from_resolved, library, pending_tag, set_hand};
    use crate::decision::{DecisionKind, OptionalKind, Purpose};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::rng::GameRng;
    use crate::state::{GameObject, LossReason, Step, ZoneId};
    use crate::testing::{
        BOLT, FOREST, ISLAND, MOUNTAIN, MURDER, PLAINS, SWAMP, WALL, cast, def, def_e4e, e3, e4e,
        main_phase_in, pass_until, pass_until_resolved, put, stack_library, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// Two players with seven-card decks, so P1's library is empty in turn
    /// 1's main phase (CR 103.8a); then P1's library is `top_first`, the
    /// first card on top.
    fn library_game(top_first: &[&str]) -> Game {
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 7]);
        assert!(library(&g, P1).is_empty());
        stack_library(&mut g, P1, top_first);
        g
    }

    /// P1 casts `card` (put into their hand if it is not there) with
    /// `lands` in play, and everyone passes until it resolves.
    fn cast_resolve(g: &mut Game, card: &str, lands: &[DefId]) {
        if !zone_names(g, ZoneId::Hand(P1)).iter().any(|n| n == card) {
            put(g, def(card), P1, ZoneId::Hand(P1));
        }
        for land in lands {
            put(g, *land, P1, ZoneId::Battlefield);
        }
        cast(g, card, &[]);
        pass_until_resolved(g);
    }

    fn resolve(top_first: &[&str], card: &str, lands: &[DefId]) -> Game {
        let mut g = library_game(top_first);
        cast_resolve(&mut g, card, lands);
        g
    }

    /// P1's library, top first.
    fn top_first(g: &Game) -> Vec<ObjectId> {
        let mut v = library(g, P1);
        v.reverse();
        v
    }

    /// The names of P1's library, top first.
    fn names_top_first(g: &Game) -> Vec<String> {
        let mut v = zone_names(g, ZoneId::Library(P1));
        v.reverse();
        v
    }

    /// The events after the `Resolved` of `card`.
    fn after_resolved(g: &Game, card: DefId) -> &[Event] {
        &from_resolved(g, card)[1..]
    }

    /// The pending decision's player, tag, rule and whether option 0 declines.
    fn asked(g: &Game) -> (PlayerId, &'static str, String, bool) {
        let d = g.pending().unwrap_or_else(|| panic!("the game is over"));
        (d.player, d.kind.tag(), d.cr.to_string(), d.has_decline())
    }

    fn purpose(g: &Game) -> Option<Purpose> {
        match g.pending().map(|d| &d.kind) {
            Some(DecisionKind::ChooseCard { purpose, .. }) => Some(*purpose),
            _ => None,
        }
    }

    /// The cards `card`'s effect drew, in order.
    fn drawn(g: &Game, card: DefId) -> Vec<DefId> {
        from_resolved(g, card)
            .iter()
            .filter_map(|e| match e {
                Event::Drew { object, .. } => g.state().object(*object).map(GameObject::card),
                _ => None,
            })
            .collect()
    }

    /// Each zone change after the `Resolved` of `card`: the old id and where it went.
    fn moves(g: &Game, card: DefId) -> Vec<(ObjectId, ZoneId)> {
        after_resolved(g, card)
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange { old, to, .. } => Some((*old, *to)),
                _ => None,
            })
            .collect()
    }

    /// A copy of the game's random stream as it stands.
    fn rng_of(g: &mut Game) -> GameRng {
        g.state_mut().procedure_mut().rng_mut().clone()
    }

    fn draws(g: &mut Game) -> u64 {
        g.state_mut().procedure_mut().rng_mut().draws()
    }

    fn count(n: usize) -> u64 {
        u64::try_from(n).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test] // CR 701.23a, CR 701.23d, CR 701.24a, H5, H11
    fn tutor_finds_any_card_without_a_stop_and_shuffles() {
        let tutor = def("Test Tutor");
        let cards = ["Test Bolt", "Test Wall", "Test Island"];
        let mut g = resolve(&cards, "Test Tutor", &[SWAMP, SWAMP]);
        assert_eq!(asked(&g), (P1, "ChooseCard", "701.23a".to_owned(), false));
        assert_eq!(purpose(&g), Some(Purpose::Search));
        assert_eq!(
            g.option_labels(),
            ["Find Test Bolt", "Find Test Wall", "Find Test Island"]
        );
        let wall = top_first(&g)[1];
        answer(&mut g, "Find Test Wall");
        let events = after_resolved(&g, tutor);
        assert!(
            matches!(
                events,
                [
                    Event::Searched {
                        player: P1,
                        found: 1
                    },
                    Event::ZoneChange {
                        old,
                        from: ZoneId::Library(P1),
                        to: ZoneId::Hand(P1),
                        ..
                    },
                    Event::Shuffled { player: P1 },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        ..
                    },
                ] if *old == wall
            ),
            "{events:?}"
        );
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));

        // One card: found unasked.
        let g = resolve(&["Test Bolt"], "Test Tutor", &[SWAMP, SWAMP]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert!(library(&g, P1).is_empty());
        assert!(zone_names(&g, ZoneId::Hand(P1)).contains(&"Test Bolt".to_owned()));
        let events = after_resolved(&g, tutor);
        assert!(
            matches!(
                events,
                [
                    Event::Searched {
                        player: P1,
                        found: 1
                    },
                    Event::ZoneChange {
                        to: ZoneId::Hand(P1),
                        ..
                    },
                    Event::Shuffled { player: P1 },
                    ..
                ]
            ),
            "{events:?}"
        );
    }

    #[test] // CR 701.23a, CR 701.23b, CR 701.20a, H11
    fn land_seeker_may_find_nothing_and_reveals_what_it_finds() {
        let seeker = def("Test Land Seeker");
        let cards = ["Test Bolt", "Test Forest", "Test Wall", "Test Island"];
        let mut g = resolve(&cards, "Test Land Seeker", &[FOREST]);
        assert_eq!(asked(&g), (P1, "ChooseCard", "701.23a".to_owned(), true));
        // Basic lands only, from the top.
        assert_eq!(
            g.option_labels(),
            ["Stop", "Find Test Forest", "Find Test Island"]
        );
        let island = top_first(&g)[3];
        answer(&mut g, "Find Test Island");
        let events = after_resolved(&g, seeker);
        let [
            Event::Searched {
                player: P1,
                found: 1,
            },
            Event::Revealed {
                player: P1,
                objects,
            },
            Event::ZoneChange {
                old,
                new,
                from: ZoneId::Library(P1),
                to: ZoneId::Battlefield,
                ..
            },
            Event::Shuffled { player: P1 },
            Event::ZoneChange {
                from: ZoneId::Stack,
                ..
            },
        ] = events
        else {
            panic!("{events:?}");
        };
        assert_eq!((objects.as_slice(), *old), (&[island][..], island));
        let land = g.state().object(*new).unwrap_or_else(|| panic!("gone"));
        assert_eq!((land.tapped(), land.controller()), (false, P1));

        // Stop: nothing is found, and the library is still shuffled.
        let mut g = resolve(&cards, "Test Land Seeker", &[FOREST]);
        answer(&mut g, "Stop");
        let events = after_resolved(&g, seeker);
        assert!(
            matches!(
                events,
                [
                    Event::Searched {
                        player: P1,
                        found: 0
                    },
                    Event::Shuffled { player: P1 },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        ..
                    },
                ]
            ),
            "{events:?}"
        );
    }

    #[test] // CR 701.24b, H11
    fn seal_puts_the_card_on_top_after_shuffling_the_rest() {
        let seal = def("Test Seal");
        let cards = ["Test Bolt", "Test Wall", "Test Island", "Test Forest"];
        let mut g = resolve(&cards, "Test Seal", &[SWAMP]);
        assert_eq!(
            g.option_labels(),
            [
                "Find Test Bolt",
                "Find Test Wall",
                "Find Test Island",
                "Find Test Forest"
            ]
        );
        let island = top_first(&g)[2];
        // Bottom first, as the library's list is.
        let mut rest: Vec<ObjectId> = library(&g, P1)
            .into_iter()
            .filter(|id| *id != island)
            .collect();
        let mut rng = rng_of(&mut g);
        answer(&mut g, "Find Test Island");
        rng.shuffle(&mut rest);
        rest.push(island);
        assert_eq!(library(&g, P1), rest);
        assert_eq!(draws(&mut g), rng.draws());
        let events = after_resolved(&g, seal);
        assert!(
            matches!(
                events,
                [
                    Event::Searched {
                        player: P1,
                        found: 1
                    },
                    Event::Shuffled { player: P1 },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        ..
                    },
                ]
            ),
            "{events:?}"
        );
    }

    #[test] // CR 701.22a, H5, H11
    fn scry_two_puts_chosen_cards_on_the_bottom_then_orders_the_rest() {
        let scry = def("Test Scry");
        let cards = ["Test Bolt", "Test Wall", "Test Island", "Test Forest"];
        let mut g = resolve(&cards, "Test Scry", &[ISLAND]);
        assert!(
            matches!(
                after_resolved(&g, scry),
                [Event::Scried {
                    player: P1,
                    count: 2
                }]
            ),
            "{:?}",
            after_resolved(&g, scry)
        );
        assert_eq!(asked(&g), (P1, "ChooseCard", "701.22a".to_owned(), true));
        assert_eq!(purpose(&g), Some(Purpose::PutOnBottom));
        assert_eq!(
            g.option_labels(),
            ["Stop", "Put on bottom Test Bolt", "Put on bottom Test Wall"]
        );
        answer(&mut g, "Put on bottom Test Bolt");
        assert_eq!(g.option_labels(), ["Stop", "Put on bottom Test Wall"]);
        answer(&mut g, "Stop");
        // Test Wall alone is left: it goes on top unasked, and is drawn.
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(drawn(&g, scry), [WALL]);
        assert_eq!(
            names_top_first(&g),
            ["Test Island", "Test Forest", "Test Bolt"]
        );
    }

    #[test] // CR 701.20e, CR 608.2d, H5, H11
    fn ponder_orders_three_then_may_shuffle_then_draws() {
        let ponder = def("Test Ponder");
        let cards = ["Test Bolt", "Test Wall", "Test Island", "Test Forest"];
        let mut g = resolve(&cards, "Test Ponder", &[ISLAND]);
        assert_eq!(asked(&g), (P1, "ChooseCard", "608.2d".to_owned(), false));
        assert_eq!(purpose(&g), Some(Purpose::PutOnTop));
        assert_eq!(
            g.option_labels(),
            [
                "Put on top Test Bolt",
                "Put on top Test Wall",
                "Put on top Test Island"
            ]
        );
        answer(&mut g, "Put on top Test Bolt");
        assert_eq!(
            g.option_labels(),
            ["Put on top Test Wall", "Put on top Test Island"]
        );
        answer(&mut g, "Put on top Test Wall");
        // The last card goes on top unasked: the last one placed is on top.
        assert_eq!(
            names_top_first(&g),
            ["Test Island", "Test Wall", "Test Bolt", "Test Forest"]
        );
        assert!(matches!(
            g.pending().map(|d| &d.kind),
            Some(DecisionKind::Optional {
                kind: OptionalKind::May,
                ..
            })
        ));
        answer(&mut g, "No");
        assert_eq!(drawn(&g, ponder), [ISLAND]);
        assert_eq!(
            names_top_first(&g),
            ["Test Wall", "Test Bolt", "Test Forest"]
        );
        assert!(
            !from_resolved(&g, ponder)
                .iter()
                .any(|e| matches!(e, Event::Shuffled { .. }))
        );
    }

    #[test] // CR 701.20e, CR 608.2d, CR 701.24a, H11
    fn seer_takes_up_to_one_creature_and_puts_the_rest_on_the_bottom_at_random() {
        let cards = [
            "Test Bolt",
            "Test Wall",
            "Test Island",
            "Test Forest",
            "Test Mountain",
            "Test Plains",
        ];
        for take in [true, false] {
            let mut g = resolve(&cards, "Test Seer", &[ISLAND, ISLAND, ISLAND]);
            assert_eq!(asked(&g), (P1, "ChooseCard", "608.2d".to_owned(), true));
            assert_eq!(purpose(&g), Some(Purpose::Take));
            assert_eq!(g.option_labels(), ["Stop", "Take Test Wall"]);
            let looked = top_first(&g)[..4].to_vec();
            let wall = looked[1];
            let mut rest: Vec<ObjectId> = looked
                .into_iter()
                .filter(|id| !take || *id != wall)
                .collect();
            let mut rng = rng_of(&mut g);
            let before = rng.draws();
            answer(&mut g, if take { "Take Test Wall" } else { "Stop" });
            // One index per card but the first, even when nothing is taken.
            assert_eq!(draws(&mut g) - before, count(rest.len()) - 1, "{take}");
            rng.shuffle(&mut rest);
            assert_eq!(draws(&mut g), rng.draws());
            // Each goes to the bottom in the shuffled order: the last ends up at
            // the very bottom.
            rest.reverse();
            assert_eq!(library(&g, P1)[..rest.len()], rest[..], "{take}");
            assert_eq!(
                names_top_first(&g)[..2],
                ["Test Mountain", "Test Plains"],
                "{take}"
            );
            let in_hand = zone_names(&g, ZoneId::Hand(P1)).contains(&"Test Wall".to_owned());
            assert_eq!(in_hand, take);
        }
    }

    #[test] // CR 201.4, CR 608.2d, CR 701.20a, decided 11, H11
    fn consult_names_a_card_and_reveals_until_it() {
        let consult = def("Test Consult");
        let cards = [
            "Test Wall",
            "Test Island",
            "Test Forest",
            "Test Mountain",
            "Test Bolt",
            "Test Plains",
        ];
        let mut g = resolve(&cards, "Test Consult", &[SWAMP]);
        assert_eq!(asked(&g), (P1, "ChooseName", "608.2d".to_owned(), false));
        // The source is the resolving Consult, as in the old engine.
        let source = match g.pending().map(|d| &d.kind) {
            Some(DecisionKind::ChooseName { source, .. }) => *source,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            (
                g.state().object(source).map(GameObject::card),
                g.state().zone_of(source)
            ),
            (Some(consult), Some(ZoneId::Stack))
        );
        let pool = e3();
        let mut names: Vec<String> = pool
            .nameable()
            .map(|c| format!("Name {}", pool.card_name(c)))
            .collect();
        names.push("Name a card not in this game".to_owned());
        assert_eq!(names.len(), pool.len() + 1);
        assert_eq!(g.option_labels(), names);
        let top = top_first(&g);
        answer(&mut g, "Name Test Bolt");
        let events = after_resolved(&g, consult);
        assert_eq!(
            events.first(),
            Some(&Event::Chose {
                player: P1,
                name: Some(BOLT)
            })
        );
        // The top two are exiled, then the cards down to the Bolt revealed.
        assert!(
            matches!(&events[3], Event::Revealed { player: P1, objects } if *objects == top[2..5]),
            "{events:?}"
        );
        let spell_to = |m: &[(ObjectId, ZoneId)]| m.last().map(|(_, z)| *z);
        let m = moves(&g, consult);
        assert_eq!(spell_to(&m), Some(ZoneId::Graveyard(P1)));
        assert_eq!(
            m[..m.len() - 1],
            [
                (top[0], ZoneId::Exile),
                (top[1], ZoneId::Exile),
                (top[4], ZoneId::Hand(P1)),
                (top[2], ZoneId::Exile),
                (top[3], ZoneId::Exile),
            ]
        );
        assert_eq!(names_top_first(&g), ["Test Plains"]);

        // A card not in this game: nothing matches, the whole library goes.
        let mut g = resolve(&cards, "Test Consult", &[SWAMP]);
        let top = top_first(&g);
        answer(&mut g, "Name a card not in this game");
        let events = after_resolved(&g, consult);
        assert_eq!(
            events.first(),
            Some(&Event::Chose {
                player: P1,
                name: None
            })
        );
        assert!(
            matches!(&events[3], Event::Revealed { player: P1, objects } if *objects == top[2..]),
            "{events:?}"
        );
        let m = moves(&g, consult);
        assert_eq!(
            m[..m.len() - 1],
            top.iter()
                .map(|id| (*id, ZoneId::Exile))
                .collect::<Vec<_>>()[..]
        );
        assert!(library(&g, P1).is_empty());
    }

    #[test] // H10, H11, CR 701.9b, CR 701.24a
    fn gamble_discards_at_random_after_the_search() {
        let gamble = def("Test Gamble");
        let mut g = library_game(&["Test Forest", "Test Plains", "Test Swamp", "Test Island"]);
        set_hand(&mut g, P1, &[gamble, BOLT, ISLAND, WALL]);
        cast_resolve(&mut g, "Test Gamble", &[MOUNTAIN]);
        assert_eq!(
            g.option_labels(),
            [
                "Find Test Forest",
                "Find Test Plains",
                "Find Test Swamp",
                "Find Test Island"
            ]
        );
        let plains = top_first(&g)[1];
        let mut rest: Vec<ObjectId> = library(&g, P1)
            .into_iter()
            .filter(|id| *id != plains)
            .collect();
        let mut rng = rng_of(&mut g);
        answer(&mut g, "Find Test Plains");
        // The discard's index is drawn first, then the shuffle's.
        let hand = [BOLT, ISLAND, WALL, PLAINS];
        let discarded = hand[rng.index(hand.len())];
        rng.shuffle(&mut rest);
        assert_eq!(library(&g, P1), rest);
        assert_eq!(draws(&mut g), rng.draws());
        let events = after_resolved(&g, gamble);
        assert!(
            matches!(
                events,
                [
                    Event::Searched {
                        player: P1,
                        found: 1
                    },
                    Event::ZoneChange {
                        old,
                        to: ZoneId::Hand(P1),
                        ..
                    },
                    Event::ZoneChange {
                        card,
                        from: ZoneId::Hand(P1),
                        to: ZoneId::Graveyard(P1),
                        ..
                    },
                    Event::Discarded { player: P1, .. },
                    Event::Shuffled { player: P1 },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        ..
                    },
                ] if *old == plains && *card == discarded
            ),
            "{events:?}"
        );
    }

    #[test] // Review Focus, CR 609.3, CR 701.22b, CR 701.23d, decided 10
    fn library_effects_do_what_they_can_with_a_short_library() {
        let scry = def("Test Scry");
        // One card: scry 2 looks at that one.
        let g = resolve(&["Test Bolt"], "Test Scry", &[ISLAND]);
        assert!(
            matches!(
                after_resolved(&g, scry),
                [Event::Scried {
                    player: P1,
                    count: 1
                }]
            ),
            "{:?}",
            after_resolved(&g, scry)
        );
        assert_eq!(g.option_labels(), ["Stop", "Put on bottom Test Bolt"]);

        // No card: no scry event and no question; then the draw fails, so
        // P1 loses (CR 121.4, CR 704.5b).
        let g = resolve(&[], "Test Scry", &[ISLAND]);
        let events = after_resolved(&g, scry);
        assert!(
            matches!(
                events.first(),
                Some(Event::ZoneChange {
                    from: ZoneId::Stack,
                    ..
                })
            ),
            "{events:?}"
        );
        assert!(!events.iter().any(|e| matches!(e, Event::Scried { .. })));
        assert!(events.contains(&Event::PlayerLost {
            player: P1,
            reason: LossReason::DrewFromEmptyLibrary
        }));

        // An empty library: searched and shuffled, nothing asked.
        let tutor = def("Test Tutor");
        let g = resolve(&[], "Test Tutor", &[SWAMP, SWAMP]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        let events = after_resolved(&g, tutor);
        assert!(
            matches!(
                events,
                [
                    Event::Searched {
                        player: P1,
                        found: 0
                    },
                    Event::Shuffled { player: P1 },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        ..
                    },
                ]
            ),
            "{events:?}"
        );

        // Two cards: Ponder asks once.
        let mut g = resolve(&["Test Bolt", "Test Wall"], "Test Ponder", &[ISLAND]);
        assert_eq!(
            g.option_labels(),
            ["Put on top Test Bolt", "Put on top Test Wall"]
        );
        answer(&mut g, "Put on top Test Bolt");
        assert_eq!(pending_tag(&g), Some(("Optional", P1)));
        assert_eq!(names_top_first(&g), ["Test Wall", "Test Bolt"]);
    }

    /// Turn 2 or later: `searcher`'s first main phase, the Overseers of
    /// `overseers` in play (the last one latest by timestamp), `cards` on top
    /// of the searcher's library of `rest` Murders, and Test Tutor cast and
    /// resolving as far as its search.
    fn searching(
        players: usize,
        overseers: &[PlayerId],
        searcher: PlayerId,
        deck: usize,
        cards: &[&str],
    ) -> (Game, Vec<ObjectId>) {
        let mut g = main_phase_in(e4e(), players, vec![MURDER; deck]);
        pass_until(&mut g, |g| {
            g.state().turn().active() == searcher
                && g.state().turn().step() == Step::PrecombatMain
                && g.pending()
                    .is_some_and(|d| d.player == searcher && d.kind.tag() == "Priority")
        });
        stack_library(&mut g, searcher, cards);
        let overseers = overseers
            .iter()
            .map(|p| put(&mut g, def_e4e("Test Overseer"), *p, ZoneId::Battlefield))
            .collect();
        put(
            &mut g,
            def_e4e("Test Tutor"),
            searcher,
            ZoneId::Hand(searcher),
        );
        put(&mut g, SWAMP, searcher, ZoneId::Battlefield);
        put(&mut g, SWAMP, searcher, ZoneId::Battlefield);
        cast(&mut g, "Test Tutor", &[]);
        pass_until(&mut g, |g| purpose(g) == Some(Purpose::Search));
        (g, overseers)
    }

    fn found_link(g: &Game, overseer: ObjectId) -> Vec<ObjectId> {
        let name = g
            .chars(overseer)
            .and_then(|c| c.search_exile())
            .unwrap_or_else(|| panic!("no search_exile"));
        g.state()
            .links()
            .get(overseer, name)
            .map_or_else(Vec::new, <[ObjectId]>::to_vec)
    }

    #[test] // CR 723.5, CR 701.23a, CR 607.2a
    fn an_overseer_picks_what_an_opponent_finds() {
        let cards = ["Test Wastes", "Test Bolt", "Test Wastes"];
        // Eight cards: seven drawn at the start, one in turn 2's draw step.
        let (mut g, overseers) = searching(2, &[P1], P2, 8, &cards);
        assert_eq!(asked(&g), (P1, "ChooseCard", "701.23a".to_owned(), false));
        assert_eq!(purpose(&g), Some(Purpose::Search));
        assert_eq!(
            g.option_labels(),
            ["Find Test Wastes", "Find Test Bolt", "Find Test Wastes"]
        );
        answer(&mut g, "Find Test Bolt");
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Bolt"]);
        assert!(!zone_names(&g, ZoneId::Hand(P2)).contains(&"Test Bolt".to_owned()));
        let events = after_resolved(&g, def_e4e("Test Tutor"));
        assert!(
            matches!(
                events,
                [
                    Event::Searched {
                        player: P2,
                        found: 1
                    },
                    Event::ZoneChange {
                        from: ZoneId::Library(P2),
                        to: ZoneId::Exile,
                        ..
                    },
                    Event::Shuffled { player: P2 },
                    ..
                ]
            ),
            "{events:?}"
        );
        assert!(!events.iter().any(|e| matches!(e, Event::Revealed { .. })));
        assert_eq!(found_link(&g, overseers[0]), g.state().zone(ZoneId::Exile));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 723.5 (the old engine's: the latest controls)
    fn the_latest_overseer_controls() {
        let cards = ["Test Bolt", "Test Wastes"];
        for (overseers, latest) in [([P2, P3], P3), ([P3, P2], P2)] {
            let (g, _) = searching(3, &overseers, P1, 20, &cards);
            assert_eq!(asked(&g).0, latest);
        }
        // Its own controller's searches it leaves alone.
        let (mut g, overseers) = searching(3, &[P2], P2, 20, &cards);
        assert_eq!(asked(&g).0, P2);
        answer(&mut g, "Find Test Bolt");
        assert!(zone_names(&g, ZoneId::Hand(P2)).contains(&"Test Bolt".to_owned()));
        assert!(g.state().zone(ZoneId::Exile).is_empty());
        assert!(found_link(&g, overseers[0]).is_empty());
    }

    #[test] // CR 723.5, CR 701.23a (the old engine's: a forced search asks nothing)
    fn a_forced_controlled_search_asks_nothing() {
        let mut g = library_game_e4e();
        let overseer = put(&mut g, def_e4e("Test Overseer"), P2, ZoneId::Battlefield);
        stack_library(&mut g, P1, &["Test Bolt"]);
        put(&mut g, def_e4e("Test Tutor"), P1, ZoneId::Hand(P1));
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Tutor", &[]);
        pass_until_resolved(&mut g);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Bolt"]);
        assert_eq!(found_link(&g, overseer), g.state().zone(ZoneId::Exile));
    }

    #[test] // CR 702.26b
    fn a_phased_out_overseer_controls_nothing() {
        let mut g = library_game_e4e();
        let overseer = put(&mut g, def_e4e("Test Overseer"), P2, ZoneId::Battlefield);
        assert_eq!(g.search_controller(P1), Some((overseer, P2)));
        assert_eq!(g.search_controller(P2), None);
        g.phase_out_all(&[overseer]);
        assert_eq!(g.search_controller(P1), None);
    }

    /// An E4e game whose P1 has an empty library in turn 1's main phase.
    fn library_game_e4e() -> Game {
        let g = main_phase_in(e4e(), 2, vec![MURDER; 7]);
        assert!(library(&g, P1).is_empty());
        g
    }
}
