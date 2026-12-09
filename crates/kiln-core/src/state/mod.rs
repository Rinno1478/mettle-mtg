//! The game's value: every part that decides what happens next. `GameState`
//! derives `Hash` over its parts, so a new field is hashed by default and
//! cannot be forgotten. What is not part of the value lives in the `Runtime`.

// The parts are read and written by the tasks that follow (E1 Tasks 4 to 8).
#![allow(dead_code, unused_imports)]

mod commander;
mod continuous;
mod objects;
mod players;
mod procedure;
mod stack;
mod triggers;
mod turn;
mod zones;

use crate::decision::PendingDecision;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::options::GameRules;
use crate::rng::GameRng;

pub(crate) use commander::Commanders;
pub(crate) use continuous::Continuous;
pub(crate) use objects::Objects;
pub use objects::{FaceState, GameObject, Knowledge};
pub(crate) use players::Players;
pub use players::{Elimination, LossReason, ManaPool, PlayerState, PlayerStatus};
pub(crate) use procedure::Procedure;
pub use procedure::{AbortReason, DrawReason, GameResult};
pub(crate) use stack::Stack;
pub(crate) use triggers::Triggers;
pub use turn::{Step, TurnState};
pub use zones::ZoneId;
pub(crate) use zones::{Place, Zones};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameState {
    rules: GameRules,
    objects: Objects,
    zones: Zones,
    stack: Stack,
    turn: TurnState,
    players: Players,
    continuous: Continuous,
    triggers: Triggers,
    commander: Commanders,
    procedure: Procedure,
}

impl GameState {
    /// The only constructor: an empty game for `seats` players.
    pub(crate) fn new(rules: GameRules, seats: usize, rng: GameRng) -> GameState {
        let players = Players::new(seats, rules.starting_life);
        GameState {
            rules,
            objects: Objects::default(),
            zones: Zones::new(seats),
            stack: Stack::default(),
            turn: TurnState::new(seats),
            players,
            continuous: Continuous::default(),
            triggers: Triggers,
            commander: Commanders,
            procedure: Procedure::new(rng),
        }
    }

    pub fn rules(&self) -> &GameRules {
        &self.rules
    }

    pub fn player_count(&self) -> usize {
        self.players.seats().count()
    }

    pub fn player(&self, p: PlayerId) -> &PlayerState {
        self.players.get(p)
    }

    pub fn turn(&self) -> &TurnState {
        &self.turn
    }

    pub fn zone(&self, z: ZoneId) -> &[ObjectId] {
        self.zones.list(z)
    }

    pub fn zone_of(&self, id: ObjectId) -> Option<ZoneId> {
        self.zones.zone_of(id)
    }

    pub fn object(&self, id: ObjectId) -> Option<&GameObject> {
        self.objects.get(id)
    }

    /// Every live object, in arena order.
    pub(crate) fn objects(&self) -> impl Iterator<Item = (ObjectId, &GameObject)> {
        self.objects.iter()
    }

    pub(crate) fn stack_is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn result(&self) -> Option<&GameResult> {
        self.procedure.result()
    }

    pub fn eliminations(&self) -> &[Elimination] {
        self.players.eliminations()
    }

    /// Every seat, in seat order (players who left included).
    pub(crate) fn seats(&self) -> impl Iterator<Item = PlayerId> + use<> {
        self.players.seats()
    }

    pub(crate) fn pending(&self) -> Option<&PendingDecision> {
        self.procedure.pending()
    }

    pub(crate) fn procedure_mut(&mut self) -> &mut Procedure {
        &mut self.procedure
    }

    pub(crate) fn player_mut(&mut self, p: PlayerId) -> &mut PlayerState {
        self.players.get_mut(p)
    }

    pub(crate) fn turn_mut(&mut self) -> &mut TurnState {
        &mut self.turn
    }

    pub(crate) fn rng_mut(&mut self) -> &mut GameRng {
        self.procedure.rng_mut()
    }

    /// Records one simultaneous loss under a new group, with the current turn
    /// number and each player's own turn count.
    pub(crate) fn record_losses(&mut self, losses: &[(PlayerId, LossReason)]) {
        let turn = &self.turn;
        self.players
            .record(losses, turn.number(), |p| turn.own_turns(p));
    }

    /// CR 800.4a: removes every object a player owns, wherever it is.
    pub(crate) fn remove_objects_owned_by(&mut self, p: PlayerId) {
        let owned: Vec<ObjectId> = self
            .objects
            .iter()
            .filter(|(_, o)| o.owner() == p)
            .map(|(id, _)| id)
            .collect();
        for id in owned {
            self.detach(id);
        }
    }

