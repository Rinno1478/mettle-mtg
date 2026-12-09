//! One game in lockstep. The old engine and kiln-core get the same seed, decks
//! and inputs; before every decision their pending decisions are compared,
//! and at each new turn and at the end their public states. The first
//! difference stops the game and is reported with what reproduces it.

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};

use kiln_policy::{Policy, RandomPolicy};
use kiln_types::PlayerId;
use serde::Serialize;

use crate::cards::CardSets;
use crate::decks::{land_deck, policy_seed};
use crate::known::explain;
use crate::snapshot::{DecisionSnapshot, EndSnapshot, PublicSummary};

/// How many of each engine's last events a divergence carries.
const LAST_EVENTS: usize = 12;

/// One comparison game: the seats, the generated decks' size, the rules
/// constants, the old harness's random AI (F1) and the game's seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameSpec {
    pub players: usize,
    pub deck_size: usize,
    pub starting_life: i64,
    pub max_turns: u32,
    pub pass_permille: u64,
    pub keep_permille: u64,
    pub seed: u64,
}

/// An answer given to both engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Input {
    /// The option with this index of the pending decision.
    Choose(u32),
}

/// What was found to differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DivergenceKind {
    /// Exactly one engine refused the setup.
    Setup,
    /// The pending decisions differ, or an engine refused an input.
    Decision,
    /// The public states differ.
    Summary,
    /// The results or the eliminations differ.
    Ending,
    /// An engine broke one of its own invariants.
    Invariant,
    /// An engine panicked.
    Panic,
}

/// The first difference in a game: where (`decision` inputs applied, the old
/// engine's turn), what each engine showed, both public states and last
/// events at that point, and the known difference that explains it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Divergence {
    pub kind: DivergenceKind,
    pub decision: u64,
    pub turn: u32,
    pub old: String,
    pub new: String,
    pub old_summary: Option<PublicSummary>,
    pub new_summary: Option<PublicSummary>,
    pub old_events: Vec<String>,
    pub new_events: Vec<String>,
    pub explained: Option<&'static str>,
}

/// One game's outcome. `seed`, `decks` and `inputs` replay it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameReport {
    pub seed: u64,
    pub decks: Vec<Vec<String>>,
    pub inputs: Vec<Input>,
    pub decisions: u64,
    pub turns: u32,
    pub tags: BTreeMap<String, u64>,
    pub end: Option<EndSnapshot>,
    pub divergence: Option<Divergence>,
}

/// Plays one game in both engines. Inputs come from `script` while it lasts
/// (no AI stream is drawn for them), then from each seat's random AI on the
/// old engine's view; a decision with one option is answered 0 without
/// asking (F1). A panic in either engine is a [`DivergenceKind::Panic`].
pub fn run_game(cards: &CardSets, spec: &GameSpec, script: &[Input]) -> GameReport {
    let decks: Vec<Vec<u32>> = (0..spec.players)
        .map(|seat| land_deck(spec.seed, seat, spec.deck_size))
        .collect();
    let mut report = GameReport {
        seed: spec.seed,
        decks: decks
            .iter()
            .map(|d| d.iter().map(|i| old_card_name(cards, *i)).collect())
            .collect(),
        inputs: Vec::new(),
        decisions: 0,
        turns: 0,
        tags: BTreeMap::new(),
        end: None,
        divergence: None,
    };
    let mut games: Option<(kiln_engine::Game, kiln_core::Game)> = None;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        lockstep(cards, spec, script, &decks, &mut report, &mut games)
    }));
    let (old, new) = match &games {
        Some((o, n)) => (Some(o), Some(n)),
        None => (None, None),
    };
    report.turns = old.map_or(0, |g| g.turn().number);
    report.divergence = match outcome {
        Ok(d) => d,
        Err(payload) => {
            let message = format!("panic: {}", panic_message(payload.as_ref()));
            let decision = report.decisions;
            // A game that panicked may be half-changed: read it under a guard too.
            let d = catch_unwind(AssertUnwindSafe(|| {
                diverge(
                    DivergenceKind::Panic,
                    decision,
                    old,
                    new,
                    message.clone(),
                    message.clone(),
                )
            }));
            Some(d.unwrap_or_else(|_| {
                diverge(
                    DivergenceKind::Panic,
                    decision,
                    None,
                    None,
                    message.clone(),
                    message,
                )
            }))
        }
    };
    report
}

