//! The known differences of commander and real cards (plan E4f): KD-23's
//! shape for a permanent that left the battlefield (cumulative upkeep) and
//! KD-25 (a phased-out commander counted as controlled), each recognised as
//! exactly its shape and nothing else and reproduced by an E4f game on
//! made-up cards against the old engine (spec §5.9). The game's inputs come
//! from a pilot played on the old engine alone ([`common::pilot_to_end`]).

mod common;

use std::collections::BTreeSet;

use common::{e3_spec, labelled, obj, old_commander_game, pilot_to_end, script_of};
use mettle_parity::cards::{CardSets, card_sets_e4f};
use mettle_parity::decks::e4f_commanders;
use mettle_parity::known::{CONTROL_COMMANDER, CUMULATIVE_UPKEEP, explain};
use mettle_parity::run::{
    DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input, run_game_with_decks,
};
use mettle_parity::snapshot::{ActionSnapshot, DecisionDetail, DecisionSnapshot, PublicSummary};

/// A 2-player E4f game (40 turns) in which seat 0's commander is a Test
/// Commander.
fn e4f_spec() -> GameSpec {
    let cards = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
    let commander = cards
        .new
        .by_name("Test Commander")
        .unwrap_or_else(|| panic!("no Test Commander"));
    let seed = (1..1000)
        .find(|s| e4f_commanders(*s, 0) == [commander.0])
        .unwrap_or_else(|| panic!("no seed"));
    GameSpec {
        players: 2,
        deck: DeckKind::E4f { land_permille: 400 },
        ..e3_spec(seed)
    }
}

/// A 40-card deck cycling through `cycle` (names of the E4f pool).
fn deck(cards: &CardSets, cycle: &[&str]) -> Vec<u32> {
    let ids: Vec<u32> = cycle
        .iter()
        .map(|n| {
            cards
                .new
                .by_name(n)
                .map_or_else(|| panic!("no {n:?} in the E4f pool"), |d| d.0)
        })
        .collect();
    (0..40).map(|i| ids[i % ids.len()]).collect()
}

/// Plays `pilot`'s game with these cycles on the old engine alone, then in
/// lockstep with its inputs as the script.
fn lockstep(
    cycles: [&[&str]; 2],
    mut pilot: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Option<u32>,
) -> GameReport {
    let cards = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
    let decks = [deck(&cards, cycles[0]), deck(&cards, cycles[1])];
    let spec = e4f_spec();
    let commanders = [e4f_commanders(spec.seed, 0), e4f_commanders(spec.seed, 1)];
    let old = old_commander_game(&cards, &spec, &decks, &commanders);
    let trace = pilot_to_end(old, |d, s| Input::Choose(pilot(d, s).unwrap_or(0)));
    run_game_with_decks(&cards, &spec, &decks, &script_of(&trace))
}

/// Whether `player` controls a permanent named `name` in `s`.
fn controls(s: &PublicSummary, player: u8, name: &str) -> bool {
    s.battlefield
        .iter()
        .any(|p| p.controller == player && p.name == name)
}

fn own_main(d: &DecisionSnapshot, s: &PublicSummary) -> bool {
    d.tag == "Priority" && s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty()
}

/// The divergence of `r`, with the kind and explanation asserted.
fn first_divergence(r: GameReport, kind: DivergenceKind, id: &str) -> Divergence {
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!((d.kind, d.explained), (kind, Some(id)), "{d:#?}");
    d
}

/// `d` changed by `change`, which no known difference may explain.
fn refused_from(d: &Divergence, change: impl Fn(&mut Divergence)) {
    let mut d = d.clone();
    change(&mut d);
    assert_eq!(explain(&d), None, "{d:#?}");
}

