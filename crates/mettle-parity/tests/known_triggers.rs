//! The known differences of triggered abilities (plan E4b): KD-9 and KD-10,
//! each recognised as exactly its shape and nothing else and reproduced by
//! an E4b game against the old engine (spec §5.9). Every input of those
//! games comes from a pilot played on the old engine alone ([`piloted`]),
//! with chosen decks. Also the e4a gate's long battery game, which KD-8
//! explained until mettle-core found loops (Task 8), and the guard of L14
//! (9b), cumulative upkeep's intervening "if".

mod common;

use common::{
    creature, decision, divergence, e3_spec, labelled, obj, permanent, piloted, priority,
    script_of, summary,
};
use mettle_parity::cards::{CardSets, card_sets_e4a, card_sets_e4b};
use mettle_parity::known::explain;
use mettle_parity::run::{
    DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input, run_game,
    run_game_with_decks,
};
use mettle_parity::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, PublicSummary, StackSummary, TargetRef,
};

/// A 2- or 3-player game of 40-card E4b decks (40 turns), whose decks the
/// test chooses and whose inputs come from a script, a [`piloted`] game's.
fn e4b_spec(seed: u64, players: usize) -> GameSpec {
    GameSpec {
        players,
        deck: DeckKind::E4b { land_permille: 400 },
        ..e3_spec(seed)
    }
}

/// A 40-card deck cycling through `cycle` (names of the E4b pool).
fn deck(cards: &CardSets, cycle: &[&str]) -> Vec<u32> {
    let ids: Vec<u32> = cycle
        .iter()
        .map(|n| {
            cards
                .new
                .by_name(n)
                .map_or_else(|| panic!("no {n:?} in the E4b pool"), |d| d.0)
        })
        .collect();
    (0..40).map(|i| ids[i % ids.len()]).collect()
}

/// The untapped lands `player` controls (the noncreature permanents with
/// "Test" land names here).
fn untapped_lands(s: &PublicSummary, player: u8) -> usize {
    s.battlefield
        .iter()
        .filter(|p| p.controller == player && !p.tapped && p.power.is_none())
        .filter(|p| {
            [
                "Test Plains",
                "Test Island",
                "Test Swamp",
                "Test Mountain",
                "Test Forest",
            ]
            .contains(&p.name.as_str())
        })
        .count()
}

/// Plays `pilot`'s game of `spec` with these decks on the old engine alone,
/// then in lockstep with its inputs as the script.
fn piloted_lockstep(
    cards: &CardSets,
    spec: &GameSpec,
    decks: &[Vec<u32>],
    pilot: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Input,
) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let trace = piloted(cards, spec, decks, pilot);
    let r = run_game_with_decks(cards, spec, decks, &script_of(&trace));
    (trace, r)
}

// ---- KD-9: the old engine reads a countered spell's X as 0 (CR 202.3e) ----

/// P1 (seat 0) holds Test Drains over Islands; P2 (seat 1) casts Test
/// Fireball for `x` at P1 when it has the mana, or `spell` if that is not
/// Test Fireball. P1 counters P2's spell with Test Drain, whose delayed
/// trigger adds {C} equal to the countered spell's mana value at the
/// beginning of P1's next main phase.
fn drain_game(x: u32, spell: &str) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
    let land = if spell == "Test Fireball" {
        "Test Mountain"
    } else {
        "Test Island"
    };
    let decks = [
        deck(&cards, &["Test Island", "Test Drain"]),
        deck(&cards, &[land, spell, land]),
    ];
    let cost = if spell == "Test Fireball" {
        usize::try_from(x).unwrap_or(0) + 1
    } else {
        2
    };
    let spell = spell.to_owned();
    piloted_lockstep(&cards, &e4b_spec(5, 2), &decks, move |d, s| {
        let own_main = s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty();
        let choice = match &d.detail {
            DecisionDetail::Priority { .. } if own_main => labelled(d, "Play ").or_else(|| {
                (d.player == 1 && untapped_lands(s, 1) >= cost)
                    .then(|| labelled(d, &format!("Cast {spell}")))
                    .flatten()
            }),
            DecisionDetail::Priority { .. }
                if d.player == 0
                    && s.stack
                        .last()
                        .is_some_and(|i| i.name == spell && i.controller == 1) =>
            {
                labelled(d, "Cast Test Drain")
            }
            DecisionDetail::ChooseNumber { .. } => labelled(d, &format!("Choose {x}")),
            DecisionDetail::ChooseTarget { spell: s, .. } if s.name == "Test Drain" => {
                labelled(d, "Target Test ")
            }
            DecisionDetail::ChooseTarget { .. } => labelled(d, "Target P1"),
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    })
}

