//! The new engine core (E1 skeleton). Behaviour is proven against the old
//! `kiln-engine` by `kiln-parity`.

pub mod card;
pub(crate) mod cr;
pub mod hash;
pub mod ids;
pub mod rng;
#[cfg(test)]
pub(crate) mod testing;

pub use card::{
    AbilityRef, AbilitySlot, CardDef, CardInput, CardPool, EngineAbility, FaceDef, FaceInput,
    Layout, ManaAbilityDef, ManaBag, ManaType, Unsupported,
};
pub use ids::{DecisionId, DefId, NameId, ObjectId, PlayerId, PlayerSet, TurnId};
