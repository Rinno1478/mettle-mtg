//! The new engine core (E1 skeleton). Behaviour is proven against the old
//! `kiln-engine` by `kiln-parity`.

pub mod card;
pub(crate) mod cr;
pub mod events;
pub mod game;
pub mod hash;
pub mod ids;
pub mod options;
pub(crate) mod procs;
pub mod rng;
pub(crate) mod runtime;
pub mod state;
#[cfg(test)]
pub(crate) mod testing;

pub use card::{
    AbilityRef, AbilitySlot, CardDef, CardInput, CardPool, EngineAbility, FaceDef, FaceInput,
    Layout, ManaAbilityDef, ManaBag, ManaType, Unsupported,
};
pub use events::Event;
pub use game::Game;
pub use ids::{DecisionId, DefId, NameId, ObjectId, PlayerId, PlayerSet, TurnId};
pub use options::{GameLimits, GameOptions, GameRules, GameSetup, SetupError};
pub use state::{
    AbortReason, DrawReason, Elimination, FaceState, GameObject, GameResult, GameState, Knowledge,
    LossReason, ManaPool, PlayerState, PlayerStatus, Step, TurnState, ZoneId,
};
