//! Picking (H5): a player chooses objects one per decision, asked again
//! until the pick is done. Each step first drops the candidates that are
//! gone, so asking again after a concession asks about what is left, and
//! a pick that asks pushes itself back and changes nothing (decided 4).
//! "Place" picks move each card as it is chosen; the others act on what
//! was chosen once the pick is done.

use mettle_types::CrRef;
use smallvec::SmallVec;

use super::{EffectCtx, EffectTask, Flow, Frame};
use crate::card::effect::{CopyExcept, Dest, RestOrder};
use crate::cr;
use crate::decision::{DecisionKind, Purpose};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::procs::escapes::{self, EscapeId};
use crate::state::{GameObject, Place, ZoneId};

/// A pick in progress (H5): `who` chooses at most `max` and at least `min`
/// more of `candidates`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Pick {
    pub(crate) who: PlayerId,
    pub(crate) purpose: Purpose,
    /// What may still be chosen, in the order offered.
    pub(crate) candidates: SmallVec<[ObjectId; 8]>,
    /// What was chosen so far, in order, for a pick that acts at the end.
    pub(crate) picked: SmallVec<[ObjectId; 4]>,
    pub(crate) max: u8,
    pub(crate) min: u8,
    pub(crate) then: AfterPick,
}

/// What a pick does with the cards chosen (H5).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum AfterPick {
    /// Each card goes there as it is chosen.
    Place(Dest),
    /// Scrying (CR 701.22a): each card goes to the bottom of the library as
    /// it is chosen, then the rest go on top.
    ScryBottom,
    Discard,
    Sacrifice,
    /// Exiling (CR 701.13a), face down if `face_down` (CR 406.3a), what is
    /// exiled remembered under `remember` (CR 607.2a).
    Exile {
        face_down: bool,
        remember: Option<u8>,
    },
    /// Tapping (CR 701.26a), as a cost is paid.
    Tap,
    /// Amassing (CR 701.47a): `count` +1/+1 counters on the Army chosen,
    /// which becomes the `subtype` too if it isn't one.
    Amass {
        count: u32,
        subtype: u32,
    },
    /// Searching (CR 701.23): the cards `searcher` found go to `to`, revealed
    /// if `reveal`. With `found_by`, a permanent that controls the search,
    /// they are exiled instead, remembered under that name (CR 607.2a).
    Search {
        to: Dest,
        reveal: bool,
        searcher: PlayerId,
        found_by: Option<(ObjectId, u8)>,
    },
    /// Taking from the cards `looked` at: the cards taken go to `to`, the
    /// rest as `rest` says.
    Take {
        to: Dest,
        rest: RestOrder,
        looked: SmallVec<[ObjectId; 8]>,
    },
    /// A card-specific procedure's pick (decided 13): the procedure's
    /// `after_pick` gets the whole pick at the end.
    Escape(EscapeId),
    /// CR 707.5: the source enters, as a copy of the one picked if any,
    /// with these exceptions (CR 707.9).
    EnterAsCopy {
        except: CopyExcept,
    },
}

impl Pick {
    /// H5: min = max = min(n, candidates).
    pub(crate) fn exact(
        who: PlayerId,
        purpose: Purpose,
        candidates: SmallVec<[ObjectId; 8]>,
        n: u32,
        then: AfterPick,
    ) -> Pick {
        let n = n.min(u32::try_from(candidates.len()).unwrap_or(u32::MAX));
        let n = u8::try_from(n).unwrap_or(u8::MAX);
        Pick {
            who,
            purpose,
            candidates,
            picked: SmallVec::new(),
            max: n,
            min: n,
            then,
        }
    }

    /// Place and ScryBottom picks are ordered (H5).
    pub(crate) fn ordered(&self) -> bool {
        matches!(self.then, AfterPick::Place(_) | AfterPick::ScryBottom)
    }

