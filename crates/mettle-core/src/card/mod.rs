//! Compiled card definitions and the card pool.

pub(crate) mod effect;
pub(crate) mod filter;
mod input;
mod lower;
mod lower_effect;
mod pool;
pub(crate) mod tokens;

use std::collections::BTreeSet;

use mettle_types::{CardType, Color, Colors, ManaCost, PlayerId, Supertype};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::cost::{CostShape, ManaShape};
use crate::ids::{DefId, NameId};
use effect::{Cond, Eff};

/// A unit of mana any of the five colors can fill (CR 106.1a): bit i is
/// `ManaType::ALL[i]`.
pub(crate) const ANY_COLOR: u8 = 0b1_1111;

/// H12: every outcome of adding mana by one of `alternatives`, each a list
/// of units (see [`ANY_COLOR`]), in descending [W, U, B, R, G, C] order (so
/// one mana of any color comes out W, U, B, R, G), as the old engine's
/// `mana_output` and `expand_bags`.
pub(crate) fn expand_bags(alternatives: &[Vec<u8>]) -> SmallVec<[ManaBag; 1]> {
    let mut out: Vec<ManaBag> = Vec::new();
    for units in alternatives {
        let mut bags: Vec<ManaBag> = vec![[0; 6]];
        for unit in units {
            let mut next = Vec::new();
            for bag in &bags {
                for t in ManaType::ALL
                    .iter()
                    .filter(|t| unit & (1 << t.index()) != 0)
                {
                    let mut b = *bag;
                    b[t.index()] += 1;
                    next.push(b);
                }
            }
            next.sort_unstable();
            next.dedup();
            bags = next;
        }
        out.extend(bags);
    }
    out.sort_unstable_by(|a, b| b.cmp(a));
    out.dedup();
    out.into_iter().collect()
}
use filter::{Filter, TargetSpec};

pub use input::{CardInput, FaceInput, Layout, Unsupported};
pub(crate) use lower::lower;
pub use pool::CardPool;
pub(crate) use pool::Names;

/// The six types of mana (CR 106.1a, 106.1b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaType {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaType {
    pub const ALL: [ManaType; 6] = [
        ManaType::White,
        ManaType::Blue,
        ManaType::Black,
        ManaType::Red,
        ManaType::Green,
        ManaType::Colorless,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The type of mana a color's mana is (CR 106.1a).
    pub(crate) fn of_color(c: Color) -> ManaType {
        match c {
            Color::White => ManaType::White,
            Color::Blue => ManaType::Blue,
            Color::Black => ManaType::Black,
            Color::Red => ManaType::Red,
            Color::Green => ManaType::Green,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            ManaType::White => "{W}",
            ManaType::Blue => "{U}",
            ManaType::Black => "{B}",
            ManaType::Red => "{R}",
            ManaType::Green => "{G}",
            ManaType::Colorless => "{C}",
        }
    }
}

/// Counts of mana by [`ManaType`], in that order.
pub type ManaBag = [u8; 6];

/// An ability the rules give an object without it being printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EngineAbility {
    /// A basic land type's intrinsic "{T}: Add {X}" (CR 305.6).
    BasicLandMana(ManaType),
}

/// Where an ability comes from on its face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AbilitySlot {
    /// The i-th printed ability.
    Printed(u16),
    /// The i-th keyword ability.
    Keyword(u16),
    Engine(EngineAbility),
}

/// A reference to one ability of one face of one definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AbilityRef {
    pub card: DefId,
    pub face: u8,
    pub slot: AbilitySlot,
}

/// A mana ability (CR 605.1a) with its outcomes precomputed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaAbilityDef {
    pub slot: AbilitySlot,
    /// Every distinct outcome of one activation.
    pub bags: SmallVec<[ManaBag; 1]>,
    /// J12: the cost is exactly {T} and the effect is only mana and life or
    /// damage for its controller; only these pay for costs (decided 7).
    pub tap_only: bool,
    /// What activating it costs (CR 605.3b): paid first, over the effect.
    pub(crate) cost: CostShape,
    /// What it does: adds mana (CR 106.3) and maybe more.
    pub(crate) effect: Eff,
}

