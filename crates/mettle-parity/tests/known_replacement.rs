//! The known difference of replacement effects (plan E4c): KD-11, recognised
//! as exactly its shape and nothing else and reproduced by an E4c game
//! against the old engine (spec §5.9). The game's inputs come from a pilot
//! played on the old engine alone ([`piloted`]), with chosen decks.

mod common;

use common::{creature, divergence, e3_spec, labelled, permanent, piloted, priority, script_of};
use mettle_parity::cards::{CardSets, card_sets_e4c, card_sets_e4d};
use mettle_parity::known::explain;
use mettle_parity::run::{
    DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input, run_game_with_decks,
};
use mettle_parity::snapshot::{
    DecisionDetail, DecisionSnapshot, ObjRef, PermanentSummary, PublicSummary, StackSummary,
    TargetRef,
};

/// A 2-player game of 40-card E4c decks (40 turns), whose decks the test
/// chooses and whose inputs come from a script, a [`piloted`] game's.
fn e4c_spec(seed: u64) -> GameSpec {
    GameSpec {
        players: 2,
        deck: DeckKind::E4c { land_permille: 400 },
        ..e3_spec(seed)
    }
}

/// A 40-card deck cycling through `cycle` (names of the E4c pool).
fn deck(cards: &CardSets, cycle: &[&str]) -> Vec<u32> {
    let ids: Vec<u32> = cycle
        .iter()
        .map(|n| {
            cards
                .new
                .by_name(n)
                .map_or_else(|| panic!("no {n:?} in the E4c pool"), |d| d.0)
        })
        .collect();
    (0..40).map(|i| ids[i % ids.len()]).collect()
}

/// Whether `player` controls a permanent named `name` in `s`.
fn controls(s: &PublicSummary, player: u8, name: &str) -> bool {
    s.battlefield
        .iter()
        .any(|p| p.name == name && p.controller == player)
}

/// P1 (seat 0) casts Test Frost Orb over Forests, then, once P2 (seat 1)
/// controls a Test Rock, Test Beast Gift at that Rock: the Rock is
/// destroyed and P2, its controller, creates a 3/3 Beast, a creature token
/// entering under an opponent's Frost Orb (CR 111.2, CR 614.1d). P2 casts
/// one Test Rock over Forests. Everything else is the first option.
fn gift_game() -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4c().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        deck(
            &cards,
            &[
                "Test Forest",
                "Test Frost Orb",
                "Test Forest",
                "Test Beast Gift",
            ],
        ),
        deck(&cards, &["Test Forest", "Test Rock"]),
    ];
    let spec = e4c_spec(5);
    let trace = piloted(&cards, &spec, &decks, |d, s| {
        let own_main = s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty();
        let choice = match &d.detail {
            DecisionDetail::Priority { .. } if own_main => {
                labelled(d, "Play ").or_else(|| match d.player {
                    0 if !controls(s, 0, "Test Frost Orb") => labelled(d, "Cast Test Frost Orb"),
                    0 if controls(s, 1, "Test Rock") => labelled(d, "Cast Test Beast Gift"),
                    1 if !controls(s, 1, "Test Rock") => labelled(d, "Cast Test Rock"),
                    _ => None,
                })
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Beast Gift" => {
                labelled(d, "Target Test Rock")
            }
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    });
    let r = run_game_with_decks(&cards, &spec, &decks, &script_of(&trace));
    (trace, r)
}

/// The Beast tokens of `s`: (controller, token, tapped).
fn beasts(s: &PublicSummary) -> Vec<(u8, bool, bool)> {
    s.battlefield
        .iter()
        .filter(|p| p.name == "Beast Token")
        .map(|p| (p.controller, p.token, p.tapped))
        .collect()
}

