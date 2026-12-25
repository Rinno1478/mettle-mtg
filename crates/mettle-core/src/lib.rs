//! The new engine core (E1 skeleton). Behaviour is proven against the old
//! `kiln-engine` by `mettle-parity`.

pub mod card;
pub(crate) mod chars;
pub(crate) mod cost;
pub mod counters;
pub(crate) mod cr;
pub mod decision;
pub(crate) mod engine;
pub mod events;
pub mod game;
pub mod hash;
pub mod ids;
mod invariants;
mod label;
pub(crate) mod layers;
pub mod options;
pub(crate) mod procs;
pub mod rng;
pub(crate) mod runtime;
pub mod state;
#[cfg(test)]
pub(crate) mod testing;
pub mod view;

pub use card::{
    AbilityRef, AbilitySlot, ActivatedDef, CardDef, CardInput, CardPool, EngineAbility, FaceDef,
    FaceInput, Layout, ManaAbilityDef, ManaBag, ManaType, TriggeredDef, Unsupported,
};
pub use cost::SymbolPay;
pub use counters::CounterKind;
pub use decision::{
    Action, Choice, ChoiceError, DecisionKind, ManaStep, OptionalKind, PaymentPlan,
    PendingDecision, Purpose, ReplacementOption,
};
pub use events::Event;
pub use game::Game;
pub use ids::{DecisionId, DefId, NameId, ObjectId, PlayerId, PlayerSet, TurnId};
pub use options::{GameLimits, GameOptions, GameRules, GameSetup, SetupError};
pub use state::{
    AbortReason, Attacker, CastCost, CastInfo, Combat, Commander, Commanders, DrawReason,
    Elimination, FaceState, GameObject, GameResult, GameState, Knowledge, LossReason, ManaPool,
    PlayerState, PlayerStatus, StackItem, StackItemKind, Step, Target, TurnState, ZoneId,
};
pub use view::{
    DecisionSnapshot, ObjectSnapshot, PlayerView, PublicPlayer, SharedView, StackItemSnapshot,
    ViewSnapshot, VisibleObject,
};