/// One compiled face. Types and subtypes are small integers; names are ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceDef {
    pub(crate) name: NameId,
    pub(crate) mana_cost: Option<ManaCost>,
    /// Bit i is `CardType::ALL[i]`.
    pub(crate) types: u16,
    /// Bit i is `Supertype::ALL[i]`.
    pub(crate) supertypes: u8,
    /// Subtype ids from the pool's subtype table, sorted.
    pub(crate) subtypes: Vec<u32>,
    pub(crate) colors: Colors,
    pub(crate) power: Option<i32>,
    pub(crate) toughness: Option<i32>,
    pub(crate) loyalty: Option<i32>,
    pub(crate) mana_abilities: Vec<ManaAbilityDef>,
    /// The mana cost's symbols, parsed once at lowering (design 5.3). None
    /// for lands and for faces without a cost (CR 202.1a).
    pub(crate) cost: Option<ManaShape>,
    pub(crate) keywords: Keywords,
    /// Protection from each of these (CR 702.16a): a source matching one
    /// can't target it, damage it, enchant it, equip it or be blocked by it
    /// (DEBT, CR 702.16b to CR 702.16f).
    pub(crate) protection: Vec<Filter>,
    /// What the spell does, for an instant or a sorcery.
    pub(crate) spell: Option<SpellDef>,
    /// The activated abilities that use the stack (CR 602), in printed order;
    /// the mana abilities are in `mana_abilities` (CR 605.1a).
    pub(crate) activated: Vec<ActivatedDef>,
}

impl FaceDef {
    pub fn name(&self) -> NameId {
        self.name
    }

    pub fn is_land(&self) -> bool {
        self.has_type(CardType::Land)
    }

    pub fn mana_abilities(&self) -> &[ManaAbilityDef] {
        &self.mana_abilities
    }

    pub(crate) fn has_type(&self, t: CardType) -> bool {
        self.types & type_bit(t) != 0
    }
}

pub(crate) const fn type_bit(t: CardType) -> u16 {
    let mut i = 0;
    while i < CardType::ALL.len() {
        if CardType::ALL[i] as u8 == t as u8 {
            return 1 << i;
        }
        i += 1;
    }
    1
}

pub(crate) fn supertype_bit(t: Supertype) -> u8 {
    let i = Supertype::ALL.iter().position(|x| *x == t).unwrap_or(0);
    1 << i
}

/// The keyword abilities the engine runs (CR 702); protection is not a bit
/// but a list of filters on the face (CR 702.16a). Plan E4 adds the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Keywords(u32);

impl Keywords {
    /// CR 702.3
    pub(crate) const DEFENDER: Keywords = Keywords(1);
    /// CR 702.61a
    pub(crate) const SPLIT_SECOND: Keywords = Keywords(1 << 1);
    /// CR 702.2
    pub(crate) const DEATHTOUCH: Keywords = Keywords(1 << 2);
    /// CR 702.4
    pub(crate) const DOUBLE_STRIKE: Keywords = Keywords(1 << 3);
    /// CR 702.7
    pub(crate) const FIRST_STRIKE: Keywords = Keywords(1 << 4);
    /// CR 702.8
    pub(crate) const FLASH: Keywords = Keywords(1 << 5);
    /// CR 702.9
    pub(crate) const FLYING: Keywords = Keywords(1 << 6);
    /// CR 702.10
    pub(crate) const HASTE: Keywords = Keywords(1 << 7);
    /// CR 702.11
    pub(crate) const HEXPROOF: Keywords = Keywords(1 << 8);
    /// CR 702.12
    pub(crate) const INDESTRUCTIBLE: Keywords = Keywords(1 << 9);
    /// CR 702.15
    pub(crate) const LIFELINK: Keywords = Keywords(1 << 10);
    /// CR 702.111
    pub(crate) const MENACE: Keywords = Keywords(1 << 11);
    /// CR 702.17
    pub(crate) const REACH: Keywords = Keywords(1 << 12);
    /// CR 702.18
    pub(crate) const SHROUD: Keywords = Keywords(1 << 13);
    /// CR 702.19
    pub(crate) const TRAMPLE: Keywords = Keywords(1 << 14);
    /// CR 702.20
    pub(crate) const VIGILANCE: Keywords = Keywords(1 << 15);

    pub(crate) fn has(self, k: Keywords) -> bool {
        self.0 & k.0 == k.0
    }

