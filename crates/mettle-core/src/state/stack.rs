//! The stack (CR 405): the spells on it, bottom first, with what was chosen
//! as each was cast. The stack zone holds the same objects in the same order;
//! only the zone-change pipeline adds an item, and an item goes when its
//! object leaves the zone (Q50).

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::ids::{ObjectId, PlayerId};
use crate::state::ZoneId;

/// A target (CR 115.1). An object target keeps the id it had when chosen (CR 400.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Target {
    Player(PlayerId),
    Object(ObjectId),
}

/// What was chosen as a spell was cast (design §5.2); plan E3b adds costs and X.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CastInfo {
    from: ZoneId,
    face: u8,
    targets: SmallVec<[Target; 1]>,
    slots: SmallVec<[u8; 1]>,
    modes: SmallVec<[u8; 2]>,
}

impl CastInfo {
    /// A spell cast from `from` with face `face` up, nothing chosen yet.
    pub(crate) fn new(from: ZoneId, face: u8) -> CastInfo {
        CastInfo {
            from,
            face,
            targets: SmallVec::new(),
            slots: SmallVec::new(),
            modes: SmallVec::new(),
        }
    }

    /// The zone the card was cast from (CR 601.2a).
    pub fn from(&self) -> ZoneId {
        self.from
    }

    pub fn face(&self) -> u8 {
        self.face
    }

    pub fn targets(&self) -> &[Target] {
        &self.targets
    }

    /// The target slot of each entry of `targets` (CR 601.2c).
    pub fn slots(&self) -> &[u8] {
        &self.slots
    }

    pub(crate) fn add_target(&mut self, target: Target, slot: u8) {
        self.targets.push(target);
        self.slots.push(slot);
    }

    /// The chosen modes, ascending (CR 700.2a).
    pub fn modes(&self) -> &[u8] {
        &self.modes
    }

    /// Adds mode `m`, keeping the modes ascending: they run in printed order
    /// whatever order they were chosen in (CR 700.2a, H13).
    pub(crate) fn add_mode(&mut self, m: u8) {
        let at = self.modes.partition_point(|&x| x < m);
        self.modes.insert(at, m);
    }
}

/// A spell on the stack (CR 405.1). Plan E3 adds abilities.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StackItem {
    object: ObjectId,
    controller: PlayerId,
    cast: CastInfo,
}

impl StackItem {
    pub(crate) fn new(object: ObjectId, controller: PlayerId, cast: CastInfo) -> StackItem {
        StackItem {
            object,
            controller,
            cast,
        }
    }

    pub fn object(&self) -> ObjectId {
        self.object
    }

    pub fn controller(&self) -> PlayerId {
        self.controller
    }

    pub fn cast(&self) -> &CastInfo {
        &self.cast
    }

    pub(crate) fn cast_mut(&mut self) -> &mut CastInfo {
        &mut self.cast
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Stack {
    /// Bottom first (CR 405.2: each new item goes on top).
    items: Vec<StackItem>,
}

impl Stack {
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Bottom first.
    pub(crate) fn items(&self) -> &[StackItem] {
        &self.items
    }

    pub(crate) fn top(&self) -> Option<&StackItem> {
        self.items.last()
    }

    pub(crate) fn item_mut(&mut self, object: ObjectId) -> Option<&mut StackItem> {
        self.items.iter_mut().find(|i| i.object == object)
    }

    pub(crate) fn push(&mut self, item: StackItem) {
        self.items.push(item);
    }

    /// Q50 (3): the object left the stack zone; its item goes with it.
    pub(crate) fn forget(&mut self, object: ObjectId) -> Option<StackItem> {
        let i = self.items.iter().position(|item| item.object == object)?;
        Some(self.items.remove(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ZoneId;
    use crate::testing::{BOLT, MURDER, RENEWAL, main_phase, put};

    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 405.2, CR 601.2a, CR 601.2c
    fn the_last_spell_cast_is_on_top_and_keeps_its_chosen_targets() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P2, ZoneId::Stack);
        let renewal = put(&mut g, RENEWAL, P3, ZoneId::Stack);
        g.state_mut()
            .stack_item_mut(bolt)
            .unwrap_or_else(|| panic!("no item"))
            .cast_mut()
            .add_target(Target::Player(P3), 0);
        assert_eq!(g.state().stack.top().map(StackItem::object), Some(renewal));
        let cast = g.state().stack()[0].cast();
        assert_eq!(
            (cast.from(), cast.face(), cast.targets(), cast.slots()),
            (ZoneId::Hand(P2), 0, &[Target::Player(P3)][..], &[0][..])
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 700.2a
    fn modes_are_kept_ascending_whatever_order_they_are_chosen_in() {
        let mut cast = CastInfo::new(ZoneId::Hand(P2), 0);
        assert!(cast.modes().is_empty());
        for m in [2, 0, 1] {
            cast.add_mode(m);
        }
        assert_eq!(cast.modes(), [0, 1, 2]);
    }

    #[test] // CR 800.4a
    fn a_player_leaving_takes_their_spells_off_the_stack() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P2, ZoneId::Stack);
        put(&mut g, RENEWAL, P3, ZoneId::Stack);
        assert!(g.concede(P2));
        assert_eq!(
            g.state()
                .stack()
                .iter()
                .map(StackItem::controller)
                .collect::<Vec<_>>(),
            vec![P3]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
