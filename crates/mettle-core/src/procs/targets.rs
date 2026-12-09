//! Targets (CR 115): who and what may be chosen, and whether a chosen
//! target is still legal (CR 608.2b). One judge for both.

use mettle_types::CardType;

use crate::card::{Filter, type_bit};
use crate::game::Game;
use crate::ids::PlayerId;
use crate::state::{Target, ZoneId};

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by plan E2: choosing targets and resolving (CR 601.2c, CR 608.2b)"
    )
)]
impl Game {
    /// G11: players in the game in seat order, then permanents in battlefield order.
    pub(crate) fn legal_targets(&self, filter: Filter, you: PlayerId) -> Vec<Target> {
        let players = self.state().seats().map(Target::Player);
        let permanents = self
            .state()
            .zone(ZoneId::Battlefield)
            .iter()
            .copied()
            .map(Target::Object);
        players
            .chain(permanents)
            .filter(|t| self.target_ok(filter, *t, you))
            .collect()
    }

    /// The one judge of a target, used when choosing and when resolving (CR 608.2b).
    /// A player must be in the game; an object must be the same object
    /// (CR 400.7), on the battlefield, with one of the filter's card types.
    /// `_you`, the spell's controller, matters from plan E3 on (hexproof,
    /// CR 702.11b).
    pub(crate) fn target_ok(&self, filter: Filter, target: Target, _you: PlayerId) -> bool {
        match target {
            Target::Player(p) => filter.players && self.in_game(p),
            Target::Object(id) => {
                self.state().zone_of(id) == Some(ZoneId::Battlefield)
                    && self.chars(id).is_some_and(|c| {
                        CardType::ALL
                            .iter()
                            .any(|&t| filter.types & type_bit(t) != 0 && c.has_type(t))
                    })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::card::Filter;
    use crate::ids::PlayerId;
    use crate::procs::MoveRequest;
    use crate::state::{Target, ZoneId};
    use crate::testing::{MOUNTAIN, MURDER, WALL, main_phase, put};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 115.4, CR 608.2b
    fn targets_are_players_in_seat_order_then_permanents_in_battlefield_order() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        let w2 = put(&mut g, WALL, P2, ZoneId::Battlefield);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let w1 = put(&mut g, WALL, P1, ZoneId::Battlefield);
        assert!(g.concede(P3));
        use Target::{Object, Player};
        assert_eq!(
            g.legal_targets(Filter::ANY, P1),
            vec![Player(P1), Player(P2), Object(w2), Object(w1)]
        );
        assert_eq!(
            g.legal_targets(Filter::CREATURE, P1),
            vec![Object(w2), Object(w1)]
        );
        assert!(!g.target_ok(Filter::ANY, Player(P3), P1));
        let gone = g.move_object(MoveRequest::new(w2, ZoneId::Graveyard(P2)));
        assert!(gone.is_some() && !g.target_ok(Filter::CREATURE, Object(w2), P1));
    }
}
