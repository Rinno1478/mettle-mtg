//! The game: its value (`GameState`) plus the runtime around it.

use std::sync::Arc;

use crate::card::{CardPool, GameCards};
use crate::hash::{STATE_HASH_VERSION, stable_hash};
use crate::ids::DefId;
use crate::options::GameOptions;
use crate::runtime::Runtime;
use crate::state::GameState;

#[derive(Debug, Clone)]
pub struct Game {
    state: GameState,
    rt: Runtime,
}

impl Game {
    /// Wraps a state with a runtime built from the pool and the decks.
    pub(crate) fn from_parts(
        state: GameState,
        pool: Arc<CardPool>,
        decks: &[Vec<DefId>],
        options: GameOptions,
    ) -> Game {
        let rt = Runtime::new(pool, GameCards::from_decks(decks), options);
        Game { state, rt }
    }

    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// The versioned hash of the game's value (ADR-0005); the runtime is not in it.
    pub fn state_hash(&self) -> u64 {
        stable_hash(&(STATE_HASH_VERSION, &self.state))
    }

    pub fn pool(&self) -> &CardPool {
        self.rt.pool()
    }

    pub(crate) fn state_mut(&mut self) -> &mut GameState {
        &mut self.state
    }

    #[allow(dead_code)]
    pub(crate) fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.rt
    }
}
