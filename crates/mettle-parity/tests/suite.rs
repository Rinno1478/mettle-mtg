use mettle_parity::cards::{card_sets, card_sets_e3, card_sets_e3b, card_sets_e4a};
use mettle_parity::report::render_json;
use mettle_parity::run::DeckKind;
use mettle_parity::suite::{
    e1, e2, e2_smoke, e3_smoke, e3b_smoke, e4a_smoke, run_suite, select, smoke,
};

#[test]
fn e1_has_the_planned_shape() {
    let c = e1();
    assert_eq!(c.len(), 80);
    assert_eq!(c.iter().map(|c| c.games).sum::<u64>(), 3_740);
    let names: std::collections::BTreeSet<&str> = c.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), 80);
    assert!(
        names.contains("p5-x100-pass950-keep700-concede2")
            && names.contains("p3-t5-pass500-keep850-concede0")
    );
    assert!(
        c.iter()
            .all(|c| c.checks && c.first_game == 0 && c.deck == DeckKind::Lands)
    );
}

#[test]
fn suite_reports_do_not_depend_on_the_thread_count() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let one = render_json(&run_suite(&cards, &smoke(), Some(1)), "smoke");
    let three = render_json(&run_suite(&cards, &smoke(), Some(3)), "smoke");
    assert_eq!(one, three);
}

#[test]
fn select_narrows_to_one_game_and_rejects_unknown_names() {
    let one =
        select(smoke(), Some("p2-s60-pass500-keep500"), Some(1)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((one.len(), one[0].games), (1, 1));
    assert!(select(smoke(), Some("nope"), None).is_err());
    assert!(select(smoke(), None, Some(1)).is_err());
}

#[test]
fn a_selected_game_keeps_its_original_seed() {
    let all = smoke();
    let one =
        select(smoke(), Some("p2-s60-pass500-keep500"), Some(1)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(one[0].spec(0).seed, all[0].spec(1).seed);
}

#[test]
fn e2_has_the_planned_shape() {
    let c = e2();
    assert_eq!(c.len(), 84);
    assert_eq!(c.iter().map(|c| c.games).sum::<u64>(), 3_460);
    let names: std::collections::BTreeSet<&str> = c.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), 84);
    assert!(names.contains("p5-x100-land600-pass700-keep700-concede3-random"));
    assert!(names.contains("p2-c40-land400-concede0-greedy"));
}

#[test]
fn e2_smoke_matches_and_reaches_every_casting_decision() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let r = run_suite(&cards, &e2_smoke(), Some(2));
    assert_eq!(r.unexplained(), 0);
    let tags = r.tags();
    for tag in ["ChooseTarget", "PayMana", "ManaStep"] {
        assert!(tags.contains_key(tag), "{tag}: {tags:?}");
    }
}

#[test]
fn e3_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
    let r = run_suite(&cards, &e3_smoke(), Some(2));
    assert_eq!(r.games.len(), 12);
    let unexplained: Vec<String> = r
        .games
        .iter()
        .filter_map(|g| {
            let d = g.report.divergence.as_ref()?;
            d.explained.is_none().then(|| {
                format!(
                    "{} game {}: {:?} at decision {}: old {} / new {}",
                    g.config, g.index, d.kind, d.decision, d.old, d.new
                )
            })
        })
        .collect();
    assert_eq!(r.unexplained(), 0, "{unexplained:#?}");
    let tags = r.tags();
    for tag in ["ChooseCard", "Optional"] {
        assert!(tags.contains_key(tag), "{tag}: {tags:?}");
    }
}

#[test]
fn e3b_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
    let r = run_suite(&cards, &e3b_smoke(), Some(2));
    assert_eq!(r.games.len(), 120);
    let unexplained: Vec<String> = r
        .games
        .iter()
        .filter_map(|g| {
            let d = g.report.divergence.as_ref()?;
            d.explained.is_none().then(|| {
                format!(
                    "{} game {}: {:?} at decision {}: old {} / new {}",
                    g.config, g.index, d.kind, d.decision, d.old, d.new
                )
            })
        })
        .collect();
    assert_eq!(r.unexplained(), 0, "{unexplained:#?}");
    // Activation and ability resolution are Priority decisions, which the tags
    // do not tell apart; the reports count them.
    let activations: u64 = r.games.iter().map(|g| g.report.activations).sum();
    let resolutions: u64 = r.games.iter().map(|g| g.report.ability_resolutions).sum();
    assert!(activations > 0, "no Activate action was taken");
    assert!(resolutions > 0, "no ability item resolved");
    let tags = r.tags();
    for tag in [
        "ChooseCost",
        "ChooseNumber",
        "ChooseSymbolPay",
        "Optional",
        "ChooseCard",
    ] {
        assert!(tags.contains_key(tag), "{tag}: {tags:?}");
    }
}

#[test]
fn e4a_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let r = run_suite(&cards, &e4a_smoke(), Some(2));
    assert_eq!(r.games.len(), 120);
    let unexplained: Vec<String> = r
        .games
        .iter()
        .filter_map(|g| {
            let d = g.report.divergence.as_ref()?;
            d.explained.is_none().then(|| {
                format!(
                    "{} game {}: {:?} at decision {}: old {} / new {}",
                    g.config, g.index, d.kind, d.decision, d.old, d.new
                )
            })
        })
        .collect();
    assert_eq!(r.unexplained(), 0, "{unexplained:#?}");
    // Declared attackers and blocks are answers to DeclareAttacker and
    // DeclareBlocker; the tags count the decisions, the reports the answers.
    // AssignDamage and LegendRule are pinned by Task 8's tests, not required here.
    let attackers: u64 = r.games.iter().map(|g| g.report.attackers_declared).sum();
    let blocks: u64 = r.games.iter().map(|g| g.report.blocks_declared).sum();
    assert!(attackers > 0, "no attacker was declared");
    assert!(blocks > 0, "no block was declared");
    let tags = r.tags();
    for tag in ["DeclareAttacker", "DeclareBlocker"] {
        assert!(tags.contains_key(tag), "{tag}: {tags:?}");
    }
}