/// The decision at which Test Drain's delayed trigger was the top of the
/// stack, in `trace`, with the state then.
fn drain_trigger_on_top(
    trace: &[(DecisionSnapshot, PublicSummary, Input)],
) -> Option<&(DecisionSnapshot, PublicSummary, Input)> {
    trace.iter().find(|(_, s, _)| {
        s.stack
            .last()
            .is_some_and(|i| i.name == "Test Drain" && i.triggered)
    })
}

#[test] // CR 202.3e, CR 608.2h, CR 603.7, spec §5.9: a test that reproduces it
fn kd_9_drain_reads_the_x_of_a_countered_spell() {
    let (trace, r) = drain_game(2, "Test Fireball");
    // The game went as steered: P1's Drain countered P2's Fireball cast for
    // X = 2, and its delayed trigger went on the stack at P1's main phase.
    let (_, at, _) =
        drain_trigger_on_top(&trace).unwrap_or_else(|| panic!("no Drain trigger on the stack"));
    assert_eq!(
        at.players[1].graveyard.last().map(String::as_str),
        Some("Test Fireball")
    );
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-9")),
        "{d:?}"
    );
    // Right after the trigger resolved: the old engine added {C} for the
    // Fireball's printed mana value, 1; mettle-core for its mana value on
    // the stack, X + 1 = 3 (CR 202.3e).
    let before = d
        .previous_summary
        .as_ref()
        .unwrap_or_else(|| panic!("{d:?}"));
    assert!(
        before
            .stack
            .last()
            .is_some_and(|i| i.name == "Test Drain" && i.triggered)
    );
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    assert_eq!(
        (old.players[0].mana_pool, new.players[0].mana_pool),
        ([0, 0, 0, 0, 0, 1], [0, 0, 0, 0, 0, 3])
    );
}

#[test] // CR 202.3e, CR 608.2h: X = 0 is the printed mana value
fn kd_9_a_fireball_for_x_0_is_no_difference() {
    let (trace, r) = drain_game(0, "Test Fireball");
    let (k, _) = trace
        .iter()
        .enumerate()
        .find(|(_, (_, s, _))| {
            s.stack
                .last()
                .is_some_and(|i| i.name == "Test Drain" && i.triggered)
        })
        .unwrap_or_else(|| panic!("no Drain trigger on the stack"));
    // Both engines add {C}: the game goes on alike past the trigger.
    assert!(
        r.divergence
            .as_ref()
            .is_none_or(|d| d.decision > k as u64 + 2),
        "{:?}",
        r.divergence
    );
    assert!(
        r.divergence
            .as_ref()
            .is_none_or(|d| d.explained != Some("KD-9")),
        "{:?}",
        r.divergence
    );
}

#[test] // CR 202.3e, CR 608.2h: a spell with no X has its printed mana value
fn kd_9_a_countered_insight_is_no_difference() {
    let (trace, r) = drain_game(0, "Test Insight");
    let (k, (_, at, _)) = trace
        .iter()
        .enumerate()
        .find(|(_, (_, s, _))| {
            s.stack
                .last()
                .is_some_and(|i| i.name == "Test Drain" && i.triggered)
        })
        .unwrap_or_else(|| panic!("no Drain trigger on the stack"));
    assert_eq!(
        at.players[1].graveyard.last().map(String::as_str),
        Some("Test Insight")
    );
    assert!(
        r.divergence
            .as_ref()
            .is_none_or(|d| d.decision > k as u64 + 2),
        "{:?}",
        r.divergence
    );
}

