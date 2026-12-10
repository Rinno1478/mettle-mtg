//! Compiled card definitions and the card pool.

mod input;
mod lower;
mod pool;

use std::collections::BTreeSet;

use mettle_types::{CardType, Color, Colors, ManaCost, PlayerId, Supertype};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::cost::CostReq;
use crate::ids::{DefId, NameId};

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
    /// The cost is exactly {T} and the effect needs no choices besides the mana.
    pub tap_only: bool,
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
    /// The mana cost, parsed once at lowering (design 5.3). None for lands
    /// and for faces without a cost (CR 202.1a).
    pub(crate) cost: Option<CostReq>,
    pub(crate) keywords: Keywords,
    /// What the spell does, for an instant or a sorcery.
    pub(crate) spell: Option<SpellDef>,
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

/// The keyword abilities E2 can run (CR 702). E4 adds the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Keywords(u32);

impl Keywords {
    /// CR 702.3
    pub(crate) const DEFENDER: Keywords = Keywords(1);

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used by plan E4: keyword abilities in combat")
    )]
    pub(crate) fn has(self, k: Keywords) -> bool {
        self.0 & k.0 == k.0
    }

    pub(crate) fn with(self, k: Keywords) -> Keywords {
        Keywords(self.0 | k.0)
    }
}

/// What a target may be: players, and permanents with any of these card types.
/// One form for every target filter (design 5.3); E3 adds conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Filter {
    pub(crate) players: bool,
    /// Bit i is `CardType::ALL[i]`.
    pub(crate) types: u16,
}

impl Filter {
    /// CR 115.4: a creature, player, planeswalker or battle.
    pub(crate) const ANY: Filter = Filter {
        players: true,
        types: type_bit(CardType::Creature)
            | type_bit(CardType::Planeswalker)
            | type_bit(CardType::Battle),
    };
    pub(crate) const CREATURE: Filter = Filter {
        players: false,
        types: type_bit(CardType::Creature),
    };
}

/// One target a spell requires (exactly one; "up to" is plan E3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TargetSpec {
    pub(crate) filter: Filter,
}

/// E2's spell effects, replaced by the IR interpreter in plan E3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SpellEffect {
    /// Damage to target 0 (CR 120.3).
    DamageTarget(u32),
    /// Destroy target 0 (CR 701.8a).
    DestroyTarget,
    /// The controller draws (CR 121.2).
    Draw(u32),
    /// The controller gains life (CR 119.3).
    GainLife(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpellDef {
    pub(crate) targets: SmallVec<[TargetSpec; 1]>,
    pub(crate) effect: SpellEffect,
}

/// A compiled card: its layout and faces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDef {
    pub(crate) layout: Layout,
    pub(crate) faces: Vec<FaceDef>,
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
}

/// The definitions in play in one game: the decks' cards (sorted, no
/// duplicates) and each seat's deck size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameCards {
    defs: BTreeSet<DefId>,
    deck_sizes: Vec<usize>,
}

impl GameCards {
    pub(crate) fn from_decks(decks: &[Vec<DefId>]) -> GameCards {
        GameCards {
            defs: decks.iter().flatten().copied().collect(),
            deck_sizes: decks.iter().map(Vec::len).collect(),
        }
    }

    pub(crate) fn contains(&self, def: DefId) -> bool {
        self.defs.contains(&def)
    }

    pub(crate) fn deck_size(&self, seat: PlayerId) -> usize {
        self.deck_sizes
            .get(usize::from(seat.0))
            .copied()
            .unwrap_or(0)
    }

    /// Test only: one more `def` in `seat`'s deck, for an object a test
    /// creates in the middle of a game (`testing::put`).
    #[cfg(test)]
    pub(crate) fn add(&mut self, def: DefId, seat: PlayerId) {
        self.defs.insert(def);
        if let Some(n) = self.deck_sizes.get_mut(usize::from(seat.0)) {
            *n += 1;
        }
    }
}
