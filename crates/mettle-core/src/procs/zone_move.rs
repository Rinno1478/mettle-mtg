//! The one zone-change pipeline (CR 400.7), drawing and shuffling. Every
//! object is created, moved and removed here: `create_object`,
//! `create_tokens`, `move_object_with` (`move_object` goes through it) and
//! `remove_object` are the only callers of `GameState::attach`,
//! `GameState::detach` and `GameState::push_stack_item`, which take a
//! [`Pipeline`] that only this module can make. So a stack item is made only
//! by a cast move or by the creation of a copy of a spell (`create_spell_copy`,
//! CR 707.10; no object is created on the stack without its item, Q55), and
//! goes with its object (Q50).
//!
//! Every event is logged through `log` (or `log_left`, for a move from the
//! battlefield or a source sacrificed for mana), which finds the triggered abilities it triggers first
//! (decided 6). The replacement effects of entering the battlefield apply in
//! `move_object_with` and `create_tokens` (plan E4c, decided 6), judged in
//! `replace.rs`.

use smallvec::SmallVec;

use crate::card::{CardDef, TriggerKinds};
use crate::decision::DecisionKind;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId, PlayerSet};
use crate::procs::effect::Known;
use crate::procs::replace::ReplacementRef;
use crate::state::{
    CastInfo, CopyValues, Duration, Knowledge, LayerEffect, Place, StackItem, ZoneId,
};

/// Proof that the caller is the zone-change pipeline. Its field is private
/// to this module, so no other module can make one, and `GameState::attach`
/// and `GameState::detach` cannot be called from anywhere else.
#[derive(Debug)]
pub(crate) struct Pipeline(());

/// Why an object moves. Replacement effects (plan E4) look at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveCause {
    /// A rule or an effect moves it.
    Rule,
    /// CR 601.2a: `caster` moves the card to the stack to cast it, with face
    /// `face` up.
    Cast { caster: PlayerId, face: u8 },
}

/// What [`Game::move_object`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveOutcome {
    /// The object moved (or took its new place in the library it is in):
    /// this is the object it is now (CR 400.7).
    Moved(ObjectId),
    /// A replacement effect replaced the move (CR 614.1a, CR 614.6): its
    /// effect was pushed as an effect task and the object stays where it is
    /// (a spell keeps its stack item, M3).
    Replaced,
    /// The object no longer exists, so nothing moved.
    Gone,
    /// The rules make no such move (a move to the stack that is not a cast,
    /// a cast that is not under its caster's control, a token that has
    /// left the battlefield): the object stays where it is.
    Refused,
}

impl MoveOutcome {
    /// The object it is now, if it moved.
    pub(crate) fn moved(self) -> Option<ObjectId> {
        match self {
            MoveOutcome::Moved(id) => Some(id),
            MoveOutcome::Replaced | MoveOutcome::Gone | MoveOutcome::Refused => None,
        }
    }
}

/// One zone change (design §5.4, Q47). Plan E4d makes it a resumable task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MoveRequest {
    pub(crate) object: ObjectId,
    pub(crate) to: ZoneId,
    pub(crate) place: Place,
    pub(crate) controller: Option<PlayerId>,
    pub(crate) cause: MoveCause,
    /// The X of "enters with X counters" (CR 107.3m): the resolving
    /// spell's X; 0 for any other move.
    pub(crate) x: u32,
    /// CR 406.3: exiled face down, so that nobody knows what it is.
    pub(crate) face_down: bool,
    /// CR 303.4f: the object an Aura enters the battlefield attached to.
    pub(crate) host: Option<ObjectId>,
    /// CR 707.5: what it enters the battlefield as a copy of.
    pub(crate) copy: Option<CopyValues>,
    /// CR 614.1c: it enters the battlefield tapped.
    pub(crate) tapped: bool,
}

impl MoveRequest {
    /// To the top of `to`, under its owner's control, for no special reason.
    pub(crate) fn new(object: ObjectId, to: ZoneId) -> MoveRequest {
        MoveRequest {
            object,
            to,
            place: Place::Top,
            controller: None,
            cause: MoveCause::Rule,
            x: 0,
            face_down: false,
            host: None,
            copy: None,
            tapped: false,
        }
    }

    /// CR 406.3a: the move to exile puts the card there face down.
    pub(crate) fn face_down(self) -> MoveRequest {
        MoveRequest {
            face_down: true,
            ..self
        }
    }

    /// CR 107.3m: a permanent spell enters with the X it was cast with.
    pub(crate) fn x(self, x: u32) -> MoveRequest {
        MoveRequest { x, ..self }
    }

    /// CR 303.4f: an Aura enters attached to `host`.
    pub(crate) fn host(self, host: ObjectId) -> MoveRequest {
        MoveRequest {
            host: Some(host),
            ..self
        }
    }

    /// CR 707.5, CR 614.1c: enters as a copy; the copy effect is added
    /// before the other entering replacements are judged (CR 614.12).
    pub(crate) fn copy(self, values: CopyValues) -> MoveRequest {
        MoveRequest {
            copy: Some(values),
            ..self
        }
    }

