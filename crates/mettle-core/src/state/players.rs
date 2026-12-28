//! Per-player state: life, status, mana pool, and the elimination record.

use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::card::{AbilityRef, ManaBag, ManaType};
use crate::ids::PlayerId;

/// Why a player lost (CR 104.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LossReason {
    /// CR 104.3b
    ZeroLife,
    /// CR 104.3c
    DrewFromEmptyLibrary,
    /// CR 104.3d
    Poison,
    /// CR 903.10a
    CommanderDamage,
    /// CR 104.3a
    Conceded,
    /// CR 104.3e
    Effect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerStatus {
    Playing,
    Lost(LossReason),
    Won,
}

/// Mana by type, in [`crate::ManaType`] order (CR 106.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaPool(pub [u32; 6]);

impl ManaPool {
    pub fn get(&self, t: ManaType) -> u32 {
        self.0[t.index()]
    }
}

/// One mana in a pool that can be spent only on some spells (CR 106.6;
/// decided 7 of plan E4g, the old engine's `RestrictedMana`). The unit is
/// counted in the pool too: this marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct RestrictedMana {
    pub(crate) mana: ManaType,
    /// The mana ability that made it: its restriction says what the mana
    /// may pay for.
    pub(crate) ability: AbilityRef,
    /// "... and that spell can't be countered" (CR 101.2).
    pub(crate) uncounterable: bool,
}

/// A rule an effect gives a player for a while (plan E4e, decided 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) enum PlayerRule {
    /// "Your life total can't change" (CR 119.7, 119.8).
    LifeCantChange,
    /// "You have protection from everything" (CR 702.16j).
    ProtectionFromEverything,
}

/// When an effect's rule for a player ends (CR 611.2a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) enum RuleEnd {
    /// "Until your next turn": as this player's next turn begins.
    NextTurnOf(PlayerId),
    /// "Until end of turn" (CR 514.2).
    EndOfTurn,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerState {
    life: i64,
    status: PlayerStatus,
    pool: ManaPool,
    lands_played: u32,
    mulligans: u32,
    kept: bool,
    /// Drew from an empty library since state-based actions last ran (CR 704.5b).
    empty_draw: bool,
    /// The rules effects gave the player, sorted, without repeats.
    rules: SmallVec<[(PlayerRule, RuleEnd); 2]>,
    /// The units of `pool` that can be spent only on some spells, in the
    /// order they were added (CR 106.6; decided 7 of plan E4g).
    restricted: Vec<RestrictedMana>,
}

impl PlayerState {
    fn new(life: i64) -> PlayerState {
        PlayerState {
            life,
            status: PlayerStatus::Playing,
            pool: ManaPool::default(),
            lands_played: 0,
            mulligans: 0,
            kept: false,
            empty_draw: false,
            rules: SmallVec::new(),
            restricted: Vec::new(),
        }
    }

    pub fn life(&self) -> i64 {
        self.life
    }
    pub fn status(&self) -> PlayerStatus {
        self.status
    }
    pub fn in_game(&self) -> bool {
        self.status == PlayerStatus::Playing
    }
    pub fn mana_pool(&self) -> ManaPool {
        self.pool
    }
    pub fn lands_played(&self) -> u32 {
        self.lands_played
    }
    pub fn mulligans(&self) -> u32 {
        self.mulligans
    }
    pub fn kept(&self) -> bool {
        self.kept
    }

    /// CR 119.3: the life total changes by `delta`.
    pub(crate) fn add_life(&mut self, delta: i64) {
        self.life += delta;
    }
    pub(crate) fn set_status(&mut self, status: PlayerStatus) {
        self.status = status;
    }
    pub(crate) fn add_mana(&mut self, bag: ManaBag) {
        for (slot, n) in self.pool.0.iter_mut().zip(bag) {
            *slot += u32::from(n);
        }
    }
    /// Spends mana from the pool by [`ManaType`] index (CR 601.2h): the last
    /// step of a payment plan.
    pub(crate) fn spend_mana(&mut self, spend: [u32; 6]) {
        for t in ManaType::ALL {
            let n = spend[t.index()];
            debug_assert!(
                self.pool.get(t) >= n,
                "spends more {t:?} than the pool holds"
            );
            self.pool.0[t.index()] = self.pool.get(t).saturating_sub(n);
        }
    }
    /// CR 500.5: mana empties from pools at the end of steps and phases,
    /// restricted mana with the rest.
    pub(crate) fn empty_pool(&mut self) {
        self.pool = ManaPool::default();
        self.restricted.clear();
    }
    /// The units of the pool that can be spent only on some spells, in the
    /// order they were added (CR 106.6).
    pub(crate) fn restricted(&self) -> &[RestrictedMana] {
        &self.restricted
    }
    /// CR 106.6: marks one unit of the pool, added to it as any mana is.
    pub(crate) fn add_restricted(&mut self, r: RestrictedMana) {
        self.restricted.push(r);
    }
    /// The mark at `index` goes: its unit was spent.
    pub(crate) fn remove_restricted(&mut self, index: usize) -> RestrictedMana {
        self.restricted.remove(index)
    }
    pub(crate) fn play_land(&mut self) {
        self.lands_played += 1;
    }
    pub(crate) fn reset_lands(&mut self) {
        self.lands_played = 0;
    }
    pub(crate) fn flag_empty_draw(&mut self) {
        self.empty_draw = true;
    }
    pub(crate) fn clear_empty_draw(&mut self) {
        self.empty_draw = false;
    }
    pub(crate) fn drew_from_empty(&self) -> bool {
        self.empty_draw
    }
    pub(crate) fn add_mulligan(&mut self) {
        self.mulligans += 1;
    }
    pub(crate) fn keep(&mut self) {
        self.kept = true;
    }

