//! The decision form (ADR-0004). The engine runs until a player must choose,
//! then exposes one [`PendingDecision`] whose options are the complete legal
//! set. Every decision is "pick one of N": a [`Choice`] names the decision and
//! an option index. Where a decline exists, it is option 0. Until the switch
//! from the old engine, the kinds, the order of the options and their labels
//! are the old engine's.

use mettle_types::CrRef;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use thiserror::Error;

use crate::card::{AbilityRef, ManaBag, ManaType};
use crate::ids::{DecisionId, ObjectId, PlayerId};

/// A player's answer: an option of the named decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Choice {
    pub decision: DecisionId,
    pub option: u32,
}

/// An action available while holding priority (CR 117.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    /// CR 117.3d
    Pass,
    /// A special action (CR 116.2a, CR 305.1).
    PlayLand(ObjectId),
    /// Activate a mana ability (CR 605.3a) of `source`.
    ActivateMana {
        source: ObjectId,
        ability: AbilityRef,
    },
}

/// One way to pay a mana cost (CR 601.2g–h): sources to activate, in order,
/// then the mana spent from the pool by ManaType index.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaymentPlan {
    pub activations: SmallVec<[(ObjectId, AbilityRef, ManaBag); 8]>,
    pub spend: [u32; 6],
}

/// One step of paying by hand (CR 601.2g).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaStep {
    /// Activate `source`'s mana ability `ability` for the outcome `bag`.
    Activate {
        source: ObjectId,
        ability: AbilityRef,
        bag: ManaBag,
    },
    /// Spend one mana of this type from the pool.
    Spend(ManaType),
}

/// What is being decided, with the legal options.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DecisionKind {
    /// CR 103.5: option 0 keeps, option 1 takes a mulligan.
    Mulligan { mulligans_taken: u32 },
    /// CR 103.5: put one card from the hand on the bottom of the library
    /// (`remaining` to go, this one included).
    BottomCard {
        remaining: u32,
        cards: Vec<ObjectId>,
    },
    /// CR 117: `actions[0]` is always [`Action::Pass`].
    Priority { actions: Vec<Action> },
    /// CR 514.1: discard one card (`remaining` to go, this one included).
    Discard {
        remaining: u32,
        cards: Vec<ObjectId>,
    },
}

impl DecisionKind {
    /// The kind's name (the old engine's variant name).
    pub fn tag(&self) -> &'static str {
        match self {
            DecisionKind::Mulligan { .. } => "Mulligan",
            DecisionKind::BottomCard { .. } => "BottomCard",
            DecisionKind::Priority { .. } => "Priority",
            DecisionKind::Discard { .. } => "Discard",
        }
    }
}

/// A decision awaiting a [`Choice`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub kind: DecisionKind,
    /// The rule that asks for the decision.
    pub cr: CrRef,
}

impl PendingDecision {
    pub fn option_count(&self) -> usize {
        match &self.kind {
            DecisionKind::Mulligan { .. } => 2,
            DecisionKind::BottomCard { cards, .. } | DecisionKind::Discard { cards, .. } => {
                cards.len()
            }
            DecisionKind::Priority { actions } => actions.len(),
        }
    }

    /// Whether option 0 declines: keeping a hand, or passing priority.
    pub fn has_decline(&self) -> bool {
        matches!(
            self.kind,
            DecisionKind::Mulligan { .. } | DecisionKind::Priority { .. }
        )
    }
}

/// Why a choice was rejected. The game does not change.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ChoiceError {
    #[error("no decision is pending (the game is over)")]
    NoDecision,
    #[error("choice answers decision {got:?} but decision {expected:?} is pending")]
    WrongDecision {
        expected: DecisionId,
        got: DecisionId,
    },
    #[error("option {option} is out of range; decision {decision:?} has {count} options")]
    OutOfRange {
        decision: DecisionId,
        option: u32,
        count: usize,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cr;

    fn pending(kind: DecisionKind) -> PendingDecision {
        PendingDecision {
            id: DecisionId(0),
            player: PlayerId(0),
            kind,
            cr: cr::PRIORITY,
        }
    }

    #[test]
    fn counts_tags_and_declines() {
        let id = ObjectId {
            index: 0,
            generation: 0,
        };
        let cases = [
            (
                DecisionKind::Mulligan { mulligans_taken: 0 },
                "Mulligan",
                2,
                true,
            ),
            (
                DecisionKind::BottomCard {
                    remaining: 1,
                    cards: vec![id; 3],
                },
                "BottomCard",
                3,
                false,
            ),
            (
                DecisionKind::Priority {
                    actions: vec![Action::Pass, Action::PlayLand(id)],
                },
                "Priority",
                2,
                true,
            ),
            (
                DecisionKind::Discard {
                    remaining: 2,
                    cards: vec![id; 9],
                },
                "Discard",
                9,
                false,
            ),
        ];
        for (kind, tag, count, decline) in cases {
            assert_eq!(kind.tag(), tag);
            let d = pending(kind);
            assert_eq!(
                (d.option_count(), d.has_decline()),
                (count, decline),
                "{tag}"
            );
        }
    }
}
