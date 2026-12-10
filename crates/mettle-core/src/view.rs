//! What one player sees of the game (design 5.7 and 5.8): their own hand,
//! the public zones (CR 400.2), each library's size, and a hidden object only
//! where its knowledge mask says the viewer knows it.

use std::fmt;
use std::sync::Arc;

use serde::Serialize;

use crate::decision::PendingDecision;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{GameResult, StackItem, Step, Target, TurnState, ZoneId};

/// What anyone may know of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PublicPlayer {
    pub id: PlayerId,
    pub in_game: bool,
    pub life: i64,
    pub hand_count: usize,
    pub library_count: usize,
    pub mana_pool: [u32; 6],
}

/// An object as its viewer may see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleObject<'g> {
    pub id: ObjectId,
    pub card: DefId,
    /// The name of the face the object shows.
    pub name: &'g str,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub zone: ZoneId,
    pub tapped: bool,
    /// CR 120.3e: damage marked on it.
    pub damage: u32,
}

/// A player's borrowed window on a game.
#[derive(Clone, Copy)]
pub struct PlayerView<'g> {
    game: &'g Game,
    me: PlayerId,
}

/// Only what anyone may know: whose view it is, the turn and step, and each
/// player's public counts. Never a card, so `{:?}` leaks no hidden zone.
impl fmt::Debug for PlayerView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let turn = self.turn();
        let players: Vec<PublicPlayer> = self
            .game
            .state()
            .seats()
            .filter_map(|p| self.player(p))
            .collect();
        f.debug_struct("PlayerView")
            .field("me", &self.me)
            .field("turn", &turn.number())
            .field("step", &turn.step())
            .field("players", &players)
            .finish_non_exhaustive()
    }
}

impl<'g> PlayerView<'g> {
    pub fn me(&self) -> PlayerId {
        self.me
    }

    /// The pending decision, only when this player makes it.
    pub fn pending(&self) -> Option<&'g PendingDecision> {
        let game = self.game;
        game.pending().filter(|_| game.decider() == Some(self.me))
    }

    /// The label of option `i`; only when [`Self::pending`] is `Some`.
    pub fn option_label(&self, i: usize) -> Option<String> {
        self.pending()?;
        self.game.option_label(i)
    }

    pub fn turn(&self) -> &'g TurnState {
        self.game.state().turn()
    }

    /// What anyone may know of player `p`: only the sizes of the hidden
    /// zones. `None` if the game has no seat `p`.
    pub fn player(&self, p: PlayerId) -> Option<PublicPlayer> {
        let state = self.game.state();
        let ps = state.player(p)?;
        Some(PublicPlayer {
            id: p,
            in_game: ps.in_game(),
            life: ps.life(),
            hand_count: state.zone(ZoneId::Hand(p)).len(),
            library_count: state.zone(ZoneId::Library(p)).len(),
            mana_pool: ps.mana_pool().0,
        })
    }

    /// This player's hand.
    pub fn hand(&self) -> &'g [ObjectId] {
        self.game.state().zone(ZoneId::Hand(self.me))
    }

    /// A public zone or this player's hand; `None` for any other.
    pub fn zone(&self, z: ZoneId) -> Option<&'g [ObjectId]> {
        let open = z.is_public() || z == ZoneId::Hand(self.me);
        open.then(|| self.game.state().zone(z))
    }

    /// Whether this player may know what the object is: it is in a public zone
    /// (CR 400.2) or its identity mask names them.
    pub fn can_see(&self, id: ObjectId) -> bool {
        let state = self.game.state();
        let (Some(o), Some(zone)) = (state.object(id), state.zone_of(id)) else {
            return false;
        };
        zone.is_public() || o.knowledge().identity.contains(self.me)
    }

    /// The object, if this player can see it.
    pub fn object(&self, id: ObjectId) -> Option<VisibleObject<'g>> {
        if !self.can_see(id) {
            return None;
        }
        let game = self.game;
        let o = game.state().object(id)?;
        let chars = game.chars(id)?;
        Some(VisibleObject {
            id,
            card: o.card(),
            name: chars.name(),
            owner: o.owner(),
            controller: o.controller(),
            zone: game.state().zone_of(id)?,
            tapped: o.tapped(),
            damage: o.damage(),
        })
    }

    pub fn result(&self) -> Option<&'g GameResult> {
        self.game.state().result()
    }

    /// The stack (CR 405), bottom first; it is public.
    pub fn stack(&self) -> &'g [StackItem] {
        self.game.state().stack()
    }

    /// Everything this player may know, owned and comparable (Q52). Hidden
    /// cards appear only as counts, or as known objects where knowledge says so.
    pub fn snapshot(&self) -> ViewSnapshot {
        let game = self.game;
        let state = game.state();
        let turn = state.turn();
        let players = state.seats().filter_map(|p| self.player(p)).collect();
        let mut zones = Vec::new();
        for z in game.all_zones() {
            let objects: Vec<ObjectSnapshot> = state
                .zone(z)
                .iter()
                .filter_map(|id| self.object(*id))
                .map(|o| ObjectSnapshot {
                    id: o.id,
                    name: o.name.to_owned(),
                    owner: o.owner,
                    controller: o.controller,
                    tapped: o.tapped,
                    damage: o.damage,
                })
                .collect();
            if !objects.is_empty() {
                zones.push((z, objects));
            }
        }
        let stack = self
            .stack()
            .iter()
            .map(|item| StackItemSnapshot {
                object: item.object(),
                name: self
                    .object(item.object())
                    .map(|o| o.name.to_owned())
                    .unwrap_or_default(),
                controller: item.controller(),
                targets: item.cast().targets().to_vec(),
            })
            .collect();
        let decision = self.pending().map(|d| DecisionSnapshot {
            tag: d.kind.tag(),
            labels: (0..d.option_count())
                .filter_map(|i| self.option_label(i))
                .collect(),
        });
        ViewSnapshot {
            me: self.me,
            turn: turn.number(),
            step: turn.step(),
            active: turn.active(),
            priority: turn.priority(),
            players,
            zones,
            stack,
            decision,
        }
    }
}