/// KD-9's shape: P1's Test Drain countered P2's Test Fireball cast for
/// X = 2; at P1's main phase its delayed trigger is on the stack, P2 passes
/// and it resolves. The old engine adds {C}, mettle-core {C}{C}{C}.
fn drain_resolved() -> Divergence {
    let mut before = summary(5, 0, [true, true, false]);
    before.step = "PrecombatMain".to_owned();
    before.players[0].graveyard = vec!["Test Drain".into()];
    before.players[1].graveyard = vec!["Test Fireball".into()];
    before.stack = vec![StackSummary {
        name: "Test Drain".into(),
        controller: 0,
        targets: Vec::new(),
        ability: Some(0),
        triggered: true,
        modes: Vec::new(),
    }];
    let mut old = before.clone();
    old.stack.clear();
    old.players[0].mana_pool = [0, 0, 0, 0, 0, 1];
    let mut new = old.clone();
    new.players[0].mana_pool = [0, 0, 0, 0, 0, 3];
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(80, 1));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(81, 0));
    d.new_decision = Some(priority(81, 0));
    d
}

#[test] // CR 202.3e, CR 608.2h
fn kd_9_is_only_the_colorless_mana_of_a_drain_trigger() {
    assert_eq!(explain(&drain_resolved()), Some("KD-9"));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = drain_resolved();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    let new = |d: &mut Divergence, f: &dyn Fn(&mut PublicSummary)| {
        if let Some(s) = &mut d.new_summary {
            f(s);
        }
    };
    // The mana differs in another color, in another player's pool, or the
    // old engine's is the larger.
    refused(&|d| new(d, &|s| s.players[0].mana_pool = [0, 2, 0, 0, 0, 1]));
    refused(&|d| new(d, &|s| s.players[1].mana_pool = [0, 0, 0, 0, 0, 2]));
    refused(&|d| {
        new(d, &|s| {
            s.players[0].mana_pool = [0, 0, 0, 0, 0, 1];
            s.players[1].mana_pool = [0, 0, 0, 0, 0, 2];
        });
    });
    refused(&|d| new(d, &|s| s.players[0].mana_pool = [0, 0, 0, 0, 0, 0]));
    // Something else differs as well.
    refused(&|d| new(d, &|s| s.players[1].life = 17));
    refused(&|d| new(d, &|s| s.players[0].hand.push("Test Drain".into())));
    // The item on top was not Test Drain's triggered ability: the spell
    // itself, another card's trigger, an activated ability, or nothing.
    let top = |d: &mut Divergence, f: &dyn Fn(&mut StackSummary)| {
        if let Some(item) = d.previous_summary.as_mut().and_then(|s| s.stack.last_mut()) {
            f(item);
        }
    };
    refused(&|d| {
        top(d, &|i| {
            i.ability = None;
            i.triggered = false;
        });
    });
    refused(&|d| top(d, &|i| i.name = "Test Herald".into()));
    refused(&|d| top(d, &|i| i.triggered = false));
    refused(&|d| {
        if let Some(s) = &mut d.previous_summary {
            s.stack.clear();
        }
    });
    refused(&|d| d.previous_summary = None);
    // Another player controls the trigger: their pool is not P1's.
    refused(&|d| top(d, &|i| i.controller = 1));
    // The trigger did not resolve: a concession, or the decisions differ.
    refused(&|d| d.last_input = Some(Input::ConcedeSeat(1)));
    refused(&|d| d.kind = DivergenceKind::Decision);
}

// ---- KD-10: a concession takes a trigger's last target candidate (CR 603.3d) ----

