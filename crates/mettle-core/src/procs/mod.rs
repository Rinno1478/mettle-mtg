//! Game procedures: setup, the zone-change pipeline, targets, turns and
//! steps, priority, casting and resolving spells, damage and life, cleanup,
//! state-based actions and the end of the game. Each file adds `impl Game`
//! methods.

mod cast;
mod cleanup;
mod damage;
mod ending;
mod mana;
mod mulligan;
mod pay;
mod priority;
mod resolve;
mod sba;
mod setup;
mod targets;
mod turn;
mod zone_move;

pub(crate) use zone_move::{MoveCause, MoveRequest, Pipeline};
