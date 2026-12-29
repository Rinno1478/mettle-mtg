//! Turns and steps (CR 500 to 514).

use crate::card::StaticKinds;
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId, PlayerSet};
use crate::procs::replace::{Applied, DrawTask};
use crate::state::{AbortReason, Combat, GameResult, RuleEnd, Step, ZoneId};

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
        // CR 701.15a, CR 800.4m: what `next` goaded stops now; so does what a
        // player who left would have goaded, once their turn would have begun
        // (the seats between the last turn's player and `next`).
        let mut over = vec![next];
        if number > 0 {
            let previous = self.state().turn().active();
            let seats = self.state().player_count();
            if previous != next {
                let seat = |p: PlayerId| usize::from(p.0);
                over.extend(
                    (1..seats)
                        .map(|i| PlayerId(u8::try_from((seat(previous) + i) % seats).unwrap_or(0)))
                        .take_while(|p| *p != next)
                        .filter(|p| !self.in_game(*p)),
                );
            }
        }
        self.state_mut().drop_goad(&over);
        self.state_mut().turn_mut().begin(next);
        self.state_mut().turn_mut().schedule_turn();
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
                // CR 611.2a: "until your next turn" ends as it begins.
                self.end_player_rules(RuleEnd::NextTurnOf(active));
                if self.in_game(active) {
                    // CR 502.1: phasing in comes before untapping.
                    self.phase_in_for(active);
                    // CR 502.3: but not those a rule says don't (M8).
                    let exempt = self.untap_exempt();
                    let tapped: Vec<ObjectId> = self
                        .state()
                        .zone(ZoneId::Battlefield)
                        .iter()
                        .copied()
                        .filter(|id| {
                            !exempt.contains(id)
                                && self
                                    .state()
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
                    // CR 504.1. Through a draw task whenever the game's
                    // cards have a draw replacement (CR 614.11, M7).
                    // A commander drawn is asked about there too (CR 903.9b).
                    if self.runtime().cards().static_kinds().has(StaticKinds::DRAW)
                        || self.draw_question(active).is_some()
                    {
                        self.push_task(Task::Draw(DrawTask {
                            player: active,
                            applied: Applied::new(),
                        }));
                    } else {
                        self.draw(active);
                    }
                }
            }
            // No priority in the cleanup step (CR 514.3).
            Step::Cleanup => self.push_task(Task::Cleanup),
            Step::BeginCombat => {
                // CR 506.1: the combat phase begins.
                self.state_mut().begin_combat();
                self.push_task(Task::Priority { checked: false });
            }
            Step::DeclareAttackers => {
                // CR 508.1: the declaration is made first (K1), then
                // priority (CR 508.2).
                self.push_task(Task::Priority { checked: false });
                let declaration = self.attack_task();
                self.push_task(Task::DeclareAttackers(declaration));
            }
            Step::DeclareBlockers => {
                // CR 509.1: the declaration is made first (K1), then
                // priority (CR 509.2).
                self.push_task(Task::Priority { checked: false });
                let declaration = self.block_task();
                self.push_task(Task::DeclareBlockers(declaration));
            }
            Step::FirstStrikeDamage | Step::CombatDamage => {
                // CR 510.1: the assignment comes first (K1), then priority
                // (CR 510.3).
                self.push_task(Task::Priority { checked: false });
                let assignment = self.damage_task(step == Step::FirstStrikeDamage);
                self.push_task(Task::CombatDamage(assignment));
            }
            Step::Upkeep
            | Step::PrecombatMain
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
        match self.state().turn().step() {
            Step::DeclareAttackers => {
                // CR 508.8: if no creature was declared as an attacker, the
                // declare blockers and combat damage steps are skipped. One
                // declared and since gone does not skip them (KD-5, decided 11).
                // The rule reads "declared as attackers or put onto the
                // battlefield attacking", so the flag covers both; plan E4h's
                // decided 4, to read the attackers there are now instead, was
                // overridden (ruling R-3b).
                if !self
                    .state()
                    .combat()
                    .is_some_and(Combat::declared_attackers)
                {
                    self.state_mut()
                        .turn_mut()
                        .skip_steps(&[Step::DeclareBlockers, Step::CombatDamage]);
                }
            }
            Step::DeclareBlockers => {
                // CR 510.4: a first strike damage step comes before the
                // combat damage step if a creature in combat has first
                // strike or double strike as the declare blockers step ends
                // (K1).
                if self.any_first_striker() {
                    self.state_mut()
                        .turn_mut()
                        .add_step_next(Step::FirstStrikeDamage);
                }
            }
            // CR 614.10: a skipped draw step is gone with its draw and its
            // priority (decided 10, M8).
            Step::Upkeep => {
                if self.skips_draw(self.state().turn().active()) {
                    self.state_mut().turn_mut().skip_steps(&[Step::Draw]);
                }
            }
            // CR 511.3: the combat is over, with no event (K1). CR 500.8:
            // an additional combat phase comes next, its steps added only
            // now, so that no skip of this combat's steps (CR 508.8) takes
            // the next one's (decided 5 of plan E4h).
            Step::EndCombat => {
                self.state_mut().end_combat();
                self.state_mut().turn_mut().take_extra_combat();
            }
            // CR 514.3a: another cleanup step begins at once (decided 8).
            Step::Cleanup if self.state().turn().extra_cleanup() => {
                let turn = self.state_mut().turn_mut();
                turn.set_extra_cleanup(false);
                turn.add_step_next(Step::Cleanup);
            }
            _ => {}
        }
        let Some(next) = self.state_mut().turn_mut().next_step() else {
            self.push_task(Task::BeginTurn);
            return;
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
    use crate::procs::MoveRequest;
    use crate::state::{GameObject, LossReason, PlayerState, PlayerStatus, Step, ZoneId};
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
                .move_object(MoveRequest::new(id, ZoneId::Battlefield))
                .moved()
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