/// P1 (seat 0) casts Test Breakers over Forests once P2 (seat 1) controls a
/// Test Rock; P2 casts one Test Rock; P3 (seat 2) casts one too if
/// `p3_rock`. When P1 is first asked for the target of a Breaker's enters
/// trigger, P2 concedes (CR 104.3a); everything else is the first option.
fn breaker_game(p3_rock: bool) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
    let p3 = if p3_rock {
        deck(&cards, &["Test Forest", "Test Rock"])
    } else {
        deck(&cards, &["Test Forest"])
    };
    let decks = [
        deck(&cards, &["Test Forest", "Test Breaker"]),
        deck(&cards, &["Test Forest", "Test Rock"]),
        p3,
    ];
    let mut conceded = false;
    piloted_lockstep(&cards, &e4b_spec(3, 3), &decks, move |d, s| {
        let own_main = s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty();
        let rocks = |p: u8| {
            s.battlefield
                .iter()
                .any(|x| x.name == "Test Rock" && x.controller == p)
        };
        let ready = rocks(1) && (!p3_rock || rocks(2));
        let choice = match &d.detail {
            DecisionDetail::ChooseTarget { spell, .. }
                if spell.name == "Test Breaker" && !conceded =>
            {
                conceded = true;
                return Input::ConcedeSeat(1);
            }
            DecisionDetail::Priority { .. } if own_main => {
                labelled(d, "Play ").or_else(|| match d.player {
                    0 if ready => labelled(d, "Cast Test Breaker"),
                    1 | 2 if !rocks(d.player) => labelled(d, "Cast Test Rock"),
                    _ => None,
                })
            }
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    })
}

#[test] // CR 603.3d, CR 800.4a, CR 601.2c, spec §5.9: a test that reproduces it
fn kd_10_a_trigger_whose_last_candidate_leaves_is_removed() {
    let (trace, r) = breaker_game(false);
    // P1 was asked for the target of its Breaker's trigger, P2's Test Rock
    // the only candidate, and P2 conceded.
    let (asked, at, _) = trace
        .iter()
        .find(|(_, _, i)| *i == Input::ConcedeSeat(1))
        .unwrap_or_else(|| panic!("no concession"));
    let DecisionDetail::ChooseTarget { spell, targets, .. } = &asked.detail else {
        panic!("{asked:?}")
    };
    assert_eq!((spell.name.as_str(), asked.player), ("Test Breaker", 0));
    assert!(
        targets.iter().all(|t| matches!(t, Some(TargetRef::Object(o))
            if o.name == "Test Rock" && at.battlefield.get(o.index).is_some_and(|p| p.controller == 1))),
        "{asked:?}"
    );
    assert!(
        at.stack
            .last()
            .is_some_and(|i| i.name == "Test Breaker" && i.triggered)
    );
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-10")),
        "{d:?}"
    );
    // mettle-core removed the trigger (CR 603.3d) and gives P1 priority
    // with the stack empty; the old engine left it on the stack with no
    // target.
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    assert!(new.stack.is_empty(), "{d:?}");
    assert_eq!(old.stack.len(), 1, "{d:?}");
    assert!(
        d.new_events.iter().any(|e| e.starts_with("TriggerRemoved")),
        "{:?}",
        d.new_events
    );
    // Both give P1 priority; the old engine counted the target decision it
    // dropped, so its number is one more.
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert_eq!((o.tag.as_str(), o.player), ("Priority", 0));
    assert_eq!((n.tag.as_str(), n.player, n.id + 1), ("Priority", 0, o.id));
}

