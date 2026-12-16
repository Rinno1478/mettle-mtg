//! State-based actions (CR 704), in the old engine's order (G7). E2 has
//! four (and CR 704.5d and CR 704.5q): a token off the battlefield ceases to
//! exist; a player with 0 or less life loses (CR 704.5a), and so does one who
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
    /// the empty-library draws are forgotten, the tokens off the battlefield
    /// cease to exist, the dying creatures move, then the losers lose.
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
        let tokens = self.tokens_off_battlefield();
        let pairs = self.counter_pairs();
        // CR 704.5b looks at the draws since the last check.
        for p in self.state().seats().collect::<Vec<_>>() {
            self.state_mut().player_mut(p).clear_empty_draw();
        }
        // CR 704.5d, as the old engine (K9): a token in a zone other than
        // the battlefield ceases to exist, with no event.
        for &id in &tokens {
            self.remove_object(id);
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
        let performed =
            !losers.is_empty() || !dying.is_empty() || !pairs.is_empty() || !tokens.is_empty();
        if performed && self.result().is_none() {
            self.push_task(Task::Sba);
        }
    }

    /// CR 704.5d: the tokens in a zone other than the battlefield, in arena
    /// order.
    fn tokens_off_battlefield(&self) -> Vec<ObjectId> {
        self.state()
            .objects()
            .filter(|(id, o)| {
                self.is_token_card(o.card())
                    && self.state().zone_of(*id) != Some(ZoneId::Battlefield)
            })
            .map(|(id, _)| id)
            .collect()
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

#[cfg(test)]
mod tests {
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::ZoneId;
    use crate::testing::{cast, def_a, e4a, main_phase_in, pass_until_resolved, put, zone_names};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    /// A game of decks of Test Beast Gift (so Beast Token is in the game),
    /// P1's first main phase, and a Beast Token of P2's on the battlefield.
    fn with_beast() -> (Game, DefId) {
        let beast = def_a("Beast Token");
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Beast Gift"); 20]);
        assert_eq!(g.create_tokens(beast, P2, 1).len(), 1);
        g.ask_again();
        (g, beast)
    }

    #[test] // CR 704.5d, CR 111.8
    fn a_token_that_left_ceases_to_exist() {
        let (mut g, beast) = with_beast();
        put(&mut g, def_a("Test Murder"), P1, ZoneId::Hand(P1));
        for land in [
            crate::testing::SWAMP,
            crate::testing::SWAMP,
            crate::testing::PLAINS,
        ] {
            put(&mut g, land, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Murder", &["Target Beast Token (P2)"]);
        pass_until_resolved(&mut g);
        // It was put into the graveyard (a zone change was logged) …
        let moved = |e: &Event| {
            matches!(
                e,
                Event::ZoneChange {
                    card,
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(P2),
                    ..
                } if *card == beast
            )
        };
        let at = g
            .events()
            .iter()
            .position(moved)
            .unwrap_or_else(|| panic!("no zone change: {:?}", g.events()));
        // … and then ceased to exist, with no event of its own.
        assert!(zone_names(&g, ZoneId::Graveyard(P2)).is_empty());
        assert!(
            zone_names(&g, ZoneId::Battlefield)
                .iter()
                .all(|n| n != "Beast Token")
        );
        assert!(
            g.events()[at + 1..]
                .iter()
                .all(|e| !matches!(e, Event::ZoneChange { card, .. } if *card == beast))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 111.8, CR 704.5d
    fn a_token_off_the_battlefield_stays_until_the_check() {
        let (mut g, _) = with_beast();
        let id = *g
            .state()
            .zone(ZoneId::Battlefield)
            .last()
            .unwrap_or_else(|| panic!("empty"));
        let dead = g
            .move_object(MoveRequest::new(id, ZoneId::Graveyard(P2)))
            .unwrap_or_else(|| panic!("no move"));
        // It can't move again before it ceases to exist.
        let logged = g.events().len();
        for to in [ZoneId::Hand(P2), ZoneId::Exile, ZoneId::Battlefield] {
            assert_eq!(g.move_object(MoveRequest::new(dead, to)), None, "{to:?}");
        }
        assert_eq!(g.state().zone_of(dead), Some(ZoneId::Graveyard(P2)));
        assert_eq!(g.events().len(), logged);
        // The next check removes it from every zone, with no event.
        g.sba();
        assert!(g.state().object(dead).is_none());
        assert!(g.state().zone(ZoneId::Graveyard(P2)).is_empty());
        assert_eq!(g.events().len(), logged);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
