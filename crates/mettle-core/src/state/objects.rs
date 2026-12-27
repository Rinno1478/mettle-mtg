//! Game objects (CR 109) in a generational arena (CR 400.7).

use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::counters::CounterKind;
use crate::ids::{DefId, ObjectId, PlayerId, PlayerSet};

/// Who knows what an object is, and where it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Knowledge {
    pub identity: PlayerSet,
    pub position: PlayerSet,
}

/// Which face of a card is up (CR 712).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FaceState {
    pub face: u8,
    pub face_down: bool,
}

/// A game object. `Clone` is written out (below) for speed; the other
/// traits are derived.
#[derive(Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameObject {
    card: DefId,
    owner: PlayerId,
    controller: PlayerId,
    tapped: bool,
    timestamp: u64,
    face: FaceState,
    knowledge: Knowledge,
    damage: u32,
    control_since: u32,
    /// CR 702.2b: it has been dealt damage by a source with deathtouch since
    /// the last time state-based actions were checked (CR 704.5h).
    deathtouched: bool,
    /// CR 122: the counters on it, one entry per kind in kind order, none
    /// with 0 (decided 6).
    counters: SmallVec<[(CounterKind, u32); 2]>,
    /// CR 701.15a: the players who goad it, sorted, without repeats. A mark
    /// stays until the goader's next turn begins (decided 9).
    goaded_by: SmallVec<[PlayerId; 2]>,
    /// CR 303.4, CR 301.5: the object an Aura or Equipment is attached to
    /// (decided 10); `None` if it is attached to nothing.
    attached_to: Option<ObjectId>,
    /// CR 707.10, CR 707.12: it is a copy of a card or a spell, not a card;
    /// it ceases to exist when it is in a zone other than the stack or the
    /// battlefield (CR 704.5e, CR 707.10a).
    copy: bool,
}

/// Every fork clones every object (look-ahead, `check_rerun`, the view
/// audit), so this is hot. The counters and the goad marks are copied as
/// slices (their items are `Copy`), which the derived clone does item by
/// item through an iterator even when they are empty, as they mostly are.
/// The pattern names every field, so a new one cannot be forgotten.
impl Clone for GameObject {
    fn clone(&self) -> GameObject {
        let GameObject {
            card,
            owner,
            controller,
            tapped,
            timestamp,
            face,
            knowledge,
            damage,
            control_since,
            deathtouched,
            counters,
            goaded_by,
            attached_to,
            copy,
        } = self;
        GameObject {
            card: *card,
            owner: *owner,
            controller: *controller,
            tapped: *tapped,
            timestamp: *timestamp,
            face: *face,
            knowledge: *knowledge,
            damage: *damage,
            control_since: *control_since,
            deathtouched: *deathtouched,
            counters: SmallVec::from_slice(counters),
            goaded_by: SmallVec::from_slice(goaded_by),
            attached_to: *attached_to,
            copy: *copy,
        }
    }
}

impl GameObject {
    pub fn card(&self) -> DefId {
        self.card
    }
    pub fn owner(&self) -> PlayerId {
        self.owner
    }
    pub fn controller(&self) -> PlayerId {
        self.controller
    }
    pub fn tapped(&self) -> bool {
        self.tapped
    }
    /// CR 613.7d: set when the object enters its zone.
    pub fn timestamp(&self) -> u64 {
        self.timestamp
    }
    pub fn face(&self) -> FaceState {
        self.face
    }
    pub fn knowledge(&self) -> Knowledge {
        self.knowledge
    }
    /// CR 120.3e: damage marked on it. Reset by a zone change (CR 400.7).
    pub fn damage(&self) -> u32 {
        self.damage
    }
    /// CR 702.2b: damaged by a deathtouch source since the last check.
    pub fn deathtouched(&self) -> bool {
        self.deathtouched
    }
    /// The number of the turn it came under its controller's control (CR 302.6).
    pub fn control_since(&self) -> u32 {
        self.control_since
    }