    /// The rule that asks (H6).
    fn cr(&self) -> CrRef {
        match self.purpose {
            Purpose::Search => cr::SEARCH,
            Purpose::Discard => cr::DISCARD,
            Purpose::Sacrifice => cr::SACRIFICE,
            Purpose::Tap => cr::TAP,
            Purpose::PutOnBottom if matches!(self.then, AfterPick::ScryBottom) => cr::SCRY_BOTTOM,
            _ => cr::RESOLUTION_CHOICE,
        }
    }
}

/// The purpose of a pick that puts cards at `to` (H6).
pub(super) fn purpose_for(to: Dest) -> Purpose {
    match to {
        Dest::Hand => Purpose::ReturnToHand,
        Dest::Battlefield | Dest::BattlefieldTapped => Purpose::PutOntoBattlefield,
        Dest::LibraryTop => Purpose::PutOnTop,
        Dest::LibraryBottom => Purpose::PutOnBottom,
        Dest::Graveyard => Purpose::PutIntoGraveyard,
        Dest::Exile => Purpose::Exile,
    }
}

/// The zone of `owner`'s that `to` names, and the place in it.
fn destination(to: Dest, owner: PlayerId) -> (ZoneId, Place) {
    match to {
        Dest::Hand => (ZoneId::Hand(owner), Place::Top),
        Dest::Graveyard => (ZoneId::Graveyard(owner), Place::Top),
        Dest::Exile => (ZoneId::Exile, Place::Top),
        Dest::Battlefield | Dest::BattlefieldTapped => (ZoneId::Battlefield, Place::Top),
        Dest::LibraryTop => (ZoneId::Library(owner), Place::Top),
        Dest::LibraryBottom => (ZoneId::Library(owner), Place::Bottom),
    }
}

impl Game {
    /// One step of a pick (H5). The pick ends unasked when nothing more can
    /// be chosen, and takes the rest unasked when all of it must be taken
    /// and the order doesn't matter (or one card is left to place).
    /// Otherwise it asks for one card, offering `Stop` first only when it
    /// may stop now.
    pub(super) fn pick_step(&mut self, t: &mut EffectTask, mut p: Pick) -> Flow {
        p.candidates.retain(|id| self.state().object(*id).is_some());
        let left = p.candidates.len();
        p.max = p.max.min(u8::try_from(left).unwrap_or(u8::MAX));
        p.min = p.min.min(p.max);
        if p.max == 0 {
            self.finish_pick(t, p);
            return Flow::Continue;
        }
        if usize::from(p.min) == left && (!p.ordered() || left == 1) {
            for id in std::mem::take(&mut p.candidates) {
                match p.then {
                    AfterPick::Place(to) => self.place_or_defer(t, id, to, p.who),
                    _ => p.picked.push(id),
                }
            }
            (p.max, p.min) = (0, 0);
            self.finish_pick(t, p);
            return Flow::Continue;
        }
        let mut cards = Vec::with_capacity(left + 1);
        if p.min == 0 {
            cards.push(None);
        }
        cards.extend(p.candidates.iter().copied().map(Some));
        let (who, cr) = (p.who, p.cr());
        // CR 400.7j: the source where this effect moved it, as the old engine
        // names it (decided 8 of plan E4g).
        let kind = DecisionKind::ChooseCard {
            source: t.ctx.source_now(),
            purpose: p.purpose,
            cards,
        };
        self.effect_ask(t, Frame::Pick(p), who, kind, cr)
    }

    /// The answer to a pick's question (H5): `None` stops it. A card chosen
    /// leaves the candidates, and one fewer is needed; a card to place
    /// moves now, any other is kept for the end. The pick goes on next.
    pub(super) fn pick_answer(
        &mut self,
        t: &mut EffectTask,
        mut p: Pick,
        chosen: Option<ObjectId>,
    ) {
        let Some(id) = chosen else {
            self.finish_pick(t, p);
            return;
        };
        p.candidates.retain(|c| *c != id);
        p.max = p.max.saturating_sub(1);
        p.min = p.min.saturating_sub(1);
        let to = match p.then {
            AfterPick::Place(to) => Some(to),
            AfterPick::ScryBottom => Some(Dest::LibraryBottom),
            _ => None,
        };
        if to.is_none() {
            p.picked.push(id);
        }
        let who = p.who;
        t.frames.push(Frame::Pick(p));
        if let Some(to) = to {
            self.place_or_defer(t, id, to, who);
        }
    }

