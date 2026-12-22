//! Renders a [`SuiteReport`] as text for people or JSON for programs. Neither
//! carries a time, so a report is the same whatever the thread count.

use std::fmt::Write;

use mettle_types::PlayerId;
use serde_json::{Value, json};

use crate::known::KNOWN;
use crate::run::{Divergence, Input};
use crate::snapshot::{PublicSummary, TargetRef};
use crate::suite::{GameEntry, SuiteReport};

/// One configuration's line: games, decisions, matches, explained and
/// unexplained divergences, in order of first appearance.
fn per_config(report: &SuiteReport) -> Vec<(String, [u64; 5])> {
    let mut rows: Vec<(String, [u64; 5])> = Vec::new();
    for g in &report.games {
        if rows.last().is_none_or(|(name, _)| *name != g.config) {
            rows.push((g.config.clone(), [0; 5]));
        }
        let Some((_, r)) = rows.last_mut() else {
            continue;
        };
        r[0] += 1;
        r[1] += g.report.decisions;
        match &g.report.divergence {
            None => r[2] += 1,
            Some(d) if d.explained.is_some() => r[3] += 1,
            Some(_) => r[4] += 1,
        }
    }
    rows
}

/// The games that diverged, unexplained first, each group in suite order.
fn divergent(report: &SuiteReport) -> Vec<(&GameEntry, &Divergence)> {
    let mut out: Vec<_> = report
        .games
        .iter()
        .filter_map(|g| g.report.divergence.as_ref().map(|d| (g, d)))
        .collect();
    out.sort_by_key(|(_, d)| d.explained.is_some());
    out
}

