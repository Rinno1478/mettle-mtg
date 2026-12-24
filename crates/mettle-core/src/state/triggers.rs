//! Triggered abilities waiting to go on the stack (CR 603.3), in the order
//! they were found, and the delayed triggered abilities not yet triggered
//! (CR 603.7), in the order they were made (decided 6, 7).

use std::hash::{Hash, Hasher};

use crate::card::effect::Path;
use crate::card::{AbilityRef, TriggerWhen};
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, Known};
use crate::state::ManaPool;

/// What the ability saw when it triggered (CR 603.2): the triggering object
/// and player, the amount of life gained or lost, the mana a permanent was
/// tapped for, the ability that made something a target, and for a dies
/// trigger, or a trigger on tapping for mana whose source its own cost
/// sacrificed, what the object last was on the battlefield (CR 603.10a,
/// 113.7a).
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
/// and its controller as it triggered (CR 603.3a). A delayed triggered
/// ability's source, ability and controller are those of the ability that
/// made it (CR 603.7d, 603.7e, L8), and it carries what it runs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PendingTrigger {
    pub(crate) source: ObjectId,
    pub(crate) ability: AbilityRef,
    pub(crate) controller: PlayerId,
    pub(crate) info: TriggerInfo,
    pub(crate) delayed: Option<Box<DelayedTrigger>>,
    /// What its source last was, if it left the battlefield while this
    /// waited (CR 608.2h, 113.7a).
    pub(crate) source_lki: Option<Box<Known>>,
}

/// A delayed triggered ability (CR 603.7) an effect made (L8): what it
/// triggers on, the context of the effect that made it (its source,
/// controller and ability, CR 603.7d, 603.7e; its targets, X and what it
/// knew of the objects it moved, CR 608.2h), and the path of its effect in
/// that ability's effect tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DelayedTrigger {
    pub(crate) when: TriggerWhen,
    pub(crate) ctx: EffectCtx,
    pub(crate) path: Path,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Triggers {
    /// In the order the abilities triggered (decided 6).
    pending: Vec<PendingTrigger>,
    /// In the order they were made (decided 6).
    delayed: Vec<DelayedTrigger>,
}

impl Triggers {
    /// CR 603.2: an ability triggered; it waits after those found before it.
    pub(crate) fn push(&mut self, t: PendingTrigger) {
        self.pending.push(t);
    }

    /// CR 603.7a: an effect made a delayed triggered ability; it is looked
    /// at after those made before it.
    pub(crate) fn push_delayed(&mut self, d: DelayedTrigger) {
        self.delayed.push(d);
    }

    /// The delayed triggered abilities not yet triggered, in the order they
    /// were made.
    pub(crate) fn delayed(&self) -> &[DelayedTrigger] {
        &self.delayed
    }

    /// CR 603.7b: the `i`-th delayed triggered ability triggered, so it
    /// leaves the list; the others keep their order.
    pub(crate) fn take_delayed(&mut self, i: usize) -> Option<DelayedTrigger> {
        (i < self.delayed.len()).then(|| self.delayed.remove(i))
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

    /// CR 608.2h: `source` left the battlefield, where it last was `k`; its
    /// abilities waiting that don't yet know this remember it.
    pub(crate) fn remember_source(&mut self, source: ObjectId, k: Known) {
        for t in &mut self.pending {
            if t.source == source && t.source_lki.is_none() {
                t.source_lki = Some(Box::new(k));
            }
        }
    }

    /// Decided 13: hashes what a loop's key takes: both lists, but the
    /// sources' last known information.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        // Every field named: a new one must be decided here.
        let Triggers {
            pending,
            delayed: waiting,
        } = self;
        pending.len().hash(h);
        for t in pending {
            let PendingTrigger {
                source,
                ability,
                controller,
                info,
                delayed,
                source_lki: _,
            } = t;
            (source, ability, controller, info, delayed).hash(h);
        }
        waiting.hash(h);
    }

    /// CR 800.4a: the abilities `p` controls cease to exist, the delayed
    /// ones too (L8).
    pub(crate) fn forget_controlled_by(&mut self, p: PlayerId) {
        self.pending.retain(|t| t.controller != p);
        self.delayed.retain(|d| d.ctx.controller != p);
    }
}
