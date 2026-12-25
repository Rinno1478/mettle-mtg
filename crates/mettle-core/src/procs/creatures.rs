//! What makes a permanent a creature in play (CR 302, CR 702): summoning
//! sickness and protection. Both are the old engine's judges (K5, K6),
//! read from the object's controller, its `control_since` and the printed
//! characteristics of what a protection keyword names.

use crate::card::Keywords;
use crate::chars::Chars;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use mettle_types::CardType;

impl Game {
    /// CR 302.6 (K5): it has not been under its controller's control
    /// continuously since their most recent turn began. An object that is
    /// not there counts as sick, as in the old engine.
    pub fn is_summoning_sick(&self, id: ObjectId) -> bool {
        let Some(o) = self.state().object(id) else {
            return true;
        };
        o.control_since() >= self.state().turn().last_turn(o.controller())
    }

    /// A creature that is summoning sick and has no haste (CR 302.6,
    /// CR 702.10c): it can't use an ability whose cost has {T} or {Q}.
    /// A permanent that isn't a creature is never sick this way.
    pub(crate) fn tap_sick(&self, id: ObjectId) -> bool {
        let Some(c) = self.chars(id) else {
            return false;
        };
        c.has_type(CardType::Creature)
            && self.is_summoning_sick(id)
            && !c.keywords().has(Keywords::HASTE)
    }

    /// CR 702.16 (K6): `id` has protection from a source with `source`'s
    /// printed characteristics controlled by `source_controller`. The
    /// controller is judged from `id`'s controller, who the protection
    /// belongs to. The one judge of protection: targets, damage and
    /// blocking use it.
    pub(crate) fn protected_from(
        &self,
        id: ObjectId,
        source: DefId,
        source_controller: PlayerId,
    ) -> bool {
        let (Some(o), Some(c)) = (self.state().object(id), self.chars(id)) else {
            return false;
        };
        // A zone, an owner or a name play no part (the old `card_matches`).
        let printed = Chars::printed(self.pool(), source);
        c.protection()
            .iter()
            .any(|f| printed.fits(f, source_controller, o.controller()))
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::PlayerId;
    use crate::procs::MoveRequest;
    use crate::state::ZoneId;
    use crate::testing::{MURDER, def_a, e4a, main_phase_in, pass_until, put};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    #[test] // CR 302.6 (K5)
    fn a_creature_is_sick_until_its_controllers_next_turn() {
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let bear = put(&mut g, def_a("Test Bear"), P1, ZoneId::Battlefield);
        assert!(g.is_summoning_sick(bear));
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        // P2's turn: it is still not P1's turn since it came.
        assert!(g.is_summoning_sick(bear));
        // CR 302.6: one that came under P1's control on P2's turn is sick
        // until P1's next turn too.
        let card = put(&mut g, def_a("Test Ogre"), P2, ZoneId::Hand(P2));
        let ogre = g
            .move_object(MoveRequest::new(card, ZoneId::Battlefield).controller(P1))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert!(g.is_summoning_sick(ogre));
        pass_until(&mut g, |g| g.state().turn().number() == 3);
        assert!(!g.is_summoning_sick(bear) && !g.is_summoning_sick(ogre));
        // An object that is not there counts as sick.
        let moved = g.move_object(MoveRequest::new(bear, ZoneId::Graveyard(P1)));
        assert!(moved.moved().is_some() && g.is_summoning_sick(bear));
        assert!(!g.is_summoning_sick(ogre));
    }

    #[test] // CR 702.10c, CR 302.6 (K5)
    fn haste_and_noncreatures_are_never_tap_sick() {
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let raider = put(&mut g, def_a("Test Raider"), P1, ZoneId::Battlefield);
        let rock = put(&mut g, def_a("Test Rock"), P1, ZoneId::Battlefield);
        let pinger = put(&mut g, def_a("Test Pinger"), P1, ZoneId::Battlefield);
        assert!(g.is_summoning_sick(raider) && g.is_summoning_sick(rock));
        assert!(!g.tap_sick(raider));
        assert!(!g.tap_sick(rock));
        assert!(g.tap_sick(pinger));
    }
}
