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
/// duplicates) and each seat's deck size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameCards {
    defs: BTreeSet<DefId>,
    deck_sizes: Vec<usize>,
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
            defs,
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

    /// Test only: the tokens a card put into a game by `testing::put` can
    /// create.
    #[cfg(test)]
    pub(crate) fn add_creates(&mut self, tokens: &[DefId]) {
        self.defs.extend(tokens.iter().copied());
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