/// P1 (seat 0) casts a Test Opal, which makes its Test Hoarder a creature,
/// and, with the Hoarder's cumulative upkeep on the stack, casts a Test Bolt
/// at it (with `bolt`): the trigger's permanent is gone when it resolves.
fn destroyed_hoarder_game(bolt: bool) -> GameReport {
    lockstep(
        [
            &[
                "Test Plains",
                "Test Mountain",
                "Test Plains",
                "Test Island",
                "Test Opal",
                "Test Hoarder",
                "Test Bolt",
            ],
            &["Test Mountain"],
        ],
        move |d, s| {
            let upkeep = s
                .stack
                .last()
                .is_some_and(|i| i.name == "Test Hoarder" && i.triggered);
            match &d.detail {
                DecisionDetail::Optional { kind, .. } if d.player == 0 && kind == "PayUnless" => {
                    labelled(d, "Pay")
                }
                DecisionDetail::ChooseTarget { .. } if d.player == 0 => {
                    labelled(d, "Target Test Hoarder")
                }
                DecisionDetail::Priority { .. } if d.player == 0 && upkeep && bolt => {
                    labelled(d, "Cast Test Bolt")
                }
                DecisionDetail::Priority { .. } if d.player == 0 && own_main(d, s) => {
                    labelled(d, "Play ")
                        .or_else(|| {
                            (!controls(s, 0, "Test Opal"))
                                .then(|| labelled(d, "Cast Test Opal"))
                                .flatten()
                        })
                        .or_else(|| {
                            (controls(s, 0, "Test Opal") && !controls(s, 0, "Test Hoarder"))
                                .then(|| labelled(d, "Cast Test Hoarder"))
                                .flatten()
                        })
                }
                _ => None,
            }
        },
    )
}

#[test] // CR 702.24a, CR 603.4, spec §5.9: a test that reproduces it
fn kd_23_asking_to_pay_for_a_destroyed_hoarder_is_explained() {
    let d = first_divergence(
        destroyed_hoarder_game(true),
        DivergenceKind::Decision,
        "KD-23",
    );
    let (Some(o), Some(n), Some(new)) = (&d.old_decision, &d.new_decision, &d.new_summary) else {
        panic!("{d:?}")
    };
    assert_eq!((o.tag.as_str(), n.tag.as_str()), ("Optional", "Priority"));
    assert!(
        new.players[0]
            .graveyard
            .contains(&"Test Hoarder".to_owned())
    );
    assert_eq!(d.new_departed_upkeep, Some(("Test Hoarder".to_owned(), 0)));
    assert_eq!(d.new_phased_upkeep, None);
    refused_from(&d, |d| d.new_departed_upkeep = None);
    refused_from(&d, |d| {
        d.new_departed_upkeep = Some(("Test Hoarder".to_owned(), 1));
    });
    // A payment asked for a source that is not shown as gone without a name.
    let source = |name: &'static str, zone: &'static str| {
        move |d: &mut Divergence| {
            if let Some(DecisionDetail::Optional { source, .. }) =
                d.old_decision.as_mut().map(|o| &mut o.detail)
            {
                *source = obj(name, zone, 0);
            }
        }
    };
    refused_from(&d, source("Test Island", "gone"));
    refused_from(&d, source("?", "Battlefield"));
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[0].life -= 1;
        }
    });
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision {
            (n.player, n.decider) = (1, 1);
        }
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.previous_summary {
            s.stack.clear();
        }
    });
    // A state difference is a phased-out permanent's shape only: the old
    // engine's sacrifice finds nothing of one that left.
    let mut sacrificed = d.clone();
    sacrificed.kind = DivergenceKind::Summary;
    sacrificed.old_summary.clone_from(&d.new_summary);
    if let Some(s) = &mut sacrificed.old_summary {
        s.players[0].graveyard.push("Test Hoarder".to_owned());
    }
    assert_eq!(explain(&sacrificed), None, "{sacrificed:#?}");
    sacrificed.new_departed_upkeep = None;
    sacrificed.new_phased_upkeep = Some(("Test Hoarder".to_owned(), 0, 0));
    assert_eq!(explain(&sacrificed), Some("KD-23"), "{sacrificed:#?}");
    // Without the Bolt, P1 goes on paying in both engines.
    assert_eq!(destroyed_hoarder_game(false).divergence, None);
}

