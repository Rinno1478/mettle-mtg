//! Effects on objects (H9): damage, destroying, exiling, moving,
//! sacrificing, amassing, countering, untapping, and winning and losing the
//! game, as the old engine does. What the effect knows of an object is
//! recorded before the effect moves it (CR 608.2h). Chosen objects are
//! picked (H5): exiling acts once the pick is done, moving as each one is
//! picked.

use mettle_types::CardType;
use smallvec::{SmallVec, smallvec};

use super::pick::{AfterPick, Pick, purpose_for};
use super::{EffectCtx, EffectTask, Flow, Frame};
use crate::card::effect::{CopyExcept, Dest, ObjRef, ObjSet, PlayerSel, Qty, Recipient};
use crate::card::filter::{Filter, FilterZone};
use crate::card::type_bit;
use crate::counters::CounterKind;
use crate::cr;
use crate::decision::{DecisionKind, Purpose};
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{
    Duration, GameObject, GameResult, LayerEffect, LossReason, PlayerStatus, ZoneId,
};

impl Game {
    /// G6: the source is the spell (CR 120.2).
    pub(super) fn damage_effect(&mut self, ctx: &EffectCtx, to: &Recipient, amount: &Qty) {
        let amount = self.amount(ctx, amount);
        // CR 608.2h: a source that is gone is read as it last was.
        let lki = match self.state().object(ctx.source) {
            Some(_) => None,
            None => self.known(ctx, ctx.source),
        };
        for target in self.recipients(ctx, to) {
            self.deal_damage(ctx.source, lki.as_ref(), target, amount, false);
        }
    }

    /// CR 707.5, CR 614.12a: the source, which would enter, may copy an
    /// object on the battlefield matching `of`, as the layers leave it;
    /// asked even with one candidate, not asked with none (P13).
    pub(super) fn enter_as_copy(&mut self, t: &mut EffectTask, of: &Filter, except: &CopyExcept) {
        let candidates = self
            .matching(&t.ctx, self.state().zone(ZoneId::Battlefield), of)
            .filter(|&id| id != t.ctx.source)
            .collect();
        t.frames.push(Frame::Pick(Pick {
            who: t.ctx.controller,
            purpose: Purpose::Copy,
            candidates,
            picked: SmallVec::new(),
            max: 1,
            min: 0,
            then: AfterPick::EnterAsCopy {
                except: except.clone(),
            },
        }));
    }

    /// CR 707.5, CR 616.1c: the source enters under the effect's controller,
    /// as a copy of `of` if one was chosen; its own "instead" has applied
    /// (CR 614.5). A move it replaced that was to put it there tapped still
    /// does (CR 614.1c, CR 616.1f; decided 11 of plan E4f).
    pub(super) fn entered_as_copy(
        &mut self,
        ctx: &EffectCtx,
        of: Option<ObjectId>,
        except: &CopyExcept,
    ) {
        let mut req = MoveRequest::new(ctx.source, ZoneId::Battlefield).controller(ctx.controller);
        if let Some(of) = of {
            let (card, face) = (ctx.ability.card, ctx.ability.face);
            req = req.copy(self.copy_values_with(of, except, card, face));
        }
        if ctx.outer_tapped {
            req = req.tapped();
        }
        self.move_object_with(req, &ctx.applied);
    }

    /// CR 701.8a: each object of the set that is on the battlefield, in the
    /// set's order (battlefield order for "all", H9). They leave together
    /// (CR 603.10a, L3; the old engine groups every set it destroys).
    pub(super) fn destroy_set(&mut self, ctx: &mut EffectCtx, set: &ObjSet) {
        let ids = self.set_now(ctx, set);
        self.begin_leaving(&ids);
        for id in ids {
            if self.state().zone_of(id) == Some(ZoneId::Battlefield) {
                self.record_known(ctx, id);
                self.destroy(id);
            }
        }
        self.end_leaving();
    }

    /// CR 702.26b: the permanents of the set phase out, in its order
    /// (battlefield order for "all"); a choice from a set does nothing, as in
    /// the old engine.
    pub(super) fn phase_out_effect(&mut self, ctx: &EffectCtx, set: &ObjSet) {
        let ids = self.set_now(ctx, set);
        self.phase_out_all(&ids);
    }

    /// CR 111.2: the tokens of `token`, as many as `count` says, for the
    /// player `controller` names; nothing if it names nobody (K8). So an
    /// attacker that left before its trigger resolved names nobody (decided
    /// 4 of plan E4h; CR 608.2h is Q55's), unless that attacker is the
    /// ability's source, whose last known information the effect has (CR
    /// 113.7a, plan E4e). With `attacking` (CR 508.4, S2), each token is
    /// created untapped (what triggers on it entering is judged then), then
    /// tapped with no event, as the old engine does (Q55); then, in the
    /// order made, each attacks.
    pub(super) fn create_token_effect(
        &mut self,
        t: &mut EffectTask,
        token: DefId,
        count: &Qty,
        controller: &PlayerSel,
        attacking: bool,
    ) {
        let n = self.amount(&t.ctx, count);
        let Some(p) = self.player_ref(&t.ctx, controller) else {
            return;
        };
        let made = self.create_tokens(token, p, n);
        if attacking {
            for &id in made.iter().rev() {
                self.state_mut().set_tapped(id, true);
                t.frames.push(Frame::EnterAttacking { creature: id });
            }
        }
    }

    /// CR 508.4: the token `creature` attacks a player: none if it has left
    /// the battlefield, if the active player doesn't control it (CR 506.3b)
    /// or if there is no combat; the one opponent of the active player
    /// still in the game unasked; else the one the active player chooses
    /// among them, in turn order (decided 4 of plan E4h, S2).
    pub(super) fn enter_attacking_step(&mut self, t: &mut EffectTask, creature: ObjectId) -> Flow {
        let active = self.state().turn().active();
        let present = self.state().zone_of(creature) == Some(ZoneId::Battlefield)
            && self
                .state()
                .object(creature)
                .is_some_and(|o| o.controller() == active);
        if !present || self.state().combat().is_none() {
            return Flow::Continue;
        }
        let players = self.defenders_of(active);
        match players[..] {
            [] => Flow::Continue,
            [only] => {
                self.enter_attacking(creature, only);
                Flow::Continue
            }
            _ => self.effect_ask(
                t,
                Frame::EnterAttacking { creature },
                active,
                DecisionKind::ChooseAttacked { creature, players },
                cr::ENTER_ATTACKING,
            ),
        }
    }

