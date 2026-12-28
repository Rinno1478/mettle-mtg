//! Loops and shortcuts (CR 732, CR 104.4b), as the old engine finds them
//! (plan E4b, L13, decided 18).
//!
//! Each grant of priority, once a step has seen [`LOOP_MIN_DECISIONS`] of
//! them, takes the state's loop key: the state without the quantities a
//! loop may change (life, mana pools, counter amounts). A key seen before
//! with the same player holding priority is a loop, and the change in those
//! quantities between the two points is one iteration's.
//!
//! - If only the holder made choices in between, they may propose a shortcut
//!   (CR 732.2a); each other player, in turn order, accepts or shortens it
//!   (CR 732.2b); it is taken at once (CR 732.2c).
//! - If nobody made a choice, the loop is mandatory (CR 732.4): it runs to
//!   the iteration where a player loses, or, if it never ends, the game is a
//!   draw (CR 104.4b). Every player may shorten it to act (CR 732.2b).
//! - A loop where several players make choices (CR 732.3) is not taken.
//!
//! CR 732 leaves how a loop is found to the players; the old engine's way is
//! the one copied here, decision for decision.

use std::hash::Hasher;

use mettle_types::hash_ids_by_slot;
use smallvec::SmallVec;

use crate::counters::CounterKind;
use crate::cr;
use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::{SbaTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::hash::StableHasher;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{DrawReason, GameResult, PlayerState};

/// The grants of priority in one step before loops are looked for: a step
/// this busy is rare outside loops, so most games never take a key (L13).
pub(crate) const LOOP_MIN_DECISIONS: u32 = 16;
/// The recent loop points remembered per step.
pub(crate) const HISTORY: usize = 256;
/// The largest shortcut.
pub(crate) const MAX_ITERATIONS: u64 = 1_000_000_000;
/// The shortcut sizes offered (L13).
const MENU: [u64; 5] = [10, 100, 1_000, 1_000_000, MAX_ITERATIONS];

/// The quantities a loop may change without breaking it, per seat and per
/// counter (object, kind, number; in arena and kind order).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Monotonic {
    pools: SmallVec<[[u32; 6]; 8]>,
    life: SmallVec<[i64; 8]>,
    counters: Vec<(ObjectId, CounterKind, u32)>,
}

/// One iteration's change in the [`Monotonic`] quantities; a counter that
/// did not change is not listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct LoopDelta {
    pools: SmallVec<[[i64; 6]; 8]>,
    life: SmallVec<[i64; 8]>,
    counters: Vec<(ObjectId, CounterKind, i64)>,
}

impl LoopDelta {
    fn is_zero(&self) -> bool {
        self.pools.iter().all(|p| p.iter().all(|d| *d == 0))
            && self.life.iter().all(|d| *d == 0)
            && self.counters.iter().all(|(_, _, d)| *d == 0)
    }
}

/// A grant of priority the tracker remembers: the state's loop key, who
/// held priority, everyone's choices so far and the monotonic quantities.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct LoopPoint {
    pub(crate) key: u64,
    pub(crate) holder: PlayerId,
    choices: [u32; 8],
    at: Monotonic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ShortcutKind {
    /// The holder proposes repeating their loop (CR 732.2a).
    Proposed(PlayerId),
    /// Nobody made a choice: the loop goes on unless someone acts (CR 732.4).
    Mandatory,
}

/// The CR 732.2 procedure for a loop found.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShortcutTask {
    kind: ShortcutKind,
    delta: Box<LoopDelta>,
    /// The iterations proposed so far (`None`: none proposed yet, or a
    /// mandatory loop that never ends).
    n: Option<u64>,
    /// The most iterations the loop's resources allow.
    max: u64,
    /// The loop ends the game by itself (a player loses) after `max`.
    terminal: bool,
    /// The players asked to accept or shorten it, in order.
    responders: SmallVec<[PlayerId; 8]>,
    /// The index in `responders` of the one asked next.
    next: u8,
}

impl Game {
    /// Decided 18: the loop key of the state: its hash without the
    /// quantities a loop may change, the timestamps, who knows each object
    /// (as kiln's key), the ids' generations, the decision ids and the loop
    /// tracker. The tasks are in it whole, so an effect's context is, with
    /// the replacement effects that have applied (plan E4c decided 18, as
    /// kiln's key has its tasks with their `applied`).
    pub(crate) fn loop_key(&self) -> u64 {
        hash_ids_by_slot(|| {
            let mut h = StableHasher::default();
            self.state().hash_loop_key(&mut h);
            h.finish()
        })
    }

    fn monotonic(&self) -> Monotonic {
        let state = self.state();
        let players = || state.seats().filter_map(|p| state.player(p));
        Monotonic {
            pools: players().map(|p| p.mana_pool().0).collect(),
            life: players().map(PlayerState::life).collect(),
            counters: state
                .objects()
                .flat_map(|(id, o)| o.counters().iter().map(move |&(k, n)| (id, k, n)))
                .collect(),
        }
    }

