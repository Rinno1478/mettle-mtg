//! Turns and steps (CR 500 to 514).

use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerSet};
use crate::state::{AbortReason, GameResult, Step, ZoneId};

impl Game {
    /// CR 500.1: the next turn begins, unless the game's turn limit is
    /// reached. The first turn is the starting player's (CR 103.8); a player
    /// who left the game takes no turn (CR 800.4k).
    pub(crate) fn begin_turn(&mut self) {
        let number = self.state().turn().number();
        if self
            .runtime()
            .options()
            .limits
            .max_turns
            .is_some_and(|limit| number >= limit)
        {
            self.end_game(GameResult::Aborted {
                reason: AbortReason::TurnLimit,
                turn: number,
            });
            return;
        }
        let in_game = self
            .state()
            .seats()
            .filter(|p| self.in_game(*p))
            .fold(PlayerSet::empty(), PlayerSet::with);
        let Some(next) = self
            .state_mut()
            .turn_mut()
            .next_turn_owner(|p| in_game.contains(p))
        else {
            unreachable!("the game ends before fewer than two players remain");
        };
        // The player's own-turn limit: counted in turns they have started.
        if self
            .runtime()
            .options()
            .limits
            .max_turns_per_player
            .is_some_and(|limit| self.state().turn().own_turns(next) >= limit)
        {
            self.end_game(GameResult::Aborted {
                reason: AbortReason::OwnTurnLimit,
                turn: number,
            });
            return;
        }
        self.state_mut().turn_mut().begin(next);
        for p in self.state().seats() {
            self.state_mut().player_mut(p).reset_lands();
        }
        let own_turn = self.state().turn().own_turns(next);
        self.log(Event::TurnBegan {
            number: number + 1,
            active: next,
            own_turn,
        });
        self.push_task(Task::BeginStep);
    }

    /// The current step begins: nobody has priority or has passed yet.
    pub(crate) fn begin_step(&mut self) {
        let step = self.state().turn().step();
        let active = self.state().turn().active();
        let turn = self.state_mut().turn_mut();
        turn.set_priority(None);
        turn.reset_passes();
        self.log(Event::StepBegan { step });
        match step {
            Step::Untap => {
                // CR 502.3: the active player untaps their permanents. No
                // player receives priority (CR 502.4).
                if self.in_game(active) {
                    let tapped: Vec<ObjectId> = self
                        .state()
                        .zone(ZoneId::Battlefield)
                        .iter()
                        .copied()
                        .filter(|id| {
                            self.state()
                                .object(*id)
                                .is_some_and(|o| o.tapped() && o.controller() == active)
                        })
                        .collect();
                    for id in tapped {
                        self.state_mut().set_tapped(id, false);
                        self.log(Event::Untapped { object: id });
                    }
                }
                self.push_task(Task::EndStep);
            }
            Step::Draw => {
                // CR 117.3a: priority after the draw. CR 103.8a: in a
                // two-player game the starting player skips their first draw.
                self.push_task(Task::Priority { checked: false });
                let turn = self.state().turn();
                let skip = self.state().player_count() == 2
                    && turn.number() == 1
                    && active == turn.starting_player();
                if self.in_game(active) && !skip {
                    // CR 504.1
                    self.draw(active);
                }
            }
            // No priority in the cleanup step (CR 514.3).
            Step::Cleanup => self.push_task(Task::Cleanup),
            Step::Upkeep
            | Step::PrecombatMain
            | Step::BeginCombat
            | Step::DeclareAttackers
            | Step::DeclareBlockers
            | Step::FirstStrikeDamage
            | Step::CombatDamage
            | Step::EndCombat
            | Step::PostcombatMain
            | Step::End => self.push_task(Task::Priority { checked: false }),
        }
    }

    /// CR 500.5: as a step ends, mana empties from every pool; then the next
    /// step begins, or after cleanup the next turn.
    pub(crate) fn end_step(&mut self) {
        for p in self.state().seats() {
            self.state_mut().player_mut(p).empty_pool();
        }
        let next = match self.state().turn().step() {
            Step::Untap => Step::Upkeep,
            Step::Upkeep => Step::Draw,
            Step::Draw => Step::PrecombatMain,
            Step::PrecombatMain => Step::BeginCombat,
            Step::BeginCombat => Step::DeclareAttackers,
            // CR 508.8: with no attackers the declare blockers and combat
            // damage steps are skipped. Nothing attacks in E1.
            Step::DeclareAttackers => Step::EndCombat,
            // CR 510.4: no first strike in E1.
            Step::DeclareBlockers | Step::FirstStrikeDamage => Step::CombatDamage,
            Step::CombatDamage => Step::EndCombat,
            Step::EndCombat => Step::PostcombatMain,
            Step::PostcombatMain => Step::End,
            Step::End => Step::Cleanup,
            Step::Cleanup => {
                self.push_task(Task::BeginTurn);
                return;
            }
        };
        self.state_mut().turn_mut().set_step(next);
        self.push_task(Task::BeginStep);
    }
}

#[cfg(test)]
mod tests {
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{GameObject, LossReason, Place, PlayerState, PlayerStatus, Step, ZoneId};
    use crate::testing::{lands, mixed, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    fn upkeep_priority(g: &Game) -> bool {
        g.pending().is_some() && g.state().turn().step() == Step::Upkeep
    }

    #[test] // CR 502.3
    fn untap_untaps_only_the_active_players_permanents() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12), mixed(12)], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        let mut tapped = Vec::new();
        for p in [P1, P2] {
            let id = g.draw(p).unwrap_or_else(|| panic!("no card"));
            let id = g
                .move_object(id, ZoneId::Battlefield, Place::Top, None)
                .unwrap_or_else(|| panic!("no move"));
            g.state_mut().set_tapped(id, true);
            tapped.push(id);
        }
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        assert!(upkeep_priority(&g));
        let is_tapped = |g: &Game, i: usize| g.state().object(tapped[i]).map(GameObject::tapped);
        assert_eq!(
            (is_tapped(&g, 0), is_tapped(&g, 1)),
            (Some(false), Some(true))
        );
        assert!(g.events().contains(&Event::Untapped { object: tapped[0] }));
    }

    #[test] // CR 800.4k (KD-1)
    fn a_starting_player_who_left_takes_no_first_turn() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P2)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        assert_eq!(
            (g.state().turn().number(), g.state().turn().active()),
            (1, P3)
        );
        assert_eq!(g.state().turn().own_turns(P3), 1);
        assert!(g.events().contains(&Event::TurnBegan {
            number: 1,
            active: P3,
            own_turn: 1
        }));
    }

    #[test] // CR 500.5
    fn mana_empties_as_a_step_ends() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 2], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        g.state_mut().player_mut(P2).add_mana([0, 0, 0, 0, 1, 0]);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            g.state().player(P2).map(PlayerState::mana_pool),
            Some(crate::state::ManaPool([0, 0, 0, 0, 1, 0]))
        );
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(g.state().turn().step(), Step::Draw);
        assert_eq!(
            g.state().player(P2).map(PlayerState::mana_pool),
            Some(crate::state::ManaPool::default())
        );
    }
}