    /// CR 701.13a: chosen objects are picked and exiled once the pick is
    /// done (H5); any other set's objects that are not in exile yet go
    /// there in order. The top of a library is exiled top first (H11).
    pub(super) fn exile(
        &mut self,
        t: &mut EffectTask,
        set: &ObjSet,
        face_down: bool,
        remember: Option<u8>,
    ) {
        let after = AfterPick::Exile {
            face_down,
            remember,
        };
        if let Some(p) = self.chosen_pick(&t.ctx, set, Purpose::Exile, after) {
            t.frames.push(Frame::Pick(p));
            return;
        }
        let ids = self.set_now(&t.ctx, set);
        self.exile_all(&mut t.ctx, &ids, face_down, remember);
    }

    /// CR 701.13a: each object still somewhere but exile goes to exile, in
    /// this order (H9), face down (CR 406.3a) if `face_down`. Under
    /// `remember`, the objects newly exiled replace what was remembered,
    /// even with nothing (CR 607.2a, decided 5).
    pub(super) fn exile_all(
        &mut self,
        ctx: &mut EffectCtx,
        ids: &[ObjectId],
        face_down: bool,
        remember: Option<u8>,
    ) {
        let who = ctx.controller;
        let mut exiled = SmallVec::new();
        for &id in ids {
            if self.state().zone_of(id).is_some_and(|z| z != ZoneId::Exile) {
                exiled.extend(self.place_as(ctx, id, Dest::Exile, who, face_down));
            }
        }
        if let Some(name) = remember {
            self.remember(ctx, name, exiled);
        }
    }

    /// CR 707.12: a copy of each object of the set that still exists, under
    /// the controller of the effect; the copies made replace what this
    /// resolution remembers under `remember` (decided 6).
    pub(super) fn copy_cards(&mut self, ctx: &mut EffectCtx, set: &ObjSet, remember: u8) {
        let you = ctx.controller;
        let copies = self
            .set_now(ctx, set)
            .into_iter()
            .filter_map(|id| self.copy_card(id, you))
            .collect();
        ctx.set_remembered(remember, copies);
    }

    /// CR 608.2g, CR 118.9: the controller casts the first object of the set
    /// without paying its mana cost; nothing if it can't be cast (CR 101.3).
    /// The rest of the effect goes under the casting, and goes on after it.
    pub(super) fn cast_effect(&mut self, t: &mut EffectTask, set: &ObjSet) -> Flow {
        let Some(&card) = self.set_now(&t.ctx, set).first() else {
            return Flow::Continue;
        };
        let you = t.ctx.controller;
        if !t.frames.is_empty() {
            let rest = EffectTask {
                ctx: t.ctx.clone(),
                frames: std::mem::take(&mut t.frames),
            };
            self.push_task(Task::Effect(Box::new(rest)));
        }
        self.begin_cast_during_resolution(you, card);
        Flow::Yielded
    }

    /// H9: the objects go to `to` in order: to their owner's hand,
    /// graveyard or library (to the top without a shuffle), to exile, or
    /// onto the battlefield under the control of the player "each player"
    /// is at, else the controller (CR 110.2). Chosen objects are picked and
    /// each goes as it is picked (H5).
    pub(super) fn move_set(&mut self, t: &mut EffectTask, what: &ObjSet, to: Dest) {
        if let Some(p) = self.chosen_pick(&t.ctx, what, purpose_for(to), AfterPick::Place(to)) {
            t.frames.push(Frame::Pick(p));
            return;
        }
        let who = t.ctx.each.unwrap_or(t.ctx.controller);
        let ids = self.set_now(&t.ctx, what).into_iter().collect();
        self.place_all(t, ids, to, who);
    }

    /// H9: `who` sacrifices (CR 701.21a). Chosen permanents come from those
    /// they control matching the filter, in battlefield order, as many as
    /// asked or all there are (H5); as in the old engine, the effect's
    /// `who` chooses. Any other set: its permanents that `who` controls.
    pub(super) fn sacrifice(&mut self, t: &mut EffectTask, who: &PlayerSel, what: &ObjSet) {
        let Some(p) = self.player_ref(&t.ctx, who) else {
            return;
        };
        if let ObjSet::ChosenFrom { filter, count, .. } = what {
            let candidates = self.own_permanents(&t.ctx, p, filter);
            t.frames.push(Frame::Pick(Pick::exact(
                p,
                Purpose::Sacrifice,
                candidates,
                u32::from(*count),
                AfterPick::Sacrifice,
            )));
            return;
        }
        let ids: Vec<ObjectId> = self
            .set_now(&t.ctx, what)
            .into_iter()
            .filter(|id| {
                self.state().zone_of(*id) == Some(ZoneId::Battlefield)
                    && self
                        .state()
                        .object(*id)
                        .is_some_and(|o| o.controller() == p)
            })
            .collect();
        self.sacrifice_all(&mut t.ctx, &ids);
    }

    /// CR 701.21a: each permanent still on the battlefield goes to its
    /// owner's graveyard, in this order, with `Sacrificed` before its move
    /// (H9). They leave together (CR 603.10a, L3).
    pub(super) fn sacrifice_all(&mut self, ctx: &mut EffectCtx, ids: &[ObjectId]) {
        self.begin_leaving(ids);
        for &id in ids {
            if self.state().zone_of(id) != Some(ZoneId::Battlefield) {
                continue;
            }
            let Some(owner) = self.state().object(id).map(GameObject::owner) else {
                continue;
            };
            self.log(Event::Sacrificed { object: id });
            self.record_known(ctx, id);
            let to = ZoneId::Graveyard(owner);
            if let Some(new) = self
                .move_object_with(MoveRequest::new(id, to), &ctx.applied)
                .moved()
            {
                ctx.follow_source(id, new, to);
            }
        }
        self.end_leaving();
    }

