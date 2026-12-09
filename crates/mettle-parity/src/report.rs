//! Renders a [`SuiteReport`] as text for people or JSON for programs. Neither
//! carries a time, so a report is the same whatever the thread count.

use std::fmt::Write;

use serde_json::{Value, json};

use crate::run::{Divergence, Input};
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
        })
        .collect::<Vec<_>>()
        .join(" ")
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