fn inputs(g: &GameEntry) -> String {
    g.report
        .inputs
        .iter()
        .map(|i| match i {
            Input::Choose(n) => n.to_string(),
            Input::Concede => "c".to_owned(),
            Input::ConcedeSeat(p) => format!("c{}", u16::from(*p) + 1),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A stack, bottom first: each item's name, controller and targets, an
/// object target by name and place (`Test Bolt (P1) -> Test Wall [Battlefield 2]`);
/// an ability with its index, a triggered one marked so.
fn stack_text(summary: Option<&PublicSummary>) -> String {
    let Some(summary) = summary else {
        return "(no game)".to_owned();
    };
    if summary.stack.is_empty() {
        return "(empty)".to_owned();
    }
    summary
        .stack
        .iter()
        .map(|item| {
            let mut s = format!("{} ({})", item.name, PlayerId(item.controller));
            let targets: Vec<String> = item
                .targets
                .iter()
                .map(|t| match t {
                    TargetRef::Player(p) => PlayerId(*p).to_string(),
                    TargetRef::Object(o) => format!("{} [{} {}]", o.name, o.zone, o.index),
                })
                .collect();
            if let Some(i) = item.ability {
                let kind = if item.triggered { "triggered " } else { "" };
                let _ = write!(s, " [{kind}ability {i}]");
            }
            if !targets.is_empty() {
                let _ = write!(s, " -> {}", targets.join(", "));
            }
            s
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Every known difference, in [`KNOWN`]'s order, with its rule, what it is
/// and how many games it explains (`  KD-1 (CR 800.4k): …: 3`).
fn known_text(report: &SuiteReport) -> String {
    KNOWN.iter().fold(String::new(), |mut s, k| {
        let games = report
            .games
            .iter()
            .filter(|g| {
                g.report
                    .divergence
                    .as_ref()
                    .is_some_and(|d| d.explained == Some(k.id))
            })
            .count();
        let _ = writeln!(s, "  {} (CR {}): {}: {games}", k.id, k.cr, k.summary);
        s
    })
}

fn counts(map: &std::collections::BTreeMap<String, u64>) -> String {
    if map.is_empty() {
        return "  (none)\n".to_owned();
    }
    map.iter().fold(String::new(), |mut s, (k, n)| {
        let _ = writeln!(s, "  {k}: {n}");
        s
    })
}

/// The report as text, with at most `show` divergences in full.
pub fn render_text(report: &SuiteReport, suite: &str, show: usize) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "suite {suite}: {} games", report.games.len());
    let _ = writeln!(
        s,
        "{:<44} {:>6} {:>10} {:>6} {:>9} {:>11}",
        "configuration", "games", "decisions", "match", "explained", "unexplained"
    );
    for (name, r) in per_config(report) {
        let _ = writeln!(
            s,
            "{name:<44} {:>6} {:>10} {:>6} {:>9} {:>11}",
            r[0], r[1], r[2], r[3], r[4]
        );
    }
    let _ = writeln!(
        s,
        "total: {} games, {} decisions, {} explained, {} unexplained",
        report.games.len(),
        report.decisions(),
        report.explained(),
        report.unexplained()
    );
    let _ = write!(s, "explained by known difference:\n{}", known_text(report));
    let _ = write!(s, "decisions by kind:\n{}", counts(&report.tags()));
    let _ = write!(s, "results:\n{}", counts(&report.results()));
    let _ = write!(
        s,
        "eliminations by reason:\n{}",
        counts(&report.eliminations())
    );
    let all = divergent(report);
    for (g, d) in all.iter().take(show) {
        let _ = writeln!(s);
        let _ = writeln!(
            s,
            "divergence ({}): config {}, game {}, seed {:#018x}",
            d.explained
                .map_or("UNEXPLAINED".to_owned(), |id| format!("explained by {id}")),
            g.config,
            g.index,
            g.report.seed
        );
        let _ = writeln!(
            s,
            "  kind {:?}, decision {}, turn {} ({})",
            d.kind, d.decision, d.turn, d.step
        );
        let _ = writeln!(s, "  old: {}", d.old);
        let _ = writeln!(s, "  new: {}", d.new);
        let has_stack = |x: &Option<PublicSummary>| x.as_ref().is_some_and(|x| !x.stack.is_empty());
        if has_stack(&d.old_summary) || has_stack(&d.new_summary) {
            let _ = writeln!(s, "  old stack: {}", stack_text(d.old_summary.as_ref()));
            let _ = writeln!(s, "  new stack: {}", stack_text(d.new_summary.as_ref()));
        }
        let _ = writeln!(s, "  inputs: {}", inputs(g));
        for (i, deck) in g.report.decks.iter().enumerate() {
            let _ = writeln!(s, "  deck {i}: {}", deck.join(", "));
        }
        let _ = writeln!(s, "  old events: {}", d.old_events.join(" | "));
        let _ = writeln!(s, "  new events: {}", d.new_events.join(" | "));
        let _ = writeln!(
            s,
            "  reproduce: mettle dev parity --suite {suite} --only {} --game {}",
            g.config, g.index
        );
    }
    if all.len() > show {
        let _ = writeln!(s, "\n({} more divergences not shown)", all.len() - show);
    }
    s
}

/// The report as JSON: per-configuration counts, totals and every divergence.
pub fn render_json(report: &SuiteReport, suite: &str) -> Value {
    let configs: Vec<Value> = per_config(report)
        .into_iter()
        .map(|(name, r)| {
            json!({
                "config": name, "games": r[0], "decisions": r[1],
                "matched": r[2], "explained": r[3], "unexplained": r[4],
            })
        })
        .collect();
    let divergences: Vec<Value> = divergent(report)
        .into_iter()
        .map(|(g, d)| {
            json!({
                "config": g.config, "game": g.index, "seed": g.report.seed,
                "inputs": g.report.inputs, "decks": g.report.decks, "divergence": d,
            })
        })
        .collect();
    json!({
        "suite": suite,
        "games": report.games.len(),
        "decisions": report.decisions(),
        "explained": report.explained(),
        "unexplained": report.unexplained(),
        "configs": configs,
        "decisions_by_kind": report.tags(),
        "results": report.results(),
        "eliminations": report.eliminations(),
        "divergences": divergences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{ObjRef, StackSummary};

    #[test]
    fn a_stack_shows_items_bottom_first_with_their_targets() {
        let mut summary = PublicSummary {
            turn: 3,
            active: 0,
            step: "PrecombatMain".to_owned(),
            players: Vec::new(),
            battlefield: Vec::new(),
            exile: Vec::new(),
            stack: Vec::new(),
        };
        assert_eq!(stack_text(None), "(no game)");
        assert_eq!(stack_text(Some(&summary)), "(empty)");
        summary.stack = vec![
            StackSummary {
                name: "Test Murder".to_owned(),
                controller: 1,
                targets: vec![TargetRef::Object(ObjRef {
                    name: "Test Wall".to_owned(),
                    zone: "Battlefield".to_owned(),
                    index: 2,
                })],
                ability: None,
                triggered: false,
                modes: Vec::new(),
            },
            StackSummary {
                name: "Test Bolt".to_owned(),
                controller: 0,
                targets: vec![TargetRef::Player(1)],
                ability: None,
                triggered: false,
                modes: Vec::new(),
            },
            StackSummary {
                name: "Test Insight".to_owned(),
                controller: 0,
                targets: Vec::new(),
                ability: Some(0),
                triggered: false,
                modes: Vec::new(),
            },
            StackSummary {
                name: "Test Herald".to_owned(),
                controller: 1,
                targets: vec![TargetRef::Player(0)],
                ability: Some(0),
                triggered: true,
                modes: Vec::new(),
            },
        ];
        assert_eq!(
            stack_text(Some(&summary)),
            "Test Murder (P2) -> Test Wall [Battlefield 2] | Test Bolt (P1) -> P2 | Test Insight (P1) [ability 0] | Test Herald (P2) [triggered ability 0] -> P1"
        );
    }

    #[test]
    fn the_text_lists_every_known_difference_with_the_games_it_explains() {
        use crate::run::{DivergenceKind, GameReport};
        let game = |index: u64, explained: Option<Option<&'static str>>| GameEntry {
            config: "c".to_owned(),
            index,
            report: GameReport {
                seed: index,
                decks: Vec::new(),
                inputs: Vec::new(),
                decisions: 1,
                turns: 1,
                tags: std::collections::BTreeMap::new(),
                activations: 0,
                ability_resolutions: 0,
                attackers_declared: 0,
                blocks_declared: 0,
                end: None,
                divergence: explained.map(|explained| Divergence {
                    kind: DivergenceKind::Decision,
                    decision: 1,
                    turn: 1,
                    step: "Upkeep".to_owned(),
                    old: String::new(),
                    new: String::new(),
                    old_summary: None,
                    new_summary: None,
                    old_events: Vec::new(),
                    new_events: Vec::new(),
                    explained,
                    last_input: None,
                    previous: None,
                    previous_summary: None,
                    old_decision: None,
                    new_decision: None,
                    new_unpaired_first_strikers: 0,
                    new_declared_attackers: false,
                    new_next_defender: None,
                }),
            },
        };
        let report = SuiteReport {
            games: vec![
                game(0, Some(Some("KD-1"))),
                game(1, None),
                game(2, Some(Some("KD-4"))),
                game(3, Some(None)),
                game(4, Some(Some("KD-1"))),
            ],
        };
        let text = render_text(&report, "t", 0);
        let lines: Vec<&str> = text.lines().collect();
        let at = lines
            .iter()
            .position(|l| *l == "explained by known difference:")
            .unwrap_or_else(|| panic!("no list of known differences in\n{text}"));
        let listed: Vec<(&str, &str)> = lines[at + 1..at + 5]
            .iter()
            .map(|l| {
                let (what, count) = l.rsplit_once(": ").unwrap_or((l, ""));
                (what.split(':').next().unwrap_or(what), count)
            })
            .collect();
        assert_eq!(
            listed,
            vec![
                ("  KD-1 (CR 800.4k)", "2"),
                ("  KD-2 (CR 733.1)", "0"),
                ("  KD-3 (CR 601.2h, 118.12a)", "0"),
                ("  KD-4 (CR 608.2c)", "1"),
            ]
        );
    }
}
