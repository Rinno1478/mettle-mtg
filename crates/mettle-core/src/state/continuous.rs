//! Continuous effects (CR 611) and the timestamp counter (CR 613.7).
//!
//! One counter hands out every timestamp: an object's when it enters a zone
//! (CR 613.7d), a new one when an Aura or Equipment is attached to another
//! object (CR 613.7e) and an effect's when a spell or ability makes it
//! (CR 613.7b). The effects saved here are the ones a resolution made
//! (decided 6); the layers' result is not stored (decided 5).

use std::hash::{Hash, Hasher};

use smallvec::SmallVec;

use crate::card::{AbilityRef, Keywords};
use crate::ids::{DefId, ObjectId, PlayerId};

/// The saved continuous effects, in the order they were made (so in
/// timestamp order), and the timestamp counter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Continuous {
    timestamp: u64,
    effects: Vec<ContinuousEffect>,
}

/// One effect a spell or ability made, with the objects it affects, fixed
/// when it was made (CR 611.2c).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ContinuousEffect {
    pub(crate) timestamp: u64,
    pub(crate) affected: SmallVec<[ObjectId; 1]>,
    pub(crate) effect: LayerEffect,
    pub(crate) duration: Duration,
}

/// What an effect does, by the layer it applies in (CR 613.1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum LayerEffect {
    /// Layer 1, CR 707.2.
    Copy(CopyValues),
    /// Layer 2. `to` took control of the object from `from`; `from` is kept
    /// to revert (decided 9, CR 613.1b).
    Control { to: PlayerId, from: PlayerId },
    /// Layer 4, CR 701.47a.
    AddSubtype(u32),
    /// Layer 6.
    GrantKeywords(Keywords),
    /// Layer 7c.
    ModifyPt { power: i32, toughness: i32 },
}

/// The copiable values a copy effect gives (CR 707.2): the definition it
/// copies, and what it gets as an exception (CR 707.9a): keywords, subtypes
/// and abilities.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct CopyValues {
    pub(crate) card: DefId,
    pub(crate) keywords: Keywords,
    /// CR 707.9a: the subtypes added.
    pub(crate) subtypes: SmallVec<[u32; 1]>,
    /// CR 707.9a, CR 707.9b: the abilities added, a copy of a copy's twice.
    pub(crate) granted: SmallVec<[AbilityRef; 1]>,
}

/// How long an effect lasts (CR 611.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Duration {
    /// "Until end of turn" (CR 514.2).
    EndOfTurn,
    /// It has no end, while any object it affects remains.
    Permanent,
}

impl Continuous {
    /// CR 613.7d: timestamps are handed out in increasing order, from 1.
    pub(crate) fn next_timestamp(&mut self) -> u64 {
        self.timestamp += 1;
        self.timestamp
    }

    /// The saved effects, in the order they were made.
    pub(crate) fn effects(&self) -> &[ContinuousEffect] {
        &self.effects
    }

    /// Whether any effect but a change of control is saved (decided 5): the
    /// layers have something to apply.
    pub(crate) fn has_layer_effects(&self) -> bool {
        self.effects
            .iter()
            .any(|e| !matches!(e.effect, LayerEffect::Control { .. }))
    }

    /// CR 613.7b: saves an effect with the next timestamp.
    pub(crate) fn add(
        &mut self,
        affected: SmallVec<[ObjectId; 1]>,
        effect: LayerEffect,
        duration: Duration,
    ) {
        let timestamp = self.next_timestamp();
        self.effects.push(ContinuousEffect {
            timestamp,
            affected,
            effect,
            duration,
        });
    }

    /// Drops the effects `ending` picks and those with no affected object
    /// left (`exists`; N8); returns the changes of control it dropped, in
    /// the order they were made.
    pub(crate) fn end(
        &mut self,
        ending: impl Fn(&ContinuousEffect) -> bool,
        exists: impl Fn(ObjectId) -> bool,
    ) -> Vec<ContinuousEffect> {
        let mut ended_control = Vec::new();
        self.effects.retain(|e| {
            if ending(e) {
                if matches!(e.effect, LayerEffect::Control { .. }) {
                    ended_control.push(e.clone());
                }
                return false;
            }
            e.affected.iter().any(|&id| exists(id))
        });
        ended_control
    }

