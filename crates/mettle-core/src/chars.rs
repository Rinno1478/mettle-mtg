//! The one place rule code reads an object's characteristics from (design
//! 5.4). In E2 an object has the printed characteristics of the face its
//! `FaceState` names (CR 712.8); E4 replaces the body with the layers
//! (CR 613.1) and keeps the methods.

use mettle_types::{CardType, Color, Colors, ManaSymbol};

use crate::card::filter::Filter;
use crate::card::{
    AbilityRef, AbilitySlot, ActivatedDef, CardPool, FaceDef, Keywords, ManaAbilityDef,
    ReplacementDef, SpellDef, StaticDef, TriggeredDef,
};
use crate::cost::ManaShape;
use crate::counters::CounterKind;
use crate::game::Game;
use crate::ids::{DefId, NameId, ObjectId, PlayerId};

/// An object's characteristics as rule code reads them (CR 109.3).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Chars<'g> {
    card: DefId,
    face: u8,
    def: &'g FaceDef,
    pool: &'g CardPool,
    /// CR 613.4c: the +1/+1 counters less the -1/-1 counters on it.
    counter_pt: i32,
}

impl Game {
    /// The one place rule code reads characteristics from (design 5.4).
    pub(crate) fn chars(&self, id: ObjectId) -> Option<Chars<'_>> {
        let o = self.state().object(id)?;
        let face = o.face().face;
        let def = self.pool().get(o.card()).faces().get(usize::from(face))?;
        let net = i64::from(o.counter(CounterKind::PLUS_ONE))
            - i64::from(o.counter(CounterKind::MINUS_ONE));
        Some(Chars {
            card: o.card(),
            face,
            def,
            pool: self.pool(),
            counter_pt: i32::try_from(net).unwrap_or(0),
        })
    }
}

impl<'g> Chars<'g> {
    /// The definition it is an object of: the source of its targeting checks.
    pub(crate) fn def_id(&self) -> DefId {
        self.card
    }

    /// The printed characteristics of definition `card`'s front face, as
    /// protection reads a source (CR 702.16a): no object, so no zone, owner
    /// or counters.
    pub(crate) fn printed(pool: &'g CardPool, card: DefId) -> Chars<'g> {
        Chars {
            card,
            face: 0,
            def: pool.get(card).front(),
            pool,
            counter_pt: 0,
        }
    }

    /// The characteristics part of the one filter judge (decided 19): types,
    /// supertypes, subtypes, color, and the controller's relation (CR 109.5),
    /// for an object controlled by `controller` and a filter read from `you`.
    /// Types, supertypes and subtypes match any one listed, "not" fields none.
    pub(crate) fn fits(&self, f: &Filter, controller: PlayerId, you: PlayerId) -> bool {
        let (types, supertypes) = (self.types(), self.supertypes());
        if (f.types != 0 && types & f.types == 0) || types & f.not_types != 0 {
            return false;
        }
        if (f.supertypes != 0 && supertypes & f.supertypes == 0)
            || supertypes & f.not_supertypes != 0
        {
            return false;
        }
        if !f.subtypes.is_empty() && !f.subtypes.iter().any(|s| self.has_subtype(*s)) {
            return false;
        }
        if f.color.is_some_and(|wanted| !self.has_any_color(wanted)) {
            return false;
        }
        f.controller.is_none_or(|r| r.holds(you, controller))
    }

    pub(crate) fn name(&self) -> &'g str {
        self.pool.name(self.def.name())
    }

    /// The name's id in the pool's table (rule code compares names by
    /// `GameCards::name_rank`, not as strings: design 5.3).
    pub(crate) fn name_id(&self) -> NameId {
        self.def.name()
    }

    pub(crate) fn is_land(&self) -> bool {
        self.has_type(CardType::Land)
    }

    pub(crate) fn has_type(&self, t: CardType) -> bool {
        self.def.has_type(t)
    }

    /// The card types; bit i is `CardType::ALL[i]`.
    pub(crate) fn types(&self) -> u16 {
        self.def.types
    }

    /// The supertypes; bit i is `Supertype::ALL[i]`.
    pub(crate) fn supertypes(&self) -> u8 {
        self.def.supertypes
    }

    /// Whether it is any of these colors (CR 105.2).
    pub(crate) fn has_any_color(&self, wanted: Colors) -> bool {
        Color::ALL
            .into_iter()
            .any(|c| wanted.contains(c) && self.def.colors.contains(c))
    }

    /// Whether it has the subtype with this id of the pool's subtype table.
    pub(crate) fn has_subtype(&self, subtype: u32) -> bool {
        self.def.subtypes.binary_search(&subtype).is_ok()
    }