    /// The end of a pick (H5): what was chosen is acted on, in the order chosen.
    fn finish_pick(&mut self, t: &mut EffectTask, p: Pick) {
        let who = p.who;
        match p.then {
            // Placed as chosen.
            AfterPick::Place(_) => {}
            // The cards not put on the bottom.
            AfterPick::ScryBottom => self.scry_rest_on_top(t, who, p.candidates),
            AfterPick::Discard => self.discard_all(&mut t.ctx, who, &p.picked),
            AfterPick::Sacrifice => self.sacrifice_all(&mut t.ctx, &p.picked),
            AfterPick::Exile {
                face_down,
                remember,
            } => self.exile_all(&mut t.ctx, &p.picked, face_down, remember),
            AfterPick::Tap => self.tap_all(&p.picked),
            AfterPick::Amass { count, subtype } => {
                for &id in &p.picked {
                    self.amass_onto(id, count, subtype);
                }
            }
            AfterPick::Search {
                to,
                reveal,
                searcher,
                found_by,
            } => self.found(t, searcher, &p.picked, to, reveal, found_by),
            AfterPick::Take { to, rest, looked } => {
                self.took(t, who, &p.picked, to, rest, looked);
            }
            // The candidates left are the ones not picked.
            AfterPick::Escape(id) => (escapes::procedure(id).after_pick)(self, t, p),
            AfterPick::EnterAsCopy { except } => {
                self.entered_as_copy(&t.ctx, p.picked.first().copied(), &except);
            }
        }
    }

    /// CR 903.9b: the question to ask before `id` is put at `to`, if it is
    /// a commander on its way into its owner's hand or library.
    fn place_question(&self, id: ObjectId, to: Dest) -> Option<(PlayerId, DecisionKind)> {
        let owner = self.state().object(id).map(GameObject::owner)?;
        let (zone, _) = destination(to, owner);
        self.commander_question(id, zone)
    }

    /// CR 303.4f: the question to ask before `id` is put onto the
    /// battlefield, if it is an Aura not cast with two or more permanents it
    /// could enchant and no host in `chosen` yet: which one, in battlefield
    /// order (the old engine's question).
    fn host_question(
        &self,
        id: ObjectId,
        to: Dest,
        chosen: &[(ObjectId, ObjectId)],
    ) -> Option<DecisionKind> {
        if !matches!(to, Dest::Battlefield | Dest::BattlefieldTapped)
            || chosen.iter().any(|&(aura, _)| aura == id)
        {
            return None;
        }
        let hosts = self.aura_hosts(id).filter(|h| h.len() > 1)?;
        Some(DecisionKind::ChooseCard {
            source: id,
            purpose: Purpose::Enchant,
            cards: hosts.into_iter().map(Some).collect(),
        })
    }

    /// [`Game::place`], unless a commander's owner must first answer
    /// CR 903.9b or an Aura's host must be chosen (CR 303.4f): then a
    /// `Place` frame goes on top, which asks and moves it after this step.
    pub(crate) fn place_or_defer(
        &mut self,
        t: &mut EffectTask,
        id: ObjectId,
        to: Dest,
        who: PlayerId,
    ) {
        if self.place_question(id, to).is_some() || self.host_question(id, to, &[]).is_some() {
            t.frames.push(Frame::Place {
                ids: SmallVec::from_elem(id, 1),
                to,
                who,
                hosts: SmallVec::new(),
            });
        } else {
            self.place(&mut t.ctx, id, to, who);
        }
    }

    /// The objects of `ids` go to `to` as one move of an effect: in order,
    /// once every commander's owner among them has answered CR 903.9b and
    /// every Aura's host is chosen (CR 303.4f; a `Place` frame asks, only
    /// when there is something to ask).
    pub(super) fn place_all(
        &mut self,
        t: &mut EffectTask,
        ids: SmallVec<[ObjectId; 2]>,
        to: Dest,
        who: PlayerId,
    ) {
        if ids.iter().any(|&id| {
            self.place_question(id, to).is_some() || self.host_question(id, to, &[]).is_some()
        }) {
            t.frames.push(Frame::Place {
                ids,
                to,
                who,
                hosts: SmallVec::new(),
            });
        } else {
            self.place_in_order(t, ids, to, who, &[]);
        }
    }

