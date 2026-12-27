//! The one place rule code reads an object's characteristics from (design
//! 5.4). An object has the printed characteristics of the face its
//! `FaceState` names (CR 712.8); on the battlefield, once a game has layer
//! static abilities or saved continuous effects, it has what the layers made
//! of them (CR 613.1; `layers.rs`, decided 4 and 5).

use std::borrow::Cow;

use mettle_types::{CardType, Colors, ManaSymbol};

use crate::card::filter::{Filter, TargetKind, TargetSpec};
use crate::card::{
    AbilityRef, AbilitySlot, ActivatedDef, CardPool, FaceDef, Keywords, ManaAbilityDef, ManaType,
    OpeningHandDef, ReplacementDef, SpellDef, StaticDef, TriggeredDef, type_bit,
};
use crate::cost::ManaShape;
use crate::counters::CounterKind;
use crate::game::Game;
use crate::ids::{DefId, NameId, ObjectId, PlayerId};
use crate::layers::{Characteristics, LayerState};
use crate::procs::effect::Known;
use crate::state::ZoneId;

/// An object's characteristics as rule code reads them (CR 109.3).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Chars<'g> {
    card: DefId,
    face: u8,
    def: &'g FaceDef,
    pool: &'g CardPool,
    /// CR 613.4c: the +1/+1 counters less the -1/-1 counters on it, clamped
    /// to the `i32` range.
    counter_pt: i32,
    /// What the layers made of it (decided 4); `None` reads the face's
    /// printed values, as every object does in a game the layers can't
    /// change.
    layered: Option<&'g Characteristics>,
    /// What a gone object last was (CR 603.10a; decided 14): overrides the
    /// definition's types, colors, abilities and power and toughness.
    looked: Option<LookedBack>,
}

/// The face of an object with no characteristics, a card exiled face down
/// (CR 406.3a): no name (`NameId(u32::MAX)` is outside every pool), types,
/// colors, abilities, mana cost or power and toughness.
static NO_CHARACTERISTICS: FaceDef = FaceDef {
    name: NameId(u32::MAX),
    mana_cost: None,
    types: 0,
    supertypes: 0,
    subtypes: Vec::new(),
    colors: Colors::COLORLESS,
    power: None,
    toughness: None,
    loyalty: None,
    mana_abilities: Vec::new(),
    cost: None,
    keywords: Keywords::NONE,
    protection: Vec::new(),
    spell: None,
    activated: Vec::new(),
    triggered: Vec::new(),
    statics: Vec::new(),
    replacements: Vec::new(),
    layers: Vec::new(),
    enchant: None,
    search_exile: None,
    granted: Vec::new(),
    opening_hand: Vec::new(),
};

/// The characteristics an object last had on the battlefield, as `Known`
/// holds them (decided 14).
#[derive(Debug, Clone, Copy)]
struct LookedBack {
    types: u16,
    supertypes: u8,
    colors: Colors,
    abilities: bool,
    power: Option<i32>,
    toughness: Option<i32>,
}

