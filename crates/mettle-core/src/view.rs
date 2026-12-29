//! What one player sees of the game (design 5.7 and 5.8): their own hand,
//! the public zones (CR 400.2), each library's size, and a hidden object only
//! where its knowledge mask says the viewer knows it.

use std::fmt;
use std::sync::Arc;

use serde::Serialize;

use crate::counters::CounterKind;
use crate::decision::{Action, DecisionKind, ManaStep, PendingDecision};
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{
    Attacker, GameObject, GameResult, GameState, StackItem, StackItemKind, Step, Target, TurnState,
    ZoneId,
};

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleObject<'g> {
    pub id: ObjectId,
    pub card: DefId,
    /// The name of the face the object shows.
    pub name: &'g str,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub zone: ZoneId,
    pub tapped: bool,
    /// CR 111.1: it is a token, not a card.
    pub token: bool,
    /// CR 120.3e: damage marked on it.
    pub damage: u32,
    /// CR 122.1: its counters, in kind order.
    pub counters: Vec<(CounterKind, u32)>,
    /// CR 613.4c: the power it has now, with its counters (CR 208.1); none
    /// for an object with no power.
    pub power: Option<i32>,
    /// CR 613.4c: the toughness it has now, with its counters.
    pub toughness: Option<i32>,
    /// CR 506.2: the player it is attacking, if it attacks (K11).
    pub attacking: Option<PlayerId>,
    /// CR 509.1g: the attacking creature it is blocking, if it blocks (K11).
    pub blocking: Option<ObjectId>,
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
    /// (CR 400.2) and not face down (CR 406.3), or its identity mask names them.
    pub fn can_see(&self, id: ObjectId) -> bool {
        self.seen(id).is_some()
    }

    /// The object and its zone, if this player may know what it is (see
    /// [`Self::can_see`]); each looked up once.
    fn seen(&self, id: ObjectId) -> Option<(&'g GameObject, ZoneId)> {
        let zone = self.game.state().zone_of(id)?;
        Some((self.seen_in(id, zone)?, zone))
    }

    /// [`Self::seen`] for an object of `zone`'s list, which is the zone
    /// `zone_of` names (invariant (1)), so it is not looked up again.
    fn seen_in(&self, id: ObjectId, zone: ZoneId) -> Option<&'g GameObject> {
        let o = self.game.state().object(id)?;
        // CR 406.3: a face-down object is known only to those its mask names,
        // even in the public exile zone.
        let open = zone.is_public() && !o.face().face_down;
        (open || o.knowledge().identity.contains(self.me)).then_some(o)
    }

    /// The object, if this player can see it.
    pub fn object(&self, id: ObjectId) -> Option<VisibleObject<'g>> {
        let (o, zone) = self.seen(id)?;
        let game = self.game;
        let chars = game.chars(id)?;
        let combat = game.state().combat();
        Some(VisibleObject {
            id,
            card: o.card(),
            name: chars.name(),
            owner: o.owner(),
            controller: o.controller(),
            zone,
            tapped: o.tapped(),
            token: game.is_token_card(o.card()),
            damage: o.damage(),
            counters: o.counters().to_vec(),
            power: chars.power(),
            toughness: chars.toughness(),
            attacking: combat.and_then(|c| c.attacker(id)).map(Attacker::defending),
            blocking: combat.and_then(|c| c.blocking(id)),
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
            // What `object` shows, without the parts a snapshot leaves out.
            let objects: Vec<ObjectSnapshot> = state
                .zone(z)
                .iter()
                .filter_map(|&id| {
                    let o = self.seen_in(id, z)?;
                    Some(ObjectSnapshot {
                        id,
                        name: game.chars(id)?.name().to_owned(),
                        owner: o.owner(),
                        controller: o.controller(),
                        tapped: o.tapped(),
                        damage: o.damage(),
                    })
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
                name: match item.kind() {
                    StackItemKind::Spell => self
                        .object(item.object())
                        .map(|o| o.name.to_owned())
                        .unwrap_or_default(),
                    // The source's name, even once the source is gone.
                    StackItemKind::Ability { ability } | StackItemKind::Triggered { ability } => {
                        game.pool().card_name(ability.card).to_owned()
                    }
                },
                controller: item.controller(),
                targets: item.cast().targets().to_vec(),
                kind: item.kind(),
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

/// A spell or ability on the stack as a snapshot shows it; an ability is
/// shown by its source (object and name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StackItemSnapshot {
    pub object: ObjectId,
    pub name: String,
    pub controller: PlayerId,
    pub targets: Vec<Target>,
    /// A spell, an activated ability or a triggered ability, with the
    /// ability's reference.
    pub kind: StackItemKind,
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

    /// Decided 18: the objects the options of the pending decision show
    /// `me` when `me` decides it, as a search (CR 701.23a), a scry
    /// (CR 701.22a) or a look (CR 701.20e) shows cards of a library. Until
    /// knowledge comes (plan E4), `me` counts as knowing them.
    fn shown_to(&self, me: PlayerId) -> Vec<ObjectId> {
        if self.decider() != Some(me) {
            return Vec::new();
        }
        self.pending()
            .map_or_else(Vec::new, |d| option_objects(&d.kind))
    }

    /// Checks that everything `me`'s view shows, the player may know.
    pub fn audit_view(&self, me: PlayerId) -> Result<(), String> {
        let v = self.view(me);
        let state = self.state();
        let shown = self.shown_to(me);
        // What the view shows of an object (its name and the rest) needs
        // `may_know`; listing an id in a public zone needs only the zone
        // (decided 14: a face-down card's id is public, what it is, is not).
        let may_list = |id: ObjectId| -> bool {
            state.zone_of(id).is_some_and(ZoneId::is_public) || may_know(state, &shown, me, id)
        };
        for z in self.all_zones() {
            let listed = v.zone(z);
            if listed.is_some() && !(z.is_public() || z == ZoneId::Hand(me)) {
                return Err(format!("{me}'s view lists the closed zone {z:?}"));
            }
            for id in state.zone(z) {
                let visible = v.object(*id).is_some();
                if visible != v.can_see(*id) {
                    return Err(format!("{me}: object() and can_see() disagree on {id}"));
                }
                if visible && !may_know(state, &shown, me, *id) {
                    return Err(format!(
                        "{me}'s view shows {id} in {z:?} without knowing it"
                    ));
                }
                if listed.is_some() && !may_list(*id) {
                    return Err(format!(
                        "{me}'s view lists {id} in {z:?} without knowing it"
                    ));
                }
            }
        }
        if v.hand().iter().any(|id| !may_know(state, &shown, me, *id)) {
            return Err(format!("{me}'s hand() holds an object they do not know"));
        }
        if v.pending().is_some() && self.decider() != Some(me) {
            return Err(format!("{me} sees a decision that is not theirs"));
        }
        // The view built above gives the snapshot to compare against; the
        // swapped copies are viewed the same way.
        self.differential_from(me, &shown, || v.snapshot(), |g| g.view(me).snapshot())
    }

    /// Q52 (3), Q55: `snapshot` must not change when two cards `me` does
    /// not know swap. `me` knows the objects their knowledge names and those
    /// their pending decision shows them (decided 18). Up to three pairs of
    /// such objects (see [`differential_pairs`]) swap their cards, one pair at a
    /// time in one fork (swapped back after each); the first pair that changes the snapshot is the error.
    #[cfg(test)]
    pub(crate) fn audit_differential<S: PartialEq + fmt::Debug>(
        &self,
        me: PlayerId,
        snapshot: impl Fn(&Game) -> S,
    ) -> Result<(), String> {
        let shown = self.shown_to(me);
        self.differential_from(me, &shown, || snapshot(self), &snapshot)
    }

    /// [`Self::audit_differential`] with `shown` already worked out and
    /// `before`, the snapshot of this game, made only if there is a pair to swap.
    fn differential_from<S: PartialEq + fmt::Debug>(
        &self,
        me: PlayerId,
        shown: &[ObjectId],
        before: impl FnOnce() -> S,
        snapshot: impl Fn(&Game) -> S,
    ) -> Result<(), String> {
        let unknown: Vec<(ObjectId, DefId)> = self
            .state()
            .objects()
            .filter(|(id, o)| !o.knowledge().identity.contains(me) && !shown.contains(id))
            .map(|(id, o)| (id, o.card()))
            .collect();
        let pairs = differential_pairs(&unknown);
        if pairs.is_empty() {
            return Ok(());
        }
        let before = before();
        // One fork for the whole audit. `swap_cards` only exchanges the
        // `card` of two objects, so a second swap restores them exactly, and
        // nothing caches card characteristics (`Caches` holds only the ids
        // of tokens that left the battlefield; `chars()` reads the pool
        // directly).
        let mut swapped = self.fork();
        for (a, b) in pairs {
            swapped.state_mut().swap_cards(a, b);
            let after = snapshot(&swapped);
            if before != after {
                return Err(format!(
                    "{me}'s snapshot depends on the cards of {a} and {b}, which they do not know: {before:?} became {after:?}"
                ));
            }
            swapped.state_mut().swap_cards(a, b);
        }
        Ok(())
    }
}

/// The audit's own judge of whether `me` may know what `id` is (decided 14):
/// it is in a public zone and not face down (CR 406.3), or the pending
/// decision shows it to `me`, or its identity mask names them. Written apart
/// from the view's `seen_in` so that the audit does not copy the view's
/// judgement.
fn may_know(state: &GameState, shown: &[ObjectId], me: PlayerId, id: ObjectId) -> bool {
    let Some(o) = state.object(id) else {
        return false;
    };
    let open = state.zone_of(id).is_some_and(ZoneId::is_public) && !o.face().face_down;
    open || shown.contains(&id) || o.knowledge().identity.contains(me)
}

/// The objects the options of a decision show: the cards to choose among,
/// the cards and sources of the actions, the objects targeted (decided 18).
fn option_objects(kind: &DecisionKind) -> Vec<ObjectId> {
    match kind {
        // No object among the options (a mode is a number, a cost is a
        // number; the spell is on the stack, in public view).
        DecisionKind::Mulligan { .. }
        | DecisionKind::ChooseMode { .. }
        | DecisionKind::ChooseCost { .. }
        | DecisionKind::ChooseNumber { .. }
        | DecisionKind::ChooseSymbolPay { .. }
        | DecisionKind::Optional { .. }
        | DecisionKind::ChooseName { .. }
        | DecisionKind::ChooseMana { .. }
        // A shortcut's options are numbers of iterations (CR 732.2).
        | DecisionKind::ProposeShortcut { .. }
        | DecisionKind::RespondShortcut { .. } => Vec::new(),
        DecisionKind::BottomCard { cards, .. } | DecisionKind::Discard { cards, .. } => {
            cards.clone()
        }
        DecisionKind::LegendRule { candidates } => candidates.clone(),
        // The commander: in a public zone, or its owner's card about to
        // move (CR 903.3: which card is a commander is public).
        DecisionKind::CommanderZone { commander, .. } => vec![*commander],
        // The attacker is the active player's own permanent, in public view;
        // so is the creature put onto the battlefield attacking.
        DecisionKind::DeclareAttacker { creature, .. }
        | DecisionKind::ChooseAttacked { creature, .. } => vec![*creature],
        // The blocker is the defending player's own permanent, in public view.
        DecisionKind::DeclareBlocker { creature, .. } => vec![*creature],
        // The attacker and the blockers are in public view on the battlefield.
        DecisionKind::AssignDamage { source, .. } => vec![*source],
        // The sources of the triggered abilities, in public view on the
        // battlefield; a dies trigger's source is gone (CR 603.10a).
        DecisionKind::OrderTriggers { triggers } => triggers.iter().map(|(s, _)| *s).collect(),
        // The sources of the replacement effects, permanents in public view
        // on the battlefield.
        DecisionKind::ChooseReplacement { options } => options.iter().map(|o| o.source).collect(),
        DecisionKind::Priority { actions } => actions
            .iter()
            .filter_map(|a| match *a {
                Action::Pass => None,
                Action::PlayLand(id)
                | Action::Cast { card: id, .. }
                | Action::ActivateMana { source: id, .. }
                | Action::Activate { source: id, .. } => Some(id),
            })
            .collect(),
        DecisionKind::ChooseTarget { targets, .. } => targets
            .iter()
            .filter_map(|t| match t {
                Some(Target::Object(id)) => Some(*id),
                _ => None,
            })
            .collect(),
        // The copy is on the stack, in public view; so are the objects it
        // targets or could target (permanents, or spells on the stack).
        DecisionKind::ChangeTarget {
            spell,
            current,
            options,
            ..
        } => std::iter::once(*spell)
            .chain(std::iter::once(current).chain(options).filter_map(|t| match t {
                Target::Object(id) => Some(*id),
                Target::Player(_) => None,
            }))
            .collect(),
        DecisionKind::PayMana { plans, .. } => plans
            .iter()
            .flat_map(|p| p.activations.iter().map(|(id, _, _)| *id))
            .collect(),
        DecisionKind::ManaStep { steps, .. } => steps
            .iter()
            .filter_map(|s| match *s {
                ManaStep::Activate { source, .. } => Some(source),
                ManaStep::Spend(_) => None,
            })
            .collect(),
        DecisionKind::ChooseCard { cards, .. } => cards.iter().flatten().copied().collect(),
    }
}

/// Q55: the pairs of objects the differential audit swaps, from those the
/// viewer does not know, in arena order: the first with the first later one
/// that is another card; the first with the first one, counting from the
/// last, that is another card; the last with the first earlier one that is
/// another card. A pair already listed (either way round) is left out.
fn differential_pairs(unknown: &[(ObjectId, DefId)]) -> Vec<(ObjectId, ObjectId)> {
    let (Some(&(first, first_card)), Some(&(last, last_card))) = (unknown.first(), unknown.last())
    else {
        return Vec::new();
    };
    let other = |card: DefId| move |&&(_, c): &&(ObjectId, DefId)| c != card;
    let candidates = [
        unknown
            .iter()
            .skip(1)
            .find(other(first_card))
            .map(|&(b, _)| (first, b)),
        unknown
            .iter()
            .rev()
            .find(other(first_card))
            .map(|&(b, _)| (first, b)),
        unknown
            .iter()
            .rev()
            .skip(1)
            .find(other(last_card))
            .map(|&(b, _)| (last, b)),
    ];
    let mut pairs: Vec<(ObjectId, ObjectId)> = Vec::new();
    for (a, b) in candidates.into_iter().flatten() {
        if !pairs.contains(&(a, b)) && !pairs.contains(&(b, a)) {
            pairs.push((a, b));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::{differential_pairs, option_objects};
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{Target, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, PLAINS, SWAMP, WALL, cast, def, def_e4c, e3, e4c, lands,
        main_phase, main_phase_in, mixed, pass_until_resolved, put, setup, stack_library,
        zone_names,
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

    /// P1 casts Test Hoard Seer over a library with a Test Bear on top; the
    /// Bear is exiled face down. Returns the game and the exiled object.
    fn hoard_seer_resolved() -> (Game, ObjectId) {
        let mut g = main_phase_in(e4c(), 2, vec![MURDER; 20]);
        put(&mut g, def_e4c("Test Hoard Seer"), P1, ZoneId::Hand(P1));
        put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        stack_library(&mut g, P1, &["Test Bear"]);
        cast(&mut g, "Test Hoard Seer", &[]);
        pass_until_resolved(&mut g);
        let exiled = *g
            .state()
            .zone(ZoneId::Exile)
            .last()
            .unwrap_or_else(|| panic!("nothing exiled"));
        (g, exiled)
    }

    #[test] // CR 406.3, CR 400.2
    fn hoard_seers_exile_is_hidden_from_everyone() {
        let (g, exiled) = hoard_seer_resolved();
        for p in [P1, P2] {
            let v = g.view(p);
            // The id is listed in the public exile zone; what it is, is not shown.
            assert_eq!(v.zone(ZoneId::Exile), Some(&[exiled][..]), "{p}");
            assert!(v.object(exiled).is_none(), "{p}");
            assert!(!v.can_see(exiled), "{p}");
        }
    }

    #[test] // CR 406.3
    fn the_audit_does_not_let_a_face_down_card_show() {
        let (g, exiled) = hoard_seer_resolved();
        for p in [P1, P2] {
            assert!(!super::may_know(g.state(), &[], p, exiled), "{p}");
        }
        // Face up, a creature exiled by Test Exile is known to everybody.
        let mut g = main_phase_in(e4c(), 2, vec![MURDER; 20]);
        let bear = put(&mut g, def_e4c("Test Bear"), P2, ZoneId::Battlefield);
        put(&mut g, def("Test Exile"), P1, ZoneId::Hand(P1));
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Exile", &["Target Test Bear (P2)"]);
        pass_until_resolved(&mut g);
        assert!(g.state().object(bear).is_none());
        let up = *g
            .state()
            .zone(ZoneId::Exile)
            .last()
            .unwrap_or_else(|| panic!("nothing exiled"));
        for p in [P1, P2] {
            assert!(super::may_know(g.state(), &[], p, up), "{p}");
        }
    }

    #[test] // CR 406.3, Q52 (3)
    fn the_audit_passes_hoard_seer() {
        let (g, _) = hoard_seer_resolved();
        for p in [P1, P2] {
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

    #[test] // Q55
    fn the_differential_audit_tries_three_pairs() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let wall = put(&mut g, WALL, P1, ZoneId::Hand(P1));
        assert_eq!(g.state().objects().last().map(|(id, _)| id), Some(wall));
        g.audit_differential(P2, |g| g.view(P2).snapshot())
            .unwrap_or_else(|e| panic!("{e}"));
        // Swapping the first Murder with the Bolt leaves the Wall alone; the
        // second pair (the first Murder and the Wall) moves it.
        let leaky = |g: &Game| {
            let last = g
                .state()
                .objects()
                .filter(|(_, o)| !o.knowledge().identity.contains(P2))
                .last()
                .map(|(_, o)| g.pool().card_name(o.card()).to_owned());
            (g.view(P2).snapshot(), last)
        };
        assert!(g.audit_differential(P2, leaky).is_err());
    }

    #[test] // Q55
    fn the_pairs_come_in_their_order_without_repeats() {
        let o = |index| ObjectId {
            index,
            generation: 0,
        };
        let (m, b, w) = (MURDER, BOLT, WALL);
        let cases = [
            (
                vec![(o(0), m), (o(1), m), (o(2), b), (o(3), w)],
                vec![(o(0), o(2)), (o(0), o(3)), (o(3), o(2))],
            ),
            // One pair, found three times.
            (vec![(o(0), m), (o(1), b)], vec![(o(0), o(1))]),
            (
                vec![(o(0), m), (o(1), b), (o(2), m)],
                vec![(o(0), o(1)), (o(2), o(1))],
            ),
            (vec![(o(0), m), (o(1), m)], vec![]),
            (vec![], vec![]),
        ];
        for (unknown, pairs) in cases {
            assert_eq!(differential_pairs(&unknown), pairs, "{unknown:?}");
        }
    }

    #[test] // decided 18, CR 701.23a
    fn a_library_choice_is_seen_only_by_its_decider() {
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 7]);
        stack_library(&mut g, P1, &["Test Bolt", "Test Wall", "Test Island"]);
        put(&mut g, def("Test Tutor"), P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Tutor", &[]);
        pass_until_resolved(&mut g);
        assert_eq!(g.decider(), Some(P1));
        let shown = g.view(P1).snapshot().decision.map(|d| d.labels);
        assert_eq!(
            shown.as_deref(),
            Some(&["Find Test Bolt", "Find Test Wall", "Find Test Island"].map(String::from)[..])
        );
        assert!(g.view(P2).pending().is_none());
        assert!(g.view(P2).snapshot().decision.is_none());
        for p in [P1, P2] {
            g.audit_view(p).unwrap_or_else(|e| panic!("{e}"));
            g.audit_differential(p, |g| g.view(p).snapshot())
                .unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test] // decided 18, CR 701.23a
    fn shown_to_is_what_the_deciders_pending_decision_shows() {
        let mut g = main_phase_in(e3(), 2, vec![MURDER; 7]);
        assert!(g.shown_to(P1).is_empty() && g.shown_to(P2).is_empty());
        stack_library(&mut g, P1, &["Test Bolt", "Test Wall", "Test Island"]);
        put(&mut g, def("Test Tutor"), P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Tutor", &[]);
        pass_until_resolved(&mut g);
        assert_eq!(g.decider(), Some(P1));
        let options = g
            .pending()
            .map(|d| option_objects(&d.kind))
            .unwrap_or_else(|| panic!("no decision"));
        assert_eq!(options.len(), 3);
        assert_eq!(g.shown_to(P1), options);
        assert!(g.shown_to(P2).is_empty());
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