    /// CR 614.1c, CR 110.5b: it enters tapped, as the move says (decided 11
    /// of plan E4f).
    pub(crate) fn tapped(self) -> MoveRequest {
        MoveRequest {
            tapped: true,
            ..self
        }
    }

    pub(crate) fn place(self, place: Place) -> MoveRequest {
        MoveRequest { place, ..self }
    }

    pub(crate) fn controller(self, p: PlayerId) -> MoveRequest {
        MoveRequest {
            controller: Some(p),
            ..self
        }
    }

    pub(crate) fn cause(self, cause: MoveCause) -> MoveRequest {
        MoveRequest { cause, ..self }
    }
}

/// Who knows a newly created object: everybody in a public zone (CR 400.2),
/// nobody in a library (CR 401.2), its owner in a hand.
fn created_knowledge(zone: ZoneId, seats: usize) -> Knowledge {
    let identity = match zone {
        ZoneId::Library(_) => PlayerSet::empty(),
        ZoneId::Hand(owner) => PlayerSet::empty().with(owner),
        _ => PlayerSet::all(seats),
    };
    Knowledge {
        identity,
        position: PlayerSet::empty(),
    }
}

/// Who knows what a moved object is and where it is (CR 400.2, CR 401.2);
/// `was_face_down` if it was face down in exile, `face_down` if it goes to
/// exile face down (CR 406.3).
fn moved_knowledge(
    old: Knowledge,
    from: ZoneId,
    to: ZoneId,
    seats: usize,
    was_face_down: bool,
    face_down: bool,
) -> Knowledge {
    // CR 406.3: a card exiled face down is known to nobody; where it is, is
    // public (CR 400.2).
    if face_down {
        return Knowledge {
            identity: PlayerSet::empty(),
            position: PlayerSet::empty(),
        };
    }
    // Public zones show their contents to everybody: playing a land
    // (CR 305.1), discarding (CR 701.9a), and so on. A card face down in
    // exile showed nothing (CR 406.3), so into a hidden zone it goes as
    // from one.
    if (from.is_public() && !was_face_down) || to.is_public() {
        return Knowledge {
            identity: PlayerSet::all(seats),
            position: if matches!(to, ZoneId::Library(_)) {
                PlayerSet::all(seats)
            } else {
                PlayerSet::empty()
            },
        };
    }
    // Private to private: those who knew the card still do; a hand's owner
    // sees what is in it (CR 121.1).
    let identity = match to {
        ZoneId::Hand(owner) => old.identity.with(owner),
        _ => old.identity,
    };
    // A card put into a library (CR 103.5, bottom of the library) stays
    // known, in place, to those who know what it is.
    let position = if matches!(to, ZoneId::Library(_)) {
        identity
    } else {
        PlayerSet::empty()
    };
    Knowledge { identity, position }
}

impl Game {
    /// How a card comes into being: the libraries at setup (CR 103.3). (A
    /// token comes through `create_tokens`, CR 111.2; a copy of a spell
    /// through `create_spell_copy`, CR 707.10.) It enters `zone` under its
    /// owner's control with the next timestamp (CR 613.7d), known as
    /// [`created_knowledge`] says. An object created on the stack needs its
    /// stack item, which only `create_spell_copy` gives it (Q55): asking for
    /// one here is a bug.
    pub(crate) fn create_object(
        &mut self,
        card: DefId,
        owner: PlayerId,
        zone: ZoneId,
        place: Place,
    ) -> ObjectId {
        self.create_object_with(card, owner, owner, zone, place, None)
            .unwrap_or_else(|| panic!("an object created on the stack needs its stack item"))
    }

    /// The one way an object is made but a token or a move (a copy of a spell
    /// or card is made here too, CR 707.10, CR 707.12): in `zone` under
    /// `controller`'s control. On the stack it is made with its item `cast`,
    /// pushed in the same step (Q55, CR 405.1); anywhere else `cast` must be
    /// `None`. A stack object with no item, or an item for another zone, is
    /// refused (`None`, nothing created).
    ///
    /// Nothing is logged, triggered or replaced: setup puts the cards into
    /// the libraries before the game starts (CR 103.3), and nothing enters
    /// the battlefield. (Tests that create a card elsewhere build a state
    /// this way, unseen by replacement effects.)
    pub(crate) fn create_object_with(
        &mut self,
        card: DefId,
        owner: PlayerId,
        controller: PlayerId,
        zone: ZoneId,
        place: Place,
        cast: Option<CastInfo>,
    ) -> Option<ObjectId> {
        if (zone == ZoneId::Stack) != cast.is_some() {
            return None;
        }
        let knowledge = created_knowledge(zone, self.state().player_count());
        let id = self.state_mut().attach(
            Pipeline(()),
            card,
            owner,
            controller,
            knowledge,
            zone,
            place,
        );
        if let Some(cast) = cast {
            let item = StackItem::new(id, controller, cast);
            self.state_mut().push_stack_item(Pipeline(()), item);
        }
        Some(id)
    }