impl Game {
    /// The one place rule code reads characteristics from (design 5.4).
    pub(crate) fn chars(&self, id: ObjectId) -> Option<Chars<'_>> {
        let o = self.state().object(id)?;
        // Decided 5: the fast path reads the printed values and leaves the
        // layer cache empty.
        let layered = if self.layers_live() && self.state().zone_of(id) == Some(ZoneId::Battlefield)
        {
            self.layer_state().get(id)
        } else {
            None
        };
        let (card, face) = layered.map_or((o.card(), o.face().face), |l| (l.card, l.face));
        let def = if o.face().face_down {
            &NO_CHARACTERISTICS
        } else {
            self.pool().get(card).faces().get(usize::from(face))?
        };
        let net = i64::from(o.counter(CounterKind::PLUS_ONE))
            - i64::from(o.counter(CounterKind::MINUS_ONE));
        Some(Chars {
            card,
            face,
            def,
            pool: self.pool(),
            // Not 0 on an overflow: the count of counters is what is huge.
            counter_pt: i32::try_from(net).unwrap_or(if net > 0 { i32::MAX } else { i32::MIN }),
            layered,
            looked: None,
        })
    }

    /// The layers' result for the battlefield, cached until the state
    /// changes (decided 5).
    pub(crate) fn layer_state(&self) -> &LayerState {
        self.runtime()
            .caches()
            .layer_state(|| self.compute_layers())
    }

    /// CR 707.2: the definition `id` has after layer 1, the one its name and
    /// copiable values are those of (decided 18); the card it is, off the
    /// battlefield.
    pub fn copiable_def(&self, id: ObjectId) -> Option<DefId> {
        self.chars(id).map(|c| c.def_id())
    }

    /// The mana abilities `id` has as the layers leave them, in the order
    /// `Chars::mana_abilities` gives (N1): the position of an ability in this
    /// list is the one `Action::ActivateMana` and a payment plan name.
    pub fn mana_abilities_of(&self, id: ObjectId) -> Vec<AbilityRef> {
        self.chars(id).map_or_else(Vec::new, |c| {
            c.mana_abilities().map(|m| c.ability(m.slot)).collect()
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
            layered: None,
            looked: None,
        }
    }

    /// CR 603.10a (decided 14): what an object that is gone last was on the
    /// battlefield: the face of the definition it last had after layer 1
    /// (`k.copiable`), with the types, supertypes, colors, power and
    /// toughness it last had, and no abilities if it had lost them.
    /// Subtypes are those the definition prints, and so are the keywords: the
    /// looked-back set falls back to the printed one (layer-6 grants are not
    /// remembered). The power and toughness already include the counters it
    /// had. `Known.copiable` has no face index, so face 0 is assumed.
    pub(crate) fn looked_back(pool: &'g CardPool, k: &Known) -> Chars<'g> {
        let creature = k.types & type_bit(CardType::Creature) != 0;
        Chars {
            looked: Some(LookedBack {
                types: k.types,
                supertypes: k.supertypes,
                colors: k.colors,
                abilities: k.abilities,
                power: creature.then_some(k.power),
                toughness: creature.then_some(k.toughness),
            }),
            ..Chars::printed(pool, k.copiable)
        }
    }

    /// The characteristics part of the one filter judge (decided 19): types,
    /// supertypes, subtypes, color, and the controller's relation (CR 109.5),
    /// for an object controlled by `controller` and a filter read from `you`.
    /// Types, supertypes and subtypes match any one listed, "not" fields none.
    pub(crate) fn fits(&self, f: &Filter, controller: PlayerId, you: PlayerId) -> bool {
        f.fits_chars(
            self.types(),
            self.supertypes(),
            self.subtypes(),
            self.colors(),
            controller,
            you,
        )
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
        self.types() & type_bit(t) != 0
    }

    /// The card types; bit i is `CardType::ALL[i]`.
    pub(crate) fn types(&self) -> u16 {
        match (self.looked, self.layered) {
            (Some(k), _) => k.types,
            (None, l) => l.map_or(self.def.types, |l| l.types),
        }
    }

    /// The supertypes; bit i is `Supertype::ALL[i]`.
    pub(crate) fn supertypes(&self) -> u8 {
        match (self.looked, self.layered) {
            (Some(k), _) => k.supertypes,
            (None, l) => l.map_or(self.def.supertypes, |l| l.supertypes),
        }
    }

    /// Its colors (CR 105.2).
    pub(crate) fn colors(&self) -> Colors {
        match (self.looked, self.layered) {
            (Some(k), _) => k.colors,
            (None, l) => l.map_or(self.def.colors, |l| l.colors),
        }
    }

    /// The subtypes, ids of the pool's subtype table, sorted.
    pub(crate) fn subtypes(&self) -> &'g [u32] {
        self.layered
            .map_or(&self.def.subtypes[..], |l| &l.subtypes[..])
    }

    /// Whether it still has the abilities its definition prints (CR 613.1f).
    pub(crate) fn has_abilities(&self) -> bool {
        match (self.looked, self.layered) {
            (Some(k), _) => k.abilities,
            (None, l) => l.is_none_or(|l| l.abilities),
        }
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

    /// The power through layer 7c and the counters' change (CR 613.4c); none
    /// if it has no power.
    pub(crate) fn power(&self) -> Option<i32> {
        let base = match self.looked {
            Some(k) => k.power,
            None => self.layered.map_or(self.def.power, |l| l.power),
        };
        base.map(|p| p.saturating_add(self.counter_pt))
    }

    /// The toughness through layer 7c and the counters' change (CR 613.4c).
    pub(crate) fn toughness(&self) -> Option<i32> {
        let base = match self.looked {
            Some(k) => k.toughness,
            None => self.layered.map_or(self.def.toughness, |l| l.toughness),
        };
        base.map(|t| t.saturating_add(self.counter_pt))
    }

    pub(crate) fn keywords(&self) -> Keywords {
        if self.looked.is_some_and(|k| !k.abilities) {
            return Keywords::default();
        }
        self.layered.map_or(self.def.keywords, |l| l.keywords)
    }

    /// CR 702.16a: the qualities it has protection from.
    pub(crate) fn protection(&self) -> &'g [Filter] {
        if self.has_abilities() {
            &self.def.protection
        } else {
            &[]
        }
    }

    pub(crate) fn spell(&self) -> Option<&'g SpellDef> {
        self.def.spell.as_ref()
    }

    /// CR 702.5a, CR 303.4a: what an Aura of this definition can enchant.
    pub(crate) fn enchant(&self) -> Option<&'g TargetKind> {
        self.def.enchant()
    }

    /// CR 601.2c, CR 303.4a: the target slots of the spell: those of its
    /// spell ability, or an Aura's one, what it enchants.
    pub(crate) fn spell_targets(&self) -> Cow<'g, [TargetSpec]> {
        match (self.def.spell.as_ref(), self.def.enchant()) {
            (Some(s), _) => Cow::Borrowed(&s.targets),
            (None, Some(kind)) => Cow::Owned(vec![TargetSpec {
                kind: kind.clone(),
                up_to: None,
            }]),
            (None, None) => Cow::Borrowed(&[]),
        }
    }

    /// Whether it has the subtype `subtype` (an id of the pool's table, or
    /// `None` for a subtype no card of the pool has).
    pub(crate) fn has_subtype(&self, subtype: Option<u32>) -> bool {
        subtype.is_some_and(|s| self.subtypes().contains(&s))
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

    /// The mana abilities (CR 605.1a): the printed ones in printed order (if
    /// it still has its abilities), then the ones basic land types gave it
    /// in the order they were added (CR 305.6; N1).
    pub(crate) fn mana_abilities(self) -> impl Iterator<Item = &'g ManaAbilityDef> + 'g {
        let printed: &'g [ManaAbilityDef] = if self.has_abilities() {
            self.def.mana_abilities()
        } else {
            &[]
        };
        let pool = self.pool;
        let given: &'g [ManaType] = self.layered.map_or(&[], |l| &l.intrinsic[..]);
        printed
            .iter()
            .chain(given.iter().map(move |t| pool.intrinsic(*t)))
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
        if self.has_abilities() {
            &self.def.activated
        } else {
            &[]
        }
    }

    /// The triggered abilities (CR 603.1): the printed ones in printed order,
    /// then the ones keywords make (L1).
    pub(crate) fn triggered(&self) -> &'g [TriggeredDef] {
        if self.has_abilities() {
            &self.def.triggered
        } else {
            &[]
        }
    }

    /// CR 613.1a: the triggered abilities a copy effect granted (none if
    /// printed); an effect that removes abilities removes them too (CR
    /// 613.1f).
    pub(crate) fn granted(&self) -> &'g [AbilityRef] {
        self.layered.map_or(&[], |l| &l.granted[..])
    }

    /// The name under which the cards a search this permanent controls finds
    /// are remembered (decided 7).
    pub(crate) fn search_exile(&self) -> Option<u8> {
        if self.has_abilities() {
            self.def.search_exile()
        } else {
            None
        }
    }

    /// Its action from an opening hand (CR 103.6; decided 8 of plan E4g).
    pub(crate) fn opening_hand(&self) -> Option<&'g OpeningHandDef> {
        if self.has_abilities() {
            self.def.opening_hand.first()
        } else {
            None
        }
    }

    /// The static abilities that change the rules (CR 604.1), in printed
    /// order.
    pub(crate) fn statics(&self) -> &'g [StaticDef] {
        if self.has_abilities() {
            self.def.statics()
        } else {
            &[]
        }
    }

    /// The replacement effects (CR 614.1), in printed order.
    pub(crate) fn replacements(&self) -> &'g [ReplacementDef] {
        if self.has_abilities() {
            self.def.replacements()
        } else {
            &[]
        }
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
        self.mana_abilities().find(|m| m.slot == r.slot)
    }
}

