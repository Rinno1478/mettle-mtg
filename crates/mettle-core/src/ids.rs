//! Small id types and the seat set.

use serde::{Deserialize, Serialize};

pub use mettle_types::{ObjectId, PlayerId};

/// Index of a card definition inside a card pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DefId(pub u32);

/// Index into the name table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NameId(pub u32);

/// Turn number, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TurnId(pub u32);

/// Sequence number of a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DecisionId(pub u64);

/// A set of seats (up to 8).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct PlayerSet(u8);

impl PlayerSet {
    pub const fn empty() -> PlayerSet {
        PlayerSet(0)
    }

    /// The first `seats` seats (clamped to 8).
    pub fn all(seats: usize) -> PlayerSet {
        let n = seats.min(8);
        PlayerSet(u8::try_from((1u16 << n) - 1).unwrap_or(u8::MAX))
    }

    /// Adds a seat; seats of 8 or more are ignored.
    pub fn with(self, p: PlayerId) -> PlayerSet {
        if p.0 >= 8 {
            return self;
        }
        PlayerSet(self.0 | (1 << p.0))
    }

    pub fn contains(self, p: PlayerId) -> bool {
        p.0 < 8 && self.0 & (1 << p.0) != 0
    }

    pub fn union(self, other: PlayerSet) -> PlayerSet {
        PlayerSet(self.0 | other.0)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Seats in seat order.
    pub fn iter(self) -> impl Iterator<Item = PlayerId> {
        (0u8..8)
            .filter(move |i| self.0 & (1 << i) != 0)
            .map(PlayerId)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_sets() {
        let s = PlayerSet::empty().with(PlayerId(0)).with(PlayerId(2));
        assert!(s.contains(PlayerId(2)) && !s.contains(PlayerId(1)));
        assert_eq!(s.iter().collect::<Vec<_>>(), vec![PlayerId(0), PlayerId(2)]);
        assert_eq!(PlayerSet::all(3), s.with(PlayerId(1)));
        assert_eq!(PlayerSet::all(8).iter().count(), 8);
        assert!(PlayerSet::empty().is_empty());
    }
}
