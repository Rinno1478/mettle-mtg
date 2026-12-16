//! State-based actions (CR 704), in the old engine's order (G7). E2 has
//! four (and CR 704.5q): a player with 0 or less life loses (CR 704.5a), and so does one who
//! drew from an empty library (CR 704.5b); a creature with toughness 0 or
//! less goes to its owner's graveyard (CR 704.5f), and one with lethal
//! damage is destroyed (CR 704.5g).

use mettle_types::CardType;

use crate::counters::CounterKind;
use crate::engine::Task;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{GameObject, LossReason, ZoneId};

/// How a creature dies to a state-based action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Death {
    /// CR 704.5f: put into its owner's graveyard, not destroyed.
    ZeroToughness,
    /// CR 704.5g: destroyed.
    LethalDamage,
}

impl Game {
    /// CR 704.3: perform every applicable action at once, and check again if
    /// any was performed and the game goes on. The checks: players in the
    /// game in seat order, then creatures in battlefield order. The actions:
    /// the empty-library draws are forgotten, the dying creatures move, then
    /// the losers lose.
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
        let dying: Vec<(ObjectId, Death)> = self
            .state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|&id| self.death(id).map(|d| (id, d)))
            .collect();
        let pairs = self.counter_pairs();
        // CR 704.5b looks at the draws since the last check.
        for p in self.state().seats().collect::<Vec<_>>() {
            self.state_mut().player_mut(p).clear_empty_draw();
        }
        // CR 704.5q, as the old engine (K9): after the checks, before the
        // dying creatures move; +1/+1 first. Task 4 sets the whole order.
        for &(id, n) in &pairs {
            self.take_counters(id, CounterKind::PLUS_ONE, n);
            self.take_counters(id, CounterKind::MINUS_ONE, n);
        }
        for &(id, death) in &dying {
            match death {
                Death::ZeroToughness => {
                    if let Some(owner) = self.state().object(id).map(GameObject::owner) {
                        self.move_object(MoveRequest::new(id, ZoneId::Graveyard(owner)));
                    }
                }
                Death::LethalDamage => self.destroy(id),
            }
        }
        if !losers.is_empty() {
            self.players_lose(&losers);
        }
        if (!losers.is_empty() || !dying.is_empty() || !pairs.is_empty()) && self.result().is_none()
        {
            self.push_task(Task::Sba);
        }
    }

    /// Whether the permanent `id` dies to CR 704.5f or CR 704.5g: only a
    /// creature does; a toughness it lacks counts as 0.
    fn death(&self, id: ObjectId) -> Option<Death> {
        let c = self.chars(id)?;
        if !c.has_type(CardType::Creature) {
            return None;
        }
        let toughness = i64::from(c.toughness().unwrap_or(0));
        let damage = i64::from(self.state().object(id)?.damage());
        if toughness <= 0 {
            Some(Death::ZeroToughness)
        } else if damage >= toughness {
            Some(Death::LethalDamage)
        } else {
            None
        }
    }
}
