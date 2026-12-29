//! Turn structure (CR 500): the turn counter, step, priority and turn order.

use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::card::AbilitySlot;
use crate::ids::{DefId, ObjectId, PlayerId, TurnId};

/// A step of the turn (CR 501 to 514). Main phases count as one step each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    FirstStrikeDamage,
    CombatDamage,
    EndCombat,
    PostcombatMain,
    End,
    Cleanup,
}

impl Step {
    pub fn is_main(self) -> bool {
        matches!(self, Step::PrecombatMain | Step::PostcombatMain)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TurnState {
    seats: u8,
    number: u32,
    active: PlayerId,
    starting: PlayerId,
    step: Step,
    priority: Option<PlayerId>,
    passes: u32,
    own_turns: Vec<u32>,
    /// Per player, the number of their most recent turn; 0 before their
    /// first (K5).
    last_turn: Vec<u32>,
    /// Owner of the last regular (not extra) turn, once there is one.
    regular_owner: Option<PlayerId>,
    /// Extra turns still to take, last in first out (CR 500.7).
    extra: Vec<PlayerId>,
    /// The steps still to come this turn, next first (CR 500.1).
    upcoming: Vec<Step>,
    /// The abilities with "activate only once each turn" activated this turn
    /// (CR 602.5b): the object and which of its abilities; emptied as a turn
    /// begins (decided 14).
    activated: Vec<(ObjectId, AbilitySlot)>,
    /// L2: the active player has drawn a card in this turn's draw step
    /// (CR 504.1); cleared as a turn begins.
    drew_in_draw_step: bool,
    /// CR 514.3a: another cleanup step follows this one (decided 8, N8);
    /// cleared as it begins and as a turn begins.
    extra_cleanup: bool,
    /// The spells cast this turn, who cast each and its card, in the order
    /// cast (plan E4e, decided 9); emptied as a turn begins.
    casts: Vec<(PlayerId, DefId)>,
    /// CR 500.8: the additional combat phases still to come this turn, each
    /// right after the combat phase in progress or the next one (decided 5
    /// of plan E4h, S3): the steps of one are added only as the end of
    /// combat step ends. Cleared as a turn begins.
    extra_combats: u8,
    /// The players dealt combat damage this turn, sorted, those who have
    /// left the game too (CR 510.2; decided 6 of plan E4h, S4). Cleared as a
    /// turn begins.
    combat_damaged: Vec<PlayerId>,
    /// CR 601.3: the cards in a graveyard a player may cast this turn, with
    /// that player, in the order granted, repeats kept as the old engine
    /// keeps them (decided 7 of plan E4h, S5). A card's are forgotten as it
    /// moves (CR 400.7); all end in the cleanup step (CR 514.2), not as a
    /// turn begins (decided 14).
    cast_permissions: Vec<(ObjectId, PlayerId)>,
    /// CR 121.2: per seat, the cards that player has drawn this turn, each
    /// draw counted (decided 13 of plan E4h, S11). Zeroed as a turn begins,
    /// the first one too, so an opening hand is not counted.
    drawn: Vec<u32>,
}

impl TurnState {
    pub(crate) fn new(seats: usize) -> TurnState {
        TurnState {
            seats: u8::try_from(seats).unwrap_or(u8::MAX),
            number: 0,
            active: PlayerId(0),
            starting: PlayerId(0),
            step: Step::Untap,
            priority: None,
            passes: 0,
            own_turns: vec![0; seats],
            last_turn: vec![0; seats],
            regular_owner: None,
            extra: Vec::new(),
            upcoming: Vec::new(),
            activated: Vec::new(),
            drew_in_draw_step: false,
            extra_cleanup: false,
            casts: Vec::new(),
            extra_combats: 0,
            combat_damaged: Vec::new(),
            cast_permissions: Vec::new(),
            drawn: vec![0; seats],
        }
    }

    pub fn number(&self) -> u32 {
        self.number
    }
    pub fn id(&self) -> TurnId {
        TurnId(self.number)
    }
    pub fn active(&self) -> PlayerId {
        self.active
    }
    pub fn starting_player(&self) -> PlayerId {
        self.starting
    }
    pub fn step(&self) -> Step {
        self.step
    }
    pub fn priority(&self) -> Option<PlayerId> {
        self.priority
    }
    /// Turns this player has started.
    pub fn own_turns(&self, p: PlayerId) -> u32 {
        self.own_turns.get(usize::from(p.0)).copied().unwrap_or(0)
    }

    /// The number of `p`'s most recent turn; 0 before their first (K5).
    pub fn last_turn(&self, p: PlayerId) -> u32 {
        self.last_turn.get(usize::from(p.0)).copied().unwrap_or(0)
    }

    /// CR 103.1: the starting player takes the first regular turn. Until a
    /// turn begins there is no active player (CR 102.1); like the old engine,
    /// the starting player is shown as active meanwhile.
    pub(crate) fn set_starting(&mut self, p: PlayerId) {
        self.starting = p;
        self.active = p;
        self.regular_owner = None;
    }

    pub(crate) fn begin(&mut self, next: PlayerId) {
        self.number += 1;
        self.active = next;
        self.step = Step::Untap;
        self.priority = None;
        self.passes = 0;
        self.upcoming.clear();
        self.activated.clear();
        self.casts.clear();
        self.drew_in_draw_step = false;
        self.extra_cleanup = false;
        self.extra_combats = 0;
        self.combat_damaged.clear();
        self.drawn.fill(0);
        if let Some(n) = self.own_turns.get_mut(usize::from(next.0)) {
            *n += 1;
        }
        if let Some(n) = self.last_turn.get_mut(usize::from(next.0)) {
            *n = self.number;
        }
    }

    /// CR 601.2i: `p` cast a spell whose card is `card`.
    pub(crate) fn record_cast(&mut self, p: PlayerId, card: DefId) {
        self.casts.push((p, card));
    }

    /// The spells cast this turn, in the order cast.
    pub(crate) fn casts(&self) -> &[(PlayerId, DefId)] {
        &self.casts
    }

    /// Decided 13 (P16): hashes what a loop's key takes of the turn: all of
    /// it, with this turn's spells as a set of `(player, card)`, since a
    /// loop may cast them again, and without the extra combat phases to
    /// come, the permissions to cast and the cards drawn, as the old
    /// engine's `loops.rs` (decided 14 of plan E4h): its `drawn_this_turn`
    /// is no part of its loop hash. The players dealt combat damage are in
    /// it.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        // Every field named: a new one must be decided here.
        let TurnState {
            seats,
            number,
            active,
            starting,
            step,
            priority,
            passes,
            own_turns,
            last_turn,
            regular_owner,
            extra,
            upcoming,
            activated,
            drew_in_draw_step,
            extra_cleanup,
            casts,
            extra_combats: _,
            combat_damaged,
            cast_permissions: _,
            drawn: _,
        } = self;
        (seats, number, active, starting, step, priority, passes).hash(h);
        (own_turns, last_turn, regular_owner, extra, upcoming).hash(h);
        (activated, drew_in_draw_step, extra_cleanup, combat_damaged).hash(h);
        let mut set = casts.clone();
        set.sort_unstable();
        set.dedup();
        set.hash(h);
    }

    /// CR 602.5b: `source`'s ability `slot` has been activated this turn.
    pub(crate) fn mark_activated(&mut self, source: ObjectId, slot: AbilitySlot) {
        if !self.activated_this_turn(source, slot) {
            self.activated.push((source, slot));
        }
    }

    /// CR 602.5b: whether `source`'s ability `slot` was activated this turn.
    pub(crate) fn activated_this_turn(&self, source: ObjectId, slot: AbilitySlot) -> bool {
        self.activated.contains(&(source, slot))
    }

    /// L2: whether `p`'s draw now is the first card the active player draws
    /// in this turn's draw step (CR 504.1), which "except the first one
    /// they draw in each of their draw steps" leaves out; if so, it is
    /// recorded, so the next one is not.
    pub(crate) fn first_draw_in_draw_step(&mut self, p: PlayerId) -> bool {
        let first = self.is_first_draw_in_draw_step(p);
        self.drew_in_draw_step |= first;
        first
    }

    /// Decided 9: first_draw_in_draw_step without recording it, for
    /// "except the first one" when replacements are looked for.
    pub(crate) fn is_first_draw_in_draw_step(&self, p: PlayerId) -> bool {
        p == self.active && self.step == Step::Draw && !self.drew_in_draw_step
    }

    /// CR 121.2: the cards `p` has drawn this turn.
    pub(crate) fn drawn(&self, p: PlayerId) -> u32 {
        self.drawn.get(usize::from(p.0)).copied().unwrap_or(0)
    }

    /// CR 121.2: `p` drew a card (decided 13 of plan E4h): one card, one
    /// draw.
    pub(crate) fn count_draw(&mut self, p: PlayerId) {
        if let Some(n) = self.drawn.get_mut(usize::from(p.0)) {
            *n = n.saturating_add(1);
        }
    }

    /// CR 500.8: the additional combat phases still to come this turn.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "tests read it; the turn takes them one by one")
    )]
    pub(crate) fn extra_combats(&self) -> u8 {
        self.extra_combats
    }

    /// CR 500.8: one more combat phase this turn; at most 255, as the old
    /// engine's count.
    pub(crate) fn add_extra_combat(&mut self) {
        self.extra_combats = self.extra_combats.saturating_add(1);
    }

    /// CR 500.8: whether a combat phase follows the one ending; if so, it is
    /// taken from the count and its steps come next (CR 506.1), with
    /// nothing after them yet (decided 5 of plan E4h).
    pub(crate) fn take_extra_combat(&mut self) -> bool {
        if self.extra_combats == 0 {
            return false;
        }
        self.extra_combats -= 1;
        let combat = [
            Step::BeginCombat,
            Step::DeclareAttackers,
            Step::DeclareBlockers,
            Step::CombatDamage,
            Step::EndCombat,
        ];
        self.upcoming.splice(0..0, combat);
        true
    }

    /// CR 510.2: the players dealt combat damage this turn, sorted.
    pub(crate) fn combat_damaged(&self) -> &[PlayerId] {
        &self.combat_damaged
    }

    /// CR 510.2: `p` was dealt combat damage (decided 6 of plan E4h): once
    /// a turn, however often.
    pub(crate) fn mark_combat_damaged(&mut self, p: PlayerId) {
        if let Err(i) = self.combat_damaged.binary_search(&p) {
            self.combat_damaged.insert(i, p);
        }
    }

    /// CR 601.3: `p` may cast `card` this turn.
    pub(crate) fn permit_cast(&mut self, card: ObjectId, p: PlayerId) {
        self.cast_permissions.push((card, p));
    }

    /// The cards a player may cast this turn, and who, in the order granted.
    pub(crate) fn cast_permissions(&self) -> &[(ObjectId, PlayerId)] {
        &self.cast_permissions
    }

    /// CR 400.7: `card` moved, and its permissions are gone.
    pub(crate) fn forget_cast_permissions(&mut self, card: ObjectId) {
        self.cast_permissions.retain(|&(c, _)| c != card);
    }

    /// CR 514.2: the permissions end with the effects that last until end
    /// of turn.
    pub(crate) fn end_cast_permissions(&mut self) {
        self.cast_permissions.clear();
    }

    /// CR 514.3a: whether another cleanup step follows the one in progress.
    pub(crate) fn extra_cleanup(&self) -> bool {
        self.extra_cleanup
    }

    pub(crate) fn set_extra_cleanup(&mut self, on: bool) {
        self.extra_cleanup = on;
    }

    /// The steps still to come this turn, next first.
    pub fn upcoming(&self) -> &[Step] {
        &self.upcoming
    }

    /// CR 500.1: the steps of a turn after its untap step, in order:
    /// Upkeep, Draw, PrecombatMain, BeginCombat, DeclareAttackers,
    /// DeclareBlockers, CombatDamage, EndCombat, PostcombatMain, End, Cleanup.
    /// The first strike damage step is not listed: it exists only when a
    /// creature has first or double strike (CR 510.4; plan E4).
    pub(crate) fn schedule_turn(&mut self) {
        self.upcoming = vec![
            Step::Upkeep,
            Step::Draw,
            Step::PrecombatMain,
            Step::BeginCombat,
            Step::DeclareAttackers,
            Step::DeclareBlockers,
            Step::CombatDamage,
            Step::EndCombat,
            Step::PostcombatMain,
            Step::End,
            Step::Cleanup,
        ];
    }

    /// Takes the next step off the list; `None` when the turn is over.
    pub(crate) fn next_step(&mut self) -> Option<Step> {
        if self.upcoming.is_empty() {
            None
        } else {
            Some(self.upcoming.remove(0))
        }
    }

    /// CR 500.11: these steps are skipped (removed from the list).
    pub(crate) fn skip_steps(&mut self, steps: &[Step]) {
        self.upcoming.retain(|s| !steps.contains(s));
    }

    /// CR 500.9: an added step comes directly after the current one (the most
    /// recently added first).
    pub(crate) fn add_step_next(&mut self, step: Step) {
        self.upcoming.insert(0, step);
    }

    pub(crate) fn set_step(&mut self, step: Step) {
        self.step = step;
    }
    pub(crate) fn set_priority(&mut self, p: Option<PlayerId>) {
        self.priority = p;
    }
    pub(crate) fn passes(&self) -> u32 {
        self.passes
    }
    pub(crate) fn add_pass(&mut self) {
        self.passes += 1;
    }
    pub(crate) fn reset_passes(&mut self) {
        self.passes = 0;
    }

    /// CR 500.7: an extra turn is taken right after the current one, the last
    /// created first.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by plan E3: effects that give extra turns (CR 500.7)"
        )
    )]
    pub(crate) fn push_extra_turn(&mut self, p: PlayerId) {
        self.extra.push(p);
    }

    /// Who takes the next turn: the newest extra turn whose owner is still in
    /// the game, else the next regular turn in seat order (CR 800.4k skips
    /// players who left). `None` if nobody is in the game.
    pub(crate) fn next_turn_owner(
        &mut self,
        in_game: impl Fn(PlayerId) -> bool,
    ) -> Option<PlayerId> {
        while let Some(p) = self.extra.pop() {
            if in_game(p) {
                return Some(p);
            }
        }
        let n = usize::from(self.seats);
        let first = match self.regular_owner {
            None => usize::from(self.starting.0),
            Some(p) => usize::from(p.0) + 1,
        };
        let found = (0..n)
            .map(|k| PlayerId(u8::try_from((first + k) % n).unwrap_or(0)))
            .find(|p| in_game(*p))?;
        self.regular_owner = Some(found);
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);
    const P4: PlayerId = PlayerId(3);
    const CARD: ObjectId = ObjectId {
        index: 7,
        generation: 0,
    };
    const OTHER: ObjectId = ObjectId {
        index: 9,
        generation: 0,
    };

    #[test] // CR 500.1, CR 508.8
    fn a_turn_lists_its_steps_and_skipping_removes_them() {
        let mut t = TurnState::new(2);
        t.begin(P1);
        t.schedule_turn();
        assert_eq!(t.upcoming().len(), 11);
        assert_eq!(t.next_step(), Some(Step::Upkeep));
        t.skip_steps(&[Step::DeclareBlockers, Step::CombatDamage]);
        let rest: Vec<Step> = std::iter::from_fn(|| t.next_step()).collect();
        assert_eq!(
            rest,
            vec![
                Step::Draw,
                Step::PrecombatMain,
                Step::BeginCombat,
                Step::DeclareAttackers,
                Step::EndCombat,
                Step::PostcombatMain,
                Step::End,
                Step::Cleanup,
            ]
        );
    }

    #[test] // CR 500.8, CR 506.1, decided 5 of plan E4h
    fn an_extra_combat_comes_after_the_combat_that_ends() {
        let mut t = TurnState::new(2);
        t.begin(P1);
        t.schedule_turn();
        assert!(!t.take_extra_combat());
        t.add_extra_combat();
        t.add_extra_combat();
        while t.next_step().is_some_and(|s| s != Step::EndCombat) {}
        assert!(t.take_extra_combat());
        assert_eq!(t.extra_combats(), 1);
        assert_eq!(
            t.upcoming(),
            [
                Step::BeginCombat,
                Step::DeclareAttackers,
                Step::DeclareBlockers,
                Step::CombatDamage,
                Step::EndCombat,
                Step::PostcombatMain,
                Step::End,
                Step::Cleanup,
            ]
        );
        // A u8, as the old engine's count is; here it stays at 255.
        for _ in 0..300 {
            t.add_extra_combat();
        }
        assert_eq!(t.extra_combats(), u8::MAX);
        // Cleared as a turn begins.
        t.begin(P2);
        assert_eq!(t.extra_combats(), 0);
    }

    #[test] // decided 14 of plan E4h: the old engine's loop key leaves it out
    fn the_loop_key_leaves_out_the_extra_combats() {
        let key = |t: &TurnState| {
            let mut h = crate::hash::StableHasher::default();
            t.hash_loop_key(&mut h);
            h.finish()
        };
        let mut a = TurnState::new(2);
        a.begin(P1);
        let mut b = a.clone();
        b.add_extra_combat();
        assert_ne!(a, b);
        assert_eq!(key(&a), key(&b));
    }

    #[test] // CR 510.2, decided 6 and 14 of plan E4h
    fn combat_damage_is_marked_once_until_the_next_turn() {
        let mut t = TurnState::new(4);
        t.begin(P1);
        for p in [P3, P2, P3, P4, P2] {
            t.mark_combat_damaged(p);
        }
        assert_eq!(t.combat_damaged(), [P2, P3, P4]);
        // The permissions are not the turn's beginning's to end.
        t.permit_cast(CARD, P1);
        t.begin(P2);
        assert_eq!(t.combat_damaged(), []);
        assert_eq!(t.cast_permissions(), [(CARD, P1)]);
    }

    #[test] // CR 601.3, CR 400.7, CR 514.2, decided 7 of plan E4h
    fn permissions_are_kept_in_order_until_a_move_or_the_cleanup() {
        let mut t = TurnState::new(2);
        t.begin(P1);
        t.permit_cast(CARD, P1);
        t.permit_cast(OTHER, P2);
        t.permit_cast(CARD, P1);
        assert_eq!(t.cast_permissions(), [(CARD, P1), (OTHER, P2), (CARD, P1)]);
        t.forget_cast_permissions(CARD);
        assert_eq!(t.cast_permissions(), [(OTHER, P2)]);
        t.end_cast_permissions();
        assert_eq!(t.cast_permissions(), []);
    }

    #[test] // decided 14 of plan E4h: as the old engine's `loops.rs`
    fn the_loop_key_has_the_combat_damage_but_not_the_permissions() {
        let key = |t: &TurnState| {
            let mut h = crate::hash::StableHasher::default();
            t.hash_loop_key(&mut h);
            h.finish()
        };
        let mut a = TurnState::new(2);
        a.begin(P1);
        let mut b = a.clone();
        b.permit_cast(CARD, P1);
        assert_ne!(a, b);
        assert_eq!(key(&a), key(&b));
        b.mark_combat_damaged(P2);
        assert_ne!(key(&a), key(&b));
    }

    #[test] // CR 121.2, decided 13 and 14 of plan E4h: as the old engine's `drawn_this_turn`
    fn draws_are_counted_per_player_until_the_next_turn_outside_the_loop_key() {
        let key = |t: &TurnState| {
            let mut h = crate::hash::StableHasher::default();
            t.hash_loop_key(&mut h);
            h.finish()
        };
        // Drawn before the first turn (an opening hand): not counted.
        let mut a = TurnState::new(3);
        a.count_draw(P1);
        a.begin(P1);
        assert_eq!(a.drawn(P1), 0);
        let mut b = a.clone();
        for p in [P2, P1, P2] {
            b.count_draw(p);
        }
        assert_eq!((b.drawn(P1), b.drawn(P2), b.drawn(P3)), (1, 2, 0));
        assert_ne!(a, b);
        assert_eq!(key(&a), key(&b));
        b.begin(P2);
        assert_eq!((b.drawn(P1), b.drawn(P2)), (0, 0));
    }

    #[test] // CR 500.9
    fn an_added_step_comes_next() {
        let mut t = TurnState::new(2);
        t.begin(P1);
        t.schedule_turn();
        t.add_step_next(Step::Cleanup);
        assert_eq!(t.next_step(), Some(Step::Cleanup));
        assert_eq!(t.next_step(), Some(Step::Upkeep));
    }

    #[test]
    fn regular_turns_skip_players_who_left() {
        // CR 800.4k
        let mut t = TurnState::new(3);
        t.set_starting(P1);
        assert_eq!(t.next_turn_owner(|_| true), Some(P1));
        t.begin(P1);
        assert_eq!(t.next_turn_owner(|p| p != P2), Some(P3));
    }

    #[test]
    fn extra_turns_are_last_in_first_out_then_regular_order_resumes() {
        // CR 500.7
        let mut t = TurnState::new(4);
        t.set_starting(P1);
        assert_eq!(t.next_turn_owner(|_| true), Some(P1));
        t.begin(P1);
        t.push_extra_turn(P3);
        t.push_extra_turn(P2);
        let mut order = Vec::new();
        for _ in 0..3 {
            let p = t.next_turn_owner(|_| true).unwrap_or(P4);
            order.push(p);
            t.begin(p);
        }
        assert_eq!(order, vec![P2, P3, P2]);
    }

    #[test]
    fn own_turns_count_started_turns() {
        let mut t = TurnState::new(2);
        for p in [P1, P2, P1] {
            t.begin(p);
        }
        assert_eq!(
            (t.own_turns(P1), t.own_turns(P2), t.number(), t.id()),
            (2, 1, 3, TurnId(3))
        );
    }

    #[test]
    fn extra_turns_of_players_who_left_are_dropped_and_nobody_left_is_none() {
        let mut t = TurnState::new(2);
        t.set_starting(P1);
        t.push_extra_turn(P2);
        assert_eq!(t.next_turn_owner(|p| p == P1), Some(P1));
        assert_eq!(t.next_turn_owner(|_| false), None);
    }

    #[test]
    fn before_the_first_turn_the_starting_player_is_shown_as_active() {
        // No turn has begun (CR 102.1 names no active player yet); like the
        // old engine, the game shows the starting player (CR 103.1).
        let mut t = TurnState::new(3);
        t.set_starting(P3);
        assert_eq!((t.number(), t.active(), t.starting_player()), (0, P3, P3));
    }

    #[test] // CR 602.5b, decided 14
    fn the_once_per_turn_record_is_kept_per_ability_and_cleared_as_a_turn_begins() {
        let mut t = TurnState::new(2);
        t.begin(P1);
        let (a, b) = (
            ObjectId {
                index: 3,
                generation: 0,
            },
            ObjectId {
                index: 4,
                generation: 0,
            },
        );
        let (s0, s1) = (AbilitySlot::Printed(0), AbilitySlot::Printed(1));
        assert!(!t.activated_this_turn(a, s0));
        t.mark_activated(a, s0);
        t.mark_activated(a, s0);
        assert!(t.activated_this_turn(a, s0));
        assert!(!t.activated_this_turn(a, s1) && !t.activated_this_turn(b, s0));
        t.begin(P2);
        assert!(!t.activated_this_turn(a, s0));
    }

    #[test]
    fn begin_resets_step_priority_and_passes() {
        let mut t = TurnState::new(2);
        t.set_step(Step::End);
        t.set_priority(Some(P2));
        t.add_pass();
        assert_eq!(t.passes(), 1);
        t.begin(P2);
        assert_eq!(
            (t.step(), t.priority(), t.passes(), t.active()),
            (Step::Untap, None, 0, P2)
        );
        assert!(Step::PostcombatMain.is_main() && !Step::End.is_main());
    }

    #[test] // CR 500.1
    fn casts_are_cleared_as_a_turn_begins() {
        let mut t = TurnState::new(2);
        t.begin(P1);
        t.record_cast(P1, DefId(3));
        t.record_cast(P2, DefId(1));
        assert_eq!(t.casts(), [(P1, DefId(3)), (P2, DefId(1))]);
        t.begin(P2);
        assert!(t.casts().is_empty());
    }
}