/// KD-10's shape: P1's Test Breaker entered, and P1 is asked for its
/// trigger's target, P2's Test Rock the only artifact; P2 concedes. The old
/// engine gives P1 priority with the trigger still on the stack, with no
/// target, one decision later; mettle-core removed it.
fn trigger_lost_its_target() -> Divergence {
    let mut before = summary(6, 0, [true; 3]);
    before.step = "PrecombatMain".to_owned();
    before.battlefield = vec![
        permanent("Test Forest", 0),
        permanent("Test Rock", 1),
        creature("Test Breaker", 0, 1, 1),
        permanent("Test Forest", 2),
    ];
    before.players[1].hand = vec!["Test Forest".into()];
    before.players[1].library = vec!["Test Rock".into()];
    before.stack = vec![StackSummary {
        name: "Test Breaker".into(),
        controller: 0,
        targets: Vec::new(),
        ability: Some(0),
        triggered: true,
        modes: Vec::new(),
    }];
    let mut old = before.clone();
    old.battlefield.remove(1);
    let gone = &mut old.players[1];
    gone.in_game = false;
    gone.hand.clear();
    gone.library.clear();
    let mut new = old.clone();
    new.stack.clear();
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.last_input = Some(Input::ConcedeSeat(1));
    d.previous = Some(decision(
        145,
        "ChooseTarget",
        0,
        DecisionDetail::ChooseTarget {
            spell: obj("Test Breaker", "Battlefield", 2),
            slot: 0,
            targets: vec![Some(TargetRef::Object(obj("Test Rock", "Battlefield", 1)))],
        },
    ));
    d.previous_summary = Some(before);
    let mut o = priority(147, 0);
    o.labels = vec!["Pass".into()];
    if let DecisionDetail::Priority { actions } = &mut o.detail {
        actions.push(ActionSnapshot::Pass);
    }
    let mut n = o.clone();
    n.id = 146;
    d.old_decision = Some(o);
    d.new_decision = Some(n);
    let events = [
        "PlayerLost { player: PlayerId(1), reason: Conceded }",
        "PlayerLeft { player: PlayerId(1) }",
    ]
    .map(str::to_owned)
    .to_vec();
    d.old_events = events.clone();
    d.new_events = events;
    d.new_events.push("TriggerRemoved { source: ObjectId { index: 39, generation: 3 }, ability: AbilityRef { card: DefId(92), face: 0, slot: Printed(0) } }".into());
    d
}

