//! Game procedures: setup, the zone-change pipeline, targets, turns and
//! steps, priority, cleanup, state-based actions and the end of the game.
//! Each file adds `impl Game` methods.

mod cleanup;
mod ending;
mod mana;
mod mulligan;
mod pay;
mod priority;
mod sba;
mod setup;
mod targets;
mod turn;
mod zone_move;

#[cfg_attr(
    not(test),
    expect(unused_imports, reason = "used by plan E2: casting (CR 601.2a)")
)]
pub(crate) use zone_move::MoveCause;
pub(crate) use zone_move::{MoveRequest, Pipeline};
