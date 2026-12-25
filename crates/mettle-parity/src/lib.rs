//! Runs `mettle-core` and the old `kiln-engine` side by side and compares them
//! decision by decision: the same seeds and decks, the old harness's random
//! AI, and a stop at the first divergence with what reproduces it.

pub mod cards;
pub mod decks;
pub mod known;
pub mod real;
pub mod report;
pub mod run;
pub mod snapshot;
pub mod suite;
