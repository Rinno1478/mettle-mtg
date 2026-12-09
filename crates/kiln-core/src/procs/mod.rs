//! Game procedures: setup, the zone-change pipeline, turns and steps,
//! priority, cleanup, state-based actions and the end of the game. Each file adds `impl Game` methods.

mod cleanup;
mod ending;
mod mana;
mod mulligan;
mod priority;
mod sba;
mod setup;
mod turn;
mod zone_move;

pub(crate) use zone_move::Pipeline;
