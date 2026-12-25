//! What a card looks like before it is compiled into a definition.

use mettle_cards::ir::Ability;
use mettle_types::{Colors, ManaCost, OracleId, TypeLine};

/// How a card's faces fit together. E3 adds the other layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layout {
    Normal,
}

/// One face of a card, as given to [`super::CardPool::from_inputs`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceInput {
    pub name: String,
    pub mana_cost: Option<ManaCost>,
    pub type_line: TypeLine,
    pub colors: Colors,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub loyalty: Option<i32>,
    pub abilities: Vec<Ability>,
}

/// A whole card: its layout and faces (front face first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardInput {
    pub oracle_id: Option<OracleId>,
    pub layout: Layout,
    pub faces: Vec<FaceInput>,
    /// The card's color identity (CR 903.4) as the card database records
    /// it; colorless for a made-up card. [`super::CardDef::color_identity`]
    /// adds the colors of the faces and of their costs.
    pub color_identity: Colors,
}

/// Why a card can't be compiled yet.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{name}: not supported by mettle-core yet: {reason}")]
pub struct Unsupported {
    pub name: String,
    pub reason: String,
}