    /// The `Place` frame: asks the first commander of `ids` still without an
    /// answer, then `who` the host of the first Aura still without one (CR
    /// 303.4f, "that player" being the one it enters under), else places
    /// them all. A commander whose owner left is gone and asks nothing (CR
    /// 800.4a).
    pub(super) fn place_frame(
        &mut self,
        t: &mut EffectTask,
        ids: SmallVec<[ObjectId; 2]>,
        to: Dest,
        who: PlayerId,
        hosts: SmallVec<[(ObjectId, ObjectId); 1]>,
    ) -> Flow {
        if let Some((owner, kind)) = ids.iter().find_map(|&id| self.place_question(id, to)) {
            let frame = Frame::Place {
                ids,
                to,
                who,
                hosts,
            };
            return self.effect_ask(t, frame, owner, kind, cr::COMMANDER_INSTEAD);
        }
        if let Some(kind) = ids
            .iter()
            .find_map(|&id| self.host_question(id, to, &hosts))
        {
            let frame = Frame::Place {
                ids,
                to,
                who,
                hosts,
            };
            return self.effect_ask(t, frame, who, kind, cr::AURA_HOST);
        }
        self.place_in_order(t, ids, to, who, &hosts);
        Flow::Continue
    }

    /// Places `ids` at `to`, each Aura with the host chosen for it in
    /// `hosts`. Onto the battlefield, the Auras whose hosts were not asked
    /// about go first, the rest keeping their order: they choose among the
    /// permanents already there, not those entering with them (the old
    /// engine's order).
    fn place_in_order(
        &mut self,
        t: &mut EffectTask,
        mut ids: SmallVec<[ObjectId; 2]>,
        to: Dest,
        who: PlayerId,
        hosts: &[(ObjectId, ObjectId)],
    ) {
        let chosen = |id: ObjectId| {
            hosts
                .iter()
                .find(|&&(aura, _)| aura == id)
                .map(|&(_, host)| host)
        };
        if matches!(to, Dest::Battlefield | Dest::BattlefieldTapped) && self.pool().has_auras() {
            ids.sort_by_key(|&id| chosen(id).is_some() || self.aura_hosts(id).is_none());
        }
        for id in ids {
            self.place_entering(&mut t.ctx, id, to, who, false, chosen(id));
        }
    }

    /// Puts `id` at `to` (H9): into its owner's hand, graveyard or library
    /// (top or bottom), into exile, or onto the battlefield under `who`'s
    /// control (CR 110.2). A card already in that library only takes its
    /// new place there; any other move is recorded first (CR 608.2h). The
    /// move carries the replacement effects that have applied to this
    /// effect (CR 614.5, decided 8). Returns the object's id afterwards (a
    /// new one if it changed zones, CR 400.7), or `None` if it is gone or a
    /// replacement effect replaced the move.
    pub(crate) fn place(
        &mut self,
        ctx: &mut EffectCtx,
        id: ObjectId,
        to: Dest,
        who: PlayerId,
    ) -> Option<ObjectId> {
        self.place_as(ctx, id, to, who, false)
    }

    /// [`Game::place`], the card going to exile face down (CR 406.3a) if
    /// `face_down`.
    pub(super) fn place_as(
        &mut self,
        ctx: &mut EffectCtx,
        id: ObjectId,
        to: Dest,
        who: PlayerId,
        face_down: bool,
    ) -> Option<ObjectId> {
        self.place_entering(ctx, id, to, who, face_down, None)
    }