    /// Takes an object out of its zone and the arena (the first half of a zone
    /// change, CR 400.7). Returns it with the zone it was in.
    pub(crate) fn detach(&mut self, id: ObjectId) -> Option<(GameObject, ZoneId)> {
        let zone = self.zones.remove(id)?;
        let object = self.objects.free(id)?;
        Some((object, zone))
    }

    /// Creates a new object in a zone with the next timestamp (CR 613.7d).
    pub(crate) fn attach(
        &mut self,
        card: DefId,
        owner: PlayerId,
        controller: PlayerId,
        knowledge: Knowledge,
        zone: ZoneId,
        place: Place,
    ) -> ObjectId {
        let timestamp = self.continuous.next_timestamp();
        let id = self.objects.alloc(GameObject::new(
            card, owner, controller, timestamp, knowledge,
        ));
        self.zones.insert(id, zone, place);
        id
    }

    /// Taps or untaps an object.
    pub(crate) fn set_tapped(&mut self, id: ObjectId, tapped: bool) {
        if let Some(o) = self.objects.get_mut(id) {
            o.set_tapped(tapped);
        }
    }

    /// CR 701.24a: puts the library in a random order; nobody knows the order
    /// or what any card is afterwards.
    pub(crate) fn shuffle_library(&mut self, p: PlayerId) {
        self.zones.shuffle_library(p, self.procedure.rng_mut());
        let ids: Vec<ObjectId> = self.zones.list(ZoneId::Library(p)).to_vec();
        for id in ids {
            if let Some(o) = self.objects.get_mut(id) {
                o.set_knowledge(Knowledge::default());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cr;
    use crate::decision::DecisionKind;
    use crate::engine::Task;
    use crate::events::Event;
    use crate::game::Game;
    use crate::hash::{STATE_HASH_VERSION, stable_hash};
    use crate::ids::DefId;
    use crate::options::GameOptions;
    use crate::testing;

    const P1: PlayerId = PlayerId(0);

    fn fresh() -> GameState {
        GameState::new(GameRules::default(), 3, GameRng::new(1))
    }

    #[test]
    fn a_new_state_is_empty() {
        let s = fresh();
        assert_eq!(s.player_count(), 3);
        assert_eq!(s.player(P1).life(), 20);
        assert_eq!((s.turn().number(), s.turn().step()), (0, Step::Untap));
        assert!(s.result().is_none() && s.eliminations().is_empty());
        assert!(s.zone(ZoneId::Battlefield).is_empty() && s.stack.is_empty());
    }

    #[test]
    fn hash_covers_every_subsystem_but_not_the_runtime() {
        let mut s = fresh();
        let mut seen = vec![stable_hash(&s)];
        let mut changed = |s: &GameState, what: &str| {
            let h = stable_hash(s);
            assert!(!seen.contains(&h), "{what} did not change the hash");
            seen.push(h);
        };

        s.players.get_mut(P1).add_life(-3);
        changed(&s, "players");
        let id = s
            .objects
            .alloc(GameObject::new(DefId(0), P1, P1, 0, Knowledge::default()));
        changed(&s, "objects");
        s.zones.insert(id, ZoneId::Hand(P1), Place::Top);
        changed(&s, "zones");
        s.turn.begin(P1);
        changed(&s, "turn");
        s.continuous.next_timestamp();
        changed(&s, "continuous");
        s.procedure.rng_mut().next_u64();
        changed(&s, "procedure rng");
        s.procedure.push_task(Task::BeginTurn);
        changed(&s, "procedure tasks");
        s.procedure.ask(
            P1,
            DecisionKind::Mulligan { mulligans_taken: 0 },
            cr::MULLIGAN,
        );
        changed(&s, "procedure pending");
        s.procedure.end(GameResult::Draw {
            reason: DrawReason::AllLost,
            turn: 1,
        });
        changed(&s, "procedure result");

        // The runtime is not part of the value.
        let mut game = Game::from_parts(
            s,
            testing::lands(),
            &vec![vec![DefId(0)]; 3],
            GameOptions::default(),
        );
        let before = game.state_hash();
        assert_eq!(before, stable_hash(&(STATE_HASH_VERSION, game.state())));
        let rt = game.runtime_mut();
        rt.set_logging(true);
        rt.emit(Event::GameOver);
        rt.count_decision();
        assert_eq!(rt.decisions_applied(), 1);
        assert!(rt.options().log_events);
        assert_eq!(rt.drain_events(), vec![Event::GameOver]);
        assert_eq!(game.state_hash(), before);
    }
}