#[test] // CR 603.3d, CR 800.4a
fn kd_10_is_only_a_trigger_removed_for_a_concession() {
    assert_eq!(explain(&trigger_lost_its_target()), Some("KD-10"));
    // mettle-core's empty stack lets it offer a land to play and a spell to
    // cast at sorcery speed besides (CR 117.1a, CR 305.1).
    let mut d = trigger_lost_its_target();
    if let Some(n) = &mut d.new_decision {
        n.labels.push("Play Test Forest".into());
        if let DecisionDetail::Priority { actions } = &mut n.detail {
            actions.push(ActionSnapshot::PlayLand(obj("Test Forest", "Hand(P1)", 0)));
        }
    }
    assert_eq!(explain(&d), Some("KD-10"), "{d:?}");
    // Only at sorcery timing: the active player's main phase (CR 305.1,
    // CR 117.1a).
    for change in [
        |s: &mut PublicSummary| s.step = "Upkeep".to_owned(),
        |s: &mut PublicSummary| s.active = 2,
    ] {
        let mut off = d.clone();
        for s in [
            &mut off.previous_summary,
            &mut off.old_summary,
            &mut off.new_summary,
        ]
        .into_iter()
        .flatten()
        {
            change(s);
        }
        assert_eq!(explain(&off), None, "{off:?}");
    }
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = trigger_lost_its_target();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // The player asked conceded, or nobody did.
    refused(&|d| d.last_input = Some(Input::Concede));
    refused(&|d| d.last_input = Some(Input::ConcedeSeat(0)));
    refused(&|d| d.last_input = Some(Input::Choose(0)));
    // A candidate was another player's: P3's Rock, or P3.
    let options = |d: &mut Divergence, extra: TargetRef| {
        if let Some(DecisionDetail::ChooseTarget { targets, .. }) =
            d.previous.as_mut().map(|p| &mut p.detail)
        {
            targets.push(Some(extra));
        }
    };
    refused(&|d| options(d, TargetRef::Player(2)));
    refused(&|d| {
        if let Some(s) = &mut d.previous_summary {
            s.battlefield.push(permanent("Test Rock", 2));
        }
        options(d, TargetRef::Object(obj("Test Rock", "Battlefield", 4)));
    });
    // Not a target choice.
    refused(&|d| d.previous = Some(priority(145, 0)));
    // The item on top was not that source's triggered ability: an activated
    // ability (KD-2's), or another card's trigger.
    let tops = |d: &mut Divergence, f: &dyn Fn(&mut StackSummary)| {
        for s in [&mut d.previous_summary, &mut d.old_summary]
            .into_iter()
            .flatten()
        {
            if let Some(item) = s.stack.last_mut() {
                f(item);
            }
        }
    };
    let mut activated = trigger_lost_its_target();
    tops(&mut activated, &|i| i.triggered = false);
    assert_eq!(explain(&activated), Some("KD-2"), "{activated:?}");
    refused(&|d| tops(d, &|i| i.name = "Test Herald".into()));
    refused(&|d| tops(d, &|i| i.controller = 2));
    // The old engine took the item away too, or something else differs.
    refused(&|d| {
        if let Some(s) = &mut d.old_summary {
            s.stack.clear();
        }
    });
    refused(&|d| {
        if let Some(s) = &mut d.new_summary {
            s.players[2].life = 18;
        }
    });
    refused(&|d| {
        if let (Some(o), Some(n)) = (&mut d.old_summary, &mut d.new_summary) {
            o.players[0].hand.push("Test Breaker".into());
            n.players[0].hand.push("Test Breaker".into());
        }
    });
    // The events: mettle-core removed nothing, or the old engine did too.
    refused(&|d| {
        d.new_events.pop();
    });
    refused(&|d| d.old_events = d.new_events.clone());
    // The decisions: the same number or two apart, another player's, an
    // option mettle-core lacks or one that is not at sorcery speed.
    let numbered = |d: &mut Divergence, id: u64| {
        if let Some(n) = &mut d.new_decision {
            n.id = id;
        }
    };
    refused(&|d| numbered(d, 147));
    refused(&|d| numbered(d, 145));
    refused(&|d| {
        if let Some(o) = &mut d.old_decision {
            o.player = 2;
            o.decider = 2;
        }
        if let Some(n) = &mut d.new_decision {
            n.player = 2;
            n.decider = 2;
        }
    });
    refused(&|d| {
        if let Some(n) = &mut d.new_decision {
            n.labels.clear();
            n.detail = DecisionDetail::Priority {
                actions: Vec::new(),
            };
        }
    });
    refused(&|d| {
        if let Some(n) = &mut d.new_decision {
            n.labels.push("Activate Test Pinger ability 1".into());
            if let DecisionDetail::Priority { actions } = &mut n.detail {
                actions.push(ActionSnapshot::Activate {
                    source: obj("Test Pinger", "Battlefield", 3),
                    ability: 0,
                });
            }
        }
    });
    // Only the states differ.
    refused(&|d| d.kind = DivergenceKind::Summary);
}

#[test] // CR 603.3d, CR 800.4a, CR 601.2c: another candidate stays
fn kd_10_a_concession_that_leaves_a_candidate_is_no_difference() {
    let (trace, r) = breaker_game(true);
    let k = trace
        .iter()
        .position(|(_, _, i)| *i == Input::ConcedeSeat(1))
        .unwrap_or_else(|| panic!("no concession"));
    // After P2's concession both engines ask P1 again, P3's Rock now the
    // only candidate.
    let (again, _, _) = &trace[k + 1];
    assert!(
        matches!(&again.detail, DecisionDetail::ChooseTarget { spell, targets, .. }
            if spell.name == "Test Breaker" && targets.len() == 1),
        "{again:?}"
    );
    assert!(
        r.divergence
            .as_ref()
            .is_none_or(|d| d.decision > k as u64 + 2 && d.explained != Some("KD-10")),
        "{:?}",
        r.divergence
    );
}

// ---- loops: the e4a gate's long battery game ----

