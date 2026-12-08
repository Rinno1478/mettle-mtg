//! Priority (CR 117).

use crate::cr;
use crate::decision::{Action, DecisionKind, PendingDecision};
use crate::engine::Task;
use crate::game::Game;

impl Game {
    /// A player receives priority (CR 117.1).
    pub(crate) fn priority(&mut self, checked: bool) {
        if !checked {
            // CR 117.5, CR 704.3: state-based actions are performed before a
            // player would receive priority.
            self.push_task(Task::Priority { checked: true });
            self.push_task(Task::Sba);
            return;
        }
        let turn = self.state().turn();
        let active = turn.active();
        let holder = match turn.priority() {
            Some(p) if self.in_game(p) => p,
            Some(p) => self.next_in_game(p),
            // CR 117.3a: the active player, or the next player in turn order
            // if the active player left the game (CR 800.4j).
            None if self.in_game(active) => active,
            None => self.next_in_game(active),
        };
        self.state_mut().turn_mut().set_priority(Some(holder));
        // Pass first; E1 Task 8 adds playing lands and mana abilities.
        let actions = vec![Action::Pass];
        self.push_task(Task::Priority { checked: true });
        self.decide(holder, DecisionKind::Priority { actions }, cr::PRIORITY);
    }

    /// The holder's answer.
    pub(crate) fn priority_answer(&mut self, decision: PendingDecision, option: usize) {
        let DecisionKind::Priority { actions } = decision.kind else {
            unreachable!("priority asked {:?}", decision.kind);
        };
        let p = decision.player;
        match actions[option] {
            Action::Pass => {
                self.state_mut().turn_mut().add_pass();
                let passes = self.state().turn().passes() as usize;
                if passes >= self.players_in_game() {
                    // CR 117.4, CR 500.2: all players passed in succession
                    // with the stack empty (always so in E1): the step ends.
                    self.state_mut().turn_mut().reset_passes();
                    self.push_task(Task::EndStep);
                } else {
                    // CR 117.3d: the next player in turn order receives priority.
                    let next = self.next_in_game(p);
                    self.state_mut().turn_mut().set_priority(Some(next));
                    self.push_task(Task::Priority { checked: false });
                }
            }
            Action::PlayLand(_) | Action::ActivateMana { .. } => {
                unreachable!("not offered before E1 Task 8")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{LossReason, PlayerStatus, Step};
    use crate::testing::{lands, mixed, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 800.4j, CR 117.4
    fn priority_skips_players_who_left_and_their_passes_are_not_awaited() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        let mut seen = Vec::new();
        for _ in 0..3 {
            let d = g.pending().unwrap_or_else(|| panic!("over"));
            seen.push((d.player, g.state().turn().step()));
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            seen,
            vec![(P1, Step::Upkeep), (P3, Step::Upkeep), (P1, Step::Draw)]
        );
        assert_eq!(g.decisions_applied(), 3);
    }

    #[test] // CR 117.3a, CR 800.4j
    fn with_the_active_player_gone_the_next_player_gets_priority() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        g.state_mut()
            .player_mut(P1)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        // P1 (holding priority as it left) and P2 pass: two passes end the
        // step, and the draw step's first priority skips P1.
        for _ in 0..2 {
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, g.state().turn().step()), (P2, Step::Draw));
    }
}
