//! The London mulligan (CR 103.5) with the multiplayer free mulligan
//! (CR 103.5c), as the old engine runs it: declarations in turn order from
//! the starting player, then every taker's mulligan, then every taker's
//! bottoming, then another round for those who have not kept.

use smallvec::SmallVec;

use crate::cr;
use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::PlayerId;
use crate::procs::MoveRequest;
use crate::state::{Place, PlayerState, ZoneId};

type Players = SmallVec<[PlayerId; 8]>;

impl Game {
    /// Cards to put on the bottom after `mulligans` mulligans. The first is
    /// free when there are more than two seats (CR 103.5c); the count is of
    /// seats, not of players still in the game.
    fn bottom_count(&self, mulligans: u32) -> u32 {
        if self.state().player_count() > 2 {
            mulligans.saturating_sub(1)
        } else {
            mulligans
        }
    }

    /// Mulligans `p` has taken (0 for a seat the game does not have).
    fn mulligans_of(&self, p: PlayerId) -> u32 {
        self.state().player(p).map_or(0, PlayerState::mulligans)
    }

    /// A round of declarations by the players in the game who have not kept.
    pub(crate) fn mulligan_round(&mut self) {
        let order: Players = self
            .turn_order_from(self.state().turn().starting_player())
            .into_iter()
            .filter(|p| !self.state().player(*p).is_some_and(PlayerState::kept))
            .collect();
        if !order.is_empty() {
            self.push_task(Task::MulliganDeclare {
                order,
                next: 0,
                takers: SmallVec::new(),
            });
        }
    }

    /// Asks the next player to keep or mulligan; after the last declaration
    /// the takers mulligan together.
    pub(crate) fn mulligan_declare(&mut self, order: Players, next: usize, takers: Players) {
        if let Some(&p) = order.get(next) {
            let mulligans_taken = self.mulligans_of(p);
            // CR 103.5: a player can mulligan until the opening hand would be zero cards.
            let can = self.state().rules().starting_hand_size > self.bottom_count(mulligans_taken);
            if !self.in_game(p) {
                // A player who left makes no more declarations (CR 800.4a).
                self.push_task(Task::MulliganDeclare {
                    order,
                    next: next + 1,
                    takers,
                });
            } else if can {
                self.decide(
                    p,
                    DecisionKind::Mulligan { mulligans_taken },
                    cr::MULLIGAN,
                    Task::MulliganDeclare {
                        order,
                        next,
                        takers,
                    },
                );
            } else {
                self.state_mut().player_mut(p).keep();
                self.push_task(Task::MulliganDeclare {
                    order,
                    next: next + 1,
                    takers,
                });
            }
            return;
        }
        if takers.is_empty() {
            return;
        }
        // CR 103.5: all mulligans happen at the same time, then the round repeats.
        self.push_task(Task::MulliganRound);
        let size = self.state().rules().starting_hand_size;
        let mut bottoms = Vec::new();
        for &p in &takers {
            // The hand goes back card by card, then the library is shuffled (CR 103.5).
            let hand = self.state().zone(ZoneId::Hand(p)).to_vec();
            for c in hand {
                self.move_object(MoveRequest::new(c, ZoneId::Library(p)));
            }
            self.shuffle_library(p);
            for _ in 0..size {
                self.draw(p);
            }
            self.state_mut().player_mut(p).add_mulligan();
            let count = self.mulligans_of(p);
            self.log(Event::Mulligan { player: p, count });
            let in_hand = u32::try_from(self.state().zone(ZoneId::Hand(p)).len()).unwrap_or(0);
            bottoms.push(Task::MulliganBottom {
                player: p,
                remaining: self.bottom_count(count).min(in_hand),
            });
        }
        // Bottoming is in turn order (CR 101.4): the first taker is on top.
        for t in bottoms.into_iter().rev() {
            self.push_task(t);
        }
    }

    /// Asks the player for the next card to put on the bottom.
    pub(crate) fn mulligan_bottom(&mut self, player: PlayerId, remaining: u32) {
        let cards = self.state().zone(ZoneId::Hand(player)).to_vec();
        if remaining == 0 || cards.is_empty() {
            return;
        }
        self.decide(
            player,
            DecisionKind::BottomCard { remaining, cards },
            cr::MULLIGAN,
            Task::MulliganBottom { player, remaining },
        );
    }

    /// Keep (0) or mulligan (1), then the next declaration.
    pub(crate) fn mulligan_answer(
        &mut self,
        order: Players,
        next: usize,
        mut takers: Players,
        decision: PendingDecision,
        option: usize,
    ) {
        let kind = decision.kind;
        let DecisionKind::Mulligan { .. } = kind else {
            unreachable!("a mulligan declaration asked {kind:?}");
        };
        let p = order[next];
        if option == 1 {
            takers.push(p);
        } else {
            self.state_mut().player_mut(p).keep();
            let hand_size = u32::try_from(self.state().zone(ZoneId::Hand(p)).len()).unwrap_or(0);
            self.log(Event::Kept {
                player: p,
                hand_size,
            });
        }
        self.push_task(Task::MulliganDeclare {
            order,
            next: next + 1,
            takers,
        });
    }

    /// The chosen card goes to the bottom of the library (CR 103.5).
    pub(crate) fn mulligan_bottom_answer(
        &mut self,
        player: PlayerId,
        remaining: u32,
        decision: PendingDecision,
        option: usize,
    ) {
        let DecisionKind::BottomCard { cards, .. } = decision.kind else {
            unreachable!("bottoming asked {:?}", decision.kind);
        };
        self.move_object(
            MoveRequest::new(cards[option], ZoneId::Library(player)).place(Place::Bottom),
        );
        self.push_task(Task::MulliganBottom {
            player,
            remaining: remaining - 1,
        });
    }
}