    /// [`Game::place_as`], an Aura put onto the battlefield enchanting
    /// `host` if one was chosen, else the only permanent it could enchant
    /// (CR 303.4f). With none it stays where it is (CR 303.4g, the move
    /// refuses it); two or more are always asked about first.
    fn place_entering(
        &mut self,
        ctx: &mut EffectCtx,
        id: ObjectId,
        to: Dest,
        who: PlayerId,
        face_down: bool,
        host: Option<ObjectId>,
    ) -> Option<ObjectId> {
        let owner = self.state().object(id).map(GameObject::owner)?;
        let (zone, place) = destination(to, owner);
        let reorder = matches!(zone, ZoneId::Library(_)) && self.state().zone_of(id) == Some(zone);
        // CR 608.2h: what the effect knew of it, kept only if it moves (a
        // replaced move never happens, CR 614.6).
        let known = if reorder { None } else { self.known(ctx, id) };
        let mut req = MoveRequest::new(id, zone).place(place).controller(who);
        if face_down {
            req = req.face_down();
        }
        if zone == ZoneId::Battlefield {
            let host = host.or_else(|| {
                let hosts = self.aura_hosts(id)?;
                debug_assert!(hosts.len() < 2, "an Aura's host was not asked (CR 303.4f)");
                hosts.first().copied().filter(|_| hosts.len() == 1)
            });
            if let Some(host) = host {
                req = req.host(host);
            }
        }
        let replaced_tapped = ctx.outer_tapped && id == ctx.source && zone == ZoneId::Battlefield;
        if to == Dest::BattlefieldTapped || replaced_tapped {
            req = req.tapped();
        }
        let new = self.move_object_with(req, &ctx.applied).moved()?;
        ctx.lki.extend(known.map(|k| (id, k)));
        ctx.follow_source(id, new, zone);
        Some(new)
    }
}

#[cfg(test)]
mod tests {
    use smallvec::SmallVec;