    /// CR 732, L13: counts a grant of priority to `holder`; the shortcut
    /// procedure when the state repeats an earlier point of this step. A
    /// grant asked again unchanged (`Game::check_rerun`) counts nothing.
    pub(crate) fn loop_check(&mut self, holder: PlayerId) -> Option<ShortcutTask> {
        let turn = self.state().turn();
        let (number, step) = (turn.number(), turn.step());
        let decisions = self
            .state_mut()
            .procedure_mut()
            .loops_mut()
            .count_grant(number, step)?;
        if decisions < LOOP_MIN_DECISIONS {
            return None;
        }
        let key = self.loop_key();
        let at = self.monotonic();
        let choices = self.state().loop_tracker().choices();
        let earlier = self
            .state_mut()
            .procedure_mut()
            .loops_mut()
            .record(LoopPoint {
                key,
                holder,
                choices,
                at: at.clone(),
            })?;
        let chose: SmallVec<[PlayerId; 8]> = self
            .state()
            .seats()
            .filter(|p| {
                let i = usize::from(p.0);
                choices.get(i) != earlier.choices.get(i)
            })
            .collect();
        let delta = delta(&earlier.at, &at);
        let (max, terminal) = self.iteration_limit(&delta, &at);
        let kind = match chose.as_slice() {
            [] => ShortcutKind::Mandatory,
            [p] if *p == holder && !delta.is_zero() && max > 0 => ShortcutKind::Proposed(holder),
            // CR 732.3: several players' choices; not taken.
            _ => return None,
        };
        let (responders, n) = match kind {
            // CR 732.2b: the other players, in turn order after the proposer.
            ShortcutKind::Proposed(p) => (
                self.turn_order_from(p)
                    .into_iter()
                    .filter(|q| *q != p)
                    .collect(),
                None,
            ),
            // Every player, in turn order from the active player (CR 101.4);
            // endless unless it ends the game or its resources run out.
            ShortcutKind::Mandatory => (
                self.turn_order_from(self.state().turn().active()),
                (terminal || max < MAX_ITERATIONS).then_some(max),
            ),
        };
        Some(ShortcutTask {
            kind,
            delta: Box::new(delta),
            n,
            max,
            terminal,
            responders,
            next: 0,
        })
    }

    /// How many iterations the loop's resources allow, and whether a
    /// player loses by then (L13).
    fn iteration_limit(&self, d: &LoopDelta, now: &Monotonic) -> (u64, bool) {
        let mut max = MAX_ITERATIONS;
        let mut terminal = false;
        let cap = |have: i64, per: i64| u64::try_from(have.max(0) / per).unwrap_or(0);
        let state = self.state();
        for (p, pool) in d.pools.iter().enumerate() {
            // Restricted mana (CR 106.6) is not what the loop spends: its
            // units stay in the pool (decided 7 of plan E4g; the old
            // engine's loops.rs:285-298).
            let restricted = u8::try_from(p)
                .ok()
                .and_then(|p| state.player(PlayerId(p)))
                .map_or(&[][..], PlayerState::restricted);
            for (t, &per) in pool.iter().enumerate() {
                if per < 0 {
                    let marked = restricted.iter().filter(|r| r.mana.index() == t).count();
                    let have =
                        i64::from(now.pools[p][t]) - i64::try_from(marked).unwrap_or(i64::MAX);
                    max = max.min(cap(have, -per));
                }
            }
        }
        for &(id, kind, per) in &d.counters {
            // Shrinking toughness changes the board as the loop goes: not taken.
            if (kind == CounterKind::MINUS_ONE && per > 0)
                || (kind == CounterKind::PLUS_ONE && per < 0)
            {
                return (0, false);
            }
            if per < 0 {
                let have = now
                    .counters
                    .iter()
                    .find(|(o, k, _)| *o == id && *k == kind)
                    .map_or(0, |(_, _, n)| i64::from(*n));
                max = max.min(cap(have, -per));
            }
        }
        for (p, &per) in d.life.iter().enumerate() {
            let in_game = u8::try_from(p).is_ok_and(|p| self.in_game(PlayerId(p)));
            if per < 0 && in_game {
                // CR 704.5a: the iteration that takes them to 0 or less.
                let life = now.life[p].max(0);
                let n = u64::try_from((life - per - 1) / -per).unwrap_or(0).max(1);
                if n <= max {
                    max = n;
                    terminal = true;
                }
            }
        }
        (max, terminal)
    }

