//! What a game needs to run but that is not part of its value: the shared
//! card pool, per-game card set, caches, the event log and the options.
//! None of it is hashed.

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

    /// The runtime of a fork: the same pool, card set, caches, options and
    /// count, with logging off and no event log. The log is not copied.
    pub(crate) fn fork(&self) -> Runtime {
        Runtime {
            pool: Arc::clone(&self.pool),
            cards: self.cards.clone(),
            caches: self.caches.clone(),
            events: None,
            options: GameOptions {
                log_events: false,
                ..self.options.clone()
            },
            decisions_applied: self.decisions_applied,
        }
    }

    pub(crate) fn pool(&self) -> &CardPool {
        &self.pool
    }

    /// The pool itself, shared: code that changes the game while it reads a
    /// definition (an effect walking its tree) holds this copy.
    pub(crate) fn shared_pool(&self) -> Arc<CardPool> {
        Arc::clone(&self.pool)
    }

    pub(crate) fn cards(&self) -> &GameCards {
        &self.cards
    }

    #[cfg(test)]
    pub(crate) fn cards_mut(&mut self) -> &mut GameCards {
        &mut self.cards
    }

    pub(crate) fn options(&self) -> &GameOptions {
        &self.options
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

    /// Turns logging on with an empty log (`Game::check_rerun`'s fork only).
    pub(crate) fn start_log(&mut self) {
        self.events = Some(Vec::new());
    }

    /// The events logged so far (empty when logging is off).
    pub(crate) fn events(&self) -> &[Event] {
        self.events.as_deref().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{lands, mixed};

    #[test]
    fn a_fork_has_no_log_and_logs_nothing() {
        let options = GameOptions {
            log_events: true,
            ..GameOptions::default()
        };
        let pool = lands();
        let cards = GameCards::from_decks(&pool, &[mixed(3)]);
        let mut rt = Runtime::new(pool, cards, options);
        rt.emit(Event::GameOver);
        rt.count_decision();
        let mut f = rt.fork();
        assert!(f.events.is_none() && !f.options().log_events);
        assert_eq!(f.decisions_applied(), 1);
        assert!(Arc::ptr_eq(&f.pool, &rt.pool));
        f.emit(Event::GameOver);
        assert!(f.events().is_empty());
        assert_eq!(rt.events(), &[Event::GameOver]);
    }
}
