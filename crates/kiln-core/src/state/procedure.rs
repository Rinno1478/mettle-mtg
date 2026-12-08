//! The state of the game's procedure: its result and its random stream.
//! Task 5 adds the task stack and the pending decision.

use serde::{Deserialize, Serialize};

use crate::ids::PlayerId;
use crate::rng::GameRng;

/// How a game ended in a draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrawReason {
    /// CR 104.4a: all remaining players lost at once.
    AllLost,
    /// CR 104.4b: a loop of mandatory actions.
    Loop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AbortReason {
    TurnLimit,
    OwnTurnLimit,
    DecisionLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameResult {
    Win { winner: PlayerId, turn: u32 },
    Draw { reason: DrawReason, turn: u32 },
    Aborted { reason: AbortReason, turn: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Procedure {
    result: Option<GameResult>,
    rng: GameRng,
}

impl Procedure {
    pub(crate) fn new(rng: GameRng) -> Procedure {
        Procedure { result: None, rng }
    }

    pub(crate) fn result(&self) -> Option<&GameResult> {
        self.result.as_ref()
    }

    pub(crate) fn set_result(&mut self, result: GameResult) {
        self.result = Some(result);
    }

    pub(crate) fn rng_mut(&mut self) -> &mut GameRng {
        &mut self.rng
    }
}