#[cfg(test)]
mod tests {
    use mettle_types::{CardType, Colors};

    use crate::card::effect::{Eff, Qty, Recipient};
    use crate::card::filter::{Filter, TargetKind};
    use crate::card::{AbilityRef, AbilitySlot, EngineAbility, Keywords, ManaType, type_bit};
    use crate::cost::requirement;
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::procs::MoveRequest;
    use crate::state::ZoneId;
    use crate::testing::{
        BOLT, FOREST, MURDER, WALL, WASTES, def_e4d, e4d, lands, main_phase_in, put, setup, spells,
    };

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
            c.mana_ability(r)
                .map(|m| g.mana_ability_bags(m, forest, P1).to_vec()),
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

    #[test] // decided 5, design 5.6: the cache never outlives a change of state
    fn the_cache_follows_an_anthem_leaving() {
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        let anthem = put(&mut g, def_e4d("Test Anthem"), P1, ZoneId::Battlefield);
        let bear = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        let read = |g: &Game| g.chars(bear).map(|c| (c.power(), c.toughness()));
        assert_eq!(read(&g), Some((Some(3), Some(3))));
        assert!(g.runtime().caches().cached_layers().is_some());
        g.move_object(MoveRequest::new(anthem, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert!(g.runtime().caches().cached_layers().is_none());
        assert_eq!(read(&g), Some((Some(2), Some(2))));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 5: nothing to apply, nothing computed
    fn the_fast_path_reads_printed_values() {
        use crate::testing::{def_e4c, e4c};
        let mut g = main_phase_in(e4c(), 2, vec![MURDER; 20]);
        let bear = put(&mut g, def_e4c("Test Bear"), P1, ZoneId::Battlefield);
        assert!(!g.layers_live());
        let c = g.chars(bear).unwrap_or_else(|| panic!("no chars"));
        assert_eq!((c.power(), c.toughness()), (Some(2), Some(2)));
        assert!(g.runtime().caches().cached_layers().is_none());
        // A game whose cards have a layer static ability takes the other path.
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        put(&mut g, def_e4d("Test Anthem"), P1, ZoneId::Battlefield);
        let bear = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        assert!(g.layers_live());
        let _ = g.chars(bear);
        assert!(g.runtime().caches().cached_layers().is_some());
    }

    #[test] // N1: a land's mana abilities in the order the layers leave them
    fn mana_abilities_of_names_the_layered_abilities() {
        let g = Game::setup(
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
        assert_eq!(
            g.mana_abilities_of(forest),
            c.mana_abilities()
                .map(|m| c.ability(m.slot))
                .collect::<Vec<_>>()
        );
        assert_eq!(g.copiable_def(forest), Some(FOREST));
    }

    #[test] // CR 406.3a: a card exiled face down has no characteristics
    fn a_face_down_exiled_card_has_no_characteristics() {
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        let bear = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        let exiled = g
            .move_object(MoveRequest::new(bear, ZoneId::Exile).face_down())
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let c = g.chars(exiled).unwrap_or_else(|| panic!("no chars"));
        assert_eq!(c.name(), "");
        assert_eq!(
            (c.types(), c.supertypes(), c.colors()),
            (0, 0, Colors::COLORLESS)
        );
        assert!(c.subtypes().is_empty() && c.cost().is_none() && c.spell().is_none());
        assert_eq!(c.keywords(), Keywords::default());
        assert_eq!((c.power(), c.toughness(), c.mana_value(0)), (None, None, 0));
        assert!(c.mana_abilities().next().is_none() && c.activated().is_empty());
        assert!(c.triggered().is_empty() && c.statics().is_empty());
        let creatures = Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        };
        assert!(!g.matches(&creatures, exiled, P1, None));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