    /// The next step of the shortcut procedure: the proposal (CR 732.2a),
    /// each responder in the game (CR 732.2b), then the shortcut is taken.
    pub(crate) fn shortcut_step(&mut self, mut t: ShortcutTask) {
        if let ShortcutKind::Proposed(p) = t.kind
            && t.n.is_none()
        {
            let counts = menu(t.max);
            self.decide(
                p,
                DecisionKind::ProposeShortcut { counts },
                cr::PROPOSE_SHORTCUT,
                Task::Shortcut(t),
            );
            return;
        }
        while let Some(&who) = t.responders.get(usize::from(t.next)) {
            // A responder who left the game is skipped, as in the old engine.
            if self.in_game(who) {
                let proposed = t.n;
                let mut stops = vec![0];
                stops.extend(
                    MENU.iter()
                        .copied()
                        .filter(|k| proposed.is_none_or(|n| *k < n)),
                );
                self.decide(
                    who,
                    DecisionKind::RespondShortcut { proposed, stops },
                    cr::RESPOND_SHORTCUT,
                    Task::Shortcut(t),
                );
                return;
            }
            t.next += 1;
        }
        self.finish_shortcut(&t);
    }

    pub(crate) fn shortcut_answer(
        &mut self,
        mut t: ShortcutTask,
        decision: &PendingDecision,
        option: usize,
    ) {
        match &decision.kind {
            DecisionKind::ProposeShortcut { counts } => {
                if option == 0 {
                    // Declined: play on (the priority under this task is
                    // granted again); the loop is offered again only after
                    // another iteration.
                    self.state_mut().procedure_mut().loops_mut().clear_history();
                    return;
                }
                t.n = Some(counts[option - 1]);
            }
            DecisionKind::RespondShortcut { stops, .. } => {
                if option > 0 {
                    // CR 732.2b: shortened to where this player acts.
                    let k = stops[option - 1];
                    t.n = Some(t.n.map_or(k, |n| n.min(k)));
                    t.terminal = false;
                }
                t.next += 1;
            }
            kind => unreachable!("a shortcut asked {kind:?}"),
        }
        self.shortcut_step(t);
    }

    /// CR 732.2c: the game advances past the agreed iterations at once; a
    /// mandatory loop that never ends and that nobody stopped is a draw
    /// (CR 104.4b).
    fn finish_shortcut(&mut self, t: &ShortcutTask) {
        self.state_mut().procedure_mut().loops_mut().clear_history();
        let Some(n) = t.n else {
            self.log(Event::LoopDraw);
            let turn = self.state().turn().number();
            self.end_game(GameResult::Draw {
                reason: DrawReason::Loop,
                turn,
            });
            return;
        };
        self.log(Event::ShortcutTaken {
            proposer: match t.kind {
                ShortcutKind::Proposed(p) => Some(p),
                ShortcutKind::Mandatory => None,
            },
            iterations: n,
        });
        if n == 0 {
            return;
        }
        let n = i64::try_from(n).unwrap_or(i64::MAX);
        let d = &t.delta;
        let seats: Vec<PlayerId> = self.state().seats().collect();
        for (i, p) in seats.into_iter().enumerate() {
            self.state_mut()
                .player_mut(p)
                .repeat_loop(d.life[i], &d.pools[i], n);
        }
        for &(id, kind, per) in &d.counters {
            let amount = u32::try_from(per.unsigned_abs().saturating_mul(n.unsigned_abs()))
                .unwrap_or(u32::MAX);
            if per > 0 {
                self.put_counters(id, kind, amount);
            } else {
                self.take_counters(id, kind, amount);
            }
        }
        // Life or toughness may have changed: state-based actions are
        // performed before the priority under this task (L13).
        self.push_task(Task::Sba(SbaTask::default()));
    }
}

/// The shortcut sizes `max` iterations allow, then `max` itself (L13).
fn menu(max: u64) -> Vec<u64> {
    let mut v: Vec<u64> = MENU.iter().copied().filter(|k| *k < max).collect();
    v.push(max.min(MAX_ITERATIONS));
    v.dedup();
    v
}