    /// CR 122.1: the counters on it, in kind order.
    pub fn counters(&self) -> &[(CounterKind, u32)] {
        &self.counters
    }
    /// The number of counters of kind `k` on it.
    pub fn counter(&self, k: CounterKind) -> u32 {
        self.counters
            .iter()
            .find(|(kind, _)| *kind == k)
            .map_or(0, |(_, n)| *n)
    }

    /// CR 701.15a: the players who goad it, in seat order.
    pub fn goaded_by(&self) -> &[PlayerId] {
        &self.goaded_by
    }

    /// CR 303.4, CR 301.5: the object it is attached to.
    pub(crate) fn attached_to(&self) -> Option<ObjectId> {
        self.attached_to
    }

    /// CR 707.10, CR 707.12: it is a copy of a card or a spell.
    pub(crate) fn is_copy(&self) -> bool {
        self.copy
    }

    pub(crate) fn new(
        card: DefId,
        owner: PlayerId,
        controller: PlayerId,
        timestamp: u64,
        knowledge: Knowledge,
        control_since: u32,
    ) -> GameObject {
        GameObject {
            card,
            owner,
            controller,
            tapped: false,
            timestamp,
            face: FaceState::default(),
            knowledge,
            damage: 0,
            control_since,
            deathtouched: false,
            counters: SmallVec::new(),
            goaded_by: SmallVec::new(),
            attached_to: None,
            copy: false,
        }
    }

    pub(crate) fn set_control_since(&mut self, turn: u32) {
        self.control_since = turn;
    }

    pub(crate) fn set_controller(&mut self, p: PlayerId) {
        self.controller = p;
    }

    pub(crate) fn set_timestamp(&mut self, timestamp: u64) {
        self.timestamp = timestamp;
    }

    pub(crate) fn set_attached_to(&mut self, host: Option<ObjectId>) {
        self.attached_to = host;
    }

    pub(crate) fn set_copy(&mut self, copy: bool) {
        self.copy = copy;
    }

    pub(crate) fn set_card(&mut self, card: DefId) {
        self.card = card;
    }

    pub(crate) fn set_tapped(&mut self, tapped: bool) {
        self.tapped = tapped;
    }

    /// CR 406.3a: turns it face down (a card put into exile); a zone change
    /// makes a new object, face up (CR 400.7).
    pub(crate) fn set_face_down(&mut self, face_down: bool) {
        self.face.face_down = face_down;
    }

    pub(crate) fn set_knowledge(&mut self, knowledge: Knowledge) {
        self.knowledge = knowledge;
    }

    pub(crate) fn add_damage(&mut self, amount: u32) {
        self.damage = self.damage.saturating_add(amount);
    }

    /// CR 702.2b: marks it as damaged by a deathtouch source.
    pub(crate) fn set_deathtouched(&mut self, marked: bool) {
        self.deathtouched = marked;
    }

    /// CR 122.1: puts `n` counters of kind `k` on it.
    pub(crate) fn add_counters(&mut self, k: CounterKind, n: u32) {
        if n == 0 {
            return;
        }
        match self.counters.binary_search_by_key(&k, |(kind, _)| *kind) {
            Ok(i) => self.counters[i].1 = self.counters[i].1.saturating_add(n),
            Err(i) => self.counters.insert(i, (k, n)),
        }
    }

    /// CR 609.3: removes up to `n` counters of kind `k`; returns how many it
    /// removed. A kind with none left is forgotten.
    pub(crate) fn remove_counters(&mut self, k: CounterKind, n: u32) -> u32 {
        let Ok(i) = self.counters.binary_search_by_key(&k, |(kind, _)| *kind) else {
            return 0;
        };
        let removed = self.counters[i].1.min(n);
        self.counters[i].1 -= removed;
        if self.counters[i].1 == 0 {
            self.counters.remove(i);
        }
        removed
    }

    pub(crate) fn clear_damage(&mut self) {
        self.damage = 0;
    }