#[test] // CR 111.2, CR 614.1d, spec §5.9: a test that reproduces it
fn kd_11_a_tapped_token_under_frost_orb_is_explained() {
    let (trace, r) = gift_game();
    // The game went as steered: P1 cast Test Beast Gift at P2's Test Rock
    // with its Test Frost Orb on the battlefield.
    let (_, at, _) = trace
        .iter()
        .find(|(d, _, _)| {
            matches!(&d.detail, DecisionDetail::ChooseTarget { spell, .. }
                if spell.name == "Test Beast Gift")
        })
        .unwrap_or_else(|| panic!("no Beast Gift cast"));
    assert!(controls(at, 0, "Test Frost Orb"), "{at:?}");
    assert!(controls(at, 1, "Test Rock"), "{at:?}");
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-11")),
        "{d:?}"
    );
    // Right after the Gift resolved: P2's Beast is tapped in mettle-core
    // only, and nothing else differs.
    let (Some(old), Some(new), Some(before)) =
        (&d.old_summary, &d.new_summary, &d.previous_summary)
    else {
        panic!("{d:?}")
    };
    assert_eq!(beasts(old), [(1, true, false)], "{old:?}");
    assert_eq!(beasts(new), [(1, true, true)], "{new:?}");
    assert!(beasts(before).is_empty(), "{before:?}");
    assert!(controls(new, 0, "Test Frost Orb"), "{new:?}");
    assert!(!controls(new, 1, "Test Rock"), "{new:?}");
}

/// A token of `owner`'s: a creature of this power and toughness.
fn token(name: &str, owner: u8, power: i32, toughness: i32) -> PermanentSummary {
    PermanentSummary {
        token: true,
        ..creature(name, owner, power, toughness)
    }
}

/// KD-11's shape: P1's Test Frost Orb is on the battlefield; P1's Test Beast
/// Gift resolves, destroying P2's Test Rock, and P2 creates a Beast. The old
/// engine shows it untapped, mettle-core tapped.
fn beast_entered() -> Divergence {
    let mut before = common::summary(7, 0, [true, true, false]);
    before.step = "PrecombatMain".to_owned();
    before.battlefield = vec![
        permanent("Test Forest", 0),
        permanent("Test Frost Orb", 0),
        permanent("Test Forest", 1),
        creature("Test Bear", 1, 2, 2),
        permanent("Test Rock", 1),
    ];
    before.stack = vec![StackSummary {
        name: "Test Beast Gift".into(),
        controller: 0,
        targets: vec![TargetRef::Object(ObjRef {
            name: "Test Rock".into(),
            zone: "Battlefield".into(),
            index: 4,
        })],
        ability: None,
        triggered: false,
        modes: Vec::new(),
    }];
    let mut old = before.clone();
    old.stack.clear();
    old.battlefield.remove(4);
    old.players[0].graveyard.push("Test Beast Gift".into());
    old.players[1].graveyard.push("Test Rock".into());
    old.battlefield.push(token("Beast Token", 1, 3, 3));
    let mut new = old.clone();
    if let Some(beast) = new.battlefield.last_mut() {
        beast.tapped = true;
    }
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(90, 1));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(91, 0));
    d.new_decision = Some(priority(91, 0));
    d
}

/// `d` changed by `change`, which KD-11 must not explain.
fn refused(change: impl Fn(&mut Divergence)) {
    let mut d = beast_entered();
    change(&mut d);
    assert_eq!(explain(&d), None, "{d:?}");
}

/// Changes every summary of `d`: the state then and both states now.
fn every_summary(d: &mut Divergence, f: impl Fn(&mut PublicSummary)) {
    for s in [
        &mut d.previous_summary,
        &mut d.old_summary,
        &mut d.new_summary,
    ]
    .into_iter()
    .flatten()
    {
        f(s);
    }
}

/// Changes both states now.
fn both_now(d: &mut Divergence, f: impl Fn(&mut PublicSummary)) {
    for s in [&mut d.old_summary, &mut d.new_summary]
        .into_iter()
        .flatten()
    {
        f(s);
    }
}