    /// CR 611.2a: an effect gives the player `rule` until `end`.
    pub(crate) fn add_rule(&mut self, rule: PlayerRule, end: RuleEnd) {
        if let Err(i) = self.rules.binary_search(&(rule, end)) {
            self.rules.insert(i, (rule, end));
        }
    }

    /// Whether an effect gives the player `rule` now.
    pub(crate) fn has_rule(&self, rule: PlayerRule) -> bool {
        self.rules.iter().any(|&(r, _)| r == rule)
    }

    /// CR 611.2a, CR 514.2: the rules whose end `ending` picks end.
    pub(crate) fn end_rules(&mut self, ending: impl Fn(RuleEnd) -> bool) {
        self.rules.retain(|&mut (_, end)| !ending(end));
    }

    /// CR 800.4a: the effects on a player who left the game go.
    pub(crate) fn clear_rules(&mut self) {
        self.rules.clear();
    }

    /// CR 732.2c, L13: a shortcut repeats a loop `n` times at once: the life
    /// total changes by `life` and the pool by `pool` per iteration, with
    /// no event; the life saturates, a pool holds 0 to `u32::MAX` of a type.
    pub(crate) fn repeat_loop(&mut self, life: i64, pool: &[i64; 6], n: i64) {
        for (have, per) in self.pool.0.iter_mut().zip(pool) {
            let v = i64::from(*have).saturating_add(per.saturating_mul(n));
            *have = u32::try_from(v.max(0)).unwrap_or(u32::MAX);
        }
        self.life = self.life.saturating_add(life.saturating_mul(n));
    }

    /// Decided 18: hashes what a loop's key takes of the player: all but the
    /// life total and the mana pool, which a loop may change, with the
    /// pool's marks (not in the old engine's key).
    fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        let PlayerState {
            life: _,
            status,
            pool: _,
            restricted: _,
            lands_played,
            mulligans,
            kept,
            empty_draw,
            // Sorted without repeats: a loop that gives a rule again
            // leaves them as they were (decided 13).
            rules,
        } = self;
        (status, lands_played, mulligans, kept, empty_draw, rules).hash(h);
    }
}

/// One player leaving the game. Players eliminated by the same check share a
/// `group` (CR 104.3, CR 800.4: simultaneous loss).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Elimination {
    pub player: PlayerId,
    pub reason: LossReason,
    pub turn: u32,
    pub own_turn: u32,
    pub group: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Players {
    states: Vec<PlayerState>,
    eliminations: Vec<Elimination>,
    next_group: u32,
}

impl Players {
    pub(crate) fn new(seats: usize, starting_life: i64) -> Players {
        Players {
            states: vec![PlayerState::new(starting_life); seats],
            eliminations: Vec::new(),
            next_group: 0,
        }
    }

    /// The seat's state; `None` for a seat the game does not have.
    pub(crate) fn get(&self, p: PlayerId) -> Option<&PlayerState> {
        self.states.get(usize::from(p.0))
    }

    /// The seat's state, for the rules to change. `p` must be a seat of the
    /// game (the rules only name seats they took from the game); panics
    /// otherwise.
    pub(crate) fn get_mut(&mut self, p: PlayerId) -> &mut PlayerState {
        &mut self.states[usize::from(p.0)]
    }

    /// Every seat, in seat order.
    pub(crate) fn seats(&self) -> impl Iterator<Item = PlayerId> + use<> {
        (0..self.states.len()).map(|i| PlayerId(u8::try_from(i).unwrap_or(u8::MAX)))
    }

    pub(crate) fn eliminations(&self) -> &[Elimination] {
        &self.eliminations
    }