/// The change from `a` to `b`; the counters of either, in (object, kind)
/// order, that changed.
fn delta(a: &Monotonic, b: &Monotonic) -> LoopDelta {
    let pools = a
        .pools
        .iter()
        .zip(&b.pools)
        .map(|(x, y)| std::array::from_fn(|t| i64::from(y[t]) - i64::from(x[t])))
        .collect();
    let life = a.life.iter().zip(&b.life).map(|(x, y)| y - x).collect();
    let mut keys: Vec<(ObjectId, CounterKind)> = a
        .counters
        .iter()
        .chain(&b.counters)
        .map(|&(o, k, _)| (o, k))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    let count = |m: &Monotonic, id: ObjectId, kind: CounterKind| {
        m.counters
            .iter()
            .find(|(o, k, _)| *o == id && *k == kind)
            .map_or(0, |(_, _, n)| i64::from(*n))
    };
    let counters = keys
        .into_iter()
        .map(|(id, kind)| (id, kind, count(b, id, kind) - count(a, id, kind)))
        .filter(|(_, _, d)| *d != 0)
        .collect();
    LoopDelta {
        pools,
        life,
        counters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::counters::CounterKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId, PlayerSet};
    use crate::procs::MoveRequest;
    use crate::state::{
        DrawReason, GameResult, LoopTracker, LossReason, PlayerState, PlayerStatus, ZoneId,
    };
    use crate::testing::{PLAINS, RENEWAL, cast, choose, def_e4b, e4b, main_phase_in, put};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// P1's first main phase in an E4b game of `players` decks of Plains.
    fn game(players: usize) -> Game {
        main_phase_in(e4b(), players, vec![PLAINS; 20])
    }

    /// The invariants hold, and asking the pending decision again changes
    /// nothing.
    fn checked(g: &Game) {
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    }

    /// The pending decision's player and tag.
    fn asked(g: &Game) -> Option<(PlayerId, &'static str)> {
        g.pending().map(|d| (d.player, d.kind.tag()))
    }

    fn life(g: &Game, p: PlayerId) -> i64 {
        g.state().player(p).map_or(0, PlayerState::life)
    }

    /// Option 0 until `stop` holds, checking every decision on the way; at
    /// most 300 answers, so a loop that is not found fails the test.
    fn pass_checked(g: &mut Game, stop: impl Fn(&Game) -> bool) {
        for _ in 0..300 {
            if g.pending().is_none() || stop(g) {
                checked(g);
                return;
            }
            checked(g);
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        panic!("no stop after 300 answers: {:?}", g.pending());
    }

    fn tag_is(tag: &'static str) -> impl Fn(&Game) -> bool {
        move |g| g.pending().is_some_and(|d| d.kind.tag() == tag)
    }

    /// The loop tracker's priority count in this step and the points it
    /// remembers.
    fn tracker(g: &Game) -> (u32, usize) {
        let t = g.state().loop_tracker();
        (t.decisions(), t.history_len())
    }

    #[test] // L13
    fn menu_lists_like_the_old_engine() {
        assert_eq!(
            menu(1_000_000_000),
            [10, 100, 1000, 1_000_000, 1_000_000_000]
        );
        assert_eq!(menu(246), [10, 100, 246]);
        assert_eq!(menu(7), [7]);
        assert_eq!(menu(10), [10]);
    }

    #[test] // CR 732.4, CR 104.4b, CR 732.2b, CR 732.5
    fn two_mirrors_make_an_endless_loop_and_a_draw() {
        let mut g = game(2);
        put(&mut g, def_e4b("Test Mirror"), P1, ZoneId::Battlefield);
        put(&mut g, def_e4b("Test Mirror"), P2, ZoneId::Battlefield);
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        put(&mut g, RENEWAL, P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Renewal", &[]);
        // Only passes since the state last repeated: mandatory (CR 732.4),
        // and both players gain life each time, so it never ends.
        pass_checked(&mut g, tag_is("RespondShortcut"));
        assert_eq!(asked(&g), Some((P1, "RespondShortcut")));
        assert_eq!(
            g.pending().map(|d| d.cr.to_string()).as_deref(),
            Some("732.2b")
        );
        assert_eq!(
            g.option_labels(),
            [
                "Let the loop continue",
                "Act before the next iteration",
                "Stop after 10 iterations",
                "Stop after 100 iterations",
                "Stop after 1000 iterations",
                "Stop after 1000000 iterations",
                "Stop after 1000000000 iterations",
            ]
        );
        choose(&mut g, "Let the loop continue");
        assert_eq!(asked(&g), Some((P2, "RespondShortcut")));
        checked(&g);
        choose(&mut g, "Let the loop continue");
        assert!(g.events().contains(&Event::LoopDraw));
        assert!(
            matches!(
                g.result(),
                Some(GameResult::Draw {
                    reason: DrawReason::Loop,
                    ..
                })
            ),
            "{:?}",
            g.result()
        );
    }

    /// P1 controls Test Bond and Test Blood, P2 has 1000 life, and P1's Test
    /// Renewal is on the stack: each life gain drains P2, which gains P1
    /// life again (`tests/scenarios/loop-mandatory-win.yaml`). Runs to P1's
    /// answer to the mandatory loop.
    fn drain() -> Game {
        let mut g = game(2);
        put(&mut g, def_e4b("Test Bond"), P1, ZoneId::Battlefield);
        put(&mut g, def_e4b("Test Blood"), P1, ZoneId::Battlefield);
        g.state_mut().player_mut(P2).add_life(980);
        put(&mut g, RENEWAL, P1, ZoneId::Stack);
        // The only choices since the last repeat are Test Bond's targets,
        // with one option each: mandatory (CR 732.4).
        pass_checked(&mut g, tag_is("RespondShortcut"));
        assert_eq!(life(&g, P2), 984);
        g
    }

    #[test] // CR 732.4, CR 732.2c, CR 704.5a
    fn bond_and_blood_drain_an_opponent() {
        let mut g = drain();
        assert_eq!(asked(&g), Some((P1, "RespondShortcut")));
        assert_eq!(
            g.option_labels(),
            [
                "Accept 246 iterations",
                "Act before the next iteration",
                "Stop after 10 iterations",
                "Stop after 100 iterations",
            ]
        );
        let p1 = life(&g, P1);
        choose(&mut g, "Accept 246 iterations");
        assert_eq!(asked(&g), Some((P2, "RespondShortcut")));
        choose(&mut g, "Accept 246 iterations");
        assert!(g.events().contains(&Event::ShortcutTaken {
            proposer: None,
            iterations: 246,
        }));
        // The life totals change with no life event (L13).
        let after = g
            .events()
            .iter()
            .rposition(|e| matches!(e, Event::ShortcutTaken { .. }))
            .unwrap_or(0);
        assert!(
            !g.events()[after..]
                .iter()
                .any(|e| matches!(e, Event::LifeGained { .. } | Event::LifeLost { .. }))
        );
        assert_eq!((life(&g, P1), life(&g, P2)), (p1 + 984, 0));
        assert_eq!(
            g.state().player(P2).map(PlayerState::status),
            Some(PlayerStatus::Lost(LossReason::ZeroLife))
        );
        assert_eq!(
            g.result(),
            Some(&GameResult::Win {
                winner: P1,
                turn: 1
            })
        );
    }

    #[test] // CR 732.2b, CR 732.5, CR 732.2c
    fn a_responder_can_shorten_a_mandatory_loop() {
        let mut g = drain();
        choose(&mut g, "Accept 246 iterations");
        let (p1, p2) = (life(&g, P1), life(&g, P2));
        choose(&mut g, "Stop after 10 iterations");
        assert!(g.events().contains(&Event::ShortcutTaken {
            proposer: None,
            iterations: 10,
        }));
        assert_eq!((life(&g, P1), life(&g, P2)), (p1 + 40, p2 - 40));
        assert!(g.result().is_none());
        assert_eq!(asked(&g), Some((P1, "Priority")));
        checked(&g);
    }

    /// One answer of the Battery loop: with priority and the stack empty, P1
    /// activates Test Battery's second ability (remove a charge counter:
    /// gain 2 life); every other decision is answered 0 (a pass).
    fn battery_step(g: &mut Game) {
        checked(g);
        if asked(g) == Some((P1, "Priority")) && g.state().stack().is_empty() {
            choose(g, "Activate Test Battery ability 2");
        } else {
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    /// P1 controls a Test Battery with 40 charge counters and spends one at a
    /// time, letting each ability resolve, in one step, until a shortcut is
    /// proposed (where the state first repeats). Returns the game and the
    /// Battery.
    fn battery(players: usize) -> (Game, ObjectId) {
        let mut g = game(players);
        let battery = put(&mut g, def_e4b("Test Battery"), P1, ZoneId::Battlefield);
        g.state_mut().add_counters(battery, CounterKind::CHARGE, 40);
        g.ask_again();
        for _ in 0..300 {
            if asked(&g) == Some((P1, "ProposeShortcut")) {
                checked(&g);
                return (g, battery);
            }
            battery_step(&mut g);
        }
        panic!("no shortcut proposed");
    }

    fn charges(g: &Game, battery: ObjectId) -> u32 {
        g.state()
            .object(battery)
            .map_or(0, |o| o.counter(CounterKind::CHARGE))
    }

    #[test] // CR 732.2a, L13
    fn battery_proposes_a_shortcut() {
        let (g, battery) = battery(2);
        let (decisions, _) = tracker(&g);
        assert!(decisions >= LOOP_MIN_DECISIONS, "{decisions}");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(d.cr.to_string(), "732.2a");
        let left = u64::from(charges(&g, battery));
        assert!(left > 0 && left < 40, "{left}");
        assert_eq!(d.kind, DecisionKind::ProposeShortcut { counts: menu(left) });
        let mut labels = vec!["Don't take a shortcut".to_owned()];
        labels.extend(
            menu(left)
                .iter()
                .map(|n| format!("Repeat the loop {n} times")),
        );
        assert_eq!(g.option_labels(), labels);
    }

    #[test] // CR 732.2a, CR 732.2b, CR 732.2c
    fn an_accepted_shortcut_repeats_the_loop() {
        let (mut g, battery) = battery(2);
        let (left, p1) = (charges(&g, battery), life(&g, P1));
        choose(&mut g, "Repeat the loop 10 times");
        assert_eq!(asked(&g), Some((P2, "RespondShortcut")));
        assert_eq!(
            g.option_labels(),
            ["Accept 10 iterations", "Act before the next iteration"]
        );
        choose(&mut g, "Accept 10 iterations");
        assert!(g.events().contains(&Event::ShortcutTaken {
            proposer: Some(P1),
            iterations: 10,
        }));
        assert_eq!(charges(&g, battery), left - 10);
        assert_eq!(life(&g, P1), p1 + 20);
        assert_eq!(asked(&g), Some((P1, "Priority")));
        checked(&g);
    }

    #[test] // CR 732.2a, L13
    fn declining_a_shortcut_clears_the_history() {
        let (mut g, _) = battery(2);
        let stack = g.state().stack().len();
        choose(&mut g, "Don't take a shortcut");
        assert_eq!(asked(&g), Some((P1, "Priority")));
        // Only the point of this priority is remembered: the loop is found
        // again at its second point, one iteration (three answers: P1's and
        // P2's passes, P1's activation) on, in the same place.
        assert_eq!(tracker(&g).1, 1);
        let mut answers = 0;
        while asked(&g) != Some((P1, "ProposeShortcut")) {
            assert!(answers < 3, "no loop one iteration on");
            battery_step(&mut g);
            answers += 1;
        }
        assert_eq!(answers, 3);
        assert_eq!(g.state().stack().len(), stack);
    }

    #[test] // CR 104.3a, CR 800.4a, CR 117.5, L11, L13
    fn a_concession_while_asked_abandons_the_shortcut() {
        let (mut g, _) = battery(3);
        let bear = put(&mut g, def_e4b("Test Bear"), P2, ZoneId::Battlefield);
        assert_eq!(asked(&g), Some((P1, "ProposeShortcut")));
        g.state_mut().add_damage(bear, 2);
        let logged = g.events().len();
        // The proposer leaves: the shortcut is asked of no one in the game,
        // so it is dropped; state-based actions are performed (the Bear
        // dies), then the next player receives priority.
        assert!(g.concede(P1));
        assert_eq!(asked(&g), Some((P2, "Priority")));
        assert_eq!(g.state().zone_of(bear), None);
        assert!(
            !g.events()[logged..]
                .iter()
                .any(|e| matches!(e, Event::ShortcutTaken { .. } | Event::LoopDraw))
        );
        checked(&g);
    }

    #[test] // CR 732.2b, CR 800.4a, L13: as the old engine, which skips them
    fn a_responder_who_concedes_is_skipped() {
        let (mut g, battery) = battery(3);
        let left = charges(&g, battery);
        choose(&mut g, "Repeat the loop 10 times");
        assert_eq!(asked(&g), Some((P2, "RespondShortcut")));
        assert!(g.concede(P2));
        assert_eq!(asked(&g), Some((P3, "RespondShortcut")));
        choose(&mut g, "Accept 10 iterations");
        assert!(g.events().contains(&Event::ShortcutTaken {
            proposer: Some(P1),
            iterations: 10,
        }));
        assert_eq!(charges(&g, battery), left - 10);
        checked(&g);
    }

    #[test] // decided 18, CR 732.1b
    fn the_loop_key_ignores_life_and_counter_amounts() {
        let mut g = game(2);
        let battery = put(&mut g, def_e4b("Test Battery"), P1, ZoneId::Battlefield);
        let bare = g.loop_key();
        g.state_mut().add_counters(battery, CounterKind::CHARGE, 3);
        let key = g.loop_key();
        assert_ne!(key, bare, "which kinds of counters it has count");
        let hash = g.state_hash();
        g.state_mut().player_mut(P1).add_life(-7);
        g.state_mut().player_mut(P2).add_mana([0, 0, 0, 0, 1, 2]);
        g.state_mut().add_counters(battery, CounterKind::CHARGE, 5);
        assert_ne!(g.state_hash(), hash);
        assert_eq!(g.loop_key(), key);
        // Another kind of counter, a tapped permanent, another zone.
        let mut other = g.fork();
        other
            .state_mut()
            .add_counters(battery, CounterKind::PLUS_ONE, 1);
        assert_ne!(other.loop_key(), key);
        let mut tapped = g.fork();
        tapped.state_mut().set_tapped(battery, true);
        assert_ne!(tapped.loop_key(), key);
        let mut moved = g.fork();
        moved.move_object(MoveRequest::new(battery, ZoneId::Graveyard(P1)));
        assert_ne!(moved.loop_key(), key);
        // Back in the same arena slot: a new object with a new id
        // generation and timestamp (CR 400.7), but the same loop state.
        let gone = moved.state().zone(ZoneId::Graveyard(P1))[0];
        let back = moved
            .move_object(MoveRequest::new(gone, ZoneId::Battlefield).controller(P1))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(back.index, battery.index);
        assert_ne!(back, battery);
        assert_eq!(moved.loop_key(), bare);
        // Who knows a card is not in the key, as kiln's has no knowledge
        // (kiln loops.rs 141-154): a card in its owner's hand, and the
        // same card back from a public zone, known to everyone (CR 400.2).
        let mut seen = game(2);
        let card = put(&mut seen, def_e4b("Test Battery"), P1, ZoneId::Hand(P1));
        let hidden = seen.fork();
        let shown = seen
            .move_object(MoveRequest::new(card, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let again = seen
            .move_object(MoveRequest::new(shown, ZoneId::Hand(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let identity = |g: &Game, id| g.state().object(id).map(|o| o.knowledge().identity);
        assert_eq!(identity(&hidden, card), Some(PlayerSet::empty().with(P1)));
        assert_eq!(identity(&seen, again), Some(PlayerSet::all(2)));
        assert_ne!(seen.state_hash(), hidden.state_hash());
        assert_eq!(seen.loop_key(), hidden.loop_key());
    }

    #[test] // plan E4c decided 18, CR 614.5
    fn the_loop_key_holds_the_replacements_an_effect_carries() {
        use crate::card::{AbilityRef, AbilitySlot};
        use crate::engine::Task;
        use crate::procs::effect::{EffectCtx, EffectTask};
        use crate::procs::replace::ReplacementRef;
        let g = game(2);
        let source = g.state().zone(ZoneId::Library(P1))[0];
        let ability = AbilityRef {
            card: PLAINS,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let with = |applied: &[ReplacementRef]| {
            let mut ctx = EffectCtx::new(source, P1, ability);
            ctx.applied = applied.iter().copied().collect();
            let mut f = g.fork();
            f.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
            f.loop_key()
        };
        let applied = [ReplacementRef { source, ability }];
        assert_ne!(with(&[]), with(&applied));
        assert_eq!(with(&applied), with(&applied));
    }

    #[test] // Q48, L13
    fn every_shortcut_decision_can_be_asked_again() {
        let (mut g, _) = battery(2);
        // `battery` checked every decision on the way, among them the
        // priorities after the 16th of the step.
        assert!(tracker(&g).0 > LOOP_MIN_DECISIONS);
        let before = tracker(&g);
        checked(&g);
        assert_eq!(tracker(&g), before);
        choose(&mut g, "Repeat the loop 10 times");
        assert_eq!(asked(&g), Some((P2, "RespondShortcut")));
        checked(&g);
        choose(&mut g, "Accept 10 iterations");
        assert_eq!(asked(&g), Some((P1, "Priority")));
        let before = tracker(&g);
        checked(&g);
        assert_eq!(tracker(&g), before);
    }

    #[test] // L11, L13: a priority asked again for a changed game counts again
    fn a_concession_counts_the_priority_again() {
        let mut g = game(3);
        let (decisions, _) = tracker(&g);
        assert_eq!(asked(&g), Some((P1, "Priority")));
        assert!(g.concede(P3));
        assert_eq!(asked(&g), Some((P1, "Priority")));
        assert_eq!(tracker(&g).0, decisions + 1);
    }

    /// `g` at its `n`th grant of priority of this step with the state as it
    /// is: `loop_check` after the counted flag is cleared, as an answer does.
    fn grant(g: &mut Game, holder: PlayerId) -> Option<ShortcutTask> {
        g.state_mut().procedure_mut().loops_mut().ask_again();
        g.loop_check(holder)
    }

    /// Grants of priority up to the point before loops are looked for.
    fn grants_before_the_minimum(g: &mut Game) {
        while tracker(g).0 < LOOP_MIN_DECISIONS - 1 {
            assert!(grant(g, P1).is_none());
        }
        assert_eq!(tracker(g).0, LOOP_MIN_DECISIONS - 1);
    }

    #[test] // CR 732.3, CR 732.4, L13
    fn several_choosers_each_get_a_shortcut_turn() {
        let mut g = game(2);
        grants_before_the_minimum(&mut g);
        // The first point is only remembered.
        assert!(grant(&mut g, P1).is_none());
        // Two players each made a choice since (a fragmented loop): no
        // shortcut is taken, even though life changed in the meantime, so
        // each goes on to take their turn at priority.
        g.state_mut().procedure_mut().loops_mut().answered(P1, true);
        g.state_mut().procedure_mut().loops_mut().answered(P2, true);
        g.state_mut().player_mut(P1).add_life(1);
        assert!(grant(&mut g, P1).is_none());
        // One chooser (the holder) with a change: proposed (CR 732.2a).
        g.state_mut().procedure_mut().loops_mut().answered(P1, true);
        g.state_mut().player_mut(P1).add_life(1);
        let Some(t) = grant(&mut g, P1) else {
            panic!("no shortcut for one chooser");
        };
        assert_eq!(t.kind, ShortcutKind::Proposed(P1));
        // A chooser who is not the holder: not taken either.
        let mut g = game(2);
        grants_before_the_minimum(&mut g);
        assert!(grant(&mut g, P1).is_none());
        g.state_mut().procedure_mut().loops_mut().answered(P2, true);
        g.state_mut().player_mut(P1).add_life(1);
        assert!(grant(&mut g, P1).is_none());
    }

    /// A game with a Battery of P1's, up to the first remembered point of
    /// a loop; one more grant after `change` finds the loop again, with P1
    /// the only chooser.
    fn loop_after(counter: CounterKind, change: u32) -> Option<ShortcutTask> {
        let mut g = game(2);
        let battery = put(&mut g, def_e4b("Test Battery"), P1, ZoneId::Battlefield);
        // Which kinds of counters it has are in the loop key, so it has the
        // kind at both points.
        g.state_mut().add_counters(battery, counter, 1);
        grants_before_the_minimum(&mut g);
        assert!(grant(&mut g, P1).is_none());
        g.state_mut().procedure_mut().loops_mut().answered(P1, true);
        g.state_mut().add_counters(battery, counter, change);
        grant(&mut g, P1)
    }

    #[test] // L13: `(0, false)`
    fn a_loop_that_shrinks_toughness_is_refused() {
        // Counters that make a creature smaller as the loop goes: refused.
        assert!(loop_after(CounterKind::MINUS_ONE, 1).is_none());
        // The same change with another kind of counter is a shortcut.
        let Some(t) = loop_after(CounterKind::CHARGE, 1) else {
            panic!("no shortcut for a charge counter");
        };
        assert_eq!(t.kind, ShortcutKind::Proposed(P1));
        // The limit itself.
        let mut g = game(2);
        let id = put(&mut g, def_e4b("Test Battery"), P1, ZoneId::Battlefield);
        let now = Monotonic::default();
        let delta = |kind, per| LoopDelta {
            counters: vec![(id, kind, per)],
            ..LoopDelta::default()
        };
        assert_eq!(
            g.iteration_limit(&delta(CounterKind::MINUS_ONE, 1), &now),
            (0, false)
        );
        assert_eq!(
            g.iteration_limit(&delta(CounterKind::PLUS_ONE, -1), &now),
            (0, false)
        );
        // Counters taken away, with none left to take, allow none either.
        assert_eq!(
            g.iteration_limit(&delta(CounterKind::CHARGE, -1), &now),
            (0, false)
        );
    }

    #[test] // CR 106.6, decided 7 of plan E4g: the old engine's loops.rs:285-298
    fn a_loop_limit_leaves_restricted_mana_out() {
        use crate::card::{AbilityRef, AbilitySlot, ManaType};
        use crate::ids::DefId;
        use crate::state::RestrictedMana;
        let mut g = game(2);
        // Three {G} in P1's pool, one of them restricted.
        g.state_mut().player_mut(P1).add_mana([0, 0, 0, 0, 3, 0]);
        g.state_mut().player_mut(P1).add_restricted(RestrictedMana {
            mana: ManaType::Green,
            ability: AbilityRef {
                card: DefId(0),
                face: 0,
                slot: AbilitySlot::Printed(0),
            },
            uncounterable: false,
        });
        let now = g.monotonic();
        // A loop that spends {G} each time: only the two plain ones pay.
        let mut pools: SmallVec<[[i64; 6]; 8]> = SmallVec::from_elem([0; 6], 2);
        pools[0][ManaType::Green.index()] = -1;
        let spends = LoopDelta {
            pools,
            ..LoopDelta::default()
        };
        assert_eq!(g.iteration_limit(&spends, &now), (2, false));
        // P1's mark doesn't limit P2's {G}.
        g.state_mut().player_mut(P2).add_mana([0, 0, 0, 0, 3, 0]);
        let now = g.monotonic();
        let mut pools: SmallVec<[[i64; 6]; 8]> = SmallVec::from_elem([0; 6], 2);
        pools[1][ManaType::Green.index()] = -1;
        let theirs = LoopDelta {
            pools,
            ..LoopDelta::default()
        };
        assert_eq!(g.iteration_limit(&theirs, &now), (3, false));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    fn point(key: u64) -> LoopPoint {
        LoopPoint {
            key,
            holder: P1,
            choices: [0; 8],
            at: Monotonic::default(),
        }
    }

    #[test] // L13
    fn a_new_step_resets_the_tracker() {
        use crate::state::Step;
        let mut t = LoopTracker::default();
        assert_eq!(t.count_grant(1, Step::PrecombatMain), Some(1));
        t.answered(P1, false);
        assert_eq!(t.count_grant(1, Step::PrecombatMain), Some(2));
        assert_eq!(t.record(point(1)), None);
        assert_eq!((t.decisions(), t.history_len()), (2, 1));
        // The same step of the same turn goes on counting.
        t.answered(P1, false);
        assert_eq!(t.count_grant(1, Step::PrecombatMain), Some(3));
        // Another step, or another turn, starts over: no count, no points.
        t.answered(P1, false);
        assert_eq!(t.count_grant(1, Step::BeginCombat), Some(1));
        assert_eq!((t.decisions(), t.history_len()), (1, 0));
        assert_eq!(t.record(point(1)), None, "the old point is forgotten");
        t.answered(P1, false);
        assert_eq!(t.count_grant(2, Step::BeginCombat), Some(1));
        assert_eq!((t.decisions(), t.history_len()), (1, 0));
    }

    #[test] // L13
    fn history_keeps_at_most_its_cap() {
        let mut t = LoopTracker::default();
        for key in 0..HISTORY as u64 + 10 {
            assert_eq!(t.record(point(key)), None);
            assert!(t.history_len() <= HISTORY);
        }
        assert_eq!(t.history_len(), HISTORY);
        // The oldest ten are forgotten; the rest are found again.
        assert_eq!(t.record(point(0)), None);
        assert_eq!(t.record(point(11)).map(|p| p.key), Some(11));
        assert_eq!(t.history_len(), HISTORY);
    }
}
