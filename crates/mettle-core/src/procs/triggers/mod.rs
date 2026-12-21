//! Triggered abilities (CR 603). An event triggers abilities as it is
//! logged (`Game::log`, decided 6): `detect` finds them, in the old engine's
//! order, and queues them in the state's `Triggers` (decided 7) until a
//! player would receive priority (CR 603.3); `put` puts them on the stack.
//! `delayed` has the delayed triggered abilities effects make (CR 603.7).

mod delayed;
mod detect;
mod put;
