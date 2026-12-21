//! Triggered abilities waiting to go on the stack (CR 603.3), in the order
//! they were found (decided 6, 7). Plan E4b's Task 5 adds the delayed
//! triggers (CR 603.7) here.

use crate::card::AbilityRef;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::Known;
use crate::state::ManaPool;

/// What the ability saw when it triggered (CR 603.2): the triggering object
/// and player, the amount of life gained or lost, the mana a permanent was
/// tapped for, the ability that made something a target, and for a dies
/// trigger what the object last was on the battlefield (CR 603.10a).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct TriggerInfo {
    pub(crate) object: Option<ObjectId>,
    pub(crate) player: Option<PlayerId>,
    pub(crate) amount: u32,
    pub(crate) mana: Option<ManaPool>,
    pub(crate) ability: Option<AbilityRef>,
    pub(crate) lki: Option<(ObjectId, Known)>,
}

/// A triggered ability waiting to be put on the stack (CR 603.3): its
/// source (maybe gone: a dies trigger looks back, CR 603.10a), the ability,
/// and its controller as it triggered (CR 603.3a).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PendingTrigger {
    pub(crate) source: ObjectId,
    pub(crate) ability: AbilityRef,
    pub(crate) controller: PlayerId,
    pub(crate) info: TriggerInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Triggers {
    /// In the order the abilities triggered (decided 6).
    pending: Vec<PendingTrigger>,
}

impl Triggers {
    /// CR 603.2: an ability triggered; it waits after those found before it.
    pub(crate) fn push(&mut self, t: PendingTrigger) {
        self.pending.push(t);
    }

    /// The triggered abilities waiting, in the order they triggered.
    pub(crate) fn pending(&self) -> &[PendingTrigger] {
        &self.pending
    }

    /// The `i`-th waiting ability leaves the queue; the others keep their
    /// order.
    pub(crate) fn take(&mut self, i: usize) -> Option<PendingTrigger> {
        (i < self.pending.len()).then(|| self.pending.remove(i))
    }

    /// CR 800.4a: the abilities `p` controls cease to exist.
    pub(crate) fn forget_controlled_by(&mut self, p: PlayerId) {
        self.pending.retain(|t| t.controller != p);
    }
}
