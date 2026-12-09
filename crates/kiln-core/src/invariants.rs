//! Consistency checks between the parts of a game state. They read only.

use std::collections::BTreeMap;

use crate::game::Game;
use crate::ids::{ObjectId, PlayerId, PlayerSet};
use crate::state::{PlayerState, PlayerStatus, ZoneId};

impl Game {
    /// Every zone of this game, per-player zones in seat order.
    pub(crate) fn all_zones(&self) -> Vec<ZoneId> {
        let mut zones = Vec::new();
        for p in self.state().seats() {
            zones.extend([ZoneId::Library(p), ZoneId::Hand(p), ZoneId::Graveyard(p)]);
        }
        zones.extend([
            ZoneId::Battlefield,
            ZoneId::Stack,
            ZoneId::Exile,
            ZoneId::Command,
        ]);
        zones
    }

    /// Checks that the state's parts agree with each other; the first
    /// violation is the error.
    pub fn check_invariants(&self) -> Result<(), String> {
        let state = self.state();
        let seats = state.player_count();

        // (1) Each live object is in exactly one zone list, the one `zone_of` names.
        let mut listed: BTreeMap<ObjectId, ZoneId> = BTreeMap::new();
        for z in self.all_zones() {
            for id in state.zone(z) {
                if state.object(*id).is_none() {
                    return Err(format!("{id} is listed in {z:?} but is not a live object"));
                }
                if let Some(other) = listed.insert(*id, z) {
                    return Err(format!("{id} is listed in both {other:?} and {z:?}"));
                }
            }
        }
        let mut owned = vec![0usize; seats];
        for (id, o) in state.objects() {
            let Some(zone) = listed.get(&id) else {
                return Err(format!("{id} is alive but in no zone"));
            };
            if state.zone_of(id) != Some(*zone) {
                return Err(format!(
                    "{id} is listed in {zone:?} but zone_of says {:?}",
                    state.zone_of(id)
                ));
            }
            // (2) Its card is in this game's set.
            if !self.runtime().cards().contains(o.card()) {
                return Err(format!("{id} is {:?}, which is not in the game", o.card()));
            }
            // (3) Knowledge (CR 400.2, CR 401.2).
            let k = o.knowledge();
            if k.position.union(k.identity) != k.identity {
                return Err(format!("{id}: its position is known beyond its identity"));
            }
            match zone {
                ZoneId::Hand(p) if !k.identity.contains(*p) => {
                    return Err(format!("{id} is in {p}'s hand and {p} does not know it"));
                }
                z if z.is_public() && k.identity != PlayerSet::all(seats) => {
                    return Err(format!("{id} is in public zone {z:?} and not all know it"));
                }
                _ => {}
            }
            if !matches!(zone, ZoneId::Library(_)) && !k.position.is_empty() {
                return Err(format!("{id} has a known position outside a library"));
            }
            match owned.get_mut(usize::from(o.owner().0)) {
                Some(n) => *n += 1,
                None => return Err(format!("{id} has the unknown owner {}", o.owner())),
            }
        }

        // (4) a player in the game owns all their deck, (5) one who left owns nothing (CR 800.4a).
        for p in state.seats() {
            let count = owned[usize::from(p.0)];
            if matches!(
                state.player(p).map(PlayerState::status),
                Some(PlayerStatus::Lost(_))
            ) {
                if count != 0 {
                    return Err(format!("{p} left the game and still owns {count} objects"));
                }
            } else {
                let deck = self.runtime().cards().deck_size(p);
                if count != deck {
                    return Err(format!("{p} owns {count} objects; their deck has {deck}"));
                }
            }
        }

        // (6) The game is over or waiting for a player who is in it.
        match (state.result(), self.pending()) {
            (None, None) => return Err("the game is not over and asks nothing".to_owned()),
            (None, Some(d)) => {
                let who: PlayerId = self.decider().unwrap_or(d.player);
                if !state.player(who).is_some_and(PlayerState::in_game) {
                    return Err(format!("the decision is for {who}, who is not in the game"));
                }
            }
            (Some(_), _) => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;
    use crate::ids::{DefId, PlayerId, PlayerSet};
    use crate::state::{Knowledge, LossReason, PlayerStatus, ZoneId};
    use crate::testing::{lands, mixed, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn game() -> Game {
        Game::new(lands(), &setup(vec![mixed(20); 2], Some(P1))).unwrap_or_else(|e| panic!("{e}"))
    }

    fn only(p: PlayerId) -> Knowledge {
        Knowledge {
            identity: PlayerSet::empty().with(p),
            position: PlayerSet::empty(),
        }
    }

    /// Adds a 21st object to `P1`'s deck in `zone` and returns the error.
    fn broken(zone: ZoneId, knowledge: Knowledge, def: DefId) -> String {
        let mut g = game();
        assert_eq!(g.check_invariants(), Ok(()));
        g.create_object_known_by(def, P1, knowledge, zone);
        g.check_invariants()
            .err()
            .unwrap_or_else(|| panic!("no violation"))
    }

    #[test]
    fn a_fresh_game_is_consistent_and_checking_does_not_change_it() {
        let g = game();
        let h = g.state_hash();
        assert_eq!(g.check_invariants(), Ok(()));
        assert_eq!(g.state_hash(), h);
    }

    #[test]
    fn knowledge_must_match_the_zone() {
        let hand = broken(ZoneId::Hand(P1), only(P2), DefId(0));
        assert!(hand.contains("does not know it"), "{hand}");
        let public = broken(ZoneId::Battlefield, only(P1), DefId(0));
        assert!(public.contains("public zone"), "{public}");
        let outside = broken(
            ZoneId::Hand(P1),
            Knowledge {
                identity: PlayerSet::all(2),
                position: PlayerSet::all(2),
            },
            DefId(0),
        );
        assert!(outside.contains("position outside"), "{outside}");
        let beyond = broken(
            ZoneId::Library(P1),
            Knowledge {
                identity: PlayerSet::empty(),
                position: PlayerSet::empty().with(P1),
            },
            DefId(0),
        );
        assert!(beyond.contains("beyond its identity"), "{beyond}");
    }

    #[test]
    fn every_card_must_be_in_the_game() {
        let e = broken(ZoneId::Library(P1), Knowledge::default(), DefId(99));
        assert!(e.contains("not in the game"), "{e}");
    }

    #[test]
    fn owners_in_the_game_have_exactly_their_deck() {
        let extra = broken(ZoneId::Library(P1), Knowledge::default(), DefId(0));
        assert!(
            extra.contains("owns 21 objects; their deck has 20"),
            "{extra}"
        );
        let mut g = game();
        let id = g.state().zone(ZoneId::Library(P1))[0];
        g.remove_object(id);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("owns 19 objects"), "{e}");
    }

    #[test]
    fn a_player_who_left_owns_nothing() {
        // CR 800.4a
        let mut g = game();
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("left the game and still owns"), "{e}");
    }

    #[test]
    fn a_running_game_needs_a_decision() {
        let mut g = game();
        g.state_mut().procedure_mut().take_pending();
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("asks nothing"), "{e}");
    }
}
