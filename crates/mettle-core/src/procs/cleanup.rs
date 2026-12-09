//! The cleanup step (CR 514).

use crate::cr;
use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::Task;
use crate::game::Game;
use crate::state::{Place, ZoneId};

impl Game {
    /// CR 514.1: the active player discards down to the maximum hand size,
    /// one card at a time. No player receives priority (CR 514.3).
    pub(crate) fn cleanup(&mut self) {
        let active = self.state().turn().active();
        let max = self.state().rules().max_hand_size as usize;
        let hand = self.state().zone(ZoneId::Hand(active));
        if self.in_game(active) && hand.len() > max {
            let remaining = u32::try_from(hand.len() - max).unwrap_or(u32::MAX);
            let cards = hand.to_vec();
            self.push_task(Task::Cleanup);
            self.decide(
                active,
                DecisionKind::Discard { remaining, cards },
                cr::CLEANUP_DISCARD,
            );
        } else {
            self.push_task(Task::EndStep);
        }
    }

    /// CR 701.9a: the chosen card goes to its owner's graveyard; then the
    /// hand size is checked again.
    pub(crate) fn cleanup_answer(&mut self, decision: PendingDecision, option: usize) {
        let DecisionKind::Discard { cards, .. } = decision.kind else {
            unreachable!("cleanup asked {:?}", decision.kind);
        };
        self.move_object(
            cards[option],
            ZoneId::Graveyard(decision.player),
            Place::Top,
            None,
        );
        self.push_task(Task::Cleanup);
    }
}
