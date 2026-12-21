//! The state of the game's procedure: the task stack, the pending decision,
//! the result, the random stream and the loop tracker.

use std::hash::{Hash, Hasher};

use mettle_types::CrRef;
use serde::{Deserialize, Serialize};

use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::Task;
use crate::ids::{DecisionId, PlayerId};
use crate::procs::loops::{HISTORY, LoopPoint};
use crate::rng::GameRng;
use crate::state::Step;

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

/// What loop detection remembers (CR 732, L13, decided 18): the grants of
/// priority in the current step, the recent points of the step's loops, and
/// the choices each player has made. It is part of the state, so it is
/// hashed, but not part of a loop's key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct LoopTracker {
    /// The turn and step the count and the points are of.
    turn: u32,
    step: Option<Step>,
    /// The grants of priority counted in that step.
    decisions: u32,
    /// The step's recent loop points, oldest first, at most [`HISTORY`].
    history: Vec<LoopPoint>,
    /// Per seat, the answers that were choices: every answer of a decision
    /// with two or more options but a pass of priority (CR 732.4,
    /// "mandatory").
    choices: [u32; 8],
    /// The grant of priority being asked has been counted. Asking it again
    /// unchanged (`Game::check_rerun`) counts nothing more; an answer or a
    /// concession (`Game::ask_again`) clears it, so a priority asked again
    /// for a changed game counts again, as in the old engine.
    counted: bool,
}

impl LoopTracker {
    /// L13: counts a grant of priority in `turn`'s `step`, starting over
    /// when they changed; the count so far in the step. `None` when this
    /// grant was counted already (it is being asked again).
    pub(crate) fn count_grant(&mut self, turn: u32, step: Step) -> Option<u32> {
        if self.counted {
            return None;
        }
        self.counted = true;
        if self.turn != turn || self.step != Some(step) {
            self.turn = turn;
            self.step = Some(step);
            self.decisions = 0;
            self.history.clear();
        }
        self.decisions += 1;
        Some(self.decisions)
    }

    /// The pending decision is answered: the next grant of priority counts.
    /// `chose` says whether the answer was a choice of `player`'s.
    pub(crate) fn answered(&mut self, player: PlayerId, chose: bool) {
        self.counted = false;
        if chose && let Some(c) = self.choices.get_mut(usize::from(player.0)) {
            *c += 1;
        }
    }

    /// A concession asks the pending decision again (L11): a priority asked
    /// again counts.
    pub(crate) fn ask_again(&mut self) {
        self.counted = false;
    }

    pub(crate) fn choices(&self) -> [u32; 8] {
        self.choices
    }

    /// Remembers `point` after the others, forgetting the oldest beyond
    /// [`HISTORY`]; the latest point remembered before it with the same key
    /// and holder, if any.
    pub(crate) fn record(&mut self, point: LoopPoint) -> Option<LoopPoint> {
        let earlier = self
            .history
            .iter()
            .rev()
            .find(|e| e.key == point.key && e.holder == point.holder)
            .cloned();
        if self.history.len() >= HISTORY {
            self.history.remove(0);
        }
        self.history.push(point);
        earlier
    }

    /// The loop was taken or declined: a loop is found again only from two
    /// new points.
    pub(crate) fn clear_history(&mut self) {
        self.history.clear();
    }

    /// The grants of priority counted in the tracker's step.
    pub(crate) fn decisions(&self) -> u32 {
        self.decisions
    }

    /// How many points the tracker remembers.
    pub(crate) fn history_len(&self) -> usize {
        self.history.len()
    }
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
    /// Loop detection (CR 732, decided 18).
    loops: LoopTracker,
}

impl Procedure {
    pub(crate) fn new(rng: GameRng) -> Procedure {
        Procedure {
            result: None,
            rng,
            tasks: Vec::new(),
            pending: None,
            next_decision: 0,
            loops: LoopTracker::default(),
        }
    }

    /// Decided 18: hashes what a loop's key takes of the procedure: the
    /// result, the random stream's position and the task stack, and the
    /// pending decision without its id; not the decision counter or the
    /// loop tracker.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        let Procedure {
            result,
            rng,
            tasks,
            pending,
            next_decision: _,
            loops: _,
        } = self;
        (result, rng, tasks).hash(h);
        pending.as_ref().map(|d| (d.player, &d.kind, d.cr)).hash(h);
    }

    pub(crate) fn loops(&self) -> &LoopTracker {
        &self.loops
    }

    pub(crate) fn loops_mut(&mut self) -> &mut LoopTracker {
        &mut self.loops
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
