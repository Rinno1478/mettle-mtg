//! Game setup and options.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{DefId, PlayerId};

/// Rules constants of the format being played.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameRules {
    pub starting_life: i64,
    pub starting_hand_size: u32,
    pub max_hand_size: u32,
}

impl Default for GameRules {
    /// CR 103.4 (20 life), CR 103.5 (seven cards), CR 402.2 (maximum hand size).
    fn default() -> Self {
        GameRules {
            starting_life: 20,
            starting_hand_size: 7,
            max_hand_size: 7,
        }
    }
}

impl GameRules {
    /// Commander: 40 starting life (CR 103.4c).
    pub fn commander() -> GameRules {
        GameRules {
            starting_life: 40,
            ..GameRules::default()
        }
    }
}

/// Caps that abort a game instead of letting it run on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameLimits {
    pub max_turns: Option<u32>,
    pub max_turns_per_player: Option<u32>,
    pub max_decisions: Option<u64>,
}

/// Options that do not change the game's value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOptions {
    pub log_events: bool,
    pub limits: GameLimits,
}

/// Everything needed to start a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSetup {
    pub rules: GameRules,
    pub options: GameOptions,
    pub decks: Vec<Vec<DefId>>,
    pub seed: u64,
    pub first_player: Option<PlayerId>,
    /// Each seat's commanders (CR 903.3), not part of its deck; empty
    /// outside Commander games. Only the lists of seats that have a deck
    /// create commanders: any lists beyond the number of decks are checked
    /// as the others are, but make nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commanders: Vec<Vec<DefId>>,
}

/// Why a setup was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SetupError {
    #[error("a game needs at least 2 players, got {0}")]
    TooFewPlayers(usize),
    #[error("a game takes at most 8 players, got {0}")]
    TooManyPlayers(usize),
    #[error("seat {seat} has a card ({def:?}) that is not in the pool")]
    UnknownDef { seat: usize, def: DefId },
    #[error("first player {0} is not a seat of this game")]
    BadFirstPlayer(PlayerId),
    #[error("seat {seat} has {count} commanders; at most 2 are allowed (CR 903.3, 702.124)")]
    TooManyCommanders { seat: usize, count: usize },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let r = GameRules::default();
        assert_eq!(
            (r.starting_life, r.starting_hand_size, r.max_hand_size),
            (20, 7, 7)
        );
        assert_eq!(GameRules::commander().starting_life, 40);
        assert_eq!(GameOptions::default().limits, GameLimits::default());
        assert!(!GameOptions::default().log_events);
    }
}
