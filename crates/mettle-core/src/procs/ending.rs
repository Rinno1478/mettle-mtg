//! Losing, leaving the game and the end of the game (CR 104, CR 800.4).

use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{DrawReason, GameResult, LossReason, PlayerStatus, StackItem, ZoneId};

impl Game {
    /// CR 104.3a: `p` concedes; they leave the game at once and lose. The
    /// pending decision is derived again for the game that remains. Not an
    /// answer to a decision, so it is not counted in `decisions_applied`.
    /// Returns `false` if the game is over, `p` is not in the game, or the
    /// game has no seat `p`.
    pub fn concede(&mut self, p: PlayerId) -> bool {
        if self.result().is_some() || !self.in_game(p) {
            return false;
        }
        self.players_lose(&[(p, LossReason::Conceded)]);
        self.ask_again();
        true
    }

    /// Asks the pending decision again for the game as it now is: the task
    /// that asked is on top of the stack and runs again (a priority performs
    /// state-based actions again first, CR 117.5, and is counted again for
    /// loops, as in the old engine, L13). A procedure that now needs a
    /// player who left, or has no legal option, ends (CR 800.4a): a
    /// shortcut proposed by a player who left is dropped (L11); an effect
    /// drops only the step that asked and goes on (decided 6).
    pub(crate) fn ask_again(&mut self) {
        let procedure = self.state_mut().procedure_mut();
        procedure.take_pending();
        procedure.loops_mut().ask_again();
        while self.result().is_none() {
            self.state_mut().procedure_mut().recheck_top_priority();
            self.run();
            match self.pending() {
                Some(d) if !self.in_game(d.player) || d.option_count() == 0 => {
                    let procedure = self.state_mut().procedure_mut();
                    procedure.take_pending();
                    match procedure.pop_task() {
                        Some(Task::Effect(t)) => self.skip_effect_step(t),
                        // CR 903.9a: the check's unasked offers end with it.
                        Some(Task::Sba(_)) => self.state_mut().commanders_mut().abandon_offers(),
                        _ => {}
                    }
                }
                _ => break,
            }
        }
    }

    /// Players lose at the same time (CR 104.3): record one group, mark each
    /// lost, then remove each from the game, then see whether the game ended.
    pub(crate) fn players_lose(&mut self, losers: &[(PlayerId, LossReason)]) {
        let losers: Vec<(PlayerId, LossReason)> = losers
            .iter()
            .copied()
            .filter(|(p, _)| self.in_game(*p))
            .collect();
        self.state_mut().record_losses(&losers);
        for &(player, reason) in &losers {
            self.state_mut()
                .player_mut(player)
                .set_status(PlayerStatus::Lost(reason));
            self.log(Event::PlayerLost { player, reason });
        }
        for &(player, _) in &losers {
            self.remove_from_game(player);
        }
        self.check_game_over();
    }

    /// CR 800.4a: a player who left has every object they own removed, in
    /// the old engine's order (N10). The effects that gave them control of
    /// anything end, whatever their duration: those objects go back to the
    /// control the effects left (CR 613.1b). Their abilities cease to exist.
    /// Anything they still control is exiled. They hold no mana and no
    /// priority, and the rules effects gave them go.
    pub(crate) fn remove_from_game(&mut self, p: PlayerId) {
        self.remove_objects_owned_by(p);
        self.end_control_of(p);
        // CR 800.4a: the abilities they control on the stack, waiting to go
        // on it and delayed cease to exist (L8, L11).
        self.state_mut().forget_abilities_of(p);
        let controlled: Vec<ObjectId> = self
            .state()
            .zone(ZoneId::Battlefield)
            .iter()
            .copied()
            .chain(self.state().phased_out().iter().map(|out| out.id))
            .chain(
                self.state()
                    .stack()
                    .iter()
                    .filter(|i| i.is_spell())
                    .map(StackItem::object),
            )
            .filter(|&id| self.state().object(id).is_some_and(|o| o.controller() == p))
            .collect();
        for id in controlled {
            // A phased-out one phases in first, as in the old engine; CR
            // 702.26n would have it wait (Q55).
            if !self.on_battlefield(id) && self.state().zone_of(id) == Some(ZoneId::Battlefield) {
                self.phase_in_with_attachments(id);
            }
            self.move_object(MoveRequest::new(id, ZoneId::Exile));
        }
        let player = self.state_mut().player_mut(p);
        player.empty_pool();
        player.clear_rules();
        self.state_mut().turn_mut().reset_passes();
        if self.state().turn().priority() == Some(p) {
            let next = self.next_in_game(p);
            self.state_mut().turn_mut().set_priority(Some(next));
        }
        self.log(Event::PlayerLeft { player: p });
    }

    /// CR 104.2a: the last player in the game wins. CR 104.4a: if every
    /// remaining player lost at once, the game is a draw.
    pub(crate) fn check_game_over(&mut self) {
        if self.result().is_some() {
            return;
        }
        let turn = self.state().turn().number();
        let remaining: Vec<PlayerId> = self.state().seats().filter(|p| self.in_game(*p)).collect();
        match remaining[..] {
            [] => self.end_game(GameResult::Draw {
                reason: DrawReason::AllLost,
                turn,
            }),
            [winner] => {
                self.state_mut()
                    .player_mut(winner)
                    .set_status(PlayerStatus::Won);
                self.end_game(GameResult::Win { winner, turn });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::Task;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{GameResult, LossReason, PlayerState, PlayerStatus, ZoneId};
    use crate::testing::{lands, mixed, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 704.5a, CR 800.4a, CR 104.2a
    fn zero_life_loses_and_takes_the_players_objects_along() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(Task::BeginTurn);
        g.run();
        g.state_mut().player_mut(P2).add_life(-20);
        g.sba(crate::engine::SbaTask::default());
        assert_eq!(
            g.state().player(P2).map(PlayerState::status),
            Some(PlayerStatus::Lost(LossReason::ZeroLife))
        );
        assert!(g.state().zone(ZoneId::Library(P2)).is_empty());
        assert_eq!(g.state().zone(ZoneId::Library(P1)).len(), 12);
        assert!(g.result().is_none());
        assert_eq!(
            g.events()
                .iter()
                .filter(|e| matches!(e, Event::PlayerLost { .. } | Event::PlayerLeft { .. }))
                .collect::<Vec<_>>(),
            vec![
                &Event::PlayerLost {
                    player: P2,
                    reason: LossReason::ZeroLife
                },
                &Event::PlayerLeft { player: P2 }
            ]
        );
        g.state_mut().player_mut(P3).add_life(-20);
        g.sba(crate::engine::SbaTask::default());
        assert_eq!(
            g.result(),
            Some(&GameResult::Win {
                winner: P1,
                turn: 1
            })
        );
        assert_eq!(
            g.state().player(P1).map(PlayerState::status),
            Some(PlayerStatus::Won)
        );
    }
}