/// P1 (seat 0) casts its Test Commander and then, with `shelter`, a Test
/// Shelter, which phases it out with P1's lands. P2 casts a Test Bolt, and at
/// P1's priority the old engine offers the free cast of a Test Guardianship.
fn guardianship_game(shelter: bool) -> GameReport {
    let mut sheltered = false;
    lockstep(
        [
            &[
                "Test Forest",
                "Test Plains",
                "Test Guardianship",
                "Test Shelter",
                "Test Forest",
            ],
            &["Test Mountain", "Test Bolt"],
        ],
        move |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if d.player == 0 && own_main(d, s) => {
                labelled(d, "Play ").or_else(|| {
                    if !controls(s, 0, "Test Commander") {
                        labelled(d, "Cast Test Commander")
                    } else if shelter && !sheltered {
                        let cast = labelled(d, "Cast Test Shelter");
                        sheltered = cast.is_some();
                        cast
                    } else {
                        None
                    }
                })
            }
            DecisionDetail::Priority { .. } if d.player == 1 && s.stack.is_empty() => {
                let ready = if shelter {
                    sheltered && !s.battlefield.iter().any(|p| p.controller == 0)
                } else {
                    controls(s, 0, "Test Commander")
                };
                labelled(d, "Play ")
                    .or_else(|| ready.then(|| labelled(d, "Cast Test Bolt")).flatten())
            }
            _ => None,
        },
    )
}

#[test] // CR 702.26b, CR 903.3d, spec §5.9: a test that reproduces it
fn kd_25_a_phased_out_commander_is_explained() {
    let d = first_divergence(guardianship_game(true), DivergenceKind::Decision, "KD-25");
    assert_eq!(d.new_phased_commander, vec![0]);
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert!(o.labels.contains(&"Cast Test Guardianship".to_owned()));
    assert!(!n.labels.contains(&"Cast Test Guardianship".to_owned()));
    refused_from(&d, |d| d.new_phased_commander.clear());
    refused_from(&d, |d| d.new_phased_commander = vec![1]);
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[0].life -= 1;
        }
    });
    // An extra option that is not a cast of such a card from the hand.
    let extra = |label: &'static str, name: &'static str, zone: &'static str| {
        move |d: &mut Divergence| {
            if let Some(o) = &mut d.old_decision {
                o.labels.push(label.to_owned());
                if let DecisionDetail::Priority { actions } = &mut o.detail {
                    actions.push(ActionSnapshot::Cast(obj(name, zone, 0)));
                }
            }
        }
    };
    refused_from(&d, extra("Cast Test Bolt", "Test Bolt", "Hand(P1)"));
    refused_from(
        &d,
        extra("Cast Test Guardianship", "Test Guardianship", "Command"),
    );
    // mettle-core offering more than the old engine.
    refused_from(&d, |d| {
        std::mem::swap(&mut d.old_decision, &mut d.new_decision);
    });
    // Without the Shelter both engines offer it.
    assert_eq!(guardianship_game(false).divergence, None);
}

/// The names of the synthetic and real cards whose definition mentions
/// `key`.
fn cards_with(key: &str) -> BTreeSet<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &std::path::Path| {
        std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    };
    let synthetic = read(&root.join("tests/fixtures/synthetic-ir-cards.yaml"));
    let mut names: BTreeSet<String> = synthetic
        .split("\n- name: ")
        .skip(1)
        .filter(|card| card.contains(key))
        .filter_map(|card| card.lines().next())
        .map(str::to_owned)
        .collect();
    let defs = root.join("cards/defs");
    let files = std::fs::read_dir(&defs).unwrap_or_else(|e| panic!("{e}"));
    for file in files {
        let text = read(&file.unwrap_or_else(|e| panic!("{e}")).path());
        if text.contains(key) {
            let name = text
                .lines()
                .find_map(|l| l.strip_prefix("card: "))
                .unwrap_or_else(|| panic!("a card file without a name"));
            names.insert(name.trim_matches('"').to_owned());
        }
    }
    names
}

#[test] // the card lists KD-23 and KD-25 name
fn the_listed_cards_are_the_synthetic_and_real_ones() {
    let listed = |l: &[&str]| -> BTreeSet<String> { l.iter().map(|n| (*n).to_owned()).collect() };
    assert_eq!(listed(CUMULATIVE_UPKEEP), cards_with("cumulative_upkeep"));
    assert_eq!(listed(CONTROL_COMMANDER), cards_with("control_commander"));
}