#[test] // CR 111.2, CR 614.1d
fn kd_11_is_only_a_new_creature_token_tapped_in_mettle_core() {
    assert_eq!(explain(&beast_entered()), Some("KD-11"));
    // Test Muster's Zombie Army (amass, CR 701.47a) is one too.
    let mut army = beast_entered();
    both_now(&mut army, |s| {
        if let Some(p) = s.battlefield.last_mut() {
            p.name = "Zombie Army Token".into();
            p.power = Some(2);
            p.toughness = Some(2);
            p.counters = vec![("+1/+1".into(), 2)];
        }
    });
    assert_eq!(explain(&army), Some("KD-11"), "{army:?}");
    // The token was there before (the state then shows it), or it is the
    // old engine's that is tapped.
    refused(|d| {
        if let (Some(before), Some(old)) = (&mut d.previous_summary, &d.old_summary)
            && let Some(beast) = old.battlefield.last()
        {
            before.battlefield.push(beast.clone());
        }
    });
    refused(|d| {
        let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) else {
            return;
        };
        std::mem::swap(old, new);
    });
    // A noncreature token (no power or toughness).
    refused(|d| {
        both_now(d, |s| {
            if let Some(p) = s.battlefield.last_mut() {
                p.name = "Treasure".into();
                p.power = None;
                p.toughness = None;
            }
        });
    });
    // Not a state divergence (a decision one is KD-11's only for a decision
    // that reads whether a permanent is tapped, the same on both sides), or
    // the state then is unknown.
    refused(|d| {
        d.kind = DivergenceKind::Decision;
        let mut ask = priority(70, 0);
        ask.tag = "DeclareBlocker".to_owned();
        d.old_decision = Some(ask.clone());
        d.new_decision = Some(ask);
    });
    // A decision of a kind that reads it, with other options than the
    // tapped state explains (mettle-core's offers one the old engine's lacks).
    refused(|d| {
        d.kind = DivergenceKind::Decision;
        let mut old = priority(70, 0);
        old.labels = vec!["Pass".to_owned()];
        let mut new = old.clone();
        new.labels.push("Tap".to_owned());
        d.old_decision = Some(old);
        d.new_decision = Some(new);
    });
    refused(|d| d.kind = DivergenceKind::Ending);
    refused(|d| d.previous_summary = None);
}

#[test] // CR 111.2, CR 614.1d
fn kd_11_not_for_a_nontoken() {
    // The permanent that entered is a card, not a token.
    refused(|d| {
        both_now(d, |s| {
            if let Some(p) = s.battlefield.last_mut() {
                p.token = false;
            }
        });
    });
    // A creature card that was there, P2's Test Bear, is tapped in
    // mettle-core besides the Beast, or instead of it.
    refused(|d| {
        if let Some(s) = &mut d.new_summary {
            s.battlefield[3].tapped = true;
        }
    });
    refused(|d| {
        if let Some(s) = &mut d.new_summary {
            s.battlefield[3].tapped = true;
            if let Some(p) = s.battlefield.last_mut() {
                p.tapped = false;
            }
        }
    });
}

#[test] // CR 111.2, CR 614.1d
fn kd_11_not_without_frost_orb() {
    // No Frost Orb on the battlefield.
    refused(|d| every_summary(d, |s| s.battlefield.retain(|p| p.name != "Test Frost Orb")));
    // Another artifact in its place: Test Orb's static ability is about
    // triggers, not entering tapped.
    refused(|d| {
        every_summary(d, |s| {
            for p in &mut s.battlefield {
                if p.name == "Test Frost Orb" {
                    p.name = "Test Orb".into();
                }
            }
        });
    });
}

#[test] // CR 111.2, CR 614.1d, CR 102.2
fn kd_11_not_for_the_orbs_controller() {
    // The Frost Orb is P2's own: the Beast's controller is no opponent of it.
    refused(|d| {
        every_summary(d, |s| {
            for p in &mut s.battlefield {
                if p.name == "Test Frost Orb" {
                    p.owner = 1;
                    p.controller = 1;
                }
            }
        });
    });
    // The token is P1's, under P1's own Frost Orb.
    refused(|d| {
        both_now(d, |s| {
            if let Some(p) = s.battlefield.last_mut() {
                p.owner = 0;
                p.controller = 0;
            }
        });
    });
}

