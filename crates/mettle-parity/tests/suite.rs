use mettle_parity::cards::{
    CardSets, card_sets, card_sets_e3, card_sets_e3b, card_sets_e4a, card_sets_e4b, card_sets_e4c,
    card_sets_e4d, card_sets_e4e, card_sets_e4f, card_sets_e4g, card_sets_e4h,
};
use mettle_parity::report::render_json;
use mettle_parity::run::{DeckKind, GameReport};
use mettle_parity::snapshot::EndSnapshot;
use mettle_parity::suite::{
    Config, SuiteReport, e1, e2, e2_smoke, e3_smoke, e3b_smoke, e4a_smoke, e4b_smoke, e4c_smoke,
    e4d_smoke, e4e_smoke, e4f_smoke, e4g_smoke, e4h_smoke, run_suite, select, smoke,
};

/// Runs a smoke set on two threads and checks that it played `games` games
/// and that no divergence is unexplained; the panic message lists the
/// unexplained ones (plan E4b, decided 20).
fn run_smoke(cards: &CardSets, configs: &[Config], games: usize) -> SuiteReport {
    let r = run_suite(cards, configs, Some(2));
    assert_eq!(r.games.len(), games);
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
    r
}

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
    let r = run_smoke(&cards, &e3_smoke(), 12);
    let tags = r.tags();
    for tag in ["ChooseCard", "Optional"] {
        assert!(tags.contains_key(tag), "{tag}: {tags:?}");
    }
}

#[test]
fn e3b_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e3b_smoke(), 120);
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
    let r = run_smoke(&cards, &e4a_smoke(), 120);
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

#[test] // plan E4b, Task 10
fn e4b_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e4b_smoke(), 120);
    // Putting a trigger on the stack is no decision of its own when its
    // controller has one pending trigger and it has no target (CR 603.3b);
    // the reports count the triggered items that join the stack.
    let stacked: u64 = r.games.iter().map(|g| g.report.triggers_stacked).sum();
    assert!(stacked > 0, "no triggered ability was put on the stack");
    // Exactly one game reaches the decision cap: Test Mirror's chain in
    // p4-c40-land400-concede0-greedy game 2, whose stack grows without end
    // in both engines (CR 104.4b; plan E4b, execution notes). A new runaway
    // game must not hide behind the cap.
    let capped: Vec<(&str, u64)> = r
        .games
        .iter()
        .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
        .map(|g| (g.config.as_str(), g.index))
        .collect();
    assert_eq!(capped, vec![("p4-c40-land400-concede0-greedy", 2)]);
    assert_eq!(r.capped(), 1);
}

#[test] // plan E4c, Task 9
fn e4c_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4c().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e4c_smoke(), 120);
    // Entering tapped logs no `Tapped` event (M4), and a permanent's own
    // "instead" or a draw replacement logs `Replaced` (CR 614.6); the
    // reports count both from mettle-core's log.
    let entered_tapped: u64 = r.games.iter().map(|g| g.report.entered_tapped).sum();
    let replaced: u64 = r.games.iter().map(|g| g.report.replaced).sum();
    assert!(
        entered_tapped > 0,
        "no permanent entered the battlefield tapped"
    );
    assert!(replaced > 0, "no replacement effect replaced an event");
    // No game reaches the decision cap, as measured (plan E4c, Task 9): a
    // new runaway game must not hide behind the cap.
    let capped: Vec<(&str, u64)> = r
        .games
        .iter()
        .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
        .map(|g| (g.config.as_str(), g.index))
        .collect();
    assert_eq!(capped, Vec::<(&str, u64)>::new());
    assert_eq!(r.capped(), 0);
}

#[test] // plan E4d, Task 9
fn e4d_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e4d_smoke(), 120);
    // Attaching logs `Attached` (CR 303.4, 301.5) and a copy logs
    // `CopyCreated` or a Copy token's `TokenCreated` (CR 707.10, 707.2);
    // the reports count both from mettle-core's log.
    let attached: u64 = r.games.iter().map(|g| g.report.attached).sum();
    let copies: u64 = r.games.iter().map(|g| g.report.copies).sum();
    assert!(attached > 0, "nothing was attached");
    assert!(copies > 0, "nothing was copied");
    let capped: Vec<(&str, u64)> = r
        .games
        .iter()
        .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
        .map(|g| (g.config.as_str(), g.index))
        .collect();
    assert_eq!(capped, Vec::<(&str, u64)>::new());
    assert_eq!(r.capped(), 0);
}

