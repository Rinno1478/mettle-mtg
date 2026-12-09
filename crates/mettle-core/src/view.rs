//! What one player sees of the game (design 5.7 and 5.8): their own hand,
//! the public zones (CR 400.2), each library's size, and a hidden object only
//! where its knowledge mask says the viewer knows it.

use std::fmt;
use std::sync::Arc;

use crate::decision::PendingDecision;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{GameResult, TurnState, ZoneId};

/// What anyone may know of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        let face = game.printed_face(id)?;
        Some(VisibleObject {
            id,
            card: o.card(),
            name: game.pool().name(face.name()),
            owner: o.owner(),
            controller: o.controller(),
            zone: game.state().zone_of(id)?,
            tapped: o.tapped(),
        })
    }

    pub fn result(&self) -> Option<&'g GameResult> {
        self.game.state().result()
    }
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
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::testing::{lands, mixed, setup};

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
