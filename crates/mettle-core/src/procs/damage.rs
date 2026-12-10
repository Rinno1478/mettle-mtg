//! Damage (CR 120), life (CR 119) and destruction (CR 701.8): the procedures
//! E2's spell effects and state-based actions use, in the old engine's order
//! of events (G6).

use mettle_types::CardType;

use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{GameObject, Target, ZoneId};

impl Game {
    /// G6: `source` deals `amount` damage to `target`. A player in the game
    /// loses that much life (CR 120.3a); a creature on the battlefield has it
    /// marked on it (CR 120.3e). Nothing happens for 0 damage, a player who
    /// left or an object that is no creature on the battlefield (damage to
    /// planeswalkers and battles, CR 120.3c and CR 120.3h, comes with them).
    pub(crate) fn deal_damage(&mut self, source: ObjectId, target: Target, amount: u32) {
        if amount == 0 {
            return;
        }
        match target {
            Target::Player(p) => {
                if !self.in_game(p) {
                    return;
                }
                self.log(Event::Damage {
                    source,
                    target,
                    amount,
                });
                self.lose_life(p, amount);
            }
            Target::Object(id) => {
                let creature = self.state().zone_of(id) == Some(ZoneId::Battlefield)
                    && self
                        .chars(id)
                        .is_some_and(|c| c.has_type(CardType::Creature));
                if !creature {
                    return;
                }
                self.state_mut().add_damage(id, amount);
                self.log(Event::Damage {
                    source,
                    target,
                    amount,
                });
            }
        }
    }

    /// CR 119.3: `p` loses `amount` life (nothing for 0).
    pub(crate) fn lose_life(&mut self, p: PlayerId, amount: u32) {
        if amount == 0 {
            return;
        }
        self.state_mut().player_mut(p).add_life(-i64::from(amount));
        self.log(Event::LifeLost { player: p, amount });
    }

    /// CR 119.3: `p` gains `amount` life (nothing for 0, or for a player who
    /// left the game).
    pub(crate) fn gain_life(&mut self, p: PlayerId, amount: u32) {
        if amount == 0 || !self.in_game(p) {
            return;
        }
        self.state_mut().player_mut(p).add_life(i64::from(amount));
        self.log(Event::LifeGained { player: p, amount });
    }

    /// CR 701.8a: a permanent is destroyed: it moves from the battlefield to
    /// its owner's graveyard. Nothing happens to an object that is not on
    /// the battlefield.
    pub(crate) fn destroy(&mut self, id: ObjectId) {
        if self.state().zone_of(id) != Some(ZoneId::Battlefield) {
            return;
        }
        let Some(owner) = self.state().object(id).map(GameObject::owner) else {
            return;
        };
        self.log(Event::Destroyed { object: id });
        self.move_object(MoveRequest::new(id, ZoneId::Graveyard(owner)));
    }
}