    /// H7: whether `who` can sacrifice `what` for an "if they do" action
    /// (CR 118.12): that many chosen permanents of theirs, or any object of
    /// another set.
    pub(super) fn can_sacrifice(&self, ctx: &EffectCtx, who: PlayerId, what: &ObjSet) -> bool {
        match what {
            ObjSet::ChosenFrom { filter, count, .. } => {
                self.own_permanents(ctx, who, filter).len() >= usize::from(*count)
            }
            _ => !self.set_now(ctx, what).is_empty(),
        }
    }

    /// CR 701.47a, L10: amass [subtype] `count`, as the old engine does
    /// (`effects.rs` 3553-3583). The controller puts that many +1/+1
    /// counters on an Army creature they control. With none, they first
    /// create the 0/0 black [subtype] Army token; with several, they choose
    /// one (`Purpose::PutCounters`). An Army without the subtype becomes
    /// that subtype too (`amass_onto`).
    pub(super) fn amass(&mut self, t: &mut EffectTask, subtype: u32, count: &Qty) {
        let Some((army, token)) = self.pool().army(subtype) else {
            return;
        };
        let who = t.ctx.controller;
        let n = self.amount(&t.ctx, count);
        let armies = Filter {
            types: type_bit(CardType::Creature),
            subtypes: smallvec![army],
            ..Filter::default()
        };
        let mut candidates = self.own_permanents(&t.ctx, who, &armies);
        if candidates.is_empty() {
            self.create_tokens(token, who, 1);
            candidates = self.own_permanents(&t.ctx, who, &armies);
        }
        match candidates.as_slice() {
            [] => {}
            [one] => self.amass_onto(*one, n, subtype),
            _ => t.frames.push(Frame::Pick(Pick::exact(
                who,
                Purpose::PutCounters,
                candidates,
                1,
                AfterPick::Amass { count: n, subtype },
            ))),
        }
    }

    /// CR 701.47a: `n` +1/+1 counters on the Army, and if it isn't the
    /// subtype it becomes that subtype in addition (layer 4, for as long as
    /// it exists; N9).
    pub(super) fn amass_onto(&mut self, army: ObjectId, n: u32, subtype: u32) {
        self.put_counters(army, CounterKind::PLUS_ONE, n);
        let has = self
            .chars(army)
            .is_some_and(|c| c.subtypes().contains(&subtype));
        if !has && self.state().zone_of(army) == Some(ZoneId::Battlefield) {
            self.state_mut().add_effect(
                SmallVec::from_elem(army, 1),
                LayerEffect::AddSubtype(subtype),
                Duration::Permanent,
            );
        }
    }

    /// CR 701.6a: each spell of the set still on the stack is countered: it
    /// goes to its owner's graveyard, with `Countered` first (H9). "That
    /// spell or ability" a trigger saw, when it is an ability (ward's, L10),
    /// is countered by removing it from the stack: the topmost item of that
    /// source and ability (the old engine's `counter_ability`). A spell that
    /// can't be countered (CR 113.6g) is left alone, with no event.
    pub(super) fn counter(&mut self, ctx: &mut EffectCtx, set: &ObjSet) {
        if let (ObjSet::One(ObjRef::Triggering), Some(info)) = (set, ctx.trigger.as_deref())
            && let (Some(source), Some(ability)) = (info.object, info.ability)
        {
            if self
                .state_mut()
                .remove_ability_item(source, ability)
                .is_some()
            {
                self.log(Event::Countered { object: source });
            }
            return;
        }
        let who = ctx.controller;
        for id in self.set_now(ctx, set) {
            // CR 113.6g: a spell that can't be countered stays (M9).
            if self.state().zone_of(id) == Some(ZoneId::Stack) && !self.cant_be_countered(id) {
                self.log(Event::Countered { object: id });
                self.place(ctx, id, Dest::Graveyard, who);
            }
        }
    }

    /// CR 701.26b: each tapped permanent of the set untaps, in order;
    /// `Untapped` only for those that change (H9). A phased-out one is
    /// treated as though it does not exist (CR 702.26b), as in the old
    /// engine.
    pub(super) fn untap_set(&mut self, ctx: &EffectCtx, set: &ObjSet) {
        for id in self.set_now(ctx, set) {
            let tapped = self.state().object(id).is_some_and(GameObject::tapped);
            if tapped && self.on_battlefield(id) {
                self.state_mut().set_tapped(id, false);
                self.log(Event::Untapped { object: id });
            }
        }
    }

    /// CR 701.26a: each untapped permanent of the set taps, in order;
    /// `Tapped` only for those that change (decided 9 of plan E4h, S8). A
    /// phased-out one is treated as though it does not exist (CR 702.26b).
    pub(super) fn tap_set(&mut self, ctx: &EffectCtx, set: &ObjSet) {
        for id in self.set_now(ctx, set) {
            if self.on_battlefield(id) {
                self.tap_now(id);
            }
        }
    }

    /// CR 608.2d: the effect's controller is asked whether to tap or untap
    /// the objects of the set on the battlefield now, if there are any
    /// (decided 9 of plan E4h, S8).
    pub(super) fn tap_or_untap(&mut self, t: &mut EffectTask, set: &ObjSet) {
        let ids: SmallVec<[ObjectId; 2]> = self
            .set_now(&t.ctx, set)
            .into_iter()
            .filter(|&id| self.on_battlefield(id))
            .collect();
        if !ids.is_empty() {
            t.frames.push(Frame::TapOrUntap { ids });
        }
    }

    /// The answer to [`Frame::TapOrUntap`] (CR 701.26a): option 0 taps,
    /// option 1 untaps each of `ids` still on the battlefield, in order,
    /// logging only those that change.
    pub(super) fn tapped_or_untapped(&mut self, ids: &[ObjectId], untap: bool) {
        for &id in ids {
            if !self.on_battlefield(id) {
                continue;
            }
            if untap {
                if self.state().object(id).is_some_and(GameObject::tapped) {
                    self.state_mut().set_tapped(id, false);
                    self.log(Event::Untapped { object: id });
                }
            } else {
                self.tap_now(id);
            }
        }
    }

    /// Taps `id` if it is untapped, logging `Tapped` (CR 701.26a).
    fn tap_now(&mut self, id: ObjectId) {
        if self.state().object(id).is_some_and(|o| !o.tapped()) {
            self.state_mut().set_tapped(id, true);
            self.log(Event::Tapped { object: id });
        }
    }

