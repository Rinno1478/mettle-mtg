//! Game procedures: setup, the zone-change pipeline, targets, turns and
//! steps, priority, casting and resolving spells, their effects, damage and
//! life, triggered abilities, cleanup, state-based actions and the end of
//! the game, and replacement effects. Each file adds `impl Game` methods;
//! `escapes` holds the card-specific procedures.

mod activate;
#[cfg(test)]
mod activation_tests;
mod attach;
#[cfg(test)]
mod attack_tests;
mod cast;
mod cleanup;
mod combat;
#[cfg(test)]
mod combat_damage_tests;
#[cfg(test)]
mod commander_tests;
mod continuous;
mod copy;
#[cfg(test)]
mod copy_draw_tests;
mod costs;
mod creatures;
mod damage;
pub(crate) mod effect;
mod ending;
pub(crate) mod escapes;
mod links;
pub(crate) mod loops;
mod mana;
#[cfg(test)]
mod mana_tests;
mod mulligan;
mod pay;
#[cfg(test)]
mod permanent_tests;
mod phasing;
mod pregame;
mod priority;
pub(crate) mod replace;
mod resolve;
#[cfg(test)]
mod restricted_tests;
mod sba;
mod setup;
#[cfg(test)]
mod shock_tests;
mod statics;
#[cfg(test)]
mod tapped_tests;
mod targets;
mod triggers;
mod turn;
mod zone_move;

pub(crate) use zone_move::{MoveCause, MoveOutcome, MoveRequest, Pipeline};