    /// CR 701.15a: `by` goads it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by the plan that adds the goading cards (decided 9); tests use it now"
        )
    )]
    pub(crate) fn goad(&mut self, by: PlayerId) {
        if let Err(i) = self.goaded_by.binary_search(&by) {
            self.goaded_by.insert(i, by);
        }
    }

    /// CR 701.15a: it is no longer goaded by any of `players`.
    pub(crate) fn drop_goad(&mut self, players: &[PlayerId]) {
        self.goaded_by.retain(|p| !players.contains(p));
    }

    /// Decided 18: hashes what a loop's key takes of the object: all but its
    /// timestamp (a loop makes objects again with later ones, CR 613.7d),
    /// who knows it, and the number of each kind of counter on it (which
    /// kinds it has count; a kind with none is never kept).
    fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        let GameObject {
            card,
            owner,
            controller,
            tapped,
            timestamp: _,
            face,
            // Not who knows it: the old engine's key has no knowledge (kiln
            // loops.rs 141-154), and decided 18 keeps its equivalence. A card
            // that goes from a public zone back to a hand is known to all
            // after the first iteration; the loop is found as kiln finds it.
            knowledge: _,
            damage,
            control_since,
            deathtouched,
            counters,
            goaded_by,
            // Decided 17 (N16): a loop's key has what an object is attached
            // to (hashed by slot) and whether it is a copy.
            attached_to,
            copy,
        } = self;
        (
            card,
            owner,
            controller,
            tapped,
            face,
            damage,
            control_since,
            deathtouched,
        )
            .hash(h);
        counters.len().hash(h);
        for (kind, _) in counters {
            kind.hash(h);
        }
        goaded_by.hash(h);
        (attached_to, copy).hash(h);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Slot {
    generation: u32,
    object: Option<GameObject>,
}

/// Slots reused LIFO; each reuse bumps the generation so stale ids miss.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Objects {
    slots: Vec<Slot>,
    free: Vec<u32>,
}