#[test] // CR 732.2a, CR 732.2b: KD-8 until plan E4b's Task 8
fn the_long_battery_game_now_matches() {
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let c = mettle_parity::suite::e4a()
        .into_iter()
        .find(|c| c.name == "p3-x100-land600-pass700-keep700-concede0-random")
        .unwrap_or_else(|| panic!("the e4a row"));
    let r = run_game(&cards, &c.spec(16), &[]);
    // KD-8 explained this game at decision 2387, where the old engine
    // proposed a shortcut (CR 732.2a) and mettle-core gave priority. Both
    // engines now propose it, and the game goes on alike to its end.
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
    assert!(r.decisions > 2387, "{}", r.decisions);
    assert!(
        r.tags.get("ProposeShortcut").is_some_and(|n| *n >= 1),
        "{:?}",
        r.tags
    );
    assert!(
        r.end.as_ref().is_some_and(|e| e.result != "none"),
        "{:?}",
        r.end
    );
}

// ---- L14 (9b): cumulative upkeep's intervening "if" ----

/// P1 (seat 0) casts Test Hoarders over Islands; P2 (seat 1) holds Test
/// Bolts over Mountains and casts one, at P1, whenever a Hoarder's
/// cumulative upkeep trigger is on the stack.
fn hoarder_game() -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        deck(&cards, &["Test Island", "Test Hoarder", "Test Island"]),
        deck(&cards, &["Test Mountain", "Test Bolt"]),
    ];
    piloted_lockstep(&cards, &e4b_spec(9, 2), &decks, |d, s| {
        let own_main = s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty();
        let choice = match &d.detail {
            DecisionDetail::Priority { .. } if own_main => labelled(d, "Play ").or_else(|| {
                (d.player == 0)
                    .then(|| labelled(d, "Cast Test Hoarder"))
                    .flatten()
            }),
            DecisionDetail::Priority { .. }
                if d.player == 1
                    && s.stack
                        .last()
                        .is_some_and(|i| i.name == "Test Hoarder" && i.triggered) =>
            {
                labelled(d, "Cast Test Bolt")
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt" => {
                labelled(d, "Target P1")
            }
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    })
}

/// L14 (9b): mettle-core's cumulative upkeep trigger has an intervening
/// "if" (if this is on the battlefield, CR 702.24a, CR 603.4); the old
/// engine's has none. It would show if the Hoarder left with its trigger
/// on the stack, but no E4b card removes an enchantment: removal targets
/// a creature, an artifact or any target (a creature, a player or a
/// planeswalker), and sacrifices name a creature or the source itself.
/// This guard keeps it so: with the trigger on the stack, P2's instant
/// never offers the Hoarder as a target, and the trigger resolves alike
/// in both engines.
#[test] // CR 702.24a, CR 603.4, CR 115.4
fn the_hoarders_upkeep_trigger_resolves_alike_with_removal_held() {
    let (trace, r) = hoarder_game();
    let on_stack: Vec<usize> = trace
        .iter()
        .enumerate()
        .filter(|(_, (d, s, _))| {
            d.player == 1
                && d.tag == "Priority"
                && s.stack
                    .last()
                    .is_some_and(|i| i.name == "Test Hoarder" && i.triggered)
        })
        .map(|(k, _)| k)
        .collect();
    assert!(!on_stack.is_empty(), "no Hoarder trigger with P2 to act");
    // P2 cast Test Bolt over a Hoarder trigger at least once.
    let bolts: Vec<&DecisionSnapshot> = trace
        .iter()
        .filter_map(|(d, _, _)| {
            matches!(&d.detail, DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt")
                .then_some(d)
        })
        .collect();
    assert!(!bolts.is_empty(), "no Bolt cast");
    for b in &bolts {
        assert!(
            b.labels.iter().all(|l| !l.contains("Test Hoarder")),
            "{b:?}"
        );
    }
    // Each trigger resolved: the Hoarder stayed with an age counter or was
    // sacrificed for an unpaid upkeep (CR 702.24a), in both engines alike.
    assert!(r.divergence.is_none(), "{:?}", r.divergence);
}
