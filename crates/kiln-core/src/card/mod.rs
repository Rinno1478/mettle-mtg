//! Compiled card definitions and the card pool.

mod input;
mod lower;
mod pool;

use std::collections::BTreeSet;

use kiln_types::{CardType, Colors, ManaCost, PlayerId, Supertype};
use smallvec::SmallVec;

use crate::ids::{DefId, NameId};

pub use input::{CardInput, FaceInput, Layout, Unsupported};
pub(crate) use lower::lower;
pub use pool::CardPool;
pub(crate) use pool::Names;

/// The six types of mana (CR 106.1a, 106.1b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EngineAbility {
    /// A basic land type's intrinsic "{T}: Add {X}" (CR 305.6).
    BasicLandMana(ManaType),
}

/// Where an ability comes from on its face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AbilitySlot {
    /// The i-th printed ability.
    Printed(u16),
    /// The i-th keyword ability.
    Keyword(u16),
    Engine(EngineAbility),
}

/// A reference to one ability of one face of one definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
// Fields beyond the lands-only needs are read by later tasks.
#[allow(dead_code)]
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

pub(crate) fn type_bit(t: CardType) -> u16 {
    let i = CardType::ALL.iter().position(|x| *x == t).unwrap_or(0);
    1 << i
}

pub(crate) fn supertype_bit(t: Supertype) -> u8 {
    let i = Supertype::ALL.iter().position(|x| *x == t).unwrap_or(0);
    1 << i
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
// Used by the game state in later tasks.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameCards {
    defs: BTreeSet<DefId>,
    deck_sizes: Vec<usize>,
}

#[allow(dead_code)]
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

    pub(crate) fn defs(&self) -> impl Iterator<Item = DefId> + '_ {
        self.defs.iter().copied()
    }
}