    /// CR 707.10: a copy of the spell `of`, which is on the stack: a new
    /// object of the same definition, owned and controlled by `controller`,
    /// on top of the stack with every choice the spell was cast with (its
    /// targets, modes, X, cost, kicker, how its symbols were paid; CR
    /// 707.2). It was not cast. It is marked as a copy of a spell, which
    /// ceases to exist off the stack (CR 704.5e). `None` if `of` is no spell
    /// on the stack.
    pub(crate) fn create_spell_copy(
        &mut self,
        of: ObjectId,
        controller: PlayerId,
    ) -> Option<ObjectId> {
        let card = self.state().object(of)?.card();
        let cast = self
            .state()
            .stack()
            .iter()
            .rev()
            .find(|i| i.is_spell() && i.object() == of)?
            .cast()
            .clone();
        let id = self.create_object_with(
            card,
            controller,
            controller,
            ZoneId::Stack,
            Place::Top,
            Some(cast),
        )?;
        self.mark_copy(id);
        Some(id)
    }

    /// Marks `id`, newly made or moved, as a copy of a spell or card (CR
    /// 707.10, CR 707.12). Off the stack and the battlefield it ceases to
    /// exist at the next check of state-based actions (CR 704.5e), found as
    /// a token is.
    pub(crate) fn mark_copy(&mut self, id: ObjectId) {
        self.state_mut().set_copy(Pipeline(()), id);
        let zone = self.state().zone_of(id);
        if !matches!(zone, Some(ZoneId::Stack | ZoneId::Battlefield)) {
            self.runtime_mut().caches_mut().copy_left(id);
        }
    }

    /// K8: `n` tokens of `def` for `p` (CR 111.2); none for a player who left
    /// (CR 800.4d).
    pub(crate) fn create_tokens(
        &mut self,
        def: DefId,
        p: PlayerId,
        n: u32,
    ) -> SmallVec<[ObjectId; 2]> {
        (0..n)
            .filter_map(|_| self.create_token(def, p, None))
            .collect()
    }

    /// One token of `def` for `p` (CR 111.2), none for a player who left
    /// (CR 800.4d). A token that is a copy (CR 707.2) takes the copy effect
    /// `copy` as it is created, before it enters: what it is, is judged
    /// after the layers (CR 614.12), and what triggers on it enters sees
    /// the copied abilities (plan E4d, decided 11).
    pub(crate) fn create_token(
        &mut self,
        def: DefId,
        p: PlayerId,
        copy: Option<CopyValues>,
    ) -> Option<ObjectId> {
        if !self.in_game(p) {
            return None;
        }
        let knowledge = created_knowledge(ZoneId::Battlefield, self.state().player_count());
        // CR 111.2: its owner and controller are the player who creates
        // it, and it enters the battlefield (with no zone change, so
        // `TokenCreated` is logged, not `ZoneChange`).
        let id = self.state_mut().attach(
            Pipeline(()),
            def,
            p,
            p,
            knowledge,
            ZoneId::Battlefield,
            Place::Top,
        );
        if let Some(cv) = copy {
            self.state_mut().add_effect(
                smallvec::smallvec![id],
                LayerEffect::Copy(cv),
                Duration::Permanent,
            );
        }
        // Decided 6: as it enters, "[objects] enter tapped" applies to
        // it (CR 614.1d, CR 614.12; the old engine's tokens enter
        // untapped, KD-11), judged on what the layers made of it, so a copy
        // takes the "enters tapped" it copies. A token's definition has no
        // other replacement effect of its own: no counters, no "instead";
        // those of a copied definition are not applied either (N14).
        self.enter_tapped(id, false);
        self.log(Event::TokenCreated {
            player: p,
            object: id,
            card: def,
        });
        Some(id)
    }

    /// CR 800.4a: an object leaves the game with its owner. It goes to no
    /// zone; it is removed. Returns the zone it was in.
    pub(crate) fn remove_object(&mut self, id: ObjectId) -> Option<ZoneId> {
        let (_, from) = self.state_mut().detach(Pipeline(()), id)?;
        Some(from)
    }

    /// CR 800.4a: removes every object `p` owns, wherever it is, in arena order.
    pub(crate) fn remove_objects_owned_by(&mut self, p: PlayerId) {
        let owned: Vec<ObjectId> = self
            .state()
            .objects()
            .filter(|(_, o)| o.owner() == p)
            .map(|(id, _)| id)
            .collect();
        for id in owned {
            // CR 903.3: the table keeps the entry, its commander damage too.
            if let Some(from) = self.remove_object(id) {
                self.state_mut().commanders_mut().moved(id, None, from);
            }
        }
    }