    use super::super::tests::{answer, from_resolved, pending_tag, set_hand};
    use super::{AfterPick, EffectCtx, Pick, purpose_for};
    use crate::card::effect::Dest;
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::decision::{DecisionKind, Purpose};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::state::{GameObject, ZoneId};
    use crate::testing::{
        BOLT, ISLAND, MURDER, SWAMP, WALL, cast, def, def_e4e, e3, e4e, main_phase_in,
        pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// Three players with `walls[seat]` Test Walls each; P1 casts Test
    /// Purge and everyone passes until it resolves.
    fn purge(walls: [usize; 3]) -> Game {
        let mut g = main_phase_in(e3(), 3, vec![MURDER; 20]);
        for (p, n) in [P1, P2, P3].into_iter().zip(walls) {
            for _ in 0..n {
                put(&mut g, WALL, p, ZoneId::Battlefield);
            }
        }
        put(&mut g, def("Test Purge"), P1, ZoneId::Hand(P1));
        for _ in 0..3 {
            put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Purge", &[]);
        pass_until_resolved(&mut g);
        g
    }

    /// The Test Walls `p` controls, in battlefield order.
    fn walls(g: &Game, p: PlayerId) -> Vec<ObjectId> {
        let wall = |id: &&ObjectId| {
            g.state()
                .object(**id)
                .is_some_and(|o| o.card() == WALL && o.controller() == p)
        };
        g.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter(wall)
            .copied()
            .collect()
    }

    /// Each `Sacrificed` with the zone change right after it (H9).
    fn sacrificed(events: &[Event]) -> Vec<(ObjectId, ZoneId)> {
        events
            .windows(2)
            .filter_map(|w| match w {
                [
                    Event::Sacrificed { object },
                    Event::ZoneChange {
                        old,
                        from: ZoneId::Battlefield,
                        to,
                        ..
                    },
                ] if old == object => Some((*object, *to)),
                [Event::Sacrificed { .. }, next] => {
                    panic!("a sacrifice without its move: {next:?}")
                }
                _ => None,
            })
            .collect()
    }

    #[test] // H5, H6
    fn exact_picks_take_as_many_as_there_are_and_placing_is_ordered() {
        let ids: SmallVec<[ObjectId; 8]> = (0..3)
            .map(|index| ObjectId {
                index,
                generation: 0,
            })
            .collect();
        let pick = |n, then| Pick::exact(P1, Purpose::Discard, ids.clone(), n, then);
        let p = pick(2, AfterPick::Discard);
        assert_eq!((p.min, p.max, p.picked.len()), (2, 2, 0));
        assert_eq!(pick(5, AfterPick::Discard).max, 3);
        assert_eq!(pick(0, AfterPick::Discard).min, 0);
        for (then, ordered) in [
            (AfterPick::Place(Dest::LibraryTop), true),
            (AfterPick::ScryBottom, true),
            (AfterPick::Discard, false),
            (AfterPick::Sacrifice, false),
        ] {
            assert_eq!(pick(1, then.clone()).ordered(), ordered, "{then:?}");
        }
        let to = [
            (Dest::Hand, Purpose::ReturnToHand),
            (Dest::Battlefield, Purpose::PutOntoBattlefield),
            (Dest::LibraryTop, Purpose::PutOnTop),
            (Dest::LibraryBottom, Purpose::PutOnBottom),
            (Dest::Graveyard, Purpose::PutIntoGraveyard),
            (Dest::Exile, Purpose::Exile),
        ];
        for (dest, purpose) in to {
            assert_eq!(purpose_for(dest), purpose);
        }
        // CR 701.22a only for scrying to the bottom; 608.2d for other placing.
        let rule = |purpose, then| {
            let mut p = pick(1, then);
            p.purpose = purpose;
            p.cr().to_string()
        };
        assert_eq!(rule(Purpose::PutOnBottom, AfterPick::ScryBottom), "701.22a");
        assert_eq!(
            rule(Purpose::PutOnBottom, AfterPick::Place(Dest::LibraryBottom)),
            "608.2d"
        );
        assert_eq!(rule(Purpose::Search, AfterPick::Discard), "701.23a");
    }

    fn purpose_of(g: &Game) -> Option<Purpose> {
        match g.pending().map(|d| &d.kind) {
            Some(DecisionKind::ChooseCard { purpose, .. }) => Some(*purpose),
            _ => None,
        }
    }

    #[test] // H5, H9, decided 9, CR 101.4, CR 701.21a
    fn purge_asks_each_player_with_a_choice_in_turn_order() {
        let purge_card = def("Test Purge");
        let mut g = purge([2, 1, 0]);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        let DecisionKind::ChooseCard { source, cards, .. } = &d.kind else {
            panic!("{d:?}");
        };
        assert_eq!(
            g.state().object(*source).map(GameObject::card),
            Some(purge_card)
        );
        assert_eq!(purpose_of(&g), Some(Purpose::Sacrifice));
        assert_eq!((d.player, d.cr.to_string()), (P1, "701.21a".to_owned()));
        assert!(!d.has_decline());
        assert_eq!(
            g.option_labels(),
            ["Sacrifice Test Wall (P1)", "Sacrifice Test Wall (P1)"]
        );
        let chosen = cards[0].unwrap_or_else(|| panic!("{cards:?}"));
        let p2_wall = walls(&g, P2)[0];
        answer(&mut g, "Sacrifice Test Wall (P1)");
        // P2's only Wall goes unasked; P3, with none, is not asked.
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(
            [P1, P2, P3].map(|p| walls(&g, p).len()),
            [1, 0, 0],
            "{:?}",
            g.events()
        );
        assert_eq!(
            sacrificed(from_resolved(&g, purge_card)),
            [
                (chosen, ZoneId::Graveyard(P1)),
                (p2_wall, ZoneId::Graveyard(P2))
            ]
        );
    }

    #[test] // Review Focus, decided 6, CR 800.4a, CR 608.2c
    fn purge_goes_on_for_the_others_when_a_chooser_concedes() {
        let mut g = purge([0, 2, 2]);
        assert_eq!(pending_tag(&g), Some(("ChooseCard", P2)));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        assert!(g.concede(P2));
        assert_eq!(pending_tag(&g), Some(("ChooseCard", P3)));
        assert_eq!(purpose_of(&g), Some(Purpose::Sacrifice));
        assert_eq!(
            g.option_labels(),
            ["Sacrifice Test Wall (P3)", "Sacrifice Test Wall (P3)"]
        );
        let chosen = walls(&g, P3)[0];
        answer(&mut g, "Sacrifice Test Wall (P3)");
        assert_eq!(walls(&g, P3).len(), 1);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(
            sacrificed(from_resolved(&g, def("Test Purge"))),
            [(chosen, ZoneId::Graveyard(P3))]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P2's hand is `cards`; P1 casts Test Mind Rot at P2 and everyone
    /// passes until it resolves.
    fn mind_rot(cards: &[DefId]) -> Game {
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 20]);
        set_hand(&mut g, P2, cards);
        put(&mut g, def("Test Mind Rot"), P1, ZoneId::Hand(P1));
        for _ in 0..3 {
            put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Mind Rot", &["Target P2"]);
        pass_until_resolved(&mut g);
        g
    }

    /// The cards discarded, in order: each zone change from `p`'s hand with
    /// the `Discarded` right after it (H10).
    fn discarded(events: &[Event], p: PlayerId) -> Vec<DefId> {
        events
            .windows(2)
            .filter_map(|w| match w {
                [
                    Event::ZoneChange {
                        card,
                        from: ZoneId::Hand(from),
                        to: ZoneId::Graveyard(to),
                        new,
                        ..
                    },
                    Event::Discarded { player, object },
                ] if *from == p && *to == p && player == from && object == new => Some(*card),
                _ => None,
            })
            .collect()
    }

    #[test] // H5, H10, CR 701.9a
    fn mind_rot_asks_one_card_at_a_time_and_discards_both_at_the_end() {
        let rot = def("Test Mind Rot");
        let mut g = mind_rot(&[BOLT, ISLAND, WALL]);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(purpose_of(&g), Some(Purpose::Discard));
        assert_eq!((d.player, d.cr.to_string()), (P2, "701.9a".to_owned()));
        assert_eq!(
            g.option_labels(),
            [
                "Discard Test Bolt",
                "Discard Test Island",
                "Discard Test Wall"
            ]
        );
        answer(&mut g, "Discard Test Island");
        // Nothing is discarded until the pick is done.
        assert!(
            !from_resolved(&g, rot)
                .iter()
                .any(|e| matches!(e, Event::ZoneChange { .. } | Event::Discarded { .. })),
            "{:?}",
            from_resolved(&g, rot)
        );
        assert_eq!(pending_tag(&g), Some(("ChooseCard", P2)));
        assert_eq!(
            g.option_labels(),
            ["Discard Test Bolt", "Discard Test Wall"]
        );
        answer(&mut g, "Discard Test Wall");
        let events = from_resolved(&g, rot);
        assert_eq!(discarded(events, P2), [ISLAND, WALL]);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Discarded { .. }))
                .count(),
            2
        );
        assert_eq!(zone_names(&g, ZoneId::Hand(P2)), ["Test Bolt"]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));

        // Two cards in hand: both, unasked.
        let g = mind_rot(&[BOLT, ISLAND]);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert_eq!(discarded(from_resolved(&g, rot), P2), [BOLT, ISLAND]);
        assert!(zone_names(&g, ZoneId::Hand(P2)).is_empty());
    }

    #[test] // CR 614.6, CR 608.2h: a move that never happens leaves nothing
    fn a_replaced_placement_leaves_no_last_known_information() {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        let diamond = put(&mut g, def_e4e("Test Diamond"), P1, ZoneId::Hand(P1));
        let ability = AbilityRef {
            card: def_e4e("Test Diamond"),
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let mut ctx = EffectCtx::new(diamond, P1, ability);
        assert_eq!(g.place(&mut ctx, diamond, Dest::Battlefield, P1), None);
        assert!(matches!(
            g.events().last(),
            Some(Event::Replaced { source, .. }) if *source == diamond
        ));
        assert_eq!(g.state().zone_of(diamond), Some(ZoneId::Hand(P1)));
        assert!(ctx.lki.is_empty(), "{:?}", ctx.lki);
    }
}