    /// CR 406.3, CR 400.7 (decided 11 of plan E4h, S9): each object of the
    /// set on the battlefield is exiled, in order; then each one exiled
    /// returns to the battlefield under its owner's control (CR 110.2), the
    /// first first, through the `Place` frame. A token can't (CR 111.8): it
    /// stays in exile, and ceases to exist at the next check of state-based
    /// actions (CR 704.5d). A commander returns before any check, so its
    /// owner is offered no command zone (CR 903.9a).
    pub(super) fn flicker(&mut self, t: &mut EffectTask, set: &ObjSet) {
        let you = t.ctx.controller;
        let mut back: SmallVec<[(ObjectId, PlayerId); 2]> = SmallVec::new();
        for id in self.set_now(&t.ctx, set) {
            if !self.on_battlefield(id) {
                continue;
            }
            let Some(owner) = self.state().object(id).map(GameObject::owner) else {
                continue;
            };
            if let Some(new) = self.place(&mut t.ctx, id, Dest::Exile, you) {
                back.push((new, owner));
            }
        }
        for (new, owner) in back.into_iter().rev() {
            t.frames.push(Frame::Place {
                ids: smallvec![new],
                to: Dest::Battlefield,
                who: owner,
                hosts: SmallVec::new(),
            });
        }
    }

    /// CR 104.2b: the player wins and the game ends at once. The others are
    /// not recorded as losing (H9).
    pub(super) fn win_game(&mut self, ctx: &EffectCtx, who: &PlayerSel) {
        let Some(winner) = self.player_ref(ctx, who) else {
            return;
        };
        self.log(Event::WonByEffect { player: winner });
        self.state_mut()
            .player_mut(winner)
            .set_status(PlayerStatus::Won);
        let turn = self.state().turn().number();
        self.end_game(GameResult::Win { winner, turn });
    }

    /// CR 104.3e: the player loses the game, as players who lose do
    /// (CR 104.3, CR 800.4a).
    pub(super) fn lose_game(&mut self, ctx: &EffectCtx, who: &PlayerSel) {
        if let Some(p) = self.player_ref(ctx, who) {
            self.players_lose(&[(p, LossReason::Effect)]);
        }
    }

    /// The pick of a chosen set (the old engine's `pick_for`): the chooser's
    /// cards of the filter's zone in its order, or the permanents they
    /// control in battlefield order, matching the filter; as many as asked
    /// or all there are (H5). `None` for any other set, or when the chooser
    /// is nobody.
    fn chosen_pick(
        &self,
        ctx: &EffectCtx,
        set: &ObjSet,
        purpose: Purpose,
        then: AfterPick,
    ) -> Option<Pick> {
        let ObjSet::ChosenFrom { who, filter, count } = set else {
            return None;
        };
        let who = self.player_ref(ctx, who)?;
        let from = |z: ZoneId| self.matching(ctx, self.state().zone(z), filter).collect();
        let candidates = match filter.zone {
            None | Some(FilterZone::Battlefield) => self.own_permanents(ctx, who, filter),
            Some(FilterZone::Hand) => from(ZoneId::Hand(who)),
            Some(FilterZone::Graveyard) => from(ZoneId::Graveyard(who)),
            Some(FilterZone::Library) => from(ZoneId::Library(who)),
        };
        Some(Pick::exact(
            who,
            purpose,
            candidates,
            u32::from(*count),
            then,
        ))
    }