    pub(crate) fn with(self, k: Keywords) -> Keywords {
        Keywords(self.0 | k.0)
    }
}

/// The spell ability of an instant or sorcery (CR 113.3a), compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpellDef {
    /// The printed ability it is: `AbilitySlot::Printed(i)`.
    pub(crate) slot: AbilitySlot,
    /// The target slots, in order (CR 601.2c).
    pub(crate) targets: SmallVec<[TargetSpec; 1]>,
    pub(crate) effect: Eff,
    /// Per mode, the target slots it uses; empty unless the effect is Modal.
    pub(crate) mode_masks: SmallVec<[u32; 3]>,
    /// The alternative costs, in printed order (CR 118.9); `Alternative(i)`
    /// names the i-th.
    pub(crate) alternatives: Vec<AltCostDef>,
    /// The additional costs, paid whatever cost is chosen (CR 118.8).
    pub(crate) additional: CostShape,
    /// The first kicker cost (CR 702.33a); a later kicker is ignored, as in
    /// the old engine.
    pub(crate) kicker: Option<CostShape>,
}

/// An activated ability that uses the stack (CR 602.2), compiled: its cost,
/// its targets and effect, and the limits on activating it (J10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedDef {
    /// The printed ability it is: `AbilitySlot::Printed(i)`, `i` the ability's
    /// index on the face (keywords and static abilities count).
    pub slot: AbilitySlot,
    /// The activation cost (CR 602.2b).
    pub(crate) cost: CostShape,
    /// The target slots, in order (CR 601.2c via CR 602.2b).
    pub(crate) targets: Vec<TargetSpec>,
    pub(crate) effect: Eff,
    /// Per mode, the target slots it uses; empty unless the effect is Modal.
    pub(crate) mode_masks: Vec<u32>,
    /// "Activate only as a sorcery" (CR 602.5d).
    pub(crate) sorcery: bool,
    /// "Activate only once each turn" (CR 602.5b).
    pub(crate) once_per_turn: bool,
    /// "Activate only if [condition]" (CR 602.1b).
    pub(crate) condition: Option<Cond>,
}

/// An alternative cost (CR 118.9): a cost that may be paid rather than the
/// mana cost, when its condition holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AltCostDef {
    pub(crate) cost: CostShape,
    pub(crate) condition: Option<Cond>,
}

/// A compiled card: its layout and faces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDef {
    pub(crate) layout: Layout,
    pub(crate) faces: Vec<FaceDef>,
    /// A token's definition (CR 111.1), made from the card that creates it
    /// (decided 7).
    pub(crate) token: bool,
    /// The token definitions this card can create (decided 7), sorted.
    pub(crate) creates: Vec<DefId>,
}

impl CardDef {
    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn faces(&self) -> &[FaceDef] {
        &self.faces
    }

    pub fn front(&self) -> &FaceDef {
        &self.faces[0]
    }

    /// Whether this is a token's definition (CR 111.1).
    pub fn is_token(&self) -> bool {
        self.token
    }

    /// The token definitions this card can create (decided 7).
    pub fn creates(&self) -> &[DefId] {
        &self.creates
    }
}

/// The definitions in play in one game: the decks' cards (sorted, no
/// duplicates), each seat's deck size, and the order of their names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameCards {
    defs: BTreeSet<DefId>,
    deck_sizes: Vec<usize>,
    /// Every name of a face of `defs`, with its place among them in the
    /// order of the names as strings; sorted by `NameId` (design 5.3: no
    /// string is compared while the game runs).
    name_ranks: Vec<(NameId, u32)>,
}

/// The names of the faces of `defs` with their places in string order,
/// sorted by `NameId`.
fn rank_names(pool: &CardPool, defs: &BTreeSet<DefId>) -> Vec<(NameId, u32)> {
    let mut names: Vec<NameId> = defs
        .iter()
        .filter_map(|d| pool.find(*d))
        .flat_map(|d| d.faces().iter().map(FaceDef::name))
        .collect();
    // One string per NameId (the pool interns them), so equal names are
    // equal ids and sit side by side.
    names.sort_unstable_by(|a, b| pool.name(*a).cmp(pool.name(*b)));
    names.dedup();
    let mut ranks: Vec<(NameId, u32)> = names
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name, u32::try_from(i).unwrap_or(u32::MAX)))
        .collect();
    ranks.sort_unstable();
    ranks
}

