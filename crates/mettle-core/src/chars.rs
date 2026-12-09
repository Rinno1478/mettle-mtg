//! The one place rule code reads an object's characteristics from (design
//! 5.4). In E2 an object has the printed characteristics of the face its
//! `FaceState` names (CR 712.8); E4 replaces the body with the layers
//! (CR 613.1) and keeps the methods.

use mettle_types::CardType;

use crate::card::{AbilityRef, AbilitySlot, CardPool, FaceDef, ManaAbilityDef};
use crate::game::Game;
use crate::ids::{DefId, ObjectId};

/// An object's characteristics as rule code reads them (CR 109.3).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Chars<'g> {
    card: DefId,
    face: u8,
    def: &'g FaceDef,
    pool: &'g CardPool,
}

impl Game {
    /// The one place rule code reads characteristics from (design 5.4).
    pub(crate) fn chars(&self, id: ObjectId) -> Option<Chars<'_>> {
        let o = self.state().object(id)?;
        let face = o.face().face;
        let def = self.pool().get(o.card()).faces().get(usize::from(face))?;
        Some(Chars {
            card: o.card(),
            face,
            def,
            pool: self.pool(),
        })
    }
}

impl<'g> Chars<'g> {
    pub(crate) fn name(&self) -> &'g str {
        self.pool.name(self.def.name())
    }

    pub(crate) fn is_land(&self) -> bool {
        self.has_type(CardType::Land)
    }

    pub(crate) fn has_type(&self, t: CardType) -> bool {
        self.def.has_type(t)
    }

    pub(crate) fn mana_abilities(&self) -> &'g [ManaAbilityDef] {
        self.def.mana_abilities()
    }

    /// The reference of one of this face's abilities.
    pub(crate) fn ability(&self, slot: AbilitySlot) -> AbilityRef {
        AbilityRef {
            card: self.card,
            face: self.face,
            slot,
        }
    }

    /// The mana ability `r` names, if the object has it.
    pub(crate) fn mana_ability(&self, r: AbilityRef) -> Option<&'g ManaAbilityDef> {
        if r.card != self.card || r.face != self.face {
            return None;
        }
        self.mana_abilities().iter().find(|m| m.slot == r.slot)
    }
}

#[cfg(test)]
mod tests {
    use crate::card::{AbilityRef, AbilitySlot, EngineAbility, ManaType};
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{Place, ZoneId};
    use crate::testing::{FOREST, WASTES, lands, setup};

    const P1: PlayerId = PlayerId(0);

    #[test] // CR 305.6, CR 109.3
    fn chars_read_the_shown_face_and_name_its_abilities() {
        let mut g = Game::setup(
            lands(),
            &setup(vec![vec![FOREST; 4], vec![WASTES; 4]], None),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let forest = *g
            .state()
            .zone(ZoneId::Library(P1))
            .last()
            .unwrap_or_else(|| panic!("empty"));
        let c = g.chars(forest).unwrap_or_else(|| panic!("no chars"));
        assert_eq!((c.name(), c.is_land()), ("Test Forest", true));
        let r = c.ability(AbilitySlot::Engine(EngineAbility::BasicLandMana(
            ManaType::Green,
        )));
        assert_eq!(r.card, FOREST);
        assert_eq!(
            c.mana_ability(r).map(|m| m.bags.to_vec()),
            Some(vec![[0, 0, 0, 0, 1, 0]])
        );
        let other = AbilityRef {
            card: WASTES,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        assert!(c.mana_ability(other).is_none());
        let moved = g
            .move_object(forest, ZoneId::Graveyard(P1), Place::Top, None)
            .unwrap_or_else(|| panic!("no move"));
        assert!(g.chars(forest).is_none() && g.chars(moved).is_some());
    }
}