    /// The only way an object changes zone (CR 400.7: it becomes a new
    /// object, so a new id comes back); a card sent to the library it is in
    /// only takes its new place there (H9). Entering the battlefield or the
    /// stack, it is controlled by `controller` (else its owner); entering the
    /// stack it gets its stack item, which only `MoveCause::Cast` may do
    /// (CR 601.2a). [`MoveOutcome::Gone`] if the object is gone,
    /// [`MoveOutcome::Refused`] if the request is not a move the rules make:
    /// a move to the stack that is not a cast, or a cast that does not go to
    /// the top of the stack under its caster's control (CR 601.2a). No
    /// replacement effect has applied to it yet: see
    /// [`Game::move_object_with`].
    pub(crate) fn move_object(&mut self, req: MoveRequest) -> MoveOutcome {
        self.move_object_with(req, &[])
    }

    /// [`Game::move_object`] for a move that replacement effects in
    /// `applied` have already applied to (CR 614.5): an effect's moves carry
    /// its context's (decided 8). Entering the battlefield takes the steps
    /// of decided 6 in order:
    ///
    /// 1. the object's own "instead", unless applied, replaces the move
    ///    ([`MoveOutcome::Replaced`]; CR 614.1a, CR 614.6);
    /// 2. the object moves, under the control it enters under, and takes
    ///    the copy effect of `req.copy` (CR 707.5), so what follows judges
    ///    the copy (CR 614.12);
    /// 3. it enters tapped, if the move or a replacement says so
    ///    (CR 614.1c, CR 614.1d);
    /// 4. it enters with its counters, X being `req.x` (CR 614.1c,
    ///    CR 107.3m);
    /// 5. the zone change is logged, and abilities trigger on it.
    pub(crate) fn move_object_with(
        &mut self,
        req: MoveRequest,
        applied: &[ReplacementRef],
    ) -> MoveOutcome {
        let MoveRequest {
            object: id,
            to,
            place,
            controller,
            cause,
            x,
            face_down,
            host,
            copy: values,
            tapped,
        } = req;
        // CR 406.3: only a card put into exile can be face down.
        let face_down = face_down && to == ZoneId::Exile;
        let seats = self.state().player_count();
        let Some(old) = self.state().object(id) else {
            return MoveOutcome::Gone;
        };
        let (card, owner, old_knowledge) = (old.card(), old.owner(), old.knowledge());
        let old_controller = old.controller();
        let was_face_down = old.face().face_down;
        let copy = old.is_copy();
        // CR 702.26b: a phased-out permanent can't be affected by anything
        // that doesn't name phased-out permanents.
        if self.state().zone_of(id) == Some(ZoneId::Battlefield) && !self.on_battlefield(id) {
            return MoveOutcome::Gone;
        }
        let token = self.is_token_card(card);
        // CR 111.8: a token that has left the battlefield stays where it is
        // until it ceases to exist (CR 704.5d).
        if token && self.state().zone_of(id) != Some(ZoneId::Battlefield) {
            return MoveOutcome::Refused;
        }
        // CR 303.4f, CR 303.4g (plan E4d, decided 10): an Aura enters
        // attached to what its spell targeted, or to the host an effect
        // chose (`effect/pick.rs`). One put onto the battlefield with no
        // host stays where it is.
        if to == ZoneId::Battlefield
            && host.is_none()
            && self
                .pool()
                .get(card)
                .faces()
                .get(usize::from(old.face().face))
                .is_some_and(|f| f.enchant().is_some())
        {
            return MoveOutcome::Refused;
        }
        // CR 903.9b: its owner may have chosen the command zone instead of
        // their hand or library; the answer is used up here. A commander
        // that goes there unasked is counted (decided 11 of plan E4g).
        let to = match to {
            ZoneId::Hand(p) | ZoneId::Library(p)
                if p == owner && !self.state().commanders().is_empty() =>
            {
                let from = self.state().zone_of(id);
                let commanders = self.state_mut().commanders_mut();
                if from.is_some_and(|z| commanders.choice_needed(id, z, to, owner)) {
                    commanders.note_unasked();
                    to
                } else if commanders.take_answer(id) == Some(true) {
                    ZoneId::Command
                } else {
                    to
                }
            }
            to => to,
        };
        let new_controller = match to {
            ZoneId::Battlefield | ZoneId::Stack => controller.unwrap_or(owner),
            // A commander put into the command zone keeps its controller, as
            // the old engine's (plan E4f, S5); only what is shown sees it.
            ZoneId::Command => old_controller,
            _ => owner,
        };
        let cast_face = match cause {
            MoveCause::Cast { caster, face }
                if to == ZoneId::Stack && place == Place::Top && new_controller == caster =>
            {
                Some(face)
            }
            MoveCause::Rule if to != ZoneId::Stack => None,
            _ => return MoveOutcome::Refused,
        };
        // H9: a card put on top or bottom of the library it is in only takes
        // its new place. It doesn't move from one zone to another, so it
        // stays the same object (CR 400.7), and no zone change is logged.
        if matches!(to, ZoneId::Library(_)) && self.state().zone_of(id) == Some(to) {
            self.state_mut().reorder(Pipeline(()), id, place);
            return MoveOutcome::Moved(id);
        }
        // Decided 6 (1), CR 614.1a: the object's own "instead" replaces the
        // move; it stays where it is, a spell with its stack item (M3).
        if to == ZoneId::Battlefield && self.replace_entering(id, new_controller, applied, tapped) {
            return MoveOutcome::Replaced;
        }
        // CR 603.10a: what a permanent last was on the battlefield, for the
        // abilities that look back as it leaves (decided 6).
        let left = if self.state().zone_of(id) == Some(ZoneId::Battlefield) {
            self.known_of(id)
        } else {
            None
        };
        let Some((_, from)) = self.state_mut().detach(Pipeline(()), id) else {
            return MoveOutcome::Gone;
        };
        let knowledge = moved_knowledge(old_knowledge, from, to, seats, was_face_down, face_down);
        let new = self.state_mut().attach(
            Pipeline(()),
            card,
            owner,
            new_controller,
            knowledge,
            to,
            place,
        );
        // CR 903.3: a commander stays one as its card moves.
        self.state_mut().commanders_mut().moved(id, Some(new), to);
        if face_down {
            self.state_mut().set_face_down(new, true);
        }
        if let Some(face) = cast_face {
            // CR 601.2a: the spell's controller is its caster.
            let item = StackItem::new(new, new_controller, CastInfo::new(from, face));
            self.state_mut().push_stack_item(Pipeline(()), item);
        }
        // A copy stays one as it moves (CR 707.10, CR 707.12).
        if copy {
            self.mark_copy(new);
        }
        // CR 608.2h, CR 113.7a: its abilities keep what it last was.
        if let Some(left) = left {
            self.state_mut().remember_source(id, left);
        }
        // K9: the next check of state-based actions finds it here and it
        // ceases to exist (CR 704.5d), without a scan of every object.
        if token && from == ZoneId::Battlefield && to != ZoneId::Battlefield {
            self.runtime_mut().caches_mut().token_left(new);
        }
        if to == ZoneId::Battlefield {
            // CR 707.5, CR 616.1c: the copy effect comes first.
            if let Some(cv) = values {
                self.state_mut().add_effect(
                    smallvec::smallvec![new],
                    LayerEffect::Copy(cv),
                    Duration::Permanent,
                );
            }
            // Decided 6 (3), (4): how it enters (CR 614.12).
            self.enter_tapped(new, tapped);
            self.enter_with_counters(new, x);
        }
        let moved = Event::ZoneChange {
            card,
            owner,
            from,
            to,
            old: id,
            new,
        };
        match left {
            Some(left) => self.log_left(moved, left),
            None => self.log(moved),
        }
        // CR 303.4f, CR 701.3a: the Aura is attached after it enters, so what
        // triggers on its entering was judged before (N11).
        if let (ZoneId::Battlefield, Some(host)) = (to, host) {
            self.attach(new, host);
        }
        MoveOutcome::Moved(new)
    }