/// The loop of [`run_game`]; leaves the games in `games` for the panic report.
fn lockstep(
    cards: &CardSets,
    spec: &GameSpec,
    script: &[Input],
    decks: &[Vec<u32>],
    report: &mut GameReport,
    games: &mut Option<(kiln_engine::Game, kiln_core::Game)>,
) -> Option<Divergence> {
    let old = kiln_engine::Game::new(
        cards.old.clone(),
        &kiln_engine::GameSetup {
            rules: kiln_engine::GameRules {
                starting_life: spec.starting_life,
                starting_hand_size: 7,
                max_hand_size: 7,
                turn_limit: Some(spec.max_turns),
                log_events: true,
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| kiln_engine::DefId(*i)).collect())
                .collect(),
            seed: spec.seed,
            first_player: None,
            commanders: Vec::new(),
        },
    );
    let new = kiln_core::Game::new(
        cards.new.clone(),
        &kiln_core::GameSetup {
            rules: kiln_core::GameRules {
                starting_life: spec.starting_life,
                starting_hand_size: 7,
                max_hand_size: 7,
            },
            options: kiln_core::GameOptions {
                log_events: true,
                limits: kiln_core::GameLimits {
                    max_turns: Some(spec.max_turns),
                    ..kiln_core::GameLimits::default()
                },
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| kiln_core::DefId(*i)).collect())
                .collect(),
            seed: spec.seed,
            first_player: None,
        },
    );
    let (old, new) = match (old, new) {
        (Ok(o), Ok(n)) => games.insert((o, n)),
        (Err(_), Err(_)) => return None,
        (o, n) => {
            return Some(diverge(
                DivergenceKind::Setup,
                0,
                o.as_ref().ok(),
                n.as_ref().ok(),
                setup_text(&o),
                setup_text(&n),
            ));
        }
    };

    let mut policies: Vec<RandomPolicy> = (0..spec.players)
        .map(|s| {
            let mut p = RandomPolicy::new(spec.pass_permille);
            p.keep_permille = spec.keep_permille;
            p.begin_game(seat(s), policy_seed(spec.seed, s));
            p
        })
        .collect();
    let mut script = script.iter().copied();
    let mut compared_turn = None;
    loop {
        let (o, n) = (DecisionSnapshot::of_old(old), DecisionSnapshot::of_new(new));
        if o != n {
            return Some(diverge(
                DivergenceKind::Decision,
                report.decisions,
                Some(&*old),
                Some(&*new),
                describe(o.as_ref()),
                describe(n.as_ref()),
            ));
        }
        let Some(decision) = o else { break };
        let turn = old.turn().number;
        if compared_turn != Some(turn) {
            compared_turn = Some(turn);
            if let Some(d) = compare_summaries(report.decisions, old, new) {
                return Some(d);
            }
        }

        let input = script
            .next()
            .unwrap_or_else(|| Input::Choose(ai_choice(old, &mut policies)));
        report.inputs.push(input);
        let (ro, rn) = match input {
            Input::Choose(option) => (old.apply_option(option), new.apply_option(option)),
        };
        if ro.is_err() || rn.is_err() {
            return Some(diverge(
                DivergenceKind::Decision,
                report.decisions,
                Some(&*old),
                Some(&*new),
                format!("{input:?}: {ro:?}"),
                format!("{input:?}: {rn:?}"),
            ));
        }
        *report.tags.entry(decision.tag).or_default() += 1;
        report.decisions += 1;
    }

    let end = EndSnapshot::of_old(old);
    report.end = Some(end.clone());
    if let Some(d) = compare_summaries(report.decisions, old, new) {
        return Some(d);
    }
    let new_end = EndSnapshot::of_new(new);
    (end != new_end).then(|| {
        diverge(
            DivergenceKind::Ending,
            report.decisions,
            Some(&*old),
            Some(&*new),
            format!("{end:?}"),
            format!("{new_end:?}"),
        )
    })
}

