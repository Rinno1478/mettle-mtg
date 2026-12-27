//! The game: its value (`GameState`) plus the runtime around it, and the
//! decision loop: `pending` → `apply`.

use std::sync::Arc;

use mettle_types::Colors;

use crate::card::{CardPool, GameCards};
use crate::decision::{Choice, ChoiceError, DecisionKind, PendingDecision};
use crate::engine::Task;
use crate::events::Event;
use crate::hash::{STATE_HASH_VERSION, stable_hash};
use crate::ids::{DefId, PlayerId};
use crate::options::{GameOptions, GameSetup, SetupError};
use crate::runtime::Runtime;
use crate::state::{AbortReason, Commander, Elimination, GameObject, GameResult, GameState};
use crate::view::PlayerView;

/// A game: its value and the runtime around it.
///
/// `Clone` copies everything, the event log included, which grows with every
/// event of the game. An AI that looks ahead should use [`Game::fork`], which
/// copies the state and the runtime without the log.
#[derive(Debug, Clone)]
pub struct Game {
    state: GameState,
    rt: Runtime,
}

impl Game {
    /// Sets up a game (CR 103) and runs it to the first decision.
    pub fn new(pool: Arc<CardPool>, setup: &GameSetup) -> Result<Game, SetupError> {
        let mut game = Game::setup(pool, setup)?;
        // The last pushed runs first: the opening hands, the mulligans, the
        // actions from the opening hands (CR 103.6; only when a card of the
        // pool has one, decided 8 of plan E4g), then the first turn.
        game.push_task(Task::BeginTurn);
        if game.pool().has_opening_hand_actions() {
            game.push_task(Task::Pregame { next: 0 });
        }
        game.push_task(Task::MulliganRound);
        game.push_task(Task::OpeningHands);
        game.run();
        game.check_decision_limit();
        Ok(game)
    }

    /// Wraps a state with a runtime built from the pool and the decks.
    pub(crate) fn from_parts(
        state: GameState,
        pool: Arc<CardPool>,
        decks: &[Vec<DefId>],
        commanders: &[Vec<DefId>],
        options: GameOptions,
    ) -> Game {
        let cards = GameCards::with_commanders(&pool, decks, commanders);
        let rt = Runtime::new(pool, cards, options);
        Game { state, rt }
    }