impl Objects {
    pub(crate) fn alloc(&mut self, object: GameObject) -> ObjectId {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.object = Some(object);
            return ObjectId {
                index,
                generation: slot.generation,
            };
        }
        let index = u32::try_from(self.slots.len()).unwrap_or(u32::MAX);
        self.slots.push(Slot {
            generation: 0,
            object: Some(object),
        });
        ObjectId {
            index,
            generation: 0,
        }
    }

    pub(crate) fn free(&mut self, id: ObjectId) -> Option<GameObject> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        let object = slot.object.take()?;
        slot.generation += 1;
        self.free.push(id.index);
        Some(object)
    }

    pub(crate) fn get(&self, id: ObjectId) -> Option<&GameObject> {
        let slot = self.slots.get(id.index as usize)?;
        if slot.generation == id.generation {
            slot.object.as_ref()
        } else {
            None
        }
    }

    pub(crate) fn get_mut(&mut self, id: ObjectId) -> Option<&mut GameObject> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation == id.generation {
            slot.object.as_mut()
        } else {
            None
        }
    }

    /// Calls `f` on every live object, in slot order.
    pub(crate) fn for_each_mut(&mut self, mut f: impl FnMut(&mut GameObject)) {
        for slot in &mut self.slots {
            if let Some(o) = slot.object.as_mut() {
                f(o);
            }
        }
    }

    /// Decided 18: hashes what a loop's key takes of the arena: each live
    /// object, in slot order, with its id; not the free slots. Inside
    /// `hash_ids_by_slot` an id hashes its slot only, so an object made
    /// again in the same slot is the same to a loop.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        // Every field named: a new one must be decided here.
        let Objects { slots: _, free: _ } = self;
        let mut live = 0usize;
        for (id, o) in self.iter() {
            id.hash(h);
            o.hash_loop_key(h);
            live += 1;
        }
        live.hash(h);
    }

    /// Live objects in slot order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (ObjectId, &GameObject)> {
        self.slots.iter().enumerate().filter_map(|(i, s)| {
            s.object.as_ref().map(|o| {
                (
                    ObjectId {
                        index: u32::try_from(i).unwrap_or(u32::MAX),
                        generation: s.generation,
                    },
                    o,
                )
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj() -> GameObject {
        GameObject::new(
            DefId(0),
            PlayerId(0),
            PlayerId(0),
            0,
            Knowledge::default(),
            0,
        )
    }

    #[test]
    fn freed_slot_is_reused_with_a_new_generation() {
        // CR 400.7: a new object after a zone change.
        let mut a = Objects::default();
        let x = a.alloc(obj());
        assert!(a.free(x).is_some());
        let y = a.alloc(obj());
        assert_eq!(x.index, y.index);
        assert_ne!(x, y);
        assert!(a.get(x).is_none() && a.free(x).is_none());
        assert!(a.get(y).is_some());
    }

    #[test]
    fn iter_is_in_slot_order_and_skips_free_slots() {
        let mut a = Objects::default();
        let ids: Vec<ObjectId> = (0..3).map(|_| a.alloc(obj())).collect();
        a.free(ids[1]);
        let seen: Vec<ObjectId> = a.iter().map(|(i, _)| i).collect();
        assert_eq!(seen, vec![ids[0], ids[2]]);
    }

    #[test] // CR 701.15a
    fn goaded_by_stays_sorted_without_repeats_and_drops_players() {
        let mut o = obj();
        for p in [2, 0, 2, 1] {
            o.goad(PlayerId(p));
        }
        assert_eq!(o.goaded_by(), [PlayerId(0), PlayerId(1), PlayerId(2)]);
        o.drop_goad(&[PlayerId(1), PlayerId(3)]);
        assert_eq!(o.goaded_by(), [PlayerId(0), PlayerId(2)]);
    }

    #[test] // CR 122.1, CR 609.3
    fn counters_stay_sorted_and_zero_kinds_vanish() {
        let mut o = obj();
        o.add_counters(CounterKind::MINUS_ONE, 1);
        o.add_counters(CounterKind::PLUS_ONE, 2);
        o.add_counters(CounterKind::PLUS_ONE, 1);
        o.add_counters(CounterKind::CHARGE, 0);
        assert_eq!(
            o.counters(),
            [(CounterKind::PLUS_ONE, 3), (CounterKind::MINUS_ONE, 1)]
        );
        assert_eq!(o.remove_counters(CounterKind::PLUS_ONE, 5), 3);
        assert_eq!(o.remove_counters(CounterKind::CHARGE, 1), 0);
        assert_eq!(o.counters(), [(CounterKind::MINUS_ONE, 1)]);
        assert_eq!(o.counter(CounterKind::PLUS_ONE), 0);
    }

    #[test] // the written-out Clone copies every field
    fn a_clone_is_equal_and_hashes_alike() {
        use crate::hash::stable_hash;
        let mut o = obj();
        let clean = o.clone();
        assert_eq!(clean, o);
        o.set_tapped(true);
        o.add_damage(2);
        o.set_deathtouched(true);
        o.set_knowledge(Knowledge {
            identity: PlayerSet::all(3),
            position: PlayerSet::empty(),
        });
        // Three kinds of counters: more than the inline room.
        for k in [
            CounterKind::PLUS_ONE,
            CounterKind::MINUS_ONE,
            CounterKind::CHARGE,
        ] {
            o.add_counters(k, 1);
        }
        o.goad(PlayerId(2));
        let copy = o.clone();
        assert_eq!(copy, o);
        assert_eq!(stable_hash(&copy), stable_hash(&o));
        assert_ne!(copy, clean);
    }

    #[test] // N16, decided 17
    fn the_loop_key_holds_effects_attachments_and_copies() {
        use crate::card::Keywords;
        use crate::hash::StableHasher;
        use crate::options::GameRules;
        use crate::rng::GameRng;
        use crate::state::{ContinuousEffect, Duration, GameState, LayerEffect};
        use mettle_types::hash_ids_by_slot;

        let key = |s: &GameState| {
            hash_ids_by_slot(|| {
                let mut h = StableHasher::default();
                s.hash_loop_key(&mut h);
                h.finish()
            })
        };
        let boost = |n| LayerEffect::ModifyPt {
            power: n,
            toughness: n,
        };
        // Two permanents, and an effect on the first, `extra` timestamps in.
        let build = |extra: u64, who: usize, effect: LayerEffect, duration: Duration| {
            let mut s = GameState::new(GameRules::default(), 2, GameRng::new(1));
            let ids: Vec<ObjectId> = (0..2).map(|_| s.objects.alloc(obj())).collect();
            for _ in 0..extra {
                s.continuous.next_timestamp();
            }
            s.add_effect(SmallVec::from_elem(ids[who], 1), effect, duration);
            (s, ids)
        };
        let (plain, ids) = build(0, 0, boost(1), Duration::EndOfTurn);
        let fingerprint = |s: &GameState| {
            s.continuous()
                .effects()
                .iter()
                .map(|e: &ContinuousEffect| e.timestamp)
                .collect::<Vec<_>>()
        };

        // Only the effect's timestamp differs: the same key, a different hash.
        let (later, _) = build(5, 0, boost(1), Duration::EndOfTurn);
        assert_ne!(fingerprint(&plain), fingerprint(&later));
        assert_eq!(key(&plain), key(&later));
        assert_ne!(
            crate::hash::stable_hash(&plain),
            crate::hash::stable_hash(&later)
        );

        // Each of the other parts of an effect is in the key.
        let (other_object, _) = build(0, 1, boost(1), Duration::EndOfTurn);
        let (other_effect, _) = build(0, 0, boost(2), Duration::EndOfTurn);
        let (other_duration, _) = build(0, 0, boost(1), Duration::Permanent);
        let (keywords, _) = build(
            0,
            0,
            LayerEffect::GrantKeywords(Keywords::default()),
            Duration::EndOfTurn,
        );
        let (subtype, _) = build(0, 0, LayerEffect::AddSubtype(3), Duration::EndOfTurn);
        let (control, _) = build(
            0,
            0,
            LayerEffect::Control {
                to: PlayerId(1),
                from: PlayerId(0),
            },
            Duration::EndOfTurn,
        );
        let (copy, _) = build(
            0,
            0,
            LayerEffect::Copy(crate::state::continuous::CopyValues {
                card: DefId(1),
                keywords: Keywords::default(),
                subtypes: SmallVec::new(),
                granted: SmallVec::new(),
            }),
            Duration::EndOfTurn,
        );
        // What an object is attached to, and whether it is a copy.
        let (mut attached, _) = build(0, 0, boost(1), Duration::EndOfTurn);
        attached.set_attached(ids[0], Some(ids[1]));
        let (mut copied, _) = build(0, 0, boost(1), Duration::EndOfTurn);
        if let Some(o) = copied.objects.get_mut(ids[0]) {
            assert!(!o.is_copy());
            o.set_copy(true);
            assert!(o.is_copy());
        }
        let keys = [
            key(&plain),
            key(&other_object),
            key(&other_effect),
            key(&other_duration),
            key(&keywords),
            key(&subtype),
            key(&control),
            key(&copy),
            key(&attached),
            key(&copied),
        ];
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b, "{keys:?}");
            }
        }
        // An effect or none: a different key.
        let none = GameState::new(GameRules::default(), 2, GameRng::new(1));
        assert_ne!(key(&none), key(&plain));
    }

    #[test] // P16, decided 13
    fn the_loop_key_holds_phasing_links_casts_and_copies() {
        use crate::card::{AbilityRef, AbilitySlot, Keywords};
        use crate::hash::StableHasher;
        use crate::options::GameRules;
        use crate::procs::effect::Known;
        use crate::rng::GameRng;
        use crate::state::{
            GameState, PendingTrigger, Place, PlayerRule, RuleEnd, StackItem, TriggerInfo, ZoneId,
        };
        use mettle_types::hash_ids_by_slot;

        let key = |s: &GameState| {
            hash_ids_by_slot(|| {
                let mut h = StableHasher::default();
                s.hash_loop_key(&mut h);
                h.finish()
            })
        };
        let (p0, p1) = (PlayerId(0), PlayerId(1));
        // Two permanents, a spell and a waiting triggered ability.
        let mut base = GameState::new(GameRules::default(), 2, GameRng::new(1));
        let ids: Vec<ObjectId> = (0..3).map(|_| base.objects.alloc(obj())).collect();
        for &id in &ids[..2] {
            base.zones.insert(id, ZoneId::Battlefield, Place::Top);
        }
        base.zones.insert(ids[2], ZoneId::Stack, Place::Top);
        let ability = AbilityRef {
            card: DefId(0),
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        base.push_ability_item(StackItem::new_ability(
            ids[2],
            p0,
            ability,
            ZoneId::Hand(p0),
        ));
        base.push_pending_trigger(PendingTrigger {
            source: ids[0],
            ability,
            controller: p0,
            info: TriggerInfo::default(),
            delayed: None,
            source_lki: None,
        });
        let with = |change: &dyn Fn(&mut GameState)| {
            let mut s = base.clone();
            change(&mut s);
            s
        };

        // This turn's spells: neither their order nor how often counts.
        let cast = |list: &'static [(u8, u32)]| {
            with(&move |s| {
                for &(p, d) in list {
                    s.turn_mut().record_cast(PlayerId(p), DefId(d));
                }
            })
        };
        assert_eq!(key(&cast(&[(0, 1), (1, 2)])), key(&cast(&[(1, 2), (0, 1)])));
        assert_eq!(key(&cast(&[(0, 1)])), key(&cast(&[(0, 1), (0, 1)])));
        assert_ne!(key(&cast(&[(0, 1)])), key(&base));
        assert_ne!(key(&cast(&[(0, 1)])), key(&cast(&[(1, 1)])));

        // A source's last known information is not in it.
        let known = Known {
            power: 2,
            toughness: 2,
            controller: p0,
            owner: p0,
            card: DefId(0),
            mana_value: 2,
            copiable: DefId(0),
            types: 0,
            supertypes: 0,
            colors: Default::default(),
            abilities: true,
            keywords: Keywords::default(),
            tapped: false,
        };
        let seen = with(&|s| {
            if let Some(item) = s.stack_item_mut(ids[2]) {
                item.set_source_lki(known);
            }
            if let Some(mut t) = s.take_pending_trigger(0) {
                t.source_lki = Some(Box::new(known));
                s.push_pending_trigger(t);
            }
        });
        assert_ne!(seen, base);
        assert_eq!(key(&seen), key(&base));

        // Phasing (and its host), links, a copy's mark and player rules are.
        let keys = [
            key(&base),
            key(&with(&|s| s.phase_out(ids[1], None))),
            key(&with(&|s| s.phase_out(ids[1], Some(ids[0])))),
            key(&with(&|s| {
                s.links_mut().set(ids[0], 0, SmallVec::from_elem(ids[1], 1));
            })),
            key(&with(&|s| {
                if let Some(o) = s.objects.get_mut(ids[0]) {
                    o.set_copy(true);
                }
            })),
            key(&with(&|s| {
                s.player_mut(p1)
                    .add_rule(PlayerRule::LifeCantChange, RuleEnd::EndOfTurn);
            })),
        ];
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b, "{keys:?}");
            }
        }
    }

    #[test]
    fn setters_change_the_object() {
        let mut o = obj();
        o.set_tapped(true);
        o.set_knowledge(Knowledge {
            identity: PlayerSet::all(2),
            position: PlayerSet::empty(),
        });
        assert!(o.tapped());
        assert_eq!(o.knowledge().identity, PlayerSet::all(2));
        assert_eq!(o.face(), FaceState::default());
    }

    #[test] // CR 302.6, CR 400.7: the turn it came under its controller's control
    fn objects_remember_when_their_controller_got_them() {
        use crate::procs::MoveRequest;
        use crate::state::ZoneId;
        use crate::testing::{MURDER, def_a, e4a, main_phase_in, pass_until, put};
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        pass_until(&mut g, |g| g.state().turn().number() == 3);
        let bear = put(&mut g, def_a("Test Bear"), PlayerId(0), ZoneId::Battlefield);
        let since = |g: &crate::game::Game, id| g.state().object(id).map(GameObject::control_since);
        assert_eq!(since(&g, bear), Some(3));
        // A new object each time it changes zone: the turn it came back.
        let dead = g
            .move_object(MoveRequest::new(bear, ZoneId::Graveyard(PlayerId(0))))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        pass_until(&mut g, |g| g.state().turn().number() == 4);
        let back = g
            .move_object(MoveRequest::new(dead, ZoneId::Battlefield))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(since(&g, back), Some(4));
    }
}