#[test] // CR 111.2, CR 614.1d
fn kd_11_not_with_other_differences() {
    let new = |d: &mut Divergence, f: &dyn Fn(&mut PublicSummary)| {
        if let Some(s) = &mut d.new_summary {
            f(s);
        }
    };
    // Something else differs as well: a player's life, a hand, the Beast's
    // damage or counters, another permanent's controller, the stack, or a
    // permanent only one state has.
    refused(|d| new(d, &|s| s.players[1].life = 17));
    refused(|d| new(d, &|s| s.players[0].hand.push("Test Forest".into())));
    refused(|d| {
        new(d, &|s| {
            if let Some(p) = s.battlefield.last_mut() {
                p.damage = 1;
            }
        });
    });
    refused(|d| {
        new(d, &|s| {
            if let Some(p) = s.battlefield.last_mut() {
                p.counters = vec![("+1/+1".into(), 1)];
            }
        });
    });
    refused(|d| new(d, &|s| s.battlefield[3].controller = 0));
    refused(|d| new(d, &|s| s.stack.push(common::spell("Test Bolt", 1))));
    refused(|d| new(d, &|s| s.battlefield.push(token("Beast Token", 1, 3, 3))));
}

/// P1 (seat 0) casts Test Frost Orb over Mountains. P2 (seat 1) casts a Test
/// Bear, which enters tapped (CR 614.1d), and a Test Reflection at it: the
/// token copy it makes, a creature token (CR 707.2), enters tapped under
/// P1's Frost Orb in mettle-core, and untapped in the old engine, which
/// applies no replacement effect to a token (plan E4d, decided 15).
fn copy_game() -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        deck(
            &cards,
            &["Test Mountain", "Test Mountain", "Test Frost Orb"],
        ),
        deck(
            &cards,
            &[
                "Test Forest",
                "Test Mountain",
                "Test Mountain",
                "Test Bear",
                "Test Mountain",
                "Test Reflection",
            ],
        ),
    ];
    let spec = GameSpec {
        deck: DeckKind::E4d { land_permille: 400 },
        ..e4c_spec(5)
    };
    let trace = piloted(&cards, &spec, &decks, |d, s| {
        let own_main = s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty();
        let bears = s
            .battlefield
            .iter()
            .filter(|p| p.name == "Test Bear" && p.controller == 1)
            .count();
        let choice = match &d.detail {
            DecisionDetail::Priority { .. } if own_main => {
                labelled(d, "Play ").or_else(|| match d.player {
                    0 if !controls(s, 0, "Test Frost Orb") => labelled(d, "Cast Test Frost Orb"),
                    1 if bears == 0 => labelled(d, "Cast Test Bear"),
                    1 if bears == 1 => labelled(d, "Cast Test Reflection"),
                    _ => None,
                })
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Reflection" => {
                labelled(d, "Target Test Bear")
            }
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    });
    let r = run_game_with_decks(&cards, &spec, &decks, &script_of(&trace));
    (trace, r)
}

#[test] // CR 111.2, CR 614.1d, CR 707.2: KD-11 for a token copy, a test that reproduces it
fn kd_11_a_tapped_token_copy_under_frost_orb_is_explained() {
    let (trace, r) = copy_game();
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-11")),
        "{d:?}"
    );
    let (Some(old), Some(new), Some(before)) =
        (&d.old_summary, &d.new_summary, &d.previous_summary)
    else {
        panic!("{d:?}")
    };
    // Right after the Reflection resolved: P2's token copy of its Bear is
    // tapped in mettle-core only (the Bear itself, a card, entered tapped in
    // both), and the Frost Orb was P1's.
    let copies = |s: &PublicSummary| -> Vec<(u8, bool)> {
        s.battlefield
            .iter()
            .filter(|p| p.name == "Test Bear" && p.token)
            .map(|p| (p.controller, p.tapped))
            .collect()
    };
    assert_eq!(copies(old), [(1, false)], "{old:?}");
    assert_eq!(copies(new), [(1, true)], "{new:?}");
    assert!(copies(before).is_empty(), "{before:?}");
    assert!(controls(new, 0, "Test Frost Orb"), "{new:?}");
    assert!(trace.len() > 10);
}
