//! The state of the game's procedure: the task stack, the pending decision,
//! the result and the random stream.

use mettle_types::CrRef;
use serde::{Deserialize, Serialize};

use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::Task;
use crate::ids::{DecisionId, PlayerId};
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
    /// Suspended procedures; the last is on top.
    tasks: Vec<Task>,
    pending: Option<PendingDecision>,
    /// The id the next decision gets.
    next_decision: u64,
}

impl Procedure {
    pub(crate) fn new(rng: GameRng) -> Procedure {
        Procedure {
            result: None,
            rng,
            tasks: Vec::new(),
            pending: None,
            next_decision: 0,
        }
    }

    pub(crate) fn result(&self) -> Option<&GameResult> {
        self.result.as_ref()
    }

    /// Records the result and drops the pending decision and every task.
    pub(crate) fn end(&mut self, result: GameResult) {
        self.result = Some(result);
        self.pending = None;
        self.tasks.clear();
    }

    pub(crate) fn rng_mut(&mut self) -> &mut GameRng {
        &mut self.rng
    }

    pub(crate) fn push_task(&mut self, task: Task) {
        self.tasks.push(task);
    }

    pub(crate) fn pop_task(&mut self) -> Option<Task> {
        self.tasks.pop()
    }

    /// The task on top of the stack (tests only).
    #[cfg(test)]
    pub(crate) fn top_task(&self) -> Option<&Task> {
        self.tasks.last()
    }

    /// The task stack, bottom first (tests only).
    #[cfg(test)]
    pub(crate) fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    /// CR 117.5: the priority on top of the stack gets its state-based
    /// actions performed again before a player receives it.
    pub(crate) fn recheck_top_priority(&mut self) {
        if let Some(Task::Priority { checked }) = self.tasks.last_mut() {
            *checked = false;
        }
    }

    pub(crate) fn pending(&self) -> Option<&PendingDecision> {
        self.pending.as_ref()
    }

    pub(crate) fn take_pending(&mut self) -> Option<PendingDecision> {
        self.pending.take()
    }

    /// The id the next decision gets.
    pub(crate) fn next_decision(&self) -> u64 {
        self.next_decision
    }

    /// Puts the decision counter and the pending decision's id back
    /// (`check_rerun` only).
    pub(crate) fn restore_decision_ids(&mut self, pending: DecisionId, next: u64) {
        self.next_decision = next;
        if let Some(d) = self.pending.as_mut() {
            d.id = pending;
        }
    }

    /// Makes a decision pending under the next decision id.
    pub(crate) fn ask(&mut self, player: PlayerId, kind: DecisionKind, cr: CrRef) {
        let id = DecisionId(self.next_decision);
        self.next_decision += 1;
        self.pending = Some(PendingDecision {
            id,
            player,
            kind,
            cr,
        });
    }
}