/// The seat's AI answers the old engine's pending decision on the decider's
/// view; one option is answered 0 without asking (`kiln_sim::runner`, F1).
fn ai_choice(old: &kiln_engine::Game, policies: &mut [RandomPolicy]) -> u32 {
    let Some(d) = old.pending() else { return 0 };
    if d.option_count() == 1 {
        return 0;
    }
    let decider = old.decider().unwrap_or(d.player);
    policies
        .get_mut(usize::from(decider.0))
        .map_or(0, |p| p.decide(&old.view(decider), d))
}

/// A [`DivergenceKind::Summary`] divergence naming the first differing part,
/// if the public states differ.
fn compare_summaries(
    decision: u64,
    old: &kiln_engine::Game,
    new: &kiln_core::Game,
) -> Option<Divergence> {
    let (o, n) = (PublicSummary::of_old(old), PublicSummary::of_new(new));
    let (a, b) = first_difference(&o, &n)?;
    Some(diverge(
        DivergenceKind::Summary,
        decision,
        Some(old),
        Some(new),
        a,
        b,
    ))
}

/// The first part of two summaries that differs, as `part: value` for each.
fn first_difference(o: &PublicSummary, n: &PublicSummary) -> Option<(String, String)> {
    fn part<T: Debug>(name: &str, a: &T, b: &T) -> (String, String, String) {
        (name.to_owned(), format!("{a:?}"), format!("{b:?}"))
    }
    let mut parts = vec![
        part("turn", &o.turn, &n.turn),
        part("active", &o.active, &n.active),
        part("step", &o.step, &n.step),
        part("players", &o.players.len(), &n.players.len()),
    ];
    for (i, (a, b)) in o.players.iter().zip(&n.players).enumerate() {
        parts.push(part(&format!("players[{i}]"), a, b));
    }
    parts.push(part("battlefield", &o.battlefield, &n.battlefield));
    parts.push(part("exile", &o.exile, &n.exile));
    parts.push(part("stack", &o.stack, &n.stack));
    parts
        .into_iter()
        .find(|(_, a, b)| a != b)
        .map(|(name, a, b)| (format!("{name}: {a}"), format!("{name}: {b}")))
}

fn diverge(
    kind: DivergenceKind,
    decision: u64,
    old: Option<&kiln_engine::Game>,
    new: Option<&kiln_core::Game>,
    old_text: String,
    new_text: String,
) -> Divergence {
    let mut d = Divergence {
        kind,
        decision,
        turn: old
            .map(|g| g.turn().number)
            .or_else(|| new.map(|g| g.state().turn().number()))
            .unwrap_or(0),
        old: old_text,
        new: new_text,
        old_summary: old.map(PublicSummary::of_old),
        new_summary: new.map(PublicSummary::of_new),
        old_events: old.map(|g| last_events(g.events())).unwrap_or_default(),
        new_events: new.map(|g| last_events(g.events())).unwrap_or_default(),
        explained: None,
    };
    d.explained = explain(&d);
    d
}

fn last_events<E: Debug>(events: &[E]) -> Vec<String> {
    events[events.len().saturating_sub(LAST_EVENTS)..]
        .iter()
        .map(|e| format!("{e:?}"))
        .collect()
}

fn describe(d: Option<&DecisionSnapshot>) -> String {
    match d {
        None => "no decision".to_owned(),
        Some(d) => format!(
            "{} for {} by {} (CR {}): {}",
            d.tag,
            PlayerId(d.player),
            PlayerId(d.decider),
            d.cr,
            d.labels.join(" | ")
        ),
    }
}

fn setup_text<T, E: Debug>(r: &Result<T, E>) -> String {
    match r {
        Ok(_) => "set up".to_owned(),
        Err(e) => format!("{e:?}"),
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_owned())
}

fn old_card_name(cards: &CardSets, i: u32) -> String {
    if (i as usize) < cards.old.len() {
        cards.old.get(kiln_engine::DefId(i)).name.clone()
    } else {
        format!("DefId({i})")
    }
}

fn seat(s: usize) -> PlayerId {
    PlayerId(u8::try_from(s).unwrap_or(u8::MAX))
}