/// An object a snapshot shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObjectSnapshot {
    pub id: ObjectId,
    pub name: String,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub tapped: bool,
    pub damage: u32,
}

/// A spell on the stack as a snapshot shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StackItemSnapshot {
    pub object: ObjectId,
    pub name: String,
    pub controller: PlayerId,
    pub targets: Vec<Target>,
}

/// The pending decision's tag and option labels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DecisionSnapshot {
    pub tag: &'static str,
    pub labels: Vec<String>,
}

/// Everything one player may know, owned, comparable and serializable (Q52):
/// whose view, the turn, step and priority, each player's public counts,
/// the objects of every zone the player can see (hidden ones only where
/// their knowledge says so) with their ids, names, controllers, tapped and
/// damage, the stack items with their targets, and the pending decision's
/// tag and labels when this player decides it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewSnapshot {
    pub me: PlayerId,
    pub turn: u32,
    pub step: Step,
    pub active: PlayerId,
    pub priority: Option<PlayerId>,
    pub players: Vec<PublicPlayer>,
    /// Each non-empty zone with the objects the viewer can see in it, in
    /// zone order.
    pub zones: Vec<(ZoneId, Vec<ObjectSnapshot>)>,
    pub stack: Vec<StackItemSnapshot>,
    pub decision: Option<DecisionSnapshot>,
}

/// An owned, read-only window for one player that can go to another thread:
/// it holds a private copy of the game and gives no way to the full state.
#[derive(Clone)]
pub struct SharedView {
    game: Arc<Game>,
    me: PlayerId,
}

/// What [`PlayerView`]'s `Debug` shows; never the copy of the game.
impl fmt::Debug for SharedView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SharedView").field(&self.view()).finish()
    }
}

impl SharedView {
    pub fn view(&self) -> PlayerView<'_> {
        self.game.view(self.me)
    }

    pub fn me(&self) -> PlayerId {
        self.me
    }
}

