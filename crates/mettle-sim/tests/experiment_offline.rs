//! The experiment pipeline on the synthetic fixture card DB, so it runs in CI
//! without the real card data: thread count must not change results, a resumed
//! run must equal a run done in one go, and goldfish mode must complete.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;

use mettle_cards::CoverageLevel;
use mettle_data::{BuildInput, CardDb, build};
use mettle_protocol::{GameRecord, Outcome, RunStatus};
use mettle_sim::experiment::{self, Experiment, Progress, RunOptions};
use mettle_sim::library::Library;

/// Commander and basic land of each pod deck (ID a, b, c, d). The commanders
/// are legendary creatures the parser supports; `fixture_cards_are_supported`
/// checks that, so a fixture change shows up there first.
const DECKS: [(&str, &str, &str); 4] = [
    ("a", "Sela of the Reeds", "Grovefield"),
    ("b", "Orrin the Bold", "Emberfield"),
    ("c", "Vexa, Tide Scholar", "Wavefield"),
    ("d", "The Ninth Traveler", "Emberfield"),
];

/// Goldfish opponents play `Island`, which the fixture lacks (its basics are
/// `Wavefield` and friends), so the DB is the fixture plus one Island, written
/// to a scratch file. The fixture file itself stays untouched.
const ISLAND: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f001","name":"Island","layout":"normal","mana_cost":"","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","colors":[],"color_identity":["U"],"keywords":[],"produced_mana":["U"],"legalities":{"commander":"legal"},"games":["paper"],"set_type":"core"}"#;

fn fixture() -> &'static (CardDb, Library) {
    static FIXTURE: OnceLock<(CardDb, Library)> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let mini =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cards-mini.jsonl");
        let mut text = std::fs::read_to_string(&mini).unwrap_or_else(|e| panic!("{e}"));
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text += ISLAND;
        text.push('\n');
        let path =
            std::env::temp_dir().join(format!("mettle-offline-{}-cards.jsonl", std::process::id()));
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));
        let input = BuildInput {
            oracle_cards: &path,
            rulings: None,
            source: "fixture/cards-mini".into(),
            source_date: "2026-10-20".into(),
        };
        let built = build(&input);
        let _ = std::fs::remove_file(&path);
        let db = built.unwrap_or_else(|e| panic!("{e}")).0;
        let lib = Library::build(&db, &[], &BTreeSet::new());
        (db, lib)
    })
}

/// A 100-card deck: the commander and 99 basics.
fn deck_text(commander: &str, basic: &str) -> String {
    format!("Commander\n1 {commander}\nDeck\n99 {basic}\n")
}

fn indented(text: &str) -> String {
    text.lines().map(|l| format!("        {l}\n")).collect()
}

fn pod_spec() -> String {
    let mut s =
        String::from("spec: mettle-spec/1\nname: offline-pod\ngames: 12\nseed: 11\ndecks:\n");
    for (id, commander, basic) in DECKS {
        s += &format!(
            "  - id: {id}\n    source:\n      text: |\n{}",
            indented(&deck_text(commander, basic))
        );
    }
    s += "policies:\n  default: { kind: greedy }\n\
          limits: { max_turns: 60, coverage: allow }\n\
          metrics: { timing: false, per_card: { enabled: true }, decision_stats: true }\n";
    s
}

fn goldfish_spec() -> String {
    let (id, commander, basic) = DECKS[0];
    format!(
        "spec: mettle-spec/1\nname: offline-goldfish\nmode: goldfish\ngames: 4\nseed: 11\n\
         decks:\n  - id: {id}\n    source:\n      text: |\n{}\
         policies: {{ default: {{ kind: greedy }} }}\n\
         goldfish: {{ opponents: 3 }}\n\
         limits: {{ max_turns: 60, coverage: allow }}\n",
        indented(&deck_text(commander, basic))
    )
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mettle-offline-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Runs (or resumes) `spec` in `dir`, then writes the report.
fn play(spec: &str, dir: &Path, threads: usize) -> Vec<GameRecord> {
    let (db, lib) = fixture();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let exp = Experiment::from_text(spec, &root, db, lib).unwrap_or_else(|e| panic!("{e}"));
    let cancel = AtomicBool::new(false);
    let progress = |_: Progress| {};
    let m = experiment::run(
        &exp,
        dir,
        RunOptions {
            threads: Some(threads),
            cancel: &cancel,
            on_progress: &progress,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(m.status, RunStatus::Complete);
    assert_eq!(m.games_done, m.games_total);
    experiment::write_report(dir).unwrap_or_else(|e| panic!("{e}"));
    experiment::read_records(dir).unwrap_or_else(|e| panic!("{e}"))
}

fn run_pod(dir: &Path, threads: usize) -> Vec<GameRecord> {
    play(&pod_spec(), dir, threads)
}

fn run_goldfish(dir: &Path, threads: usize) -> Vec<GameRecord> {
    play(&goldfish_spec(), dir, threads)
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn keep_first_lines(path: &Path, n: usize) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{e}"));
    let kept: String = text.lines().take(n).map(|l| format!("{l}\n")).collect();
    std::fs::write(path, kept).unwrap_or_else(|e| panic!("{e}"));
}

fn cleanup(dirs: &[&Path]) {
    for d in dirs {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn fixture_cards_are_supported() {
    let (db, lib) = fixture();
    for (_, commander, basic) in DECKS {
        for name in [commander, basic] {
            let rec = db
                .cards()
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("{name} is not in the fixture"));
            assert_ne!(
                lib.coverage(rec.oracle_id).level(),
                CoverageLevel::Unsupported,
                "{name} is unsupported: {:?}",
                lib.coverage(rec.oracle_id)
            );
        }
    }
}

#[test]
fn offline_pod_is_byte_identical_across_thread_counts() {
    let (a, b) = (scratch("threads-1"), scratch("threads-3"));
    let records = run_pod(&a, 1);
    run_pod(&b, 3);
    assert_eq!(records.len(), 12);
    // Not a degenerate pin: every game made real decisions, so equal bytes mean something.
    let least = records.iter().map(|r| r.decisions).min().unwrap_or(0);
    assert!(least > 500, "a pod game has only {least} decisions");
    assert_eq!(read(&a, "games.jsonl"), read(&b, "games.jsonl"));
    assert_eq!(read(&a, "report.json"), read(&b, "report.json"));
    cleanup(&[&a, &b]);
}

#[test]
fn offline_pod_resume_reproduces_the_full_run() {
    let (full, cut) = (scratch("full"), scratch("cut"));
    run_pod(&full, 2);
    run_pod(&cut, 2);
    keep_first_lines(&cut.join("games.jsonl"), 5);
    let resumed = run_pod(&cut, 2);
    assert_eq!(resumed.len(), 12);
    assert_eq!(read(&full, "games.jsonl"), read(&cut, "games.jsonl"));
    assert_eq!(read(&full, "report.json"), read(&cut, "report.json"));
    cleanup(&[&full, &cut]);
}

#[test]
fn offline_goldfish_completes() {
    let dir = scratch("goldfish");
    let records = run_goldfish(&dir, 2);
    assert_eq!(records.len(), 4);
    assert!(
        records
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Win | Outcome::Lost | Outcome::Capped))
    );
    cleanup(&[&dir]);
}
