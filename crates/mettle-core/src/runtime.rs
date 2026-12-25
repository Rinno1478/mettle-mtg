//! What a game needs to run but that is not part of its value: the shared
//! card pool, per-game card set, caches, the event log and the options.
//! None of it is hashed.

use std::sync::{Arc, OnceLock};

use crate::card::{CardPool, GameCards};
use crate::events::Event;
use crate::ids::ObjectId;
use crate::layers::LayerState;
use crate::options::GameOptions;
use crate::procs::effect::Known;

/// Derived data that can be rebuilt from the state.
#[derive(Debug, Clone, Default)]
pub(crate) struct Caches {
    /// K9, CR 704.5d: the tokens moved off the battlefield since the last
    /// check of state-based actions, as they left (the new objects, CR
    /// 400.7). A token stays where it went until it ceases to exist (CR
    /// 111.8), so each one still here is a token off the battlefield; one
    /// that left the game with its owner (CR 800.4a) is gone and skipped.
    tokens_left: Vec<ObjectId>,
    /// CR 704.5e, plan E4d (decided 12): the copies of spells moved off the
    /// stack since the last check of state-based actions, as they left (the
    /// new objects), in the shape of `tokens_left`. A copy that is on the
    /// battlefield is no copy of a spell any more (CR 707.10a). A copy of a
    /// permanent spell is not yet made a token as it resolves (CR 707.10a,
    /// CR 111.13): no E4d card copies a permanent spell.
    copies_left: Vec<ObjectId>,
    /// Decided 5, design 5.6: what the layers made of the battlefield, filled
    /// by `Game::chars` and emptied by `Game::state_mut`, so it is always
    /// what a fresh computation gives (invariant (16)). A `OnceLock`, so a
    /// game stays `Send + Sync`; empty while no layer can change anything.
    layers: OnceLock<Arc<LayerState>>,
}

impl Caches {
    /// A token has left the battlefield: `id` is the object it is now.
    pub(crate) fn token_left(&mut self, id: ObjectId) {
        self.tokens_left.push(id);
    }

    /// A copy of a spell is in a zone other than the stack and the
    /// battlefield: `id` is the object it is now.
    pub(crate) fn copy_left(&mut self, id: ObjectId) {
        self.copies_left.push(id);
    }

    /// The copies that left since the last check, which empties the cache.
    pub(crate) fn take_copies_left(&mut self) -> Vec<ObjectId> {
        std::mem::take(&mut self.copies_left)
    }

    /// The copies that left since the last check (invariant (11b)).
    pub(crate) fn copies_left(&self) -> &[ObjectId] {
        &self.copies_left
    }

    /// The tokens that left since the last check, which empties the cache.
    pub(crate) fn take_tokens_left(&mut self) -> Vec<ObjectId> {
        std::mem::take(&mut self.tokens_left)
    }

    /// The layers' result, computed by `compute` the first time it is read
    /// since the state last changed.
    pub(crate) fn layer_state(&self, compute: impl FnOnce() -> LayerState) -> &LayerState {
        self.layers.get_or_init(|| Arc::new(compute()))
    }

    /// The layers' result, if one is cached (invariant (16)).
    pub(crate) fn cached_layers(&self) -> Option<&LayerState> {
        self.layers.get().map(|s| &**s)
    }

    /// The state changed: the layers' result may be stale (decided 5).
    pub(crate) fn drop_layers(&mut self) {
        self.layers.take();
    }

    /// Test only: caches `state` as the layers' result.
    #[cfg(test)]
    pub(crate) fn set_layers(&mut self, state: LayerState) {
        self.layers = OnceLock::from(Arc::new(state));
    }

    /// The tokens that left since the last check (invariant (11)).
    pub(crate) fn tokens_left(&self) -> &[ObjectId] {
        &self.tokens_left
    }
}

/// What a game needs to run that is not its value. The caches and work
/// areas here are only what can be derived from the state, or what is empty
/// whenever a decision waits (invariant (15) for the look-back group). So a
/// fork may start from cold caches.
#[derive(Debug, Clone)]
pub(crate) struct Runtime {
    pool: Arc<CardPool>,
    /// Shared with forks: it does not change while the game runs.
    cards: Arc<GameCards>,
    caches: Caches,
    /// CR 603.10a, L3: the permanents leaving the battlefield together (in
    /// a check of state-based actions, or as an effect destroys or
    /// sacrifices several), each with what it last was there, while they
    /// move. A work area: nothing is asked while they move, so it is empty
    /// between decisions and a fork starts without it.
    leaving: Vec<(ObjectId, Known)>,
    events: Option<Vec<Event>>,
    options: GameOptions,
    decisions_applied: u64,
}

impl Runtime {
    pub(crate) fn new(pool: Arc<CardPool>, cards: GameCards, options: GameOptions) -> Runtime {
        Runtime {
            pool,
            cards: Arc::new(cards),
            caches: Caches::default(),
            leaving: Vec::new(),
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
            cards: Arc::clone(&self.cards),
            caches: self.caches.clone(),
            leaving: Vec::new(),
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

    /// Test only: one more `def` in `seat`'s deck (`testing::put`).
    #[cfg(test)]
    pub(crate) fn add_card(&mut self, def: crate::ids::DefId, seat: crate::ids::PlayerId) {
        Arc::make_mut(&mut self.cards).add(&self.pool, def, seat);
    }

    /// Test only: the tokens a card put into a game by `testing::put` can
    /// create.
    #[cfg(test)]
    pub(crate) fn add_creates(&mut self, tokens: &[crate::ids::DefId]) {
        Arc::make_mut(&mut self.cards).add_creates(&self.pool, tokens);
    }

    pub(crate) fn caches(&self) -> &Caches {
        &self.caches
    }

    pub(crate) fn caches_mut(&mut self) -> &mut Caches {
        &mut self.caches
    }

    /// The permanents leaving the battlefield together, with what each last
    /// was there; empty outside such a group.
    pub(crate) fn leaving(&self) -> &[(ObjectId, Known)] {
        &self.leaving
    }

    /// A group of permanents begins to leave the battlefield together.
    pub(crate) fn set_leaving(&mut self, group: Vec<(ObjectId, Known)>) {
        self.leaving = group;
    }

    /// The group has left.
    pub(crate) fn clear_leaving(&mut self) {
        self.leaving.clear();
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
        rt.caches_mut().token_left(ObjectId {
            index: 3,
            generation: 1,
        });
        let mut f = rt.fork();
        assert!(f.events.is_none() && !f.options().log_events);
        assert_eq!(f.decisions_applied(), 1);
        assert!(Arc::ptr_eq(&f.pool, &rt.pool) && Arc::ptr_eq(&f.cards, &rt.cards));
        // Design §5.2: the caches go with the fork.
        assert_eq!(f.caches().tokens_left(), rt.caches().tokens_left());
        f.emit(Event::GameOver);
        assert!(f.events().is_empty());
        assert_eq!(rt.events(), &[Event::GameOver]);
    }
}
