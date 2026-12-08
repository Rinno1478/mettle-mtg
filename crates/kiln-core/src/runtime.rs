//! What a game needs to run but that is not part of its value: the shared
//! card pool, per-game card set, caches, the event log and the options.
//! None of it is hashed.

// The runtime is read and written by the tasks that follow (E1 Tasks 4 to 8).
#![allow(dead_code, unused_imports)]

use std::sync::Arc;

use crate::card::{CardPool, GameCards};
use crate::events::Event;
use crate::options::GameOptions;

/// Derived data that can be rebuilt from the state. Empty in E1.
#[derive(Debug, Clone, Default)]
pub(crate) struct Caches;

#[derive(Debug, Clone)]
pub(crate) struct Runtime {
    pool: Arc<CardPool>,
    cards: GameCards,
    caches: Caches,
    events: Option<Vec<Event>>,
    options: GameOptions,
    decisions_applied: u64,
}

impl Runtime {
    pub(crate) fn new(pool: Arc<CardPool>, cards: GameCards, options: GameOptions) -> Runtime {
        Runtime {
            pool,
            cards,
            caches: Caches,
            events: options.log_events.then(Vec::new),
            options,
            decisions_applied: 0,
        }
    }

    pub(crate) fn pool(&self) -> &CardPool {
        &self.pool
    }

    pub(crate) fn cards(&self) -> &GameCards {
        &self.cards
    }

    pub(crate) fn options(&self) -> &GameOptions {
        &self.options
    }

    /// Turns event logging on or off. The flag in the options and the event
    /// store change together, so they cannot disagree.
    pub(crate) fn set_logging(&mut self, on: bool) {
        self.options.log_events = on;
        match (on, self.events.is_some()) {
            (true, false) => self.events = Some(Vec::new()),
            (false, true) => self.events = None,
            _ => {}
        }
    }

    pub(crate) fn decisions_applied(&self) -> u64 {
        self.decisions_applied
    }

    pub(crate) fn count_decision(&mut self) {
        self.decisions_applied += 1;
    }

    /// Records an event if logging is on.
    pub(crate) fn emit(&mut self, event: Event) {
        if let Some(log) = &mut self.events {
            log.push(event);
        }
    }

    /// The events logged so far (empty when logging is off).
    pub(crate) fn events(&self) -> &[Event] {
        self.events.as_deref().unwrap_or_default()
    }

    /// Takes the events logged so far (empty when logging is off).
    pub(crate) fn drain_events(&mut self) -> Vec<Event> {
        self.events.as_mut().map(std::mem::take).unwrap_or_default()
    }
}
