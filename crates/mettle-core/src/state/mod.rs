//! The game's value: every part that decides what happens next. `GameState`
//! derives `Hash` over its parts, so a new field is hashed by default and
//! cannot be forgotten. What is not part of the value lives in the `Runtime`.

mod combat;
mod commander;
pub(crate) mod continuous;
mod links;
mod objects;
mod players;
mod procedure;
mod stack;
mod triggers;
mod turn;
mod zones;

use std::hash::{Hash, Hasher};

use smallvec::SmallVec;

use crate::card::AbilityRef;
use crate::counters::CounterKind;
use crate::decision::PendingDecision;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::options::GameRules;
use crate::procs::Pipeline;
use crate::procs::effect::Known;
use crate::rng::GameRng;

pub use combat::{Attacker, Combat};
pub use commander::{Commander, Commanders};
pub(crate) use continuous::{Continuous, ContinuousEffect, CopyValues, Duration, LayerEffect};
pub(crate) use links::Links;
pub(crate) use objects::Objects;
pub use objects::{FaceState, GameObject, Knowledge};
pub(crate) use players::Players;
pub use players::{Elimination, LossReason, ManaPool, PlayerState, PlayerStatus};
pub(crate) use players::{PlayerRule, RestrictedMana, RuleEnd};
pub use procedure::{AbortReason, DrawReason, GameResult};
pub(crate) use procedure::{LoopTracker, Procedure};
pub(crate) use stack::Stack;
pub use stack::{CastCost, CastInfo, StackItem, StackItemKind, Target};
pub(crate) use triggers::{DelayedTrigger, PendingTrigger, TriggerInfo, Triggers};
pub use turn::{Step, TurnState};
pub use zones::ZoneId;
pub(crate) use zones::{PhasedOut, Place, Zones};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameState {
    rules: GameRules,
    objects: Objects,
    zones: Zones,
    stack: Stack,
    turn: TurnState,
    /// CR 506: `Some` from the beginning of combat step to the end of the
    /// end of combat step (decided 9).
    combat: Option<Combat>,
    players: Players,
    continuous: Continuous,
    triggers: Triggers,
    /// CR 607.2a: what abilities remember across resolutions.
    links: Links,
    commander: Commanders,
    procedure: Procedure,
}