    /// CR 613.1b: the controller an object has with no change of control is
    /// the `from` of the oldest one. When changes of control that ended
    /// (`ended`, in the order made) were all older than the ones still
    /// saved for an object, the oldest saved one takes over that `from`, so
    /// the base is not lost when the saved ones end later.
    pub(crate) fn keep_base_controller(&mut self, ended: &[ContinuousEffect]) {
        let mut done: SmallVec<[ObjectId; 2]> = SmallVec::new();
        for e in ended {
            let LayerEffect::Control { from, .. } = e.effect else {
                continue;
            };
            for &id in &e.affected {
                if done.contains(&id) {
                    continue;
                }
                done.push(id);
                // `ended` is in the order made: `e` is the object's oldest.
                let oldest_saved = self
                    .effects
                    .iter_mut()
                    .filter(|s| s.affected.contains(&id))
                    .filter(|s| matches!(s.effect, LayerEffect::Control { .. }))
                    .min_by_key(|s| s.timestamp);
                if let Some(saved) = oldest_saved
                    && saved.timestamp > e.timestamp
                    && let LayerEffect::Control { to, .. } = saved.effect
                {
                    saved.effect = LayerEffect::Control { to, from };
                }
            }
        }
    }

    /// The `to` of the newest change of control still saved for `id`.
    pub(crate) fn latest_controller(&self, id: ObjectId) -> Option<PlayerId> {
        self.effects
            .iter()
            .filter(|e| e.affected.contains(&id))
            .filter_map(|e| match e.effect {
                LayerEffect::Control { to, .. } => Some((e.timestamp, to)),
                _ => None,
            })
            .max_by_key(|&(t, _)| t)
            .map(|(_, to)| to)
    }

    /// Decided 17 (N16): hashes what a loop's key takes: each effect's
    /// `(affected, effect, duration)`, not its timestamp nor the counter. The
    /// ids hash by slot inside `hash_ids_by_slot`.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        // Every field named: a new one must be decided here.
        let Continuous {
            timestamp: _,
            effects,
        } = self;
        effects.len().hash(h);
        for e in effects {
            let ContinuousEffect {
                timestamp: _,
                affected,
                effect,
                duration,
            } = e;
            (affected, effect, duration).hash(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn one(index: u32) -> SmallVec<[ObjectId; 1]> {
        SmallVec::from_elem(
            ObjectId {
                index,
                generation: 0,
            },
            1,
        )
    }

    #[test] // CR 613.7b: effects and objects share one counter
    fn an_effect_takes_the_next_timestamp() {
        let mut c = Continuous::default();
        assert_eq!(c.next_timestamp(), 1);
        c.add(one(0), LayerEffect::AddSubtype(1), Duration::Permanent);
        c.add(one(0), LayerEffect::AddSubtype(2), Duration::Permanent);
        assert_eq!(c.next_timestamp(), 4);
        let stamps: Vec<u64> = c.effects().iter().map(|e| e.timestamp).collect();
        assert_eq!(stamps, [2, 3]);
    }

    #[test] // decided 5: a change of control alone leaves the layers nothing to do
    fn only_a_change_of_control_is_no_layer_effect() {
        let mut c = Continuous::default();
        assert!(!c.has_layer_effects());
        c.add(
            one(0),
            LayerEffect::Control { to: P2, from: P1 },
            Duration::EndOfTurn,
        );
        assert!(!c.has_layer_effects());
        for effect in [
            LayerEffect::Copy(CopyValues {
                card: DefId(0),
                keywords: Keywords::default(),
                subtypes: SmallVec::new(),
                granted: SmallVec::new(),
            }),
            LayerEffect::AddSubtype(0),
            LayerEffect::GrantKeywords(Keywords::default()),
            LayerEffect::ModifyPt {
                power: 0,
                toughness: 0,
            },
        ] {
            let mut with = c.clone();
            let what = format!("{effect:?}");
            with.add(one(1), effect, Duration::Permanent);
            assert!(with.has_layer_effects(), "{what}");
        }
    }
}
