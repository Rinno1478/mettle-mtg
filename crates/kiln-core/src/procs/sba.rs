//! State-based actions (CR 704). E1 has two: a player with 0 or less life
//! loses (CR 704.5a), and so does one who drew from an empty library
//! (CR 704.5b).

use crate::engine::Task;
use crate::game::Game;
use crate::ids::PlayerId;
use crate::state::LossReason;

impl Game {
    /// CR 704.3: perform every applicable action at once, and check again if
    /// any was performed and the game goes on.
    pub(crate) fn sba(&mut self) {
        let losers: Vec<(PlayerId, LossReason)> = self
            .state()
            .seats()
            .filter(|p| self.in_game(*p))
            .filter_map(|p| {
                let player = self.state().player(p)?;
                if player.life() <= 0 {
                    Some((p, LossReason::ZeroLife))
                } else if player.drew_from_empty() {
                    Some((p, LossReason::DrewFromEmptyLibrary))
                } else {
                    None
                }
            })
            .collect();
        for p in self.state().seats().collect::<Vec<_>>() {
            self.state_mut().player_mut(p).clear_empty_draw();
        }
        if losers.is_empty() {
            return;
        }
        self.players_lose(&losers);
        if self.result().is_none() {
            self.push_task(Task::Sba);
        }
    }
}