    /// CR 903.9b: the question to ask before `id` moves to `to`: it is a
    /// commander on its way into its owner's hand or library, and its owner
    /// has not answered yet.
    pub(crate) fn commander_question(
        &self,
        id: ObjectId,
        to: ZoneId,
    ) -> Option<(PlayerId, DecisionKind)> {
        if self.state().commanders().is_empty() {
            return None;
        }
        let owner = self.state().object(id)?.owner();
        let from = self.state().zone_of(id)?;
        self.state()
            .commanders()
            .choice_needed(id, from, to, owner)
            .then_some((owner, DecisionKind::CommanderZone { commander: id, to }))
    }

    /// Whether `card` is a token's definition (CR 111.1).
    pub(crate) fn is_token_card(&self, card: DefId) -> bool {
        self.pool().find(card).is_some_and(CardDef::is_token)
    }

    /// CR 121.1: the top card of the library goes to the end of the hand.
    /// CR 121.4: drawing from an empty library flags the player (checked as
    /// a state-based action, CR 704.5b). L2: the first card the active
    /// player draws in their draw step is marked as such: the one of the
    /// turn-based action (CR 504.1), or, when that draw was skipped (CR
    /// 103.8a), the first other one, as in the old engine. Only a card
    /// drawn uses the mark up (M7). A draw a draw replacement effect
    /// changed (Thief's way) never comes here (CR 614.6), so it neither uses
    /// the mark nor flags the player. CR 903.9b is applied inside the move,
    /// so a draw it sends to the command zone does come here: it logs
    /// [`Event::Drew`] and uses the mark, as in the old engine, though no
    /// card was drawn (CR 121.1, CR 614.6; Q55). A card drawn, the command
    /// zone's too, counts in the turn's record before `Drew` is logged, so a
    /// trigger on the second card each turn sees it; a replaced draw and one
    /// from an empty library do not (decided 13 of plan E4h, S11).
    pub(crate) fn draw(&mut self, p: PlayerId) -> Option<ObjectId> {
        let Some(&top) = self.state().zone(ZoneId::Library(p)).last() else {
            self.state_mut().player_mut(p).flag_empty_draw();
            return None;
        };
        let first_in_draw_step = self.state_mut().turn_mut().first_draw_in_draw_step(p);
        let new = self
            .move_object(MoveRequest::new(top, ZoneId::Hand(p)))
            .moved()?;
        self.state_mut().turn_mut().count_draw(p);
        self.log(Event::Drew {
            player: p,
            object: new,
            first_in_draw_step,
        });
        Some(new)
    }

