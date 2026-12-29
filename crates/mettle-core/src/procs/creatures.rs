//! What makes a permanent a creature in play (CR 302, CR 702): summoning
//! sickness and protection. Both are the old engine's judges (K5, K6),
//! read from the object's controller, its `control_since` and the printed
//! characteristics of what a protection keyword names.

use crate::card::Keywords;
use crate::chars::Chars;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::effect::Known;
use mettle_types::CardType;

/// What protection judges a source by (decided 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quality {
    /// A permanent: the blocking creature, the source of damage, an Aura or
    /// Equipment attached. Its characteristics after the layers.
    Object(ObjectId),
    /// The definition of a spell or ability that targets. Its printed
    /// characteristics.
    Def(DefId),
    /// A departed source's last known characteristics (CR 608.2h).
    Known(Known),
}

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

    /// CR 702.16a (decided 13): `id` has protection from a source with
    /// `source`'s characteristics controlled by `source_controller`. The
    /// controller is judged from `id`'s controller, who the protection
    /// belongs to. The one judge of protection: targets, damage, blocking
    /// and attachment use it. A permanent source is read by what it is after
    /// the layers (CR 613.1; one that is gone is no source), a definition by
    /// what it prints (CR 702.16b: a spell or ability), a departed damage
    /// source by what it last was (CR 608.2h).
    pub(crate) fn protected_from(
        &self,
        id: ObjectId,
        source: Quality,
        source_controller: PlayerId,
    ) -> bool {
        let (Some(o), Some(c)) = (self.state().object(id), self.chars(id)) else {
            return false;
        };
        // A zone, an owner or a name play no part (the old `card_matches`).
        let source = match source {
            Quality::Object(s) => match self.chars(s) {
                Some(s) => s,
                None => return false,
            },
            Quality::Def(d) => Chars::printed(self.pool(), d),
            Quality::Known(k) => Chars::looked_back(self.pool(), &k),
        };
        c.protection()
            .iter()
            .any(|f| source.fits(f, source_controller, o.controller()))
    }
}

#[cfg(test)]
mod tests {
    use crate::card::effect::CopyExcept;
    use crate::card::filter::{TargetKind, TargetSpec};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::procs::combat::BlockRefusal;
    use crate::state::{Target, ZoneId};
    use crate::testing::{
        MURDER, choose, def_a, def_e4d, e4a, e4d, main_phase_in, pass_until, put, ready,
    };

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

    /// A token that is a copy of `of`, under `controller` (CR 707.2).
    fn copy_of(g: &mut Game, of: ObjectId, controller: PlayerId) -> ObjectId {
        g.create_token_copy(of, controller, &CopyExcept::default(), DefId(0), 0)
            .unwrap_or_else(|| panic!("no token copy"))
    }

    /// P1's Test Paladin (protection from red), ready, and P2's Test Ogre
    /// (red) and Test Bear (green), with a token copy of each of P2's.
    fn paladin_and_copies() -> (Game, ObjectId, ObjectId, ObjectId) {
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        let paladin = put(&mut g, def_e4d("Test Paladin"), P1, ZoneId::Battlefield);
        ready(&mut g, paladin);
        let ogre = put(&mut g, def_e4d("Test Ogre"), P2, ZoneId::Battlefield);
        let bear = put(&mut g, def_e4d("Test Bear"), P2, ZoneId::Battlefield);
        let red = copy_of(&mut g, ogre, P2);
        let green = copy_of(&mut g, bear, P2);
        (g, paladin, red, green)
    }

    #[test] // CR 702.16f, CR 707.2: a token copy is as red as what it copies
    fn a_red_token_copy_cannot_block_the_paladin() {
        let (mut g, paladin, red, green) = paladin_and_copies();
        assert!(
            g.block_refusals(P2, &[(red, paladin)])
                .contains(&BlockRefusal::Protection)
        );
        assert!(
            !g.block_refusals(P2, &[(green, paladin)])
                .contains(&BlockRefusal::Protection)
        );
        // The decision offers what is legal: the Bear's copy blocks, the
        // Ogre's copy doesn't.
        pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareAttacker")
        });
        choose(&mut g, "Test Paladin attacks P2");
        pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareBlocker")
        });
        let labels = g.option_labels();
        assert!(
            labels
                .iter()
                .any(|l| l == "Test Bear blocks Test Paladin (P1)"),
            "{labels:?}"
        );
        assert!(
            !labels.iter().any(|l| l.starts_with("Test Ogre blocks")),
            "{labels:?}"
        );
    }

    #[test] // CR 702.16e, CR 707.2
    fn damage_from_a_red_token_copy_to_the_paladin_is_prevented() {
        let (mut g, paladin, red, green) = paladin_and_copies();
        let from = g.events().len();
        g.deal_damage(red, None, Target::Object(paladin), 3, true);
        assert!(
            g.events()[from..]
                .iter()
                .any(|e| matches!(e, Event::DamagePrevented { source, .. } if *source == red)),
            "{:?}",
            &g.events()[from..]
        );
        assert_eq!(
            g.state()
                .object(paladin)
                .map(crate::state::GameObject::damage),
            Some(0)
        );
        // A green copy hurts it.
        g.deal_damage(green, None, Target::Object(paladin), 1, true);
        assert_eq!(
            g.state()
                .object(paladin)
                .map(crate::state::GameObject::damage),
            Some(1)
        );
    }

    #[test] // CR 702.16b: a spell or ability is judged by its definition
    fn spells_and_abilities_still_judge_by_their_definition() {
        let (g, paladin, _, _) = paladin_and_copies();
        let any = TargetSpec {
            kind: TargetKind::Any,
            up_to: None,
        };
        let bolt = g.legal_targets(&any, P1, None, def_e4d("Test Bolt"));
        assert!(!bolt.contains(&Target::Object(paladin)), "{bolt:?}");
        // A white spell may target it.
        let insight = g.legal_targets(&any, P2, None, def_e4d("Test Insight"));
        assert!(insight.contains(&Target::Object(paladin)), "{insight:?}");
    }
}
