//! Game objects (CR 109) in a generational arena (CR 400.7).

use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    /// The number of the turn it came under its controller's control (CR 302.6).
    pub fn control_since(&self) -> u32 {
        self.control_since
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
        }
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by plan E4d: a change of control (decided 4); tests use it now"
        )
    )]
    pub(crate) fn set_control_since(&mut self, turn: u32) {
        self.control_since = turn;
    }

    pub(crate) fn set_card(&mut self, card: DefId) {
        self.card = card;
    }

    pub(crate) fn set_tapped(&mut self, tapped: bool) {
        self.tapped = tapped;
    }

    pub(crate) fn set_knowledge(&mut self, knowledge: Knowledge) {
        self.knowledge = knowledge;
    }

    pub(crate) fn add_damage(&mut self, amount: u32) {
        self.damage = self.damage.saturating_add(amount);
    }

    pub(crate) fn clear_damage(&mut self) {
        self.damage = 0;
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
            .unwrap_or_else(|| panic!("no move"));
        pass_until(&mut g, |g| g.state().turn().number() == 4);
        let back = g
            .move_object(MoveRequest::new(dead, ZoneId::Battlefield))
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(since(&g, back), Some(4));
    }
}