    /// CR 701.24a: random order; nobody knows what any card is afterwards.
    pub(crate) fn shuffle_library(&mut self, p: PlayerId) {
        self.state_mut().shuffle_library(p);
        self.log(Event::Shuffled { player: p });
    }

    /// Records an event when logging is on, once the triggered abilities it
    /// triggers are found: so their `Triggered` events come before it
    /// (decided 6, L2). An event triggers abilities whether or not it is
    /// logged (CR 603.2).
    pub(crate) fn log(&mut self, e: Event) {
        self.detect_triggers(&e, None);
        self.runtime_mut().emit(e);
    }

    /// [`Game::log`] for a zone change from the battlefield, or for a
    /// permanent tapped for mana that its cost took away: `left` is what the
    /// object last was there, which the abilities that look back see
    /// (CR 603.10a), and a trigger on tapping for mana judges (CR 113.7a,
    /// CR 608.2h).
    pub(crate) fn log_left(&mut self, e: Event, left: Known) {
        self.detect_triggers(&e, Some(left));
        self.runtime_mut().emit(e);
    }

    /// CR 603.10a, L3: the permanents of `ids` on the battlefield begin to
    /// leave it together (a check of state-based actions, or an effect that
    /// destroys or sacrifices several): until [`Game::end_leaving`], a dies
    /// ability of one that has gone still sees the others leave after it.
    /// Only a dies ability looks back, so a game whose cards have none
    /// keeps no group.
    pub(crate) fn begin_leaving(&mut self, ids: &[ObjectId]) {
        if !self
            .runtime()
            .cards()
            .trigger_kinds()
            .has(TriggerKinds::DIES)
        {
            return;
        }
        let group: Vec<(ObjectId, Known)> = ids
            .iter()
            .filter(|id| self.state().zone_of(**id) == Some(ZoneId::Battlefield))
            .filter_map(|id| Some((*id, self.known_of(*id)?)))
            .collect();
        self.runtime_mut().set_leaving(group);
    }

    /// The group that began with [`Game::begin_leaving`] has left.
    pub(crate) fn end_leaving(&mut self) {
        self.runtime_mut().clear_leaving();
    }