    /// The permanents `who` controls matching `f`, in battlefield order.
    pub(crate) fn own_permanents(
        &self,
        ctx: &EffectCtx,
        who: PlayerId,
        f: &Filter,
    ) -> SmallVec<[ObjectId; 8]> {
        let mine = |id: &ObjectId| {
            self.state()
                .object(*id)
                .is_some_and(|o| o.controller() == who)
        };
        self.matching(ctx, self.state().zone(ZoneId::Battlefield), f)
            .filter(mine)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use mettle_types::{CardType, Color, Colors};

    use super::super::tests::{answer, from_resolved, hand, library, life, pending_tag};
    use crate::card::effect::Eff;
    use crate::counters::CounterKind;
    use crate::decision::{Action, DecisionKind, Purpose};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::priority::Refusal;
    use crate::state::{GameObject, GameResult, ManaPool, Place, PlayerState, ZoneId};
    use crate::testing::{
        BOLT, FOREST, INSIGHT, ISLAND, MOUNTAIN, MURDER, PLAINS, SWAMP, WALL, cast, choose, def,
        def_a, def_e4b, e4a, e4b, extra, extra_def, main_phase_in, pass_until, pass_until_resolved,
        put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    /// `players` players with 20 Murders each, in P1's first main phase.
    fn game(players: usize) -> Game {
        main_phase_in(extra(), players, vec![MURDER; 20])
    }

    /// P1 casts `card` (put into their hand) with `lands` put onto the
    /// battlefield, choosing `targets`; everyone passes until the stack is
    /// empty or the game is over.
    fn cast_resolve(g: &mut Game, card: &str, lands: &[DefId], targets: &[&str]) {
        put(g, extra_def(card), P1, ZoneId::Hand(P1));
        for land in lands {
            put(g, *land, P1, ZoneId::Battlefield);
        }
        cast(g, card, targets);
        pass_until_resolved(g);
    }

    /// The events after the first `Resolved` of `card`.
    fn after_resolved(g: &Game, card: DefId) -> &[Event] {
        &from_resolved(g, card)[1..]
    }

    /// The battlefield's objects of `card`, in its order.
    fn on_battlefield(g: &Game, card: DefId) -> Vec<ObjectId> {
        g.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .copied()
            .filter(|id| g.state().object(*id).is_some_and(|o| o.card() == card))
            .collect()
    }

    #[test] // H9, CR 701.8a
    fn reckoning_destroys_every_creature_in_battlefield_order() {
        let reckoning = def("Test Reckoning");
        let mut g = game(2);
        let theirs = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let mine = put(&mut g, WALL, P1, ZoneId::Battlefield);
        cast_resolve(&mut g, "Test Reckoning", &[PLAINS; 4], &[]);
        let events = after_resolved(&g, reckoning);
        assert!(
            matches!(
                events,
                [
                    Event::Destroyed { object: a },
                    Event::ZoneChange {
                        old: b,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Graveyard(P2),
                        ..
                    },
                    Event::Destroyed { object: c },
                    Event::ZoneChange {
                        old: d,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Graveyard(P1),
                        ..
                    },
                    Event::ZoneChange {
                        card,
                        from: ZoneId::Stack,
                        to: ZoneId::Graveyard(P1),
                        ..
                    },
                ] if (*a, *b, *c, *d, *card) == (theirs, theirs, mine, mine, reckoning)
            ),
            "{events:?}"
        );
        // The lands are not creatures.
        assert_eq!(on_battlefield(&g, PLAINS).len(), 4);
    }

    #[test] // Review Focus, H4, CR 608.2h, CR 701.13a
    fn exile_gains_life_from_the_power_the_creature_had() {
        let exile = def("Test Exile");
        let mut g = game(2);
        let ogre = put(&mut g, extra_def("Test Ogre"), P2, ZoneId::Battlefield);
        cast_resolve(&mut g, "Test Exile", &[PLAINS], &["Target Test Ogre (P2)"]);
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Ogre"]);
        assert_eq!(life(&g, P2), 23);
        let events = after_resolved(&g, exile);
        assert!(
            matches!(
                events,
                [
                    Event::ZoneChange {
                        old,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Exile,
                        ..
                    },
                    Event::LifeGained {
                        player: P2,
                        amount: 3
                    },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        to: ZoneId::Graveyard(P1),
                        ..
                    },
                ] if *old == ogre
            ),
            "{events:?}"
        );
    }

    #[test] // H9, CR 400.7
    fn bounce_returns_and_tuck_puts_on_top_without_shuffling() {
        let mut g = game(2);
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let cards = hand(&g, P2);
        cast_resolve(
            &mut g,
            "Test Bounce",
            &[ISLAND; 2],
            &["Target Test Wall (P2)"],
        );
        assert_eq!(hand(&g, P2), cards + 1);
        assert_eq!(
            zone_names(&g, ZoneId::Hand(P2)).last().map(String::as_str),
            Some("Test Wall")
        );
        let events = after_resolved(&g, def("Test Bounce"));
        assert!(
            matches!(
                events,
                [
                    Event::ZoneChange {
                        old,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Hand(P2),
                        ..
                    },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        ..
                    },
                ] if *old == wall
            ),
            "{events:?}"
        );

        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let deck = library(&g, P2).len();
        cast_resolve(&mut g, "Test Tuck", &[ISLAND], &["Target Test Wall (P2)"]);
        let top = library(&g, P2).last().copied();
        assert_eq!(library(&g, P2).len(), deck + 1);
        assert_eq!(
            top.and_then(|id| g.state().object(id))
                .map(GameObject::card),
            Some(WALL)
        );
        let events = after_resolved(&g, def("Test Tuck"));
        assert!(
            matches!(
                events,
                [
                    Event::ZoneChange {
                        old,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Library(P2),
                        new,
                        ..
                    },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        ..
                    },
                ] if *old == wall && Some(*new) == top
            ),
            "{events:?}"
        );
        assert!(!events.iter().any(|e| matches!(e, Event::Shuffled { .. })));
    }

    #[test] // H9, CR 701.26b
    fn reversal_untaps_your_nonland_permanents_only() {
        let mut g = game(2);
        let mine =
            [WALL, def("Test Blade"), MOUNTAIN].map(|c| put(&mut g, c, P1, ZoneId::Battlefield));
        let theirs = put(&mut g, WALL, P2, ZoneId::Battlefield);
        for id in mine.into_iter().chain([theirs]) {
            g.state_mut().set_tapped(id, true);
        }
        cast_resolve(&mut g, "Test Reversal", &[ISLAND; 2], &[]);
        let tapped = |id| g.state().object(id).is_some_and(GameObject::tapped);
        assert_eq!(
            [mine[0], mine[1], mine[2], theirs].map(tapped),
            [false, false, true, true]
        );
        let untapped: Vec<ObjectId> = after_resolved(&g, def("Test Reversal"))
            .iter()
            .filter_map(|e| match e {
                Event::Untapped { object } => Some(*object),
                _ => None,
            })
            .collect();
        assert_eq!(untapped, [mine[0], mine[1]]);
    }

    #[test] // Review Focus, H14, CR 115.5, CR 701.6a
    fn counterspell_targets_spells_top_first_but_not_itself() {
        let counterspell = def("Test Counterspell");
        let mut g = game(2);
        for (card, p) in [(BOLT, P1), (INSIGHT, P1), (counterspell, P2)] {
            put(&mut g, card, p, ZoneId::Hand(p));
        }
        for (land, p) in [
            (MOUNTAIN, P1),
            (ISLAND, P1),
            (ISLAND, P1),
            (ISLAND, P2),
            (ISLAND, P2),
        ] {
            put(&mut g, land, p, ZoneId::Battlefield);
        }
        // P1 keeps priority after casting (CR 117.3c).
        cast(&mut g, "Test Bolt", &["Target P2"]);
        cast(&mut g, "Test Insight", &[]);
        let insight = g.state().zone(ZoneId::Stack)[1];
        answer(&mut g, "Pass");
        assert_eq!(pending_tag(&g), Some(("Priority", P2)));
        answer(&mut g, "Cast Test Counterspell");
        assert_eq!(pending_tag(&g), Some(("ChooseTarget", P2)));
        assert_eq!(
            g.option_labels(),
            ["Target Test Insight", "Target Test Bolt"]
        );
        answer(&mut g, "Target Test Insight");
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        let events = after_resolved(&g, counterspell);
        assert!(
            matches!(
                events,
                [
                    Event::Countered { object },
                    Event::ZoneChange {
                        old,
                        card: INSIGHT,
                        from: ZoneId::Stack,
                        to: ZoneId::Graveyard(P1),
                        ..
                    },
                    Event::ZoneChange {
                        card,
                        from: ZoneId::Stack,
                        to: ZoneId::Graveyard(P2),
                        ..
                    },
                    ..
                ] if *object == insight && *old == insight && *card == counterspell
            ),
            "{events:?}"
        );
        // Insight never resolved; Bolt did.
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::Resolved { card: INSIGHT, .. }))
        );
        assert_eq!(life(&g, P2), 17);
    }

    #[test] // H14, CR 115.1, CR 601.2c
    fn pierce_cannot_target_a_creature_spell() {
        let mut g = game(2);
        let pierce = put(&mut g, def("Test Pierce"), P1, ZoneId::Hand(P1));
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P2, ZoneId::Stack);
        let cast_pierce = Action::Cast {
            card: pierce,
            face: 0,
        };
        assert_eq!(
            g.check_action(P1, &cast_pierce),
            [Refusal::NoLegalTarget { slot: 0 }]
        );
        // A noncreature spell can be its target, and only that one.
        put(&mut g, BOLT, P2, ZoneId::Stack);
        assert_eq!(g.check_action(P1, &cast_pierce), []);
        answer(&mut g, "Cast Test Pierce");
        assert_eq!(g.option_labels(), ["Target Test Bolt"]);
    }

    #[test] // Review Focus, CR 608.2b, CR 800.4a
    fn a_counterspell_whose_spell_left_does_not_resolve() {
        let counterspell = def("Test Counterspell");
        let mut g = game(3);
        put(&mut g, BOLT, P2, ZoneId::Stack);
        put(&mut g, counterspell, P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Counterspell", &["Target Test Bolt"]);
        assert!(g.concede(P2));
        pass_until_resolved(&mut g);
        let events = g.events();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::DidNotResolve { card, .. } if *card == counterspell)),
            "{events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::Countered { .. } | Event::Resolved { .. }))
        );
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Counterspell"]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // H4, H9, CR 104.2b
    fn ascension_wins_with_three_creatures() {
        let ascension = def("Test Ascension");
        let mut g = game(3);
        for _ in 0..3 {
            put(&mut g, WALL, P1, ZoneId::Battlefield);
        }
        cast_resolve(&mut g, "Test Ascension", &[PLAINS; 5], &[]);
        assert_eq!(
            g.result(),
            Some(&GameResult::Win {
                winner: P1,
                turn: 1
            })
        );
        assert!(g.eliminations().is_empty());
        assert_eq!(
            after_resolved(&g, ascension),
            [Event::WonByEffect { player: P1 }, Event::GameOver]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

        // Two creatures of yours (an opponent's doesn't count): nothing happens.
        let mut g = game(3);
        for p in [P1, P1, P2] {
            put(&mut g, WALL, p, ZoneId::Battlefield);
        }
        cast_resolve(&mut g, "Test Ascension", &[PLAINS; 5], &[]);
        assert!(g.result().is_none());
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        assert!(
            matches!(
                after_resolved(&g, ascension),
                [Event::ZoneChange {
                    from: ZoneId::Stack,
                    to: ZoneId::Graveyard(P1),
                    ..
                }]
            ),
            "{:?}",
            after_resolved(&g, ascension)
        );
    }

    #[test] // CR 608.3a, CR 110.2
    fn enchantment_and_blade_are_permanents() {
        let mut g = game(2);
        for name in ["Test Enchantment", "Test Blade"] {
            let card = def(name);
            cast_resolve(&mut g, name, &[PLAINS; 2], &[]);
            let permanents = on_battlefield(&g, card);
            assert_eq!(permanents.len(), 1, "{name}");
            let o = g.state().object(permanents[0]);
            assert_eq!(o.map(GameObject::controller), Some(P1), "{name}");
            assert!(
                matches!(
                    after_resolved(&g, card),
                    [Event::ZoneChange {
                        from: ZoneId::Stack,
                        to: ZoneId::Battlefield,
                        ..
                    }]
                ),
                "{:?}",
                after_resolved(&g, card)
            );
        }
    }

    #[test] // H5, H9, CR 701.13a, CR 608.2d
    fn chosen_cards_are_exiled_when_the_pick_ends_and_moved_as_they_are_picked() {
        let sift = extra_def("Test Sift");
        let mut g = game(2);
        let walls = [WALL, BOLT, WALL].map(|c| put(&mut g, c, P1, ZoneId::Graveyard(P1)));
        put(&mut g, sift, P1, ZoneId::Hand(P1));
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Sift", &[]);
        pass_until_resolved(&mut g);
        // Only creature cards, in graveyard order; no `Stop`.
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "608.2d".to_owned()));
        assert!(!d.has_decline());
        assert_eq!(g.option_labels(), ["Exile Test Wall", "Exile Test Wall"]);
        answer(&mut g, "Exile Test Wall");
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Wall"]);
        assert!(g.state().object(walls[0]).is_none());
        // Any card of what is left, as it is picked.
        assert_eq!(
            g.option_labels(),
            ["Return to hand Test Bolt", "Return to hand Test Wall"]
        );
        answer(&mut g, "Return to hand Test Bolt");
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Wall", "Test Sift"]
        );
        assert_eq!(
            zone_names(&g, ZoneId::Hand(P1)).last().map(String::as_str),
            Some("Test Bolt")
        );
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
    }

    /// A two-player game of the E4a pool in P1's first main phase.
    fn game_a() -> Game {
        main_phase_in(e4a(), 2, vec![MURDER; 20])
    }

    /// P1 casts `card` with `lands` put onto the battlefield, choosing `targets`.
    fn cast_a(g: &mut Game, card: &str, lands: &[DefId], targets: &[&str]) {
        put(g, def_a(card), P1, ZoneId::Hand(P1));
        for land in lands {
            put(g, *land, P1, ZoneId::Battlefield);
        }
        cast(g, card, targets);
        pass_until_resolved(g);
    }

    fn counters_of(g: &Game, id: ObjectId) -> Vec<(CounterKind, u32)> {
        g.state()
            .object(id)
            .map(|o| o.counters().to_vec())
            .unwrap_or_default()
    }

    fn stats(g: &Game, id: ObjectId) -> (Option<i32>, Option<i32>) {
        let c = g.chars(id).unwrap_or_else(|| panic!("no chars"));
        (c.power(), c.toughness())
    }

    #[test] // CR 122.1, CR 613.4c
    fn growth_counter_makes_a_bear_four_four() {
        let mut g = game_a();
        let bear = put(&mut g, def_a("Test Bear"), P2, ZoneId::Battlefield);
        assert_eq!(stats(&g, bear), (Some(2), Some(2)));
        cast_a(
            &mut g,
            "Test Growth Counter",
            &[FOREST],
            &["Target Test Bear (P2)"],
        );
        assert_eq!(counters_of(&g, bear), [(CounterKind::PLUS_ONE, 2)]);
        assert_eq!(stats(&g, bear), (Some(4), Some(4)));
        let put_events: Vec<&Event> = g
            .events()
            .iter()
            .filter(|e| matches!(e, Event::CountersPut { .. }))
            .collect();
        assert_eq!(
            put_events,
            [&Event::CountersPut {
                object: bear,
                counter: CounterKind::PLUS_ONE,
                amount: 2
            }]
        );
        assert_eq!(
            g.view(P1)
                .object(bear)
                .map(|o| (o.power, o.toughness, o.counters)),
            Some((Some(4), Some(4), vec![(CounterKind::PLUS_ONE, 2)]))
        );
    }

    #[test] // CR 704.5f, CR 702.12b: no toughness left, so no "destroy"
    fn wither_kills_an_indestructible_creature() {
        let mut g = game_a();
        put(&mut g, def_a("Test Guardian"), P2, ZoneId::Battlefield);
        cast_a(
            &mut g,
            "Test Wither",
            &[SWAMP],
            &["Target Test Guardian (P2)"],
        );
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Guardian"]);
        assert!(
            zone_names(&g, ZoneId::Battlefield)
                .iter()
                .all(|n| n != "Test Guardian")
        );
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::Destroyed { .. }))
        );
    }

    #[test] // CR 704.5q
    fn plus_and_minus_counters_annihilate() {
        let mut g = game_a();
        let bear = put(&mut g, def_a("Test Bear"), P2, ZoneId::Battlefield);
        g.state_mut().add_counters(bear, CounterKind::PLUS_ONE, 2);
        cast_a(&mut g, "Test Wither", &[SWAMP], &["Target Test Bear (P2)"]);
        assert!(counters_of(&g, bear).is_empty());
        assert_eq!(stats(&g, bear), (Some(2), Some(2)));
        assert_eq!(
            zone_names(&g, ZoneId::Battlefield)
                .iter()
                .filter(|n| *n == "Test Bear")
                .count(),
            1
        );
        let removed: Vec<(CounterKind, u32)> = g
            .events()
            .iter()
            .filter_map(|e| match e {
                Event::CountersRemoved {
                    object,
                    counter,
                    amount,
                } if *object == bear => Some((*counter, *amount)),
                _ => None,
            })
            .collect();
        assert_eq!(
            removed,
            [(CounterKind::PLUS_ONE, 2), (CounterKind::MINUS_ONE, 2)]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 122.2, CR 400.7
    fn counters_do_not_follow_a_zone_change() {
        let mut g = game_a();
        let bear = put(&mut g, def_a("Test Bear"), P2, ZoneId::Battlefield);
        g.state_mut().add_counters(bear, CounterKind::PLUS_ONE, 1);
        cast_a(
            &mut g,
            "Test Murder",
            &[SWAMP, SWAMP, PLAINS],
            &["Target Test Bear (P2)"],
        );
        let dead = g.state().zone(ZoneId::Graveyard(P2)).to_vec();
        assert_eq!(dead.len(), 1);
        assert!(counters_of(&g, dead[0]).is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// The tokens created, as `(controller, object, definition)`, in order.
    fn created(g: &Game) -> Vec<(PlayerId, ObjectId, DefId)> {
        g.events()
            .iter()
            .filter_map(|e| match e {
                Event::TokenCreated {
                    player,
                    object,
                    card,
                } => Some((*player, *object, *card)),
                _ => None,
            })
            .collect()
    }

    #[test] // CR 111.2, CR 111.10a, K8
    fn treasure_maker_makes_two_treasures() {
        let treasure = def_a("Treasure");
        let mut g = game_a();
        cast_a(&mut g, "Test Treasure Maker", &[MOUNTAIN, MOUNTAIN], &[]);
        let ids = on_battlefield(&g, treasure);
        assert_eq!(ids.len(), 2);
        assert_eq!(
            created(&g),
            [(P1, ids[0], treasure), (P1, ids[1], treasure)]
        );
        // A token enters with no zone change (CR 111.1).
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::ZoneChange { card, .. } if *card == treasure))
        );
        for id in ids {
            let o = g.state().object(id).unwrap_or_else(|| panic!("gone"));
            assert_eq!((o.owner(), o.controller(), o.tapped()), (P1, P1, false));
        }
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 111.10a, CR 605.1a, CR 106.4, CR 704.5d, decided 7
    fn a_treasure_sacrifices_for_any_color() {
        let treasure = def_a("Treasure");
        let mut g = game_a();
        cast_a(&mut g, "Test Treasure Maker", &[MOUNTAIN, MOUNTAIN], &[]);
        let label = "Activate Treasure for mana";
        assert!(g.option_labels().contains(&label.to_owned()));
        answer(&mut g, label);
        assert_eq!(pending_tag(&g), Some(("ChooseMana", P1)));
        assert_eq!(
            g.option_labels(),
            ["Add {W}", "Add {U}", "Add {B}", "Add {R}", "Add {G}"]
        );
        answer(&mut g, "Add {G}");
        assert_eq!(
            g.state().player(P1).map(PlayerState::mana_pool),
            Some(ManaPool([0, 0, 0, 0, 1, 0]))
        );
        // The sacrificed token went to the graveyard, then ceased to exist.
        let moved = g.events().iter().any(|e| {
            matches!(
                e,
                Event::ZoneChange {
                    card,
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(P1),
                    ..
                } if *card == treasure
            )
        });
        assert!(moved);
        assert!(
            zone_names(&g, ZoneId::Graveyard(P1))
                .iter()
                .all(|n| n != "Treasure")
        );
        assert_eq!(on_battlefield(&g, treasure).len(), 1);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 111.10f, CR 602.2b, CR 701.21a
    fn clue_draws_for_two() {
        let mut g = game_a();
        cast_a(&mut g, "Test Clue Maker", &[ISLAND], &[]);
        let before = hand(&g, P1);
        for _ in 0..2 {
            put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        }
        choose(&mut g, "Activate Clue ability 1");
        // The cost {2}, then it is activated; the Clue is sacrificed with it.
        assert_eq!(pending_tag(&g), Some(("PayMana", P1)));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert!(on_battlefield(&g, def_a("Clue")).is_empty());
        pass_until_resolved(&mut g);
        assert_eq!(hand(&g, P1), before + 1);
        assert!(on_battlefield(&g, def_a("Clue")).is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 608.2h, CR 111.2, CR 302.6
    fn beast_gift_gives_the_artifacts_controller_a_beast() {
        let beast = def_a("Beast Token");
        let mut g = game_a();
        let rock = put(&mut g, def_a("Test Rock"), P2, ZoneId::Battlefield);
        cast_a(
            &mut g,
            "Test Beast Gift",
            &[FOREST],
            &["Target Test Rock (P2)"],
        );
        assert!(g.state().object(rock).is_none());
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Rock"]);
        let beasts = on_battlefield(&g, beast);
        assert_eq!(beasts.len(), 1);
        assert_eq!(created(&g), [(P2, beasts[0], beast)]);
        let o = g
            .state()
            .object(beasts[0])
            .unwrap_or_else(|| panic!("gone"));
        assert_eq!((o.owner(), o.controller()), (P2, P2));
        // P2 has had no turn: sick, until their next turn begins.
        assert!(g.is_summoning_sick(beasts[0]));
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert!(!g.is_summoning_sick(beasts[0]));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1 casts Test Muster (put into their hand) with a Swamp put onto the
    /// battlefield, and everyone passes until it resolves or asks.
    fn muster(g: &mut Game) {
        put(g, def_e4b("Test Muster"), P1, ZoneId::Hand(P1));
        put(g, SWAMP, P1, ZoneId::Battlefield);
        cast(g, "Test Muster", &[]);
        pass_until_resolved(g);
    }

    #[test] // CR 701.47a, CR 111.4, CR 122.1, CR 704.5f, decided 16, L10
    fn muster_creates_a_zombie_army_with_two_counters() {
        let army = def_e4b("Zombie Army Token");
        let mut g = main_phase_in(e4b(), 2, vec![MURDER; 20]);
        muster(&mut g);
        let armies = on_battlefield(&g, army);
        assert_eq!(armies.len(), 1);
        assert_eq!(created(&g), [(P1, armies[0], army)]);
        // A 0/0 black Zombie Army creature token.
        let pool = e4b();
        assert_eq!(pool.card_name(army), "Zombie Army Token");
        assert!(pool.get(army).is_token());
        let face = pool.get(army).front();
        assert!(face.has_type(CardType::Creature));
        assert_eq!((face.power, face.toughness), (Some(0), Some(0)));
        assert_eq!(face.colors, Colors::single(Color::Black));
        let effect = pool
            .get(def_e4b("Test Muster"))
            .front()
            .spell
            .clone()
            .map(|s| s.effect);
        let Some(Eff::Amass {
            subtype: zombie, ..
        }) = effect
        else {
            panic!("{effect:?}");
        };
        let (army_type, token) = pool.army(zombie).unwrap_or_else(|| panic!("no Army"));
        assert_eq!(token, army);
        let mut subtypes = vec![zombie, army_type];
        subtypes.sort_unstable();
        assert_eq!(face.subtypes, subtypes);
        // Created, then two +1/+1 counters put on it: a 2/2, so the
        // state-based actions left it there (CR 704.5f).
        assert_eq!(counters_of(&g, armies[0]), [(CounterKind::PLUS_ONE, 2)]);
        assert_eq!(stats(&g, armies[0]), (Some(2), Some(2)));
        let made = g
            .events()
            .iter()
            .position(|e| matches!(e, Event::TokenCreated { .. }));
        let counters = g.events().iter().position(|e| {
            *e == Event::CountersPut {
                object: armies[0],
                counter: CounterKind::PLUS_ONE,
                amount: 2,
            }
        });
        assert!(made.is_some() && made < counters, "{:?}", g.events());
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 701.47a, L10
    fn muster_puts_counters_on_an_existing_army() {
        let army = def_e4b("Zombie Army Token");
        let mut g = main_phase_in(e4b(), 2, vec![MURDER; 20]);
        muster(&mut g);
        let first = on_battlefield(&g, army);
        assert_eq!(first.len(), 1);
        muster(&mut g);
        // No second token: the counters go on the Army there is.
        assert_eq!(on_battlefield(&g, army), first);
        assert_eq!(created(&g).len(), 1);
        assert_eq!(counters_of(&g, first[0]), [(CounterKind::PLUS_ONE, 4)]);
        assert_eq!(stats(&g, first[0]), (Some(4), Some(4)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 701.47a, H5, H16, decided 16, L10
    fn two_armies_ask_which_gets_the_counters() {
        let army = def_e4b("Zombie Army Token");
        let mut g = main_phase_in(e4b(), 2, vec![MURDER; 20]);
        // Two Armies: the first amassed (two counters), the second put there
        // with one counter, before the state-based actions are checked.
        muster(&mut g);
        let mut armies = on_battlefield(&g, army);
        let second = g.create_object(army, P1, ZoneId::Battlefield, Place::Top);
        g.state_mut().add_counters(second, CounterKind::PLUS_ONE, 1);
        g.ask_again();
        armies.push(second);
        assert_eq!(on_battlefield(&g, army), armies);
        let made = created(&g).len();
        muster(&mut g);
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "608.2d".to_owned()));
        let DecisionKind::ChooseCard { purpose, cards, .. } = &d.kind else {
            panic!("{d:?}");
        };
        assert_eq!(*purpose, Purpose::PutCounters);
        // Exactly one: no `Stop`.
        assert_eq!(*cards, [Some(armies[0]), Some(armies[1])]);
        assert_eq!(
            g.option_labels(),
            [
                "Put counters on Zombie Army Token (P1)",
                "Put counters on Zombie Army Token (P1)"
            ]
        );
        assert_eq!(created(&g).len(), made);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(counters_of(&g, armies[0]), [(CounterKind::PLUS_ONE, 2)]);
        assert_eq!(counters_of(&g, armies[1]), [(CounterKind::PLUS_ONE, 3)]);
        assert_eq!(created(&g).len(), made);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