    /// The mana cost's symbols, if the face has a cost (CR 202.1a).
    pub(crate) fn cost(&self) -> Option<&'g ManaShape> {
        self.def.cost.as_ref()
    }

    /// The mana value (CR 202.3), with each X in the mana cost counted as
    /// `x` (CR 202.3e); 0 with no mana cost (CR 202.3a).
    pub(crate) fn mana_value(&self, x: u32) -> u32 {
        self.def.mana_cost.as_ref().map_or(0, |cost| {
            let xs = cost
                .symbols()
                .iter()
                .filter(|s| matches!(s, ManaSymbol::Variable(_)))
                .count();
            let xs = u32::try_from(xs).unwrap_or(u32::MAX);
            cost.mana_value().saturating_add(x.saturating_mul(xs))
        })
    }

    /// The printed power and the counters' change (CR 613.4c; layers come in
    /// E4d); none if it has no printed power.
    pub(crate) fn power(&self) -> Option<i32> {
        self.def.power.map(|p| p.saturating_add(self.counter_pt))
    }

    /// The printed toughness and the counters' change (CR 613.4c).
    pub(crate) fn toughness(&self) -> Option<i32> {
        self.def
            .toughness
            .map(|t| t.saturating_add(self.counter_pt))
    }

    pub(crate) fn keywords(&self) -> Keywords {
        self.def.keywords
    }

    /// CR 702.16a: the qualities it has protection from.
    pub(crate) fn protection(&self) -> &'g [Filter] {
        &self.def.protection
    }

    pub(crate) fn spell(&self) -> Option<&'g SpellDef> {
        self.def.spell.as_ref()
    }

    /// CR 110.4: artifact, battle, creature, enchantment, land or planeswalker.
    pub(crate) fn is_permanent(&self) -> bool {
        [
            CardType::Artifact,
            CardType::Battle,
            CardType::Creature,
            CardType::Enchantment,
            CardType::Land,
            CardType::Planeswalker,
        ]
        .into_iter()
        .any(|t| self.has_type(t))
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

    /// The activated abilities that use the stack, in printed order (J10).
    pub(crate) fn activated(&self) -> &'g [ActivatedDef] {
        &self.def.activated
    }

    /// The triggered abilities (CR 603.1): the printed ones in printed order,
    /// then the ones keywords make (L1).
    pub(crate) fn triggered(&self) -> &'g [TriggeredDef] {
        &self.def.triggered
    }

    /// The static abilities that change the rules (CR 604.1), in printed
    /// order.
    pub(crate) fn statics(&self) -> &'g [StaticDef] {
        self.def.statics()
    }

    /// The replacement effects (CR 614.1), in printed order.
    pub(crate) fn replacements(&self) -> &'g [ReplacementDef] {
        self.def.replacements()
    }

    /// The activated ability `r` names (one that uses the stack), if the
    /// object has it.
    pub(crate) fn activated_ability(&self, r: AbilityRef) -> Option<&'g ActivatedDef> {
        if r.card != self.card || r.face != self.face {
            return None;
        }
        self.activated().iter().find(|a| a.slot == r.slot)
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
    use crate::card::effect::{Eff, Qty, Recipient};
    use crate::card::filter::TargetKind;
    use crate::card::{AbilityRef, AbilitySlot, EngineAbility, Keywords, ManaType};
    use crate::cost::requirement;
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::procs::MoveRequest;
    use crate::state::ZoneId;
    use crate::testing::{BOLT, FOREST, WALL, WASTES, lands, setup, spells};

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
            .move_object(MoveRequest::new(forest, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert!(g.chars(forest).is_none() && g.chars(moved).is_some());
    }

    #[test] // CR 110.4, CR 202.1a
    fn chars_read_cost_stats_keywords_and_spell() {
        let g = Game::setup(
            spells(),
            &setup(vec![vec![WALL, BOLT], vec![FOREST; 2]], None),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let lib = g.state().zone(ZoneId::Library(P1));
        let (bolt, wall) = (lib[0], lib[1]);
        let (w, b) = (
            g.chars(wall).unwrap_or_else(|| panic!("no chars")),
            g.chars(bolt).unwrap_or_else(|| panic!("no chars")),
        );
        assert_eq!(
            (w.power(), w.toughness(), w.is_permanent(), w.spell()),
            (Some(0), Some(4), true, None)
        );
        assert!(w.keywords().has(Keywords::DEFENDER) && !b.keywords().has(Keywords::DEFENDER));
        assert_eq!(w.cost().map(|c| requirement(c, 0, &[]).0.total()), Some(2));
        assert_eq!(b.power(), None);
        assert!(!b.is_permanent());
        let s = b.spell().unwrap_or_else(|| panic!("a spell"));
        assert_eq!(
            (&s.effect, &s.targets[0].kind),
            (
                &Eff::DealDamage {
                    to: Recipient::Target(0),
                    amount: Qty::Fixed(3)
                },
                &TargetKind::Any
            )
        );
    }
}