impl Game {
    /// The view for `me`.
    pub fn view(&self, me: PlayerId) -> PlayerView<'_> {
        PlayerView { game: self, me }
    }

    /// An owned view for `me` on a copy of this game.
    pub fn share(&self, me: PlayerId) -> SharedView {
        SharedView {
            game: Arc::new(self.fork()),
            me,
        }
    }

    /// A copy that evolves on its own: the state and the runtime, without
    /// the event log, which is not copied (logging is off in the copy). Use
    /// it rather than `clone` to look ahead.
    pub fn fork(&self) -> Game {
        Game::from_state_and_runtime(self.state().clone(), self.runtime().fork())
    }

    /// Checks that everything `me`'s view shows, the player may know.
    pub fn audit_view(&self, me: PlayerId) -> Result<(), String> {
        let v = self.view(me);
        let state = self.state();
        let allowed = |id: ObjectId| -> bool {
            let public = state.zone_of(id).is_some_and(ZoneId::is_public);
            public
                || state
                    .object(id)
                    .is_some_and(|o| o.knowledge().identity.contains(me))
        };
        for z in self.all_zones() {
            let listed = v.zone(z);
            if listed.is_some() && !(z.is_public() || z == ZoneId::Hand(me)) {
                return Err(format!("{me}'s view lists the closed zone {z:?}"));
            }
            for id in state.zone(z) {
                let shown = v.object(*id).is_some();
                if shown != v.can_see(*id) {
                    return Err(format!("{me}: object() and can_see() disagree on {id}"));
                }
                if shown && !allowed(*id) {
                    return Err(format!(
                        "{me}'s view shows {id} in {z:?} without knowing it"
                    ));
                }
                if listed.is_some() && !allowed(*id) {
                    return Err(format!(
                        "{me}'s view lists {id} in {z:?} without knowing it"
                    ));
                }
            }
        }
        if v.hand().iter().any(|id| !allowed(*id)) {
            return Err(format!("{me}'s hand() holds an object they do not know"));
        }
        if v.pending().is_some() && self.decider() != Some(me) {
            return Err(format!("{me} sees a decision that is not theirs"));
        }
        self.audit_differential(me, |g| g.view(me).snapshot())
    }

    /// Q52 (3): `snapshot` must not change when two cards `me` does not know
    /// swap. Takes the first object `me` does not know (arena order) and the
    /// first later one with another card, swaps their cards in a fork and
    /// compares; does nothing if there are no two such objects.
    pub(crate) fn audit_differential<S: PartialEq + fmt::Debug>(
        &self,
        me: PlayerId,
        snapshot: impl Fn(&Game) -> S,
    ) -> Result<(), String> {
        let mut unknown = self
            .state()
            .objects()
            .filter(|(_, o)| !o.knowledge().identity.contains(me));
        let Some((a, first)) = unknown.next() else {
            return Ok(());
        };
        let Some((b, _)) = unknown.find(|(_, o)| o.card() != first.card()) else {
            return Ok(());
        };
        let mut swapped = self.fork();
        swapped.state_mut().swap_cards(a, b);
        let (before, after) = (snapshot(self), snapshot(&swapped));
        if before == after {
            Ok(())
        } else {
            Err(format!(
                "{me}'s snapshot depends on the cards of {a} and {b}, which they do not know: {before:?} became {after:?}"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{Target, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, WALL, cast, lands, main_phase, mixed, pass_until_resolved, put,
        setup, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 400.2, CR 405.1
    fn everyone_sees_the_stack_and_damage() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target Test Wall (P2)"]);
        let stack = g.view(P3).stack();
        assert_eq!(
            (
                stack.len(),
                stack[0].controller(),
                stack[0].cast().targets()
            ),
            (1, P1, &[Target::Object(wall)][..])
        );
        pass_until_resolved(&mut g);
        assert_eq!(g.view(P3).object(wall).map(|o| o.damage), Some(3));
        for p in [P1, P2, P3] {
            g.audit_view(p).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test] // Q52 (3)
    fn the_differential_audit_catches_a_view_that_depends_on_a_hidden_card() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        // The Bolt is the only hidden card unlike the others, so the audit swaps it.
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        g.audit_differential(P2, |g| g.view(P2).snapshot())
            .unwrap_or_else(|e| panic!("{e}"));
        // A snapshot that also names P1's hand depends on cards P2 does not know.
        let leaky = |g: &Game| (g.view(P2).snapshot(), zone_names(g, ZoneId::Hand(P1)));
        assert!(g.audit_differential(P2, leaky).is_err());
    }

    #[test]
    fn only_the_decider_sees_the_decision() {
        let g = Game::new(lands(), &setup(vec![mixed(20); 2], Some(PlayerId(1))))
            .unwrap_or_else(|e| panic!("{e}"));
        let decider = g.decider().unwrap_or_else(|| panic!("over"));
        assert_eq!(decider, PlayerId(1));
        assert_eq!(g.view(decider).me(), decider);
        assert_eq!(g.view(decider).pending(), g.pending());
        assert!(g.view(PlayerId(0)).pending().is_none());
    }
}