#[test] // plan E4e, Task 10
fn e4e_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e4e_smoke(), 120);
    // Phasing logs `PhasedOut` (CR 702.26), a copy of a card `CopyCreated`
    // (CR 707.12), entering as a copy asks what to copy (CR 707.5), a
    // controlled search is answered by another seat (CR 723.5) and Test
    // Sentinel's trigger is logged (CR 603.2). The counts are as measured.
    let sum = |f: fn(&GameReport) -> u64| r.games.iter().map(|g| f(&g.report)).sum::<u64>();
    let counts = [
        sum(|g| g.phased),
        sum(|g| g.card_copies),
        sum(|g| g.copy_choices),
        sum(|g| g.controlled_searches),
        sum(|g| g.sentinel_triggers),
    ];
    assert_eq!(counts, [62, 52, 6, 3, 6]);
    let capped: Vec<(&str, u64)> = r
        .games
        .iter()
        .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
        .map(|g| (g.config.as_str(), g.index))
        .collect();
    assert_eq!(capped, Vec::<(&str, u64)>::new());
    assert_eq!(r.capped(), 0);
}

#[test] // plan E4f, Task 9
fn e4f_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e4f_smoke(), 120);
    // Casts from the command zone (CR 903.8), CR 903.9a offers and CR 903.9b
    // questions answered, and losses to commander damage (CR 903.10a). The
    // counts are as measured; no game of this set ends by commander damage.
    let sum = |f: fn(&GameReport) -> u64| r.games.iter().map(|g| f(&g.report)).sum::<u64>();
    let counts = [
        sum(|g| g.command_casts),
        sum(|g| g.commander_offers),
        sum(|g| g.commander_redirects),
        sum(|g| g.commander_damage_losses),
    ];
    assert_eq!(counts, [115, 36, 2, 0]);
    let capped: Vec<(&str, u64)> = r
        .games
        .iter()
        .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
        .map(|g| (g.config.as_str(), g.index))
        .collect();
    assert_eq!(capped, Vec::<(&str, u64)>::new());
    assert_eq!(r.capped(), 0);
}

#[test] // plan E4g, Task 7
fn e4g_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e4g_smoke(), 120);
    // Abilities activated from a hand (CR 113.6m), actions from an opening
    // hand (CR 103.6), restricted mana added (CR 106.6) and abilities that
    // triggered as their permanent became tapped (CR 603.2e). The counts are
    // as measured. No smoke game adds Test Burrower's restricted mana, so
    // that 0 is no coverage of CR 106.6; mettle-core's unit tests
    // (`procs/restricted_tests.rs`) cover it, and the lockstep game
    // `an_e4g_game_agrees_to_the_end` (seed 8) adds some.
    let sum = |f: fn(&GameReport) -> u64| r.games.iter().map(|g| f(&g.report)).sum::<u64>();
    let counts = [
        sum(|g| g.hand_activations),
        sum(|g| g.opening_hand_actions),
        sum(|g| g.restricted_mana),
        sum(|g| g.tapped_triggers),
    ];
    assert_eq!(counts, [46, 32, 0, 287]);
    let capped: Vec<(&str, u64)> = r
        .games
        .iter()
        .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
        .map(|g| (g.config.as_str(), g.index))
        .collect();
    assert_eq!(capped, Vec::<(&str, u64)>::new());
    assert_eq!(r.capped(), 0);
}

#[test] // plan E4h, Task 8
fn e4h_smoke_has_no_unexplained_divergence() {
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let r = run_smoke(&cards, &e4h_smoke(), 120);
    // Attack triggers (CR 508.3a), tokens entering attacking (CR 508.4),
    // additional combat phases (CR 500.8), casts from a graveyard, flickered
    // permanents, `TapOrUntap` questions (CR 701.26a), modes of modal
    // triggers (CR 700.2b) and triggers on a second card drawn (CR 121.2).
    // The counts are as measured. No smoke game flickers a permanent (Test
    // Kitten's triggers there exile nothing), so that 0 is no coverage of CR
    // 400.7; mettle-core's unit tests (`procs/permanent_tests.rs`) cover it,
    // and the lockstep game `an_e4h_game_agrees_to_the_end` (seed 1063).
    let sum = |f: fn(&GameReport) -> u64| r.games.iter().map(|g| f(&g.report)).sum::<u64>();
    let counts = [
        sum(|g| g.attack_triggers),
        sum(|g| g.entered_attacking),
        sum(|g| g.extra_combats),
        sum(|g| g.graveyard_casts),
        sum(|g| g.flickered),
        sum(|g| g.tap_or_untap),
        sum(|g| g.trigger_modes),
        sum(|g| g.second_draw_triggers),
    ];
    assert_eq!(counts, [110, 109, 11, 9, 0, 12, 19, 5]);
    let capped: Vec<(&str, u64)> = r
        .games
        .iter()
        .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
        .map(|g| (g.config.as_str(), g.index))
        .collect();
    assert_eq!(capped, Vec::<(&str, u64)>::new());
    assert_eq!(r.capped(), 0);
}