    /// A game from a state and a runtime that already belong together.
    pub(crate) fn from_state_and_runtime(state: GameState, rt: Runtime) -> Game {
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

    /// CR 903.4, CR 702.124c: the combined color identity of the commanders
    /// `p` owns; `None` if `p` has none (CR 903.4f).
    pub fn commander_identity(&self, p: PlayerId) -> Option<Colors> {
        self.state()
            .commanders()
            .list()
            .iter()
            .filter(|c| c.owner() == p)
            .map(|c| self.pool().get(c.def()).color_identity())
            .reduce(Colors::union)
    }

    /// CR 903.3d: whether `p` controls a permanent that is a commander,
    /// anyone's; a phased-out one is not controlled (CR 702.26b).
    pub(crate) fn controls_commander(&self, p: PlayerId) -> bool {
        self.state()
            .commanders()
            .list()
            .iter()
            .filter_map(Commander::object)
            .any(|id| {
                self.on_battlefield(id)
                    && self.state().object(id).map(GameObject::controller) == Some(p)
            })
    }

    /// The decision waiting for an answer; `None` once the game is over.
    pub fn pending(&self) -> Option<&PendingDecision> {
        self.state.pending()
    }

    /// Who makes the pending decision. In E1 that is always the decision's
    /// player (control of another player, CR 723, comes later).
    pub fn decider(&self) -> Option<PlayerId> {
        self.pending().map(|d| d.player)
    }

    /// Answers the pending decision. A choice that names another decision or
    /// an option out of range is rejected without changing the game.
    pub fn apply(&mut self, choice: Choice) -> Result<(), ChoiceError> {
        let Some(pending) = self.pending() else {
            return Err(ChoiceError::NoDecision);
        };
        if pending.id != choice.decision {
            return Err(ChoiceError::WrongDecision {
                expected: pending.id,
                got: choice.decision,
            });
        }
        let count = pending.option_count();
        if choice.option as usize >= count {
            return Err(ChoiceError::OutOfRange {
                decision: pending.id,
                option: choice.option,
                count,
            });
        }
        let procedure = self.state.procedure_mut();
        let (Some(decision), Some(task)) = (procedure.take_pending(), procedure.pop_task()) else {
            unreachable!("a pending decision always has its task on top");
        };
        // L13: a loop of only passes is mandatory (CR 732.4). Every other
        // answer is a choice, but for a decision with one option.
        let pass = matches!(decision.kind, DecisionKind::Priority { .. }) && choice.option == 0;
        procedure
            .loops_mut()
            .answered(decision.player, !pass && count > 1);
        self.answer(&task, decision, choice.option as usize);
        self.run();
        self.rt.count_decision();
        self.check_decision_limit();
        Ok(())
    }

    /// The decision limit, checked as a decision is offered (like the old
    /// harness, which stopped before deciding once `max_decisions` were
    /// answered): with that many answered, the game aborts instead of asking
    /// another. `Some(0)` aborts at the first decision; a game that ended on
    /// its last allowed answer keeps its result.
    fn check_decision_limit(&mut self) {
        let limit = self.rt.options().limits.max_decisions;
        if limit.is_some_and(|m| self.rt.decisions_applied() >= m) && self.pending().is_some() {
            let turn = self.state.turn().number();
            self.end_game(GameResult::Aborted {
                reason: AbortReason::DecisionLimit,
                turn,
            });
        }
    }

    /// Answers the pending decision by option index.
    pub fn apply_option(&mut self, option: u32) -> Result<(), ChoiceError> {
        let Some(pending) = self.pending() else {
            return Err(ChoiceError::NoDecision);
        };
        let decision = pending.id;
        self.apply(Choice { decision, option })
    }

    /// Answers decisions until the game is over. `decide` gets the decider's
    /// view and the decision; a decision with one option is answered 0
    /// without asking (design §5.8).
    pub fn drive<F>(&mut self, mut decide: F) -> Result<(), ChoiceError>
    where
        F: FnMut(&PlayerView<'_>, &PendingDecision) -> u32,
    {
        while let Some(d) = self.pending() {
            let option = if d.option_count() == 1 {
                0
            } else {
                let me = self.decider().unwrap_or(d.player);
                decide(&self.view(me), d)
            };
            self.apply_option(option)?;
        }
        Ok(())
    }

    pub fn result(&self) -> Option<&GameResult> {
        self.state.result()
    }

    /// Players who left the game, in the order they left.
    pub fn eliminations(&self) -> &[Elimination] {
        self.state.eliminations()
    }

    /// Decisions answered so far.
    pub fn decisions_applied(&self) -> u64 {
        self.rt.decisions_applied()
    }

    /// The event log; empty unless the setup turned logging on.
    pub fn events(&self) -> &[Event] {
        self.rt.events()
    }

    /// The one way to change the state: it empties the layer cache (decided
    /// 5), since a change may alter what the layers give.
    pub(crate) fn state_mut(&mut self) -> &mut GameState {
        self.rt.caches_mut().drop_layers();
        &mut self.state
    }

    pub(crate) fn runtime(&self) -> &Runtime {
        &self.rt
    }

    pub(crate) fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.rt
    }
}

#[cfg(test)]
mod tests {
    use mettle_types::{Color, Colors};

    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::testing::{commander_pool, commander_setup, lands, mixed, setup};

    #[test] // CR 903.4, CR 702.124c, CR 903.4f
    fn commander_identity_joins_a_players_commanders() {
        let g = Game::new(commander_pool(), &commander_setup()).unwrap_or_else(|e| panic!("{e}"));
        let of = |p| g.commander_identity(PlayerId(p));
        assert_eq!(of(0), Some(Colors::single(Color::Green)));
        assert_eq!(of(1), None);
        assert_eq!(
            of(2),
            Some(Colors::single(Color::Red).union(Colors::single(Color::Blue)))
        );
    }

    #[test] // design §5.8
    fn drive_plays_a_game_to_its_end() {
        let mut s = setup(vec![mixed(20); 2], Some(PlayerId(0)));
        s.options.limits.max_turns = Some(20);
        let mut g = Game::new(lands(), &s).unwrap_or_else(|e| panic!("{e}"));
        let mut asked = 0;
        g.drive(|view, decision| {
            // E1: the decider is always the decision's player.
            assert_eq!(view.me(), decision.player);
            assert_eq!(view.pending().map(|d| d.id), Some(decision.id));
            asked += 1;
            0
        })
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(g.result().is_some());
        assert!(g.pending().is_none());
        assert!(asked > 0, "a decision with several options was asked");
    }
}