    /// Test only: an object with any knowledge, to build broken states.
    #[cfg(test)]
    pub(crate) fn create_object_known_by(
        &mut self,
        card: DefId,
        owner: PlayerId,
        knowledge: Knowledge,
        zone: ZoneId,
    ) -> ObjectId {
        self.state_mut().attach(
            Pipeline(()),
            card,
            owner,
            owner,
            knowledge,
            zone,
            Place::Top,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{GameObject, PlayerState};
    use crate::testing::{BOLT, MURDER, WALL, lands, main_phase, mixed, put, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn two_player_game() -> Game {
        Game::setup(lands(), &setup(vec![mixed(12), mixed(12)], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn knowledge(g: &Game, id: ObjectId) -> Knowledge {
        g.state()
            .object(id)
            .map(GameObject::knowledge)
            .unwrap_or_default()
    }

    fn drawn(g: &mut Game) -> ObjectId {
        g.draw(P1).unwrap_or_else(|| panic!("no card"))
    }

    #[test] // CR 406.3, CR 400.7
    fn a_face_down_exile_is_known_to_nobody() {
        let mut g = two_player_game();
        let top = *g
            .state()
            .zone(ZoneId::Library(P1))
            .last()
            .unwrap_or_else(|| panic!("empty"));
        let exiled = g
            .move_object(MoveRequest::new(top, ZoneId::Exile).face_down())
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let face = g.state().object(exiled).map(GameObject::face);
        assert_eq!(face.map(|f| f.face_down), Some(true));
        assert_eq!(knowledge(&g, exiled).identity, PlayerSet::empty());
        // CR 400.7: it leaves exile as a new object, face up, known to all.
        let dead = g
            .move_object(MoveRequest::new(exiled, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let face = g.state().object(dead).map(GameObject::face);
        assert_eq!(face.map(|f| f.face_down), Some(false));
        assert_eq!(knowledge(&g, dead).identity, PlayerSet::all(2));
    }

    #[test] // CR 121.1, CR 400.7
    fn draw_moves_the_top_card_and_tells_only_its_owner() {
        let mut g = two_player_game();
        let top = *g
            .state()
            .zone(ZoneId::Library(P1))
            .last()
            .unwrap_or_else(|| panic!("empty"));
        let card = g.state().object(top).map(GameObject::card);
        let new = g.draw(P1).unwrap_or_else(|| panic!("no card"));
        assert_ne!(new, top);
        assert!(g.state().object(top).is_none());
        assert_eq!(g.state().zone_of(new), Some(ZoneId::Hand(P1)));
        assert_eq!(g.state().object(new).map(GameObject::card), card);
        assert_eq!(
            knowledge(&g, new),
            Knowledge {
                identity: PlayerSet::empty().with(P1),
                position: PlayerSet::empty()
            }
        );
        assert!(g.events().contains(&Event::Drew {
            player: P1,
            object: new,
            first_in_draw_step: false,
        }));
    }

    #[test] // CR 121.4
    fn drawing_from_an_empty_library_flags_the_player() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(1), mixed(1)], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(g.draw(P1).is_some());
        let flagged = |g: &Game| {
            g.state()
                .player(P1)
                .is_some_and(PlayerState::drew_from_empty)
        };
        assert!(!flagged(&g));
        assert!(g.draw(P1).is_none());
        assert!(flagged(&g));
        assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), 1);
    }

    #[test] // CR 305.1, CR 701.9a
    fn public_moves_tell_everyone() {
        let mut g = two_player_game();
        let (a, b) = (drawn(&mut g), drawn(&mut g));
        let on_bf = g
            .move_object(MoveRequest::new(a, ZoneId::Battlefield).controller(P1))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let o = g.state().object(on_bf).unwrap_or_else(|| panic!("gone"));
        assert_eq!(o.knowledge().identity, PlayerSet::all(2));
        assert_eq!(o.controller(), P1);
        assert!(!o.tapped());
        let in_gy = g
            .move_object(MoveRequest::new(b, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(
            knowledge(&g, in_gy),
            Knowledge {
                identity: PlayerSet::all(2),
                position: PlayerSet::empty()
            }
        );
    }

    #[test] // CR 103.5
    fn a_card_put_on_the_bottom_is_known_to_those_who_knew_it() {
        let mut g = two_player_game();
        let a = drawn(&mut g);
        let back = g
            .move_object(MoveRequest::new(a, ZoneId::Library(P1)).place(Place::Bottom))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(g.state().zone(ZoneId::Library(P1))[0], back);
        let only_p1 = PlayerSet::empty().with(P1);
        assert_eq!(
            knowledge(&g, back),
            Knowledge {
                identity: only_p1,
                position: only_p1
            }
        );
    }

    #[test] // H9, CR 400.7
    fn a_card_put_into_the_library_it_is_in_only_takes_its_new_place() {
        let mut g = two_player_game();
        let library = |g: &Game| g.state().zone(ZoneId::Library(P1)).to_vec();
        let before = library(&g);
        let (bottom, top) = (before[0], before[before.len() - 1]);
        let logged = g.events().len();
        let to_library = MoveRequest::new(bottom, ZoneId::Library(P1));
        // The same object, on top, with no zone change logged.
        assert_eq!(g.move_object(to_library), MoveOutcome::Moved(bottom));
        let after = library(&g);
        assert_eq!(
            (after.len(), after[after.len() - 1]),
            (before.len(), bottom)
        );
        assert_eq!(&after[..after.len() - 1], &before[1..]);
        assert_eq!(
            g.move_object(MoveRequest::new(top, ZoneId::Library(P1)).place(Place::Bottom)),
            MoveOutcome::Moved(top)
        );
        assert_eq!(library(&g)[0], top);
        assert_eq!(g.events().len(), logged);
        // From another zone it is a zone change, to the place asked.
        let a = drawn(&mut g);
        let back = g
            .move_object(MoveRequest::new(a, ZoneId::Library(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_ne!(back, a);
        assert_eq!(library(&g).last(), Some(&back));
        assert!(matches!(
            g.events().last(),
            Some(Event::ZoneChange {
                from: ZoneId::Hand(P1),
                to: ZoneId::Library(P1),
                ..
            })
        ));
    }

    #[test] // CR 701.24a
    fn shuffling_forgets_identity_and_position() {
        let mut g = two_player_game();
        let a = drawn(&mut g);
        g.move_object(MoveRequest::new(a, ZoneId::Library(P1)).place(Place::Bottom));
        let before = g.state_mut().procedure_mut().rng_mut().draws();
        g.shuffle_library(P1);
        let lib = g.state().zone(ZoneId::Library(P1)).to_vec();
        assert_eq!(lib.len(), 12);
        assert!(
            lib.iter()
                .all(|id| knowledge(&g, *id) == Knowledge::default())
        );
        assert!(g.state_mut().procedure_mut().rng_mut().draws() >= before + 11);
        assert!(g.events().contains(&Event::Shuffled { player: P1 }));
    }

    #[test] // CR 601.2a, CR 405.1, CR 400.7
    fn a_cast_move_makes_a_stack_item_and_leaving_the_stack_forgets_it() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let spell = g
            .move_object(MoveRequest::new(bolt, ZoneId::Stack).controller(P1).cause(
                MoveCause::Cast {
                    caster: P1,
                    face: 0,
                },
            ))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let item = &g.state().stack()[0];
        assert_eq!(
            (item.object(), item.controller(), item.cast().from()),
            (spell, P1, ZoneId::Hand(P1))
        );
        g.move_object(MoveRequest::new(spell, ZoneId::Graveyard(P1)));
        assert!(g.state().stack().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 601.2a
    fn only_a_cast_puts_an_object_on_the_stack_under_its_casters_control() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let cast_by = |caster| MoveCause::Cast { caster, face: 0 };
        let refused = [
            MoveRequest::new(bolt, ZoneId::Stack),
            MoveRequest::new(bolt, ZoneId::Stack).cause(cast_by(P2)),
            MoveRequest::new(bolt, ZoneId::Stack)
                .place(Place::Bottom)
                .cause(cast_by(P1)),
            MoveRequest::new(bolt, ZoneId::Graveyard(P1)).cause(cast_by(P1)),
        ];
        for req in refused {
            assert_eq!(g.move_object(req.clone()), MoveOutcome::Refused, "{req:?}");
        }
        assert_eq!(g.state().zone_of(bolt), Some(ZoneId::Hand(P1)));
        assert!(g.state().stack().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 120.3e, CR 400.7, CR 514.2
    fn damage_stays_on_the_object_until_it_moves_or_wears_off() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let w = put(&mut g, WALL, P2, ZoneId::Battlefield);
        g.state_mut().add_damage(w, 3);
        assert_eq!(g.state().object(w).map(GameObject::damage), Some(3));
        g.state_mut().clear_damage();
        assert_eq!(g.state().object(w).map(GameObject::damage), Some(0));
        g.state_mut().add_damage(w, 1);
        let moved = g
            .move_object(MoveRequest::new(w, ZoneId::Hand(P2)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(g.state().object(moved).map(GameObject::damage), Some(0));
    }

    #[test] // CR 613.7d
    fn each_move_takes_a_later_timestamp() {
        let mut g = two_player_game();
        let a = drawn(&mut g);
        let t1 = g.state().object(a).map(GameObject::timestamp).unwrap_or(0);
        let b = g
            .move_object(MoveRequest::new(a, ZoneId::Battlefield))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let t2 = g.state().object(b).map(GameObject::timestamp).unwrap_or(0);
        let c = g
            .move_object(MoveRequest::new(b, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let t3 = g.state().object(c).map(GameObject::timestamp).unwrap_or(0);
        assert!(t1 < t2 && t2 < t3);
    }

    #[test] // CR 800.4a, CR 800.4d
    fn a_player_leaving_takes_their_tokens() {
        use crate::testing::{def_a, e4a, main_phase_in};
        let treasure = def_a("Treasure");
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Treasure Maker"); 20]);
        assert_eq!(g.create_tokens(treasure, P2, 2).len(), 2);
        assert_eq!(g.create_tokens(treasure, P1, 1).len(), 1);
        g.ask_again();
        assert!(g.concede(P2));
        let on_field = |g: &Game, p: PlayerId| {
            g.state()
                .zone(ZoneId::Battlefield)
                .iter()
                .filter(|id| g.state().object(**id).is_some_and(|o| o.owner() == p))
                .count()
        };
        assert_eq!((on_field(&g, P2), on_field(&g, P1)), (0, 1));
        // Nothing is created for a player who left (CR 800.4d).
        assert!(g.create_tokens(treasure, P2, 1).is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 400.7, CR 601.2a (ledger R4)
    fn move_outcomes_tell_gone_from_refused() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        // A move the rules don't make leaves the object where it is.
        assert_eq!(
            g.move_object(MoveRequest::new(bolt, ZoneId::Stack).controller(P1)),
            MoveOutcome::Refused
        );
        assert_eq!(g.state().zone_of(bolt), Some(ZoneId::Hand(P1)));
        // An ordinary move gives the new object (CR 400.7).
        let MoveOutcome::Moved(new) = g.move_object(MoveRequest::new(bolt, ZoneId::Graveyard(P1)))
        else {
            panic!("the move was not made");
        };
        assert_ne!(new, bolt);
        assert_eq!(g.state().zone_of(new), Some(ZoneId::Graveyard(P1)));
        assert_eq!(
            g.move_object(MoveRequest::new(new, ZoneId::Hand(P1)))
                .moved(),
            g.state().zone(ZoneId::Hand(P1)).last().copied()
        );
        // The old object is gone: asking to move it again moves nothing.
        assert_eq!(
            g.move_object(MoveRequest::new(bolt, ZoneId::Hand(P1))),
            MoveOutcome::Gone
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 406.3: leaving exile face down tells nobody what the card is
    fn a_face_down_card_moving_to_a_hand_stays_hidden() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let top = *g
            .state()
            .zone(ZoneId::Library(P1))
            .last()
            .unwrap_or_else(|| panic!("empty"));
        let exiled = g
            .move_object(MoveRequest::new(top, ZoneId::Exile).face_down())
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let identity = |g: &Game, id| g.state().object(id).map(|o| o.knowledge().identity);
        assert_eq!(identity(&g, exiled), Some(PlayerSet::empty()));
        let held = g
            .move_object(MoveRequest::new(exiled, ZoneId::Hand(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        // Only the owner, who holds it and may look at their hand (CR 402.3).
        assert_eq!(identity(&g, held), Some(PlayerSet::empty().with(P1)));
        g.ask_again();
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