    /// Decided 18: hashes what a loop's key takes of the players (see
    /// [`PlayerState`]'s), and the elimination record.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        let Players {
            states,
            eliminations,
            next_group,
        } = self;
        states.len().hash(h);
        for s in states {
            s.hash_loop_key(h);
        }
        (eliminations, next_group).hash(h);
    }

    /// Records one simultaneous loss, in seat order, under a new group.
    pub(crate) fn record(
        &mut self,
        losses: &[(PlayerId, LossReason)],
        turn: u32,
        own_turn: impl Fn(PlayerId) -> u32,
    ) {
        if losses.is_empty() {
            return;
        }
        let group = self.next_group;
        self.next_group += 1;
        let mut sorted = losses.to_vec();
        sorted.sort_by_key(|(p, _)| *p);
        for (player, reason) in sorted {
            self.eliminations.push(Elimination {
                player,
                reason,
                turn,
                own_turn: own_turn(player),
                group,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test]
    fn losses_in_one_call_share_a_group() {
        let mut ps = Players::new(3, 20);
        ps.record(
            &[
                (P2, LossReason::DrewFromEmptyLibrary),
                (P3, LossReason::DrewFromEmptyLibrary),
            ],
            4,
            |_| 1,
        );
        ps.record(&[(P1, LossReason::Conceded)], 5, |_| 2);
        let g: Vec<(PlayerId, u32)> = ps
            .eliminations()
            .iter()
            .map(|e| (e.player, e.group))
            .collect();
        assert_eq!(g, vec![(P2, 0), (P3, 0), (P1, 1)]);
    }

    #[test]
    fn mana_accumulates_and_empties() {
        let mut ps = Players::new(2, 40);
        ps.get_mut(P1).add_mana([1, 0, 0, 0, 0, 2]);
        ps.get_mut(P1).add_mana([1, 0, 0, 0, 0, 0]);
        assert_eq!(
            ps.get(P1).map(PlayerState::mana_pool),
            Some(ManaPool([2, 0, 0, 0, 0, 2]))
        );
        ps.get_mut(P1).spend_mana([1, 0, 0, 0, 0, 1]);
        let pool = ps.get(P1).map(PlayerState::mana_pool).unwrap_or_default();
        assert_eq!(
            (pool.get(ManaType::White), pool.get(ManaType::Colorless)),
            (1, 1)
        );
        ps.get_mut(P1).empty_pool();
        assert_eq!(
            ps.get(P1).map(PlayerState::mana_pool),
            Some(ManaPool::default())
        );
        assert_eq!(ps.get(P2).map(PlayerState::life), Some(40));
        assert!(ps.get(PlayerId(2)).is_none());
        assert_eq!(ps.seats().collect::<Vec<_>>(), vec![P1, P2]);
    }

    #[test] // CR 106.6, CR 500.5, decided 7 of plan E4g
    fn restricted_mana_is_marked_and_empties_with_the_pool() {
        use crate::card::{AbilityRef, AbilitySlot};
        use crate::ids::DefId;
        let mark = |mana| RestrictedMana {
            mana,
            ability: AbilityRef {
                card: DefId(0),
                face: 0,
                slot: AbilitySlot::Printed(1),
            },
            uncounterable: true,
        };
        let mut ps = Players::new(2, 40);
        let p = ps.get_mut(P1);
        p.add_mana([0, 0, 0, 0, 1, 1]);
        p.add_restricted(mark(ManaType::Green));
        p.add_restricted(mark(ManaType::Colorless));
        // The marked units are in the pool.
        assert_eq!(p.mana_pool(), ManaPool([0, 0, 0, 0, 1, 1]));
        assert_eq!(p.remove_restricted(0), mark(ManaType::Green));
        assert_eq!(p.restricted(), [mark(ManaType::Colorless)]);
        p.empty_pool();
        assert!(p.restricted().is_empty());
        assert_eq!(p.mana_pool(), ManaPool::default());
    }

    #[test]
    fn status_and_flags() {
        let mut ps = Players::new(2, 20);
        let p = ps.get_mut(P1);
        assert!(p.in_game() && !p.kept() && !p.drew_from_empty());
        p.keep();
        p.add_mulligan();
        p.play_land();
        p.flag_empty_draw();
        p.set_status(PlayerStatus::Lost(LossReason::ZeroLife));
        assert!(!p.in_game() && p.kept() && p.drew_from_empty());
        assert_eq!((p.mulligans(), p.lands_played()), (1, 1));
        p.reset_lands();
        p.clear_empty_draw();
        assert_eq!(p.lands_played(), 0);
        assert!(!p.drew_from_empty());
    }

    #[test] // CR 611.2a, CR 514.2
    fn rules_are_sorted_without_repeats_and_end_by_their_end() {
        let mut ps = Players::new(2, 20);
        let p = ps.get_mut(P1);
        p.add_rule(PlayerRule::ProtectionFromEverything, RuleEnd::EndOfTurn);
        for _ in 0..2 {
            p.add_rule(PlayerRule::LifeCantChange, RuleEnd::NextTurnOf(P1));
        }
        assert_eq!(
            p.rules.as_slice(),
            [
                (PlayerRule::LifeCantChange, RuleEnd::NextTurnOf(P1)),
                (PlayerRule::ProtectionFromEverything, RuleEnd::EndOfTurn),
            ]
        );
        p.end_rules(|e| e == RuleEnd::EndOfTurn);
        assert!(p.has_rule(PlayerRule::LifeCantChange));
        assert!(!p.has_rule(PlayerRule::ProtectionFromEverything));
        p.clear_rules();
        assert!(!p.has_rule(PlayerRule::LifeCantChange));
        assert!(!p.has_rule(PlayerRule::ProtectionFromEverything));
    }
}