impl GameState {
    /// The names of the parts that differ from `other`, in field order.
    pub(crate) fn differing_parts(&self, other: &GameState) -> Vec<&'static str> {
        let parts = [
            ("rules", self.rules == other.rules),
            ("objects", self.objects == other.objects),
            ("zones", self.zones == other.zones),
            ("stack", self.stack == other.stack),
            ("turn", self.turn == other.turn),
            ("combat", self.combat == other.combat),
            ("players", self.players == other.players),
            ("continuous", self.continuous == other.continuous),
            ("triggers", self.triggers == other.triggers),
            ("links", self.links == other.links),
            ("commander", self.commander == other.commander),
            ("procedure", self.procedure == other.procedure),
        ];
        parts
            .into_iter()
            .filter_map(|(name, same)| (!same).then_some(name))
            .collect()
    }

    /// Decided 18: hashes a loop's key, the state as the state hash has it
    /// without what a loop may change or renumber: the life totals, the
    /// mana pools and the number of each kind of counter; the timestamps
    /// (the effects' too, but not what they do); the decision ids; the loop
    /// tracker. Hashed inside
    /// `hash_ids_by_slot`, ids leave out their generation. Each part is
    /// read in place: nothing is copied.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        let GameState {
            rules,
            objects,
            zones,
            stack,
            turn,
            combat,
            players,
            continuous,
            triggers,
            links,
            // Plan E4f, decided 3: the commander table is no part of the
            // key, as in the old engine's.
            commander: _,
            procedure,
        } = self;
        rules.hash(h);
        objects.hash_loop_key(h);
        zones.hash(h);
        // Decided 13 (P16): without the sources' last known information,
        // and this turn's spells as a set.
        stack.hash_loop_key(h);
        turn.hash_loop_key(h);
        combat.hash(h);
        players.hash_loop_key(h);
        // Decided 17 (N16): the effects without their timestamps.
        continuous.hash_loop_key(h);
        triggers.hash_loop_key(h);
        links.hash(h);
        procedure.hash_loop_key(h);
    }

    /// Loop detection's memory (CR 732, decided 18).
    pub(crate) fn loop_tracker(&self) -> &LoopTracker {
        self.procedure.loops()
    }

    /// The only constructor: an empty game for `seats` players.
    pub(crate) fn new(rules: GameRules, seats: usize, rng: GameRng) -> GameState {
        let players = Players::new(seats, rules.starting_life);
        GameState {
            rules,
            objects: Objects::default(),
            zones: Zones::new(seats),
            stack: Stack::default(),
            turn: TurnState::new(seats),
            combat: None,
            players,
            continuous: Continuous::default(),
            triggers: Triggers::default(),
            links: Links::default(),
            commander: Commanders::default(),
            procedure: Procedure::new(rng),
        }
    }

    /// The commanders of the game (CR 903.3); empty outside Commander.
    pub fn commanders(&self) -> &Commanders {
        &self.commander
    }

    pub(crate) fn commanders_mut(&mut self) -> &mut Commanders {
        &mut self.commander
    }

    pub fn rules(&self) -> &GameRules {
        &self.rules
    }

    pub fn player_count(&self) -> usize {
        self.players.seats().count()
    }

    /// The player in seat `p`; `None` if the game has no such seat.
    pub fn player(&self, p: PlayerId) -> Option<&PlayerState> {
        self.players.get(p)
    }

    pub fn turn(&self) -> &TurnState {
        &self.turn
    }

    /// The combat in progress (CR 506); `None` outside the combat phase.
    pub fn combat(&self) -> Option<&Combat> {
        self.combat.as_ref()
    }

    /// CR 506.1: the combat phase begins with the beginning of combat step, which
    /// starts a new combat.
    pub(crate) fn begin_combat(&mut self) {
        self.combat = Some(Combat::default());
    }

    /// CR 511.3: the end of combat step ends the combat.
    pub(crate) fn end_combat(&mut self) {
        self.combat = None;
    }

    /// CR 508.1: `id` is declared as an attacker of `defending`.
    pub(crate) fn declare_attacker(&mut self, id: ObjectId, defending: PlayerId) {
        if let Some(c) = &mut self.combat {
            c.declare(id, defending);
        }
    }

    /// CR 508.4: `id` is put onto the battlefield attacking `defending`.
    pub(crate) fn enter_attacking(&mut self, id: ObjectId, defending: PlayerId) {
        if let Some(c) = &mut self.combat {
            c.enter(id, defending);
        }
    }

    /// CR 509.1: `blocker` is declared as a blocker of `attacker`.
    pub(crate) fn declare_blocker(&mut self, blocker: ObjectId, attacker: ObjectId) {
        let present = self.zone_of(blocker) == Some(ZoneId::Battlefield);
        if let Some(c) = &mut self.combat {
            c.block(blocker, attacker, present);
        }
    }

    /// CR 510.4: the first strike damage step begins; `strikers` assign
    /// combat damage in it.
    pub(crate) fn begin_first_strike_step(&mut self, strikers: Vec<ObjectId>) {
        if let Some(c) = &mut self.combat {
            c.begin_first_strike_step(strikers);
        }
    }

    /// CR 701.15a: `by` goads `id`.
    #[cfg(test)]
    pub(crate) fn goad(&mut self, id: ObjectId, by: PlayerId) {
        if let Some(o) = self.objects.get_mut(id) {
            o.goad(by);
        }
    }

    /// CR 701.15a: every object stops being goaded by these players.
    pub(crate) fn drop_goad(&mut self, players: &[PlayerId]) {
        self.objects.for_each_mut(|o| o.drop_goad(players));
    }

    pub fn zone(&self, z: ZoneId) -> &[ObjectId] {
        self.zones.list(z)
    }

    pub fn zone_of(&self, id: ObjectId) -> Option<ZoneId> {
        self.zones.zone_of(id)
    }

    /// What the object `id` is attached to now (CR 701.3a); `None` if to
    /// nothing or if there is no such object.
    pub fn attached_to(&self, id: ObjectId) -> Option<ObjectId> {
        self.object(id)?.attached_to()
    }

    pub fn object(&self, id: ObjectId) -> Option<&GameObject> {
        self.objects.get(id)
    }

    /// The phased-out permanents (CR 702.26b), in the order they phased
    /// out.
    pub(crate) fn phased_out(&self) -> &[PhasedOut] {
        self.zones.phased_out()
    }

    /// Every live object, in arena order.
    pub(crate) fn objects(&self) -> impl Iterator<Item = (ObjectId, &GameObject)> {
        self.objects.iter()
    }

    pub(crate) fn stack_is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    /// The spells and abilities on the stack, bottom first (CR 405.2); the
    /// spells are in the stack zone's order.
    pub fn stack(&self) -> &[StackItem] {
        self.stack.items()
    }

    /// The item that resolves next (CR 405.5).
    pub(crate) fn stack_top(&self) -> Option<&StackItem> {
        self.stack.top()
    }

    /// Q50: drops the stack item of `object` when the stack zone no longer
    /// holds the object (a resolution that finds its object gone).
    pub(crate) fn forget_stack_item(&mut self, object: ObjectId) -> Option<StackItem> {
        self.stack.forget(object)
    }

    /// The stack part, for tests that need an item without its object.
    #[cfg(test)]
    pub(crate) fn stack_part_mut(&mut self) -> &mut Stack {
        &mut self.stack
    }

    /// The topmost stack item of `object`: the spell, or the latest ability
    /// of that source (decided 6).
    pub(crate) fn stack_item(&self, object: ObjectId) -> Option<&StackItem> {
        self.stack.item(object)
    }

    pub(crate) fn stack_item_mut(&mut self, object: ObjectId) -> Option<&mut StackItem> {
        self.stack.item_mut(object)
    }

    /// CR 602.2a: an activated ability goes on top of the stack. It is no
    /// object in the stack zone, so no pipeline token is needed.
    pub(crate) fn push_ability_item(&mut self, item: StackItem) {
        self.stack.push_ability(item);
    }

    /// CR 608.2n: the topmost item of `source` for `ability` ceases to exist.
    pub(crate) fn remove_ability_item(
        &mut self,
        source: ObjectId,
        ability: AbilityRef,
    ) -> Option<StackItem> {
        self.stack.remove_ability(source, ability)
    }

    /// CR 113.7a, CR 608.2h: `source` left the battlefield, where it last was
    /// `k`: its abilities on the stack and waiting remember that.
    pub(crate) fn remember_source(&mut self, source: ObjectId, k: Known) {
        self.stack.remember_source(source, k);
        self.triggers.remember_source(source, k);
    }

    /// CR 800.4a: the abilities `player` controls cease to exist, on the
    /// stack, waiting to go on it and delayed (L8).
    pub(crate) fn forget_abilities_of(&mut self, player: PlayerId) {
        self.stack.forget_abilities_of(player);
        self.triggers.forget_controlled_by(player);
    }

    /// CR 603.2: a triggered ability triggered; it waits to be put on the
    /// stack (CR 603.3) after those that triggered before it.
    pub(crate) fn push_pending_trigger(&mut self, t: PendingTrigger) {
        self.triggers.push(t);
    }

    /// The triggered abilities waiting to be put on the stack, in the order
    /// they triggered.
    pub(crate) fn pending_triggers(&self) -> &[PendingTrigger] {
        self.triggers.pending()
    }

    /// CR 603.3b: the `i`-th waiting triggered ability leaves the queue, to
    /// be put on the stack or removed (CR 603.3d).
    pub(crate) fn take_pending_trigger(&mut self, i: usize) -> Option<PendingTrigger> {
        self.triggers.take(i)
    }

    /// CR 603.7a: an effect made a delayed triggered ability.
    pub(crate) fn push_delayed_trigger(&mut self, d: DelayedTrigger) {
        self.triggers.push_delayed(d);
    }

    /// The delayed triggered abilities not yet triggered, in the order they
    /// were made.
    pub(crate) fn delayed_triggers(&self) -> &[DelayedTrigger] {
        self.triggers.delayed()
    }

    /// CR 603.7b: the `i`-th delayed triggered ability triggered and ceases
    /// to wait for its event.
    pub(crate) fn take_delayed_trigger(&mut self, i: usize) -> Option<DelayedTrigger> {
        self.triggers.take_delayed(i)
    }

    /// CR 120.3e: marks damage on an object.
    pub(crate) fn add_damage(&mut self, id: ObjectId, amount: u32) {
        if let Some(o) = self.objects.get_mut(id) {
            o.add_damage(amount);
        }
    }

    /// CR 702.2b, CR 704.5h: marks an object as damaged by a deathtouch source.
    pub(crate) fn mark_deathtouch(&mut self, id: ObjectId) {
        if let Some(o) = self.objects.get_mut(id) {
            o.set_deathtouched(true);
        }
    }

    /// CR 704.5h: every permanent's deathtouch mark is forgotten (each check
    /// of state-based actions looks at the damage since the last one). Only
    /// a marked permanent is written.
    pub(crate) fn clear_deathtouch(&mut self) {
        for &id in self.zones.list(ZoneId::Battlefield) {
            if let Some(o) = self.objects.get_mut(id)
                && o.deathtouched()
            {
                o.set_deathtouched(false);
            }
        }
    }

    /// CR 122.1: puts counters on an object.
    pub(crate) fn add_counters(&mut self, id: ObjectId, k: CounterKind, n: u32) {
        if let Some(o) = self.objects.get_mut(id) {
            o.add_counters(k, n);
        }
    }

    /// CR 609.3: takes up to `n` counters off an object; how many went.
    pub(crate) fn remove_counters(&mut self, id: ObjectId, k: CounterKind, n: u32) -> u32 {
        self.objects
            .get_mut(id)
            .map_or(0, |o| o.remove_counters(k, n))
    }

    /// The saved continuous effects (decided 6).
    pub(crate) fn continuous(&self) -> &Continuous {
        &self.continuous
    }

    /// CR 613.7b: saves an effect a spell or ability made; its timestamp is
    /// taken here.
    pub(crate) fn add_effect(
        &mut self,
        affected: SmallVec<[ObjectId; 1]>,
        effect: LayerEffect,
        duration: Duration,
    ) {
        self.continuous.add(affected, effect, duration);
    }

    /// Ends the effects `ending` picks and drops those with no affected
    /// object left (N8); then reverts control (CR 613.1b, decided 9): an
    /// object whose change of control ended goes to the `to` of the newest
    /// one still saved, or else to the `from` of the oldest one that ended.
    pub(crate) fn end_effects(&mut self, ending: impl Fn(&ContinuousEffect) -> bool, turn: u32) {
        let objects = &self.objects;
        let ended = self.continuous.end(ending, |id| objects.get(id).is_some());
        self.continuous.keep_base_controller(&ended);
        let mut reverted: SmallVec<[ObjectId; 2]> = SmallVec::new();
        for e in &ended {
            let LayerEffect::Control { from, .. } = e.effect else {
                continue;
            };
            for &id in &e.affected {
                if reverted.contains(&id) {
                    continue;
                }
                reverted.push(id);
                // `ended` is in the order made: the first is the oldest.
                let back = self.continuous.latest_controller(id).unwrap_or(from);
                self.set_controller(id, back, turn);
            }
        }
    }

    /// CR 302.6, CR 506.4: a permanent that changes controller is new to
    /// its new controller this `turn` and leaves combat; nothing changes if
    /// `p` already controls it.
    pub(crate) fn set_controller(&mut self, id: ObjectId, p: PlayerId, turn: u32) {
        let Some(o) = self.objects.get_mut(id) else {
            return;
        };
        if o.controller() == p {
            return;
        }
        o.set_controller(p);
        o.set_control_since(turn);
        if let Some(c) = &mut self.combat {
            c.remove(id);
        }
    }

    /// CR 702.26b: `id` phases out: it leaves the battlefield's list but
    /// stays in the battlefield zone, and is removed from combat (CR 506.4).
    /// `host` is what it phases in with (CR 702.26g). Nothing for an object
    /// not in the list.
    pub(crate) fn phase_out(&mut self, id: ObjectId, host: Option<ObjectId>) {
        if !self.zones.list(ZoneId::Battlefield).contains(&id) {
            return;
        }
        let Some(o) = self.objects.get(id) else {
            return;
        };
        let controller = o.controller();
        self.zones.phase_out(PhasedOut {
            id,
            controller,
            host,
        });
        if let Some(c) = &mut self.combat {
            c.remove(id);
        }
    }

    /// CR 702.26c: `id` phases in, at the end of the battlefield's list.
    pub(crate) fn phase_in(&mut self, id: ObjectId) {
        self.zones.phase_in(id);
    }

    /// What abilities remember (CR 607.2a).
    pub(crate) fn links(&self) -> &Links {
        &self.links
    }

    pub(crate) fn links_mut(&mut self) -> &mut Links {
        &mut self.links
    }

    /// The zones, for tests that need them inconsistent.
    #[cfg(test)]
    pub(crate) fn zones_part_mut(&mut self) -> &mut Zones {
        &mut self.zones
    }

    /// CR 701.3b, CR 701.3c, CR 613.7e: an Aura or Equipment attached to
    /// another object gets a new timestamp; attaching it to the object it is
    /// attached to does nothing. `None` unattaches it.
    pub(crate) fn set_attached(&mut self, id: ObjectId, host: Option<ObjectId>) {
        let Some(o) = self.objects.get(id) else {
            return;
        };
        if o.attached_to() == host {
            return;
        }
        let timestamp = host.map(|_| self.continuous.next_timestamp());
        if let Some(o) = self.objects.get_mut(id) {
            o.set_attached_to(host);
            if let Some(t) = timestamp {
                o.set_timestamp(t);
            }
        }
    }

    /// CR 707.10, CR 707.12: marks an object as a copy of a card or a spell.
    /// Only the zone-change pipeline does, as it makes or moves one.
    pub(crate) fn set_copy(&mut self, _: Pipeline, id: ObjectId) {
        if let Some(o) = self.objects.get_mut(id) {
            o.set_copy(true);
        }
    }

    /// Sets the turn an object came under its controller's control (CR 302.6).
    #[cfg(test)]
    pub(crate) fn set_control_since(&mut self, id: ObjectId, turn: u32) {
        if let Some(o) = self.objects.get_mut(id) {
            o.set_control_since(turn);
        }
    }

    /// CR 514.2: damage on every permanent wears off.
    pub(crate) fn clear_damage(&mut self) {
        // Phased-out permanents too: they are still on the battlefield
        // (CR 702.26d).
        let listed = self.zones.list(ZoneId::Battlefield).iter().copied();
        for id in listed.chain(self.zones.phased_out().iter().map(|p| p.id)) {
            if let Some(o) = self.objects.get_mut(id) {
                o.clear_damage();
            }
        }
    }

    pub fn result(&self) -> Option<&GameResult> {
        self.procedure.result()
    }

    pub fn eliminations(&self) -> &[Elimination] {
        self.players.eliminations()
    }

    /// Every seat, in seat order (players who left included).
    pub(crate) fn seats(&self) -> impl Iterator<Item = PlayerId> + use<> {
        self.players.seats()
    }

    pub(crate) fn pending(&self) -> Option<&PendingDecision> {
        self.procedure.pending()
    }

    pub(crate) fn procedure_mut(&mut self) -> &mut Procedure {
        &mut self.procedure
    }

    /// The task on top of the procedure stack: the one that asked the
    /// pending decision, if any.
    pub(crate) fn top_task(&self) -> Option<&crate::engine::Task> {
        self.procedure.top_task()
    }

    pub(crate) fn player_mut(&mut self, p: PlayerId) -> &mut PlayerState {
        self.players.get_mut(p)
    }

    pub(crate) fn turn_mut(&mut self) -> &mut TurnState {
        &mut self.turn
    }

    /// Records one simultaneous loss under a new group, with the current turn
    /// number and each player's own turn count.
    pub(crate) fn record_losses(&mut self, losses: &[(PlayerId, LossReason)]) {
        let turn = &self.turn;
        self.players
            .record(losses, turn.number(), |p| turn.own_turns(p));
    }

    /// Takes an object out of its zone and the arena (the first half of a zone
    /// change, CR 400.7, or its removal, CR 800.4a). Returns it with the zone
    /// it was in. A part that keeps data on objects forgets the object here
    /// (Q50): leaving the stack zone takes its stack item along. Only the
    /// zone-change pipeline can call it: it alone can make a [`Pipeline`].
    pub(crate) fn detach(&mut self, _: Pipeline, id: ObjectId) -> Option<(GameObject, ZoneId)> {
        let zone = self.zones.remove(id)?;
        let object = self.objects.free(id)?;
        // CR 506.4: a permanent that leaves the battlefield (or the game)
        // is removed from combat.
        if let Some(c) = &mut self.combat {
            c.remove(id);
        }
        if zone == ZoneId::Stack {
            self.stack.forget(id);
        }
        // CR 400.7: a permission to cast the card is for this object only
        // (decided 7 of plan E4h).
        self.turn.forget_cast_permissions(id);
        Some((object, zone))
    }

    /// Creates a new object in a zone with the next timestamp (CR 613.7d).
    /// It makes no stack item: that is the pipeline's to add, for a cast.
    /// Only the zone-change pipeline can call it: it alone can make a
    /// [`Pipeline`].
    #[expect(
        clippy::too_many_arguments,
        reason = "the token and every field a new object starts with"
    )]
    pub(crate) fn attach(
        &mut self,
        _: Pipeline,
        card: DefId,
        owner: PlayerId,
        controller: PlayerId,
        knowledge: Knowledge,
        zone: ZoneId,
        place: Place,
    ) -> ObjectId {
        let timestamp = self.continuous.next_timestamp();
        // CR 302.6: it comes under its controller's control this turn.
        let since = self.turn.number();
        let id = self.objects.alloc(GameObject::new(
            card, owner, controller, timestamp, knowledge, since,
        ));
        self.zones.insert(id, zone, place);
        id
    }

    /// Puts an object on top or bottom of the zone it is in: the same object,
    /// with the same knowledge (H9). Only the zone-change pipeline can call it.
    pub(crate) fn reorder(&mut self, _: Pipeline, id: ObjectId, place: Place) -> Option<ZoneId> {
        self.zones.reorder(id, place)
    }

    /// Puts a spell on top of the stack; its object is already on top of the
    /// stack zone (CR 405.2). Only the zone-change pipeline can call it.
    pub(crate) fn push_stack_item(&mut self, _: Pipeline, item: StackItem) {
        self.stack.push(item);
    }

    /// Swaps the cards of two objects, nothing else: not their knowledge or
    /// zones (the differential audit only).
    pub(crate) fn swap_cards(&mut self, a: ObjectId, b: ObjectId) {
        let (Some(ca), Some(cb)) = (
            self.objects.get(a).map(GameObject::card),
            self.objects.get(b).map(GameObject::card),
        ) else {
            return;
        };
        if let Some(o) = self.objects.get_mut(a) {
            o.set_card(cb);
        }
        if let Some(o) = self.objects.get_mut(b) {
            o.set_card(ca);
        }
    }

    /// CR 406.3a: turns an object face down or up.
    pub(crate) fn set_face_down(&mut self, id: ObjectId, face_down: bool) {
        if let Some(o) = self.objects.get_mut(id) {
            o.set_face_down(face_down);
        }
    }

    /// Taps or untaps an object.
    pub(crate) fn set_tapped(&mut self, id: ObjectId, tapped: bool) {
        if let Some(o) = self.objects.get_mut(id) {
            o.set_tapped(tapped);
        }
    }

    /// CR 701.24a: puts the library in a random order; nobody knows the order
    /// or what any card is afterwards.
    pub(crate) fn shuffle_library(&mut self, p: PlayerId) {
        self.zones.shuffle_library(p, self.procedure.rng_mut());
        let ids: Vec<ObjectId> = self.zones.list(ZoneId::Library(p)).to_vec();
        self.forget(&ids);
    }

    /// CR 701.24b: shuffles `p`'s library except the cards of `top`, which
    /// then go on top in this order (the last on top), the same objects
    /// with the same knowledge; nobody knows the shuffled ones.
    pub(crate) fn shuffle_library_under(&mut self, p: PlayerId, top: &[ObjectId]) {
        let shuffled = self
            .zones
            .shuffle_library_under(p, top, self.procedure.rng_mut());
        self.forget(&shuffled);
    }

    /// Nobody knows what these objects are any more.
    fn forget(&mut self, ids: &[ObjectId]) {
        for id in ids {
            if let Some(o) = self.objects.get_mut(*id) {
                o.set_knowledge(Knowledge::default());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Keywords;
    use crate::cr;
    use crate::decision::DecisionKind;
    use crate::engine::Task;
    use crate::events::Event;
    use crate::game::Game;
    use crate::hash::{STATE_HASH_VERSION, stable_hash};
    use crate::ids::DefId;
    use crate::options::GameOptions;
    use crate::procs::effect::Known;
    use crate::testing;

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// Some last known information of a creature of P1's.
    fn known() -> Known {
        Known {
            power: 2,
            toughness: 2,
            controller: P1,
            owner: P1,
            card: DefId(0),
            mana_value: 2,
            copiable: DefId(0),
            types: 0,
            supertypes: 0,
            colors: Default::default(),
            abilities: true,
            keywords: Keywords::default(),
            tapped: false,
        }
    }

    fn fresh() -> GameState {
        GameState::new(GameRules::default(), 3, GameRng::new(1))
    }

    #[test]
    fn a_new_state_is_empty() {
        let s = fresh();
        assert_eq!(s.player_count(), 3);
        assert_eq!(s.player(P1).map(PlayerState::life), Some(20));
        assert_eq!((s.turn().number(), s.turn().step()), (0, Step::Untap));
        assert!(s.result().is_none() && s.eliminations().is_empty());
        assert!(s.zone(ZoneId::Battlefield).is_empty() && s.stack.is_empty());
    }

    #[test]
    fn hash_covers_every_subsystem_but_not_the_runtime() {
        let mut s = fresh();
        let mut seen = vec![stable_hash(&s)];
        let mut changed = |s: &GameState, what: &str| {
            let h = stable_hash(s);
            assert!(!seen.contains(&h), "{what} did not change the hash");
            seen.push(h);
        };

        s.players.get_mut(P1).add_life(-3);
        changed(&s, "players");
        let id = s.objects.alloc(GameObject::new(
            DefId(0),
            P1,
            P1,
            0,
            Knowledge::default(),
            0,
        ));
        changed(&s, "objects");
        s.zones.insert(id, ZoneId::Hand(P1), Place::Top);
        changed(&s, "zones");
        s.add_damage(id, 2);
        changed(&s, "object damage");
        s.mark_deathtouch(id);
        changed(&s, "object deathtouch mark");
        s.stack
            .push(StackItem::new(id, P1, CastInfo::new(ZoneId::Hand(P1), 0)));
        changed(&s, "stack");
        s.turn.begin(P1);
        changed(&s, "turn");
        s.begin_combat();
        changed(&s, "combat (begun)");
        s.declare_attacker(id, PlayerId(1));
        changed(&s, "combat (an attacker)");
        s.goad(id, PlayerId(1));
        changed(&s, "object goad mark");
        s.continuous.next_timestamp();
        changed(&s, "continuous (the timestamp counter)");
        s.add_effect(
            SmallVec::from_elem(id, 1),
            LayerEffect::ModifyPt {
                power: 1,
                toughness: 1,
            },
            Duration::EndOfTurn,
        );
        changed(&s, "continuous (an effect)");
        let host = s.objects.alloc(GameObject::new(
            DefId(0),
            P1,
            P1,
            0,
            Knowledge::default(),
            0,
        ));
        changed(&s, "a second object");
        s.set_attached(id, Some(host));
        changed(&s, "object attached_to");
        if let Some(o) = s.objects.get_mut(id) {
            o.set_copy(true);
        }
        changed(&s, "object copy");
        s.players
            .get_mut(P1)
            .add_rule(PlayerRule::LifeCantChange, RuleEnd::EndOfTurn);
        changed(&s, "player rules");
        s.zones.insert(host, ZoneId::Battlefield, Place::Top);
        changed(&s, "a permanent");
        s.phase_out(host, None);
        changed(&s, "phased out");
        s.links_mut().set(id, 0, SmallVec::from_elem(host, 1));
        changed(&s, "links");
        assert!(!s.links().is_empty());
        s.turn.record_cast(P1, DefId(0));
        changed(&s, "a spell cast this turn");
        if let Some(item) = s.stack.item_mut(id) {
            item.set_source_lki(known());
        }
        changed(&s, "stack (the source's last known information)");
        assert_eq!(
            s.stack.item(id).and_then(StackItem::source_lki),
            Some(&known())
        );
        if let Some(item) = s.stack.item_mut(id) {
            item.cast_mut().set_any_color();
        }
        changed(&s, "stack (mana of any color)");
        assert!(s.stack.item(id).is_some_and(|i| i.cast().any_color()));
        // Two copy effects that differ in the subtypes only.
        for subtypes in [SmallVec::new(), SmallVec::from_elem(3u32, 1)] {
            let mut copied = s.clone();
            copied.add_effect(
                SmallVec::from_elem(id, 1),
                LayerEffect::Copy(CopyValues {
                    card: DefId(1),
                    keywords: Keywords::default(),
                    subtypes,
                    granted: SmallVec::new(),
                }),
                Duration::Permanent,
            );
            changed(&copied, "continuous (copy values)");
        }
        // CR 903.3: the commander table is hashed, but is no part of a
        // loop's key (decided 3 of plan E4f).
        let loop_key = |s: &GameState| {
            let mut h = std::hash::DefaultHasher::new();
            s.hash_loop_key(&mut h);
            std::hash::Hasher::finish(&h)
        };
        let key = loop_key(&s);
        s.commanders_mut().add(P1, DefId(0), id, 3);
        changed(&s, "commanders");
        assert_eq!(loop_key(&s), key, "commanders changed the loop key");
        s.procedure.rng_mut().next_u64();
        changed(&s, "procedure rng");
        s.procedure.push_task(Task::BeginTurn);
        changed(&s, "procedure tasks");
        s.procedure.ask(
            P1,
            DecisionKind::Mulligan { mulligans_taken: 0 },
            cr::MULLIGAN,
        );
        changed(&s, "procedure pending");
        s.procedure.end(GameResult::Draw {
            reason: DrawReason::AllLost,
            turn: 1,
        });
        changed(&s, "procedure result");

        // The runtime is not part of the value.
        let mut game = Game::from_parts(
            s,
            testing::lands(),
            &vec![vec![DefId(0)]; 3],
            &[],
            GameOptions {
                log_events: true,
                ..GameOptions::default()
            },
        );
        let before = game.state_hash();
        assert_eq!(before, stable_hash(&(STATE_HASH_VERSION, game.state())));
        let rt = game.runtime_mut();
        rt.emit(Event::GameOver);
        rt.count_decision();
        assert_eq!(rt.decisions_applied(), 1);
        assert!(rt.options().log_events);
        assert_eq!(rt.events(), &[Event::GameOver]);
        assert_eq!(game.state_hash(), before);
    }

    /// A state with one permanent per entry of `controllers`, on the battlefield.
    fn with_permanents(controllers: &[PlayerId]) -> (GameState, Vec<ObjectId>) {
        let mut s = fresh();
        let ids = controllers
            .iter()
            .map(|&p| {
                let id =
                    s.objects
                        .alloc(GameObject::new(DefId(0), p, p, 0, Knowledge::default(), 0));
                s.zones.insert(id, ZoneId::Battlefield, Place::Top);
                id
            })
            .collect();
        (s, ids)
    }

    fn controller_of(s: &GameState, id: ObjectId) -> Option<PlayerId> {
        s.object(id).map(GameObject::controller)
    }

    #[test] // CR 302.6, CR 506.4
    fn set_controller_starts_control_and_leaves_combat() {
        let (mut s, ids) = with_permanents(&[P1]);
        let id = ids[0];
        s.begin_combat();
        s.declare_attacker(id, P3);
        s.set_controller(id, P2, 5);
        assert_eq!(controller_of(&s, id), Some(P2));
        assert_eq!(s.object(id).map(GameObject::control_since), Some(5));
        assert!(s.combat().is_some_and(|c| c.attacker(id).is_none()));

        // The same player again changes neither the turn nor the combat.
        s.declare_attacker(id, P3);
        let before = stable_hash(&s);
        s.set_controller(id, P2, 9);
        assert_eq!(s.object(id).map(GameObject::control_since), Some(5));
        assert!(s.combat().is_some_and(|c| c.attacker(id).is_some()));
        assert_eq!(stable_hash(&s), before);
    }

    #[test] // CR 613.7e, CR 701.3b, CR 701.3c
    fn attaching_gives_a_new_timestamp_once() {
        let (mut s, ids) = with_permanents(&[P1, P1, P1]);
        let (aura, a, b) = (ids[0], ids[1], ids[2]);
        let stamp = |s: &GameState| s.object(aura).map(GameObject::timestamp);
        let first = stamp(&s);

        s.set_attached(aura, Some(a));
        let on_a = stamp(&s);
        assert!(on_a > first);
        assert_eq!(s.attached_to(aura), Some(a));

        // Attached again to the same object: nothing changes, not even the
        // counter.
        let before = stable_hash(&s);
        s.set_attached(aura, Some(a));
        assert_eq!(stable_hash(&s), before);

        // Another object: a later timestamp.
        s.set_attached(aura, Some(b));
        assert!(stamp(&s) > on_a);
        assert_eq!(s.object(aura).and_then(GameObject::attached_to), Some(b));

        // Unattached: no new timestamp.
        let on_b = stamp(&s);
        s.set_attached(aura, None);
        assert_eq!(stamp(&s), on_b);
        assert_eq!(s.object(aura).and_then(GameObject::attached_to), None);
    }

    /// `to` takes control of `id` from its controller until `duration` ends.
    fn gain(s: &mut GameState, id: ObjectId, to: PlayerId, duration: Duration) {
        let Some(from) = controller_of(s, id) else {
            return;
        };
        s.add_effect(
            SmallVec::from_elem(id, 1),
            LayerEffect::Control { to, from },
            duration,
        );
        s.set_controller(id, to, 1);
    }

    #[test] // CR 613.1b
    fn ending_control_returns_to_the_controller_before() {
        let end_of_turn = |e: &ContinuousEffect| e.duration == Duration::EndOfTurn;

        // One effect ends: back to its `from`.
        let (mut s, ids) = with_permanents(&[P1]);
        gain(&mut s, ids[0], P2, Duration::EndOfTurn);
        assert_eq!(controller_of(&s, ids[0]), Some(P2));
        s.end_effects(end_of_turn, 2);
        assert_eq!(controller_of(&s, ids[0]), Some(P1));
        assert_eq!(s.object(ids[0]).map(GameObject::control_since), Some(2));
        assert!(s.continuous().effects().is_empty());

        // Two on the same object end together (P1 -> P2, P2 -> P3): back to
        // the first controller, not the one before the second effect.
        let (mut s, ids) = with_permanents(&[P1]);
        gain(&mut s, ids[0], P2, Duration::EndOfTurn);
        gain(&mut s, ids[0], P3, Duration::EndOfTurn);
        assert_eq!(controller_of(&s, ids[0]), Some(P3));
        s.end_effects(end_of_turn, 2);
        assert_eq!(controller_of(&s, ids[0]), Some(P1));

        // An older permanent effect stays (P1 -> P2) when only the newer
        // one ends (P2 -> P3): back to P2.
        let (mut s, ids) = with_permanents(&[P1]);
        gain(&mut s, ids[0], P2, Duration::Permanent);
        gain(&mut s, ids[0], P3, Duration::EndOfTurn);
        s.end_effects(end_of_turn, 2);
        assert_eq!(controller_of(&s, ids[0]), Some(P2));
        assert_eq!(s.continuous().effects().len(), 1);
    }

    #[test] // CR 613.1b: the controller with no effect is the oldest one's `from`
    fn an_older_control_ending_under_a_newer_one_keeps_the_base_controller() {
        let end_of_turn = |e: &ContinuousEffect| e.duration == Duration::EndOfTurn;
        let permanent = |e: &ContinuousEffect| e.duration == Duration::Permanent;
        // P3's object: P1 takes it until end of turn, then P2 for good.
        let (mut s, ids) = with_permanents(&[P3]);
        gain(&mut s, ids[0], P1, Duration::EndOfTurn);
        gain(&mut s, ids[0], P2, Duration::Permanent);
        s.end_effects(end_of_turn, 2);
        assert_eq!(controller_of(&s, ids[0]), Some(P2));
        // The effect left remembers P3, not P1, who is gone.
        s.end_effects(permanent, 3);
        assert_eq!(controller_of(&s, ids[0]), Some(P3));
        assert!(s.continuous().effects().is_empty());
    }

    #[test] // N8
    fn effects_of_gone_objects_stay_until_ended() {
        let (mut s, ids) = with_permanents(&[P1, P1]);
        let bear = SmallVec::from_elem(ids[0], 1);
        let both: SmallVec<[ObjectId; 1]> = ids.iter().copied().collect();
        let boost = LayerEffect::ModifyPt {
            power: 2,
            toughness: 2,
        };
        s.add_effect(bear, boost.clone(), Duration::Permanent);
        s.add_effect(both, boost, Duration::Permanent);
        let with_both_there = stable_hash(&s);
        s.zones.remove(ids[0]);
        s.objects.free(ids[0]);
        assert_eq!(s.continuous().effects().len(), 2);
        assert_ne!(stable_hash(&s), with_both_there);
        // Nothing ends, but the effect with no object left goes; the other
        // still has one.
        s.end_effects(|_| false, 3);
        assert_eq!(s.continuous().effects().len(), 1);
        s.zones.remove(ids[1]);
        s.objects.free(ids[1]);
        assert_eq!(s.continuous().effects().len(), 1);
        s.end_effects(|_| false, 3);
        assert!(s.continuous().effects().is_empty());
    }

    #[test] // CR 702.26b, CR 702.26c
    fn phasing_out_keeps_the_zone_and_leaves_the_list() {
        let (mut s, ids) = with_permanents(&[P1, P2]);
        let id = ids[0];
        s.phase_out(id, None);
        assert_eq!(s.zone_of(id), Some(ZoneId::Battlefield));
        assert_eq!(s.zone(ZoneId::Battlefield), &[ids[1]]);
        assert_eq!(
            s.zones.phased_out(),
            &[PhasedOut {
                id,
                controller: P1,
                host: None
            }]
        );
        // Already phased out: nothing more.
        s.phase_out(id, None);
        assert_eq!(s.zones.phased_out().len(), 1);
        s.phase_in(id);
        assert_eq!(s.zone(ZoneId::Battlefield), &[ids[1], id]);
        assert!(s.zones.phased_out().is_empty());
    }

    #[test] // CR 506.4, CR 702.26b
    fn phasing_out_leaves_combat() {
        let (mut s, ids) = with_permanents(&[P1]);
        s.begin_combat();
        s.declare_attacker(ids[0], P2);
        s.phase_out(ids[0], None);
        assert!(s.combat().is_some_and(|c| c.attacker(ids[0]).is_none()));
    }

    #[test] // CR 702.26k, CR 800.4a
    fn detaching_a_phased_out_object_drops_it() {
        use crate::testing::{MURDER, def_e4d, e4d, main_phase_in, put};
        let mut g = main_phase_in(e4d(), 3, vec![MURDER; 20]);
        let bear = put(&mut g, def_e4d("Test Bear"), P2, ZoneId::Battlefield);
        g.state_mut().phase_out(bear, None);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        assert!(g.concede(P2));
        assert!(g.state().object(bear).is_none());
        assert!(g.state().zones.phased_out().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