impl GameCards {
    /// The decks' cards and the tokens they can create (design 5.3, decided
    /// 7); a token makes no token, so one step closes the set. A DefId the
    /// pool lacks makes nothing (setup refuses such a deck).
    pub(crate) fn from_decks(pool: &CardPool, decks: &[Vec<DefId>]) -> GameCards {
        let mut defs: BTreeSet<DefId> = decks.iter().flatten().copied().collect();
        let made: Vec<DefId> = defs
            .iter()
            .filter_map(|d| pool.find(*d))
            .flat_map(|d| d.creates().iter().copied())
            .collect();
        defs.extend(made);
        GameCards {
            name_ranks: rank_names(pool, &defs),
            defs,
            deck_sizes: decks.iter().map(Vec::len).collect(),
        }
    }

    pub(crate) fn contains(&self, def: DefId) -> bool {
        self.defs.contains(&def)
    }

    /// The place of `name` among the names of the game's definitions in
    /// the order of the strings, so ranks compare as the names do. Every
    /// object's card is in the game (invariant (2)), so every name an
    /// object has is ranked; any other name is `u32::MAX`.
    pub(crate) fn name_rank(&self, name: NameId) -> u32 {
        let found = self.name_ranks.binary_search_by_key(&name, |(n, _)| *n);
        debug_assert!(found.is_ok(), "{name:?} is no name of the game's cards");
        found.map_or(u32::MAX, |i| self.name_ranks[i].1)
    }

    pub(crate) fn deck_size(&self, seat: PlayerId) -> usize {
        self.deck_sizes
            .get(usize::from(seat.0))
            .copied()
            .unwrap_or(0)
    }

    /// Test only: the tokens a card put into a game by `testing::put` can
    /// create.
    #[cfg(test)]
    pub(crate) fn add_creates(&mut self, pool: &CardPool, tokens: &[DefId]) {
        self.defs.extend(tokens.iter().copied());
        self.name_ranks = rank_names(pool, &self.defs);
    }

    /// Test only: one more `def` in `seat`'s deck, for an object a test
    /// creates in the middle of a game (`testing::put`).
    #[cfg(test)]
    pub(crate) fn add(&mut self, pool: &CardPool, def: DefId, seat: PlayerId) {
        self.defs.insert(def);
        if let Some(n) = self.deck_sizes.get_mut(usize::from(seat.0)) {
            *n += 1;
        }
        self.name_ranks = rank_names(pool, &self.defs);
    }
}

#[cfg(test)]
mod tests {
    use super::FaceDef;
    use crate::game::Game;
    use crate::ids::{DefId, NameId, PlayerId};
    use crate::testing::{e4a, setup};

    #[test] // design 5.3
    fn name_rank_orders_like_the_names() {
        let pool = e4a();
        let deck: Vec<DefId> = pool.nameable().collect();
        let g = Game::setup(e4a(), &setup(vec![deck; 2], Some(PlayerId(0))))
            .unwrap_or_else(|e| panic!("{e}"));
        let cards = g.runtime().cards();
        // Every name of the game's definitions, the tokens' too.
        let mut names: Vec<NameId> = (0..pool.len())
            .map(|i| DefId(u32::try_from(i).unwrap_or_else(|e| panic!("{e}"))))
            .filter(|d| cards.contains(*d))
            .flat_map(|d| pool.get(d).faces().iter().map(FaceDef::name))
            .collect();
        names.sort_unstable();
        names.dedup();
        assert!(names.iter().any(|n| pool.name(*n) == "Treasure"));
        let mut by_string = names.clone();
        by_string.sort_by(|a, b| pool.name(*a).cmp(pool.name(*b)));
        // The ids alone are in another order, so the ranks are not the ids.
        assert_ne!(names, by_string);
        let mut by_rank = names.clone();
        by_rank.sort_by_key(|n| cards.name_rank(*n));
        assert_eq!(by_rank, by_string);
        // One rank per name, from 0 on.
        let mut ranks: Vec<u32> = names.iter().map(|n| cards.name_rank(*n)).collect();
        ranks.sort_unstable();
        let count = u32::try_from(names.len()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ranks, (0..count).collect::<Vec<_>>());
    }
}
