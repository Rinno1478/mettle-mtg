//! The known differences of the verified decks' commanders and combat (plan
//! E4h): KD-30 (a shockland that an effect puts onto the battlefield tapped,
//! which the old engine puts there untapped once its 2 life is paid), KD-31
//! (an attacking Test Blossom or Najeela that left before its own attack
//! trigger resolved, whose token mettle-core still makes), KD-26's form of
//! an ability of a permanent the player controls (ruling R-6b), KD-27
//! counting a phased-out creature token, and KD-13's form of a red copy that
//! is not a token (a Test Mimic's) whose damage kills a Test Paladin in the
//! old engine only (ruling R-7a). Each is recognised as exactly its shapes
//! and nothing else, and reproduced by E4h games on made-up cards against
//! the old engine (spec §5.9): a scripted game's inputs come from a pilot
//! played on the old engine alone ([`common::pilot_to_end`]), and three
//! 4-player games with random pilots show the shapes they first appeared in.

mod common;

use std::collections::BTreeSet;

use common::{deck, e3_spec, labelled, old_game_with, pilot_to_end, refused_from, script_of};
use mettle_cards::ir::Ability;
use mettle_parity::cards::{CardSets, card_sets_e4h};
use mettle_parity::known::{ARTIFACT_COUNT_MOXES, BLOSSOM_TOKEN, BLOSSOMS, LIFE_LOSS_WATCHERS};
use mettle_parity::run::{
    DEFAULT_MAX_DECISIONS, DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input,
    Pilots, run_game, run_game_with_decks,
};
use mettle_parity::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, ObjRef, PublicSummary, StepSnapshot,
    TargetRef,
};
use mettle_parity::suite::{e4h, select};

const TRITON: &str = "Test Triton";
const SHOCK: &str = "Test Shock Grave";
const BLOSSOM: &str = "Test Blossom";
const ORCHARD: &str = "Test Orchard";
const CAVERNS: &str = "Test Caverns";
const MASTERMIND: &str = "Test Mastermind";

/// A pilot of the old engine's game: the input at a decision, the state
/// being the summary.
type Pilot<'a> = dyn FnMut(&DecisionSnapshot, &PublicSummary) -> Option<u32> + 'a;

/// A game (40 turns, 20 life, no commanders) of the E4h pool, one seat for
/// each of these decks (each a deck of 40 cards: a list of 40 names, or a
/// cycle of fewer), with `seed`, played by `pilot` on the old engine alone
/// and then in lockstep. A decision the pilot leaves is the first option.
fn e4h_game(decks: &[&[&str]], seed: u64, pilot: &mut Pilot) -> GameReport {
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let decks: Vec<Vec<u32>> = decks.iter().map(|d| deck(&cards, d)).collect();
    let spec = spec(seed, decks.len());
    let old = old_game_with(&cards, &spec, &decks);
    let trace = pilot_to_end(old, |d, s| Input::Choose(pilot(d, s).unwrap_or(0)));
    run_game_with_decks(&cards, &spec, &decks, &script_of(&trace))
}

fn spec(seed: u64, players: usize) -> GameSpec {
    GameSpec {
        players,
        ..e3_spec(seed)
    }
}

fn own_main(d: &DecisionSnapshot, s: &PublicSummary) -> bool {
    d.tag == "Priority" && s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty()
}

/// Whether `player` controls a permanent named `name` in `s`.
fn controls(s: &PublicSummary, player: u8, name: &str) -> bool {
    s.battlefield
        .iter()
        .any(|p| p.controller == player && p.name == name)
}

/// The divergence of `r`, with its kind and explanation asserted.
fn divergence_of(r: GameReport, kind: DivergenceKind, id: &str) -> Divergence {
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!((d.kind, d.explained), (kind, Some(id)), "{d:#?}");
    d
}

/// Asserts that `r` agrees to its end.
fn agrees(r: &GameReport) {
    assert!(r.divergence.is_none(), "{:#?}", r.divergence);
    assert!(r.end.is_some());
}

/// When P1 activates Test Triton.
#[derive(Clone, Copy)]
enum When {
    /// In its own main phase.
    OwnTurn,
    /// When it has priority in P2's turn.
    OpponentsTurn,
}

/// P1 (seat 0) plays a deck of Test Triton, Test Forest, Test Island and
/// Test Shock Grave, P2 one of Test Swamps. P1 plays a land each turn and
/// casts a Triton when it controls none, and activates it (`when`), keeping
/// a Shock Grave on top when it scries and putting anything else on the
/// bottom. Asked to pay 2 life for a Shock Grave the Triton puts onto the
/// battlefield, P1 pays if `pay`; one it plays enters tapped.
fn triton_game(when: When, pay: bool) -> GameReport {
    triton_game_with(&[TRITON, "Test Forest", "Test Island", SHOCK], 1, when, pay)
}

/// [`triton_game`] with P1's deck `p1` and `seed`.
fn triton_game_with(p1: &[&str], seed: u64, when: When, pay: bool) -> GameReport {
    e4h_game(&[p1, &["Test Swamp"]], seed, &mut |d, s| match d.player {
        0 if own_main(d, s) => labelled(d, "Play ")
            .or_else(|| {
                (!controls(s, 0, TRITON))
                    .then(|| labelled(d, "Cast Test Triton"))
                    .flatten()
            })
            .or_else(|| {
                matches!(when, When::OwnTurn)
                    .then(|| labelled(d, "Activate Test Triton"))
                    .flatten()
            }),
        0 if d.tag == "Priority" && s.active == 1 && s.stack.is_empty() => {
            matches!(when, When::OpponentsTurn)
                .then(|| labelled(d, "Activate Test Triton"))
                .flatten()
        }
        0 => match &d.detail {
            DecisionDetail::ChooseCard { purpose, cards, .. } if purpose == "PutOnBottom" => {
                let shock = cards.iter().flatten().any(|c| c.name == SHOCK);
                (!shock).then(|| labelled(d, "Put on bottom")).flatten()
            }
            DecisionDetail::Optional { source, kind } if kind == "IfDoes" => {
                let effect = source.zone.starts_with("Library");
                labelled(d, if effect && pay { "Yes" } else { "No" })
            }
            _ => None,
        },
        _ => (own_main(d, s)).then(|| labelled(d, "Play ")).flatten(),
    })
}

/// The place in both engines' battlefields of the permanent whose tapped
/// state alone differs: untapped in the old engine, tapped in mettle-core.
fn the_tapped_land(d: &Divergence) -> usize {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:#?}")
    };
    assert_eq!(old.battlefield.len(), new.battlefield.len(), "{d:#?}");
    let differ: Vec<usize> = (0..old.battlefield.len())
        .filter(|i| old.battlefield[*i] != new.battlefield[*i])
        .collect();
    let [at] = differ[..] else {
        panic!("{differ:?}")
    };
    let (o, n) = (&old.battlefield[at], &new.battlefield[at]);
    assert_eq!((o.name.as_str(), o.tapped, n.tapped), (SHOCK, false, true));
    at
}

#[test] // CR 614.1c, CR 616.1f, CR 110.5b: a test that reproduces it
fn kd_30_reproduces() {
    // Test Triton puts the Shock Grave on top onto the battlefield tapped,
    // and P1 pays 2 life for it: mettle-core keeps it tapped, the old engine
    // has it enter untapped, and then offers its mana abilities.
    let d = divergence_of(
        triton_game(When::OwnTurn, true),
        DivergenceKind::Decision,
        "KD-30",
    );
    let at = the_tapped_land(&d);
    assert_eq!(d.old_paid_entries, [(at, true)]);
    let (Some(o), Some(n), Some(previous)) = (&d.old_decision, &d.new_decision, &d.previous) else {
        panic!("{d:#?}")
    };
    assert_eq!(
        (o.tag.as_str(), n.tag.as_str(), o.player),
        ("Priority", "Priority", 0)
    );
    assert!(
        o.labels.len() > n.labels.len()
            && o.labels
                .iter()
                .filter(|l| !n.labels.contains(l))
                .all(|l| l.starts_with("Tap Test Shock Grave for ")),
        "{o:#?} {n:#?}"
    );
    assert_eq!(
        previous.detail,
        DecisionDetail::Optional {
            source: ObjRef {
                name: SHOCK.to_owned(),
                zone: "Library(P1)".to_owned(),
                index: 0,
            },
            kind: "IfDoes".to_owned(),
        }
    );
    refused_outside_kd_30(&d, at);
}

#[test] // CR 614.1c, CR 616.1f, CR 110.5b: a test that reproduces it
fn kd_30_reproduces_in_an_opponents_turn() {
    // The same in P2's turn: P2 gets priority next with the same options,
    // and only the states differ.
    let d = divergence_of(
        triton_game(When::OpponentsTurn, true),
        DivergenceKind::Summary,
        "KD-30",
    );
    let at = the_tapped_land(&d);
    assert_eq!(d.old_paid_entries, [(at, true)]);
    assert_eq!(d.old_summary.as_ref().map(|s| s.active), Some(1), "{d:#?}");
    refused_outside_kd_30(&d, at);
}

/// Changes to the KD-30 divergence `d` (its land at `at`) that no known
/// difference may explain.
fn refused_outside_kd_30(d: &Divergence, at: usize) {
    // The old log shows no paid entry, one by a move that was not tapped,
    // one of another place, or two.
    refused_from(d, |d| d.old_paid_entries.clear());
    refused_from(d, |d| d.old_paid_entries = vec![(at, false)]);
    refused_from(d, |d| d.old_paid_entries = vec![(at + 1, true)]);
    refused_from(d, |d| d.old_paid_entries = vec![(at, true), (at, true)]);
    // P1 did not pay, or was asked something else, or about another land.
    refused_from(d, |d| d.last_input = Some(Input::Choose(0)));
    refused_from(d, |d| d.last_input = Some(Input::Concede));
    refused_from(d, |d| {
        if let Some(DecisionDetail::Optional { kind, .. }) =
            d.previous.as_mut().map(|p| &mut p.detail)
        {
            "May".clone_into(kind);
        }
    });
    refused_from(d, |d| {
        if let Some(DecisionDetail::Optional { source, .. }) =
            d.previous.as_mut().map(|p| &mut p.detail)
        {
            "Test Island".clone_into(&mut source.name);
        }
    });
    refused_from(d, |d| {
        if let Some(p) = &mut d.previous {
            p.player = 1;
        }
    });
    // Another land's tapped state differs too, or instead.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary
            && let Some(x) = s.battlefield.iter_mut().find(|p| p.name != SHOCK)
        {
            x.tapped = !x.tapped;
        }
    });
    refused_from(d, |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[at].tapped = false;
        }
        if let Some(s) = &mut d.new_summary
            && let Some(x) = s
                .battlefield
                .iter_mut()
                .find(|p| p.name != SHOCK && !p.tapped)
        {
            x.tapped = true;
        }
    });
    // The other way round: tapped in the old engine.
    refused_from(d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield[at].tapped = true;
        }
        if let Some(s) = &mut d.new_summary {
            s.battlefield[at].tapped = false;
        }
    });
    // Something else differs too.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[0].life -= 1;
        }
    });
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.battlefield[at].counters.push(("luck".to_owned(), 1));
        }
    });
    // Not a decision or state divergence.
    refused_from(d, |d| d.kind = DivergenceKind::Ending);
    if d.kind == DivergenceKind::Decision {
        refused_outside_kd_30_decision(d, at);
    }
}

/// The changes of [`refused_outside_kd_30`] to the decision form's
/// decisions.
fn refused_outside_kd_30_decision(d: &Divergence, at: usize) {
    let old_extras = |d: &mut Divergence, f: &dyn Fn(&mut ActionSnapshot, &mut String)| {
        let Some(o) = &mut d.old_decision else { return };
        let DecisionDetail::Priority { actions } = &mut o.detail else {
            return;
        };
        for (a, l) in actions.iter_mut().zip(&mut o.labels) {
            if matches!(a, ActionSnapshot::ActivateMana { source, .. } if source.index == at) {
                f(a, l);
            }
        }
    };
    // An extra of another place, or of another kind, or labelled otherwise.
    refused_from(d, |d| {
        old_extras(d, &|a, _| {
            if let ActionSnapshot::ActivateMana { source, .. } = a {
                source.index += 1;
            }
        });
    });
    refused_from(d, |d| {
        old_extras(d, &|a, _| {
            if let ActionSnapshot::ActivateMana { source, ability } = a {
                *a = ActionSnapshot::Activate {
                    source: source.clone(),
                    ability: *ability,
                };
            }
        });
    });
    refused_from(d, |d| old_extras(d, &|_, l| "Pass".clone_into(l)));
    // mettle-core offers them too, or offers one more.
    refused_from(d, |d| d.new_decision.clone_from(&d.old_decision));
    refused_from(d, |d| {
        if let Some(n) = &mut d.new_decision
            && let DecisionDetail::Priority { actions } = &mut n.detail
        {
            actions.push(ActionSnapshot::Pass);
            n.labels.push("Pass".to_owned());
        }
    });
    // Another asker, or another kind of decision.
    refused_from(d, |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            x.player = 1;
            x.decider = 1;
        }
    });
    refused_from(d, |d| {
        if let Some(n) = &mut d.new_decision {
            n.id += 1;
        }
    });
    refused_from(d, |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            "Optional".clone_into(&mut x.tag);
        }
    });
}

/// P1's deck in [`kd_30_reproduces_with_what_only_the_land_pays`]: that of
/// [`triton_game`] with a Test Scry.
const TRITON_SCRY: &[&str] = &[TRITON, "Test Forest", "Test Island", SHOCK, "Test Scry"];

/// The old engine's options at the decision divergence `d` that mettle-core
/// does not offer, by label, with their places among the old ones.
fn old_extras(d: &Divergence) -> Vec<(usize, &str)> {
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:#?}")
    };
    let mut kept = n.labels.iter().peekable();
    let mut out = Vec::new();
    for (i, l) in o.labels.iter().enumerate() {
        if kept.peek() == Some(&l) {
            kept.next();
        } else {
            out.push((i, l.as_str()));
        }
    }
    out
}

#[test] // CR 614.1c, CR 616.1f, CR 601.2h: a test that reproduces it
fn kd_30_reproduces_with_what_only_the_land_pays() {
    // As in kd_30_reproduces, the Triton's {4} taps P1's other lands: the
    // old engine, its Shock Grave untapped, also offers the Test Scry in
    // P1's hand, whose {U} only that land can pay (seen with real cards in
    // the E4h gates, Task 9).
    let d = divergence_of(
        triton_game_with(TRITON_SCRY, 37, When::OwnTurn, true),
        DivergenceKind::Decision,
        "KD-30",
    );
    let at = the_tapped_land(&d);
    let extras = old_extras(&d);
    let labels: Vec<&str> = extras.iter().map(|(_, l)| *l).collect();
    assert_eq!(
        labels,
        [
            "Cast Test Scry",
            "Tap Test Shock Grave for {U}",
            "Tap Test Shock Grave for {B}"
        ],
        "{d:#?}"
    );
    let bound: Vec<usize> = (0..d.old_land_bound.len())
        .filter(|i| d.old_land_bound[*i])
        .collect();
    assert_eq!(bound, [extras[0].0], "{d:#?}");
    refused_outside_kd_30(&d, at);
    // The Scry payable some other way, or read from no copy.
    refused_from(&d, |d| d.old_land_bound.iter_mut().for_each(|b| *b = false));
    refused_from(&d, |d| d.old_land_bound.clear());
    // The Scry alone: the land's own mana abilities are not among the extras.
    refused_from(&d, |d| {
        let places: Vec<usize> = old_extras(d).iter().skip(1).map(|(i, _)| *i).collect();
        let Some(o) = &mut d.old_decision else { return };
        let DecisionDetail::Priority { actions } = &mut o.detail else {
            return;
        };
        for i in places.into_iter().rev() {
            actions.remove(i);
            o.labels.remove(i);
            d.old_land_bound.remove(i);
        }
    });
}

/// P1's deck in [`kd_30_a_phyrexian_symbol_paid_with_life_is_not_the_lands`]:
/// that of [`triton_game`] with a Test Probe.
const TRITON_PROBE: &[&str] = &[TRITON, "Test Forest", "Test Island", SHOCK, "Test Probe"];

#[test] // CR 107.4f, CR 601.2b, CR 601.2h: how a symbol is paid is chosen before the mana
fn kd_30_a_phyrexian_symbol_paid_with_life_is_not_the_lands() {
    // P1's Test Probe in hand costs {U/P}: {U}, which only the Shock Grave
    // makes now, or 2 life. The old engine asks which before it asks for the
    // mana, {U} first. Paid with 2 life it needs no land, so it is not the
    // land's, and mettle-core, the land tapped, still offers it.
    let d = divergence_of(
        triton_game_with(TRITON_PROBE, 37, When::OwnTurn, true),
        DivergenceKind::Decision,
        "KD-30",
    );
    let at = the_tapped_land(&d);
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:#?}")
    };
    let probe = |labels: &[String]| labels.iter().position(|l| l == "Cast Test Probe");
    let (Some(i), Some(j)) = (probe(&o.labels), probe(&n.labels)) else {
        panic!("{d:#?}")
    };
    assert_eq!(d.old_land_bound.get(i), Some(&false), "{d:#?}");
    refused_outside_kd_30(&d, at);
    // mettle-core does not offer it: an error of mettle-core's, which no
    // known difference may explain.
    refused_from(&d, |d| {
        let Some(n) = &mut d.new_decision else { return };
        let DecisionDetail::Priority { actions } = &mut n.detail else {
            return;
        };
        actions.remove(j);
        n.labels.remove(j);
    });
}

#[test] // CR 601.2h, CR 602.2b: the twins of the land
fn kd_30_reproduces_with_its_twins() {
    // P1 has two more Shock Graves untapped, which the old engine's plans take
    // as one source with the land, in order: the Triton's {4}, which every
    // plan pays with all three and the Forest, is the land's to pay, and
    // the Scry's {U}, which either of the others can pay, is not.
    let d = divergence_of(
        triton_game_with(TRITON_SCRY, 42, When::OwnTurn, true),
        DivergenceKind::Decision,
        "KD-30",
    );
    let at = the_tapped_land(&d);
    let Some(o) = &d.old_decision else {
        panic!("{d:#?}")
    };
    let untapped = |s: &Option<PublicSummary>| {
        s.iter()
            .flat_map(|s| &s.battlefield)
            .filter(|p| p.name == SHOCK && !p.tapped)
            .count()
    };
    assert_eq!((untapped(&d.old_summary), untapped(&d.new_summary)), (3, 2));
    let bound: Vec<&str> = (0..d.old_land_bound.len())
        .filter(|i| d.old_land_bound[*i])
        .map(|i| o.labels[i].as_str())
        .collect();
    assert_eq!(bound, ["Activate Test Triton ability 1"], "{d:#?}");
    assert!(o.labels.iter().any(|l| l == "Cast Test Scry"), "{o:#?}");
    refused_outside_kd_30(&d, at);
    refused_from(&d, |d| d.old_land_bound.iter_mut().for_each(|b| *b = false));
}

/// P1's deck in [`kd_30_reproduces_when_the_plans_reach_the_cap`]: that of
/// [`triton_game`] with a Test Confluence, a Test Petal and a Test Prism
/// Bird.
const TRITON_BIRDS: &[&str] = &[
    TRITON,
    "Test Confluence",
    "Test Petal",
    "Test Prism Bird",
    SHOCK,
    "Test Forest",
    "Test Island",
];

#[test] // CR 601.2g, CR 601.2h, CR 602.2b: a list of plans at its most
fn kd_30_reproduces_when_the_plans_reach_the_cap() {
    // P1 also casts each Test Petal and Test Prism Bird it can. Its three
    // untapped Birds, which add any color and which the old engine's plans
    // take as one group (35 ways for the three), and the Shock Grave are
    // the only sources it pays with (the Petal's and the Confluence's costs
    // are more than {T}), so the old engine lists 32 plans, its most, for
    // the Triton's {4}, each with the land; paying by hand, no way that
    // leaves the land out pays it (seen with Thrasios in the E4h real-card
    // gate, Task 9).
    let r = e4h_game(
        &[TRITON_BIRDS, &["Test Swamp"]],
        6,
        &mut |d, s| match d.player {
            0 if own_main(d, s) => labelled(d, "Play ")
                .or_else(|| labelled(d, "Cast Test Petal"))
                .or_else(|| labelled(d, "Cast Test Prism Bird"))
                .or_else(|| {
                    (!controls(s, 0, TRITON))
                        .then(|| labelled(d, "Cast Test Triton"))
                        .flatten()
                })
                .or_else(|| labelled(d, "Activate Test Triton")),
            0 => match &d.detail {
                DecisionDetail::ChooseCard { purpose, cards, .. } if purpose == "PutOnBottom" => {
                    let shock = cards.iter().flatten().any(|c| c.name == SHOCK);
                    (!shock).then(|| labelled(d, "Put on bottom")).flatten()
                }
                DecisionDetail::Optional { source, kind } if kind == "IfDoes" => labelled(
                    d,
                    if source.zone.starts_with("Library") {
                        "Yes"
                    } else {
                        "No"
                    },
                ),
                _ => None,
            },
            _ => (own_main(d, s)).then(|| labelled(d, "Play ")).flatten(),
        },
    );
    let d = divergence_of(r, DivergenceKind::Decision, "KD-30");
    let at = the_tapped_land(&d);
    let Some(o) = &d.old_decision else {
        panic!("{d:#?}")
    };
    let birds = d.old_summary.iter().flat_map(|s| &s.battlefield);
    let birds = birds
        .filter(|p| p.name == "Test Prism Bird" && p.controller == 0 && !p.tapped)
        .count();
    assert_eq!(birds, 3, "{d:#?}");
    let bound: Vec<&str> = (0..d.old_land_bound.len())
        .filter(|i| d.old_land_bound[*i])
        .map(|i| o.labels[i].as_str())
        .collect();
    assert_eq!(bound, ["Activate Test Triton ability 1"], "{d:#?}");
    assert!(
        old_extras(&d)
            .iter()
            .any(|(_, l)| *l == "Activate Test Triton ability 1"),
        "{d:#?}"
    );
    refused_outside_kd_30(&d, at);
    refused_from(&d, |d| d.old_land_bound.iter_mut().for_each(|b| *b = false));
}

#[test] // CR 614.1c, CR 110.5b: what KD-30 is not
fn kd_30_negatives() {
    // Not paid: the land enters tapped in both engines.
    agrees(&triton_game(When::OwnTurn, false));
    // A move that is not tapped: Test Fetch puts the Shock Grave onto the
    // battlefield, P1 pays, and it is untapped in both engines.
    let mut asked = 0;
    let r = e4h_game(
        &[&["Test Fetch", SHOCK, "Test Forest"], &["Test Swamp"]],
        1,
        &mut |d, s| match d.player {
            0 if own_main(d, s) => labelled(d, "Play Test Fetch")
                .or_else(|| labelled(d, "Activate Test Fetch"))
                .or_else(|| labelled(d, "Play ")),
            0 => match &d.detail {
                DecisionDetail::ChooseCard { purpose, .. } if purpose == "Search" => {
                    labelled(d, &format!("Find {SHOCK}"))
                        .or_else(|| labelled(d, &format!("Take {SHOCK}")))
                }
                DecisionDetail::Optional { source, kind } if kind == "IfDoes" => {
                    if source.zone.starts_with("Library") {
                        asked += 1;
                        labelled(d, "Yes")
                    } else {
                        labelled(d, "No")
                    }
                }
                _ => None,
            },
            _ => (own_main(d, s)).then(|| labelled(d, "Play ")).flatten(),
        },
    );
    assert!(asked > 0);
    agrees(&r);
}

/// What P2 does with its Test Bolt in [`blossom_game`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bolt {
    /// Nothing.
    Keep,
    /// Deals 3 damage to the Test Blossom while the trigger of its attack is
    /// on the stack.
    TheBlossom,
    /// Deals 3 damage to an attacking Warrior token while the triggers of
    /// its attack and the Blossom's are on the stack.
    TheToken,
}

/// P1 (seat 0) plays a deck of Test Blossom and Test Mountains, P2 one of
/// Test Bolt and Test Mountains, and in a game of 3 `players` P3 one of
/// Test Mountains. P1 casts a Blossom when it controls none, attacks the
/// first player it may with every creature it can and makes the token each
/// time it may; P2 uses its Bolts as `bolt` says. The second number is how
/// many Bolts P2 aimed at a Warrior token.
fn blossom_game(bolt: Bolt, players: usize) -> (GameReport, u32) {
    blossom_game_at(bolt, players, 0, 1)
}

/// [`blossom_game`] with the Blossom's deck in seat `blossom` and the
/// Bolt's in seat `bolter`; the other seat, if any, plays Test Mountains.
fn blossom_game_at(bolt: Bolt, players: usize, blossom: u8, bolter: u8) -> (GameReport, u32) {
    let mut at_tokens = 0;
    let decks: Vec<&[&str]> = (0..players)
        .map(|p| -> &[&str] {
            match u8::try_from(p) {
                Ok(p) if p == blossom => &[BLOSSOM, "Test Mountain", "Test Mountain"],
                Ok(p) if p == bolter => &["Test Bolt", "Test Mountain"],
                _ => &["Test Mountain"],
            }
        })
        .collect();
    let r = e4h_game(&decks, 1, &mut |d, s| {
        let trigger = s
            .stack
            .last()
            .is_some_and(|t| t.triggered && t.name == BLOSSOM);
        let token = s
            .battlefield
            .iter()
            .any(|p| p.name == BLOSSOM_TOKEN && p.attacking.is_some());
        let triggers = s.stack.iter().filter(|t| t.triggered).count();
        match d.player {
            p if p == blossom && own_main(d, s) => labelled(d, "Play ").or_else(|| {
                (!controls(s, blossom, BLOSSOM))
                    .then(|| labelled(d, "Cast Test Blossom"))
                    .flatten()
            }),
            p if p == blossom => match &d.detail {
                DecisionDetail::DeclareAttacker { creature, .. } => {
                    labelled(d, &format!("{} attacks", creature.name))
                }
                DecisionDetail::Optional { kind, .. } if kind == "May" => labelled(d, "Yes"),
                _ => None,
            },
            p if p == bolter && own_main(d, s) => labelled(d, "Play "),
            p if p == bolter && d.tag == "Priority" && trigger => match bolt {
                Bolt::TheBlossom => labelled(d, "Cast Test Bolt"),
                Bolt::TheToken if token && triggers > 1 => labelled(d, "Cast Test Bolt"),
                _ => None,
            },
            p if p == bolter && d.tag == "ChooseTarget" => match bolt {
                Bolt::TheToken => {
                    at_tokens += 1;
                    labelled(d, &format!("Target {BLOSSOM_TOKEN}"))
                }
                _ => labelled(d, &format!("Target {BLOSSOM}")),
            },
            _ => None,
        }
    });
    (r, at_tokens)
}

#[test] // CR 608.2h, CR 113.7a: a test that reproduces it
fn kd_31_reproduces() {
    // P2 bolts the attacking Test Blossom while the trigger of its attack is
    // on the stack, and P1 makes the token: mettle-core makes it under the
    // Blossom's last known controller, attacking P2; the old engine makes
    // none.
    let d = divergence_of(
        blossom_game(Bolt::TheBlossom, 2).0,
        DivergenceKind::Summary,
        "KD-31",
    );
    let (Some(old), Some(new), Some(previous), Some(before)) = (
        &d.old_summary,
        &d.new_summary,
        &d.previous,
        &d.previous_summary,
    ) else {
        panic!("{d:#?}")
    };
    assert_eq!(new.battlefield.len(), old.battlefield.len() + 1);
    let token = new.battlefield.last().unwrap_or_else(|| panic!("{d:#?}"));
    assert_eq!(
        (
            token.name.as_str(),
            token.token,
            token.controller,
            token.attacking
        ),
        (BLOSSOM_TOKEN, true, 0, Some(1))
    );
    assert!(!old.battlefield.iter().any(|p| p.name == BLOSSOM));
    assert_eq!(
        (previous.tag.as_str(), &previous.labels[..], d.last_input),
        (
            "Optional",
            &["No".to_owned(), "Yes".to_owned()][..],
            Some(Input::Choose(1))
        )
    );
    let top = before.stack.last().unwrap_or_else(|| panic!("{d:#?}"));
    assert_eq!(
        (top.name.as_str(), top.ability, top.triggered),
        (BLOSSOM, Some(0), true)
    );
    refused_outside_kd_31(&d);
}

#[test] // CR 608.2h, CR 113.7a, CR 508.4: a test that reproduces it
fn kd_31_reproduces_in_a_pod() {
    // The same with three players: mettle-core asks P1 which of its two
    // opponents the token attacks as it enters, while the trigger still
    // resolves; the old engine, with no token, asks something else.
    let d = divergence_of(
        blossom_game(Bolt::TheBlossom, 3).0,
        DivergenceKind::Decision,
        "KD-31",
    );
    let (Some(old), Some(new), Some(n)) = (&d.old_summary, &d.new_summary, &d.new_decision) else {
        panic!("{d:#?}")
    };
    let at = old.battlefield.len();
    assert_eq!(
        (n.tag.as_str(), n.cr.as_str(), n.player, &n.labels[..]),
        (
            "ChooseAttacked",
            "508.4",
            0,
            &[
                format!("{BLOSSOM_TOKEN} attacks P2"),
                format!("{BLOSSOM_TOKEN} attacks P3")
            ][..]
        )
    );
    assert_eq!(
        n.detail,
        DecisionDetail::ChooseAttacked {
            creature: ObjRef {
                name: BLOSSOM_TOKEN.to_owned(),
                zone: "Battlefield".to_owned(),
                index: at,
            },
            players: vec![1, 2],
        }
    );
    assert_eq!(new.stack.len(), old.stack.len() + 1);
    refused_outside_kd_31(&d);
    let choose = |d: &mut Divergence, f: &dyn Fn(&mut DecisionSnapshot)| {
        if let Some(n) = &mut d.new_decision {
            f(n);
        }
    };
    // Another question, or of another rule, or for another player.
    refused_from(&d, |d| choose(d, &|n| "Priority".clone_into(&mut n.tag)));
    refused_from(&d, |d| choose(d, &|n| "508.1a".clone_into(&mut n.cr)));
    refused_from(&d, |d| choose(d, &|n| n.player = 1));
    refused_from(&d, |d| choose(d, &|n| n.id += 1));
    // Its options are not the opponents, in seat order, or its labels not
    // theirs, or its creature another.
    let attacked = |d: &mut Divergence, f: &dyn Fn(&mut ObjRef, &mut Vec<u8>)| {
        choose(d, &|n| {
            if let DecisionDetail::ChooseAttacked { creature, players } = &mut n.detail {
                f(creature, players);
            }
        });
    };
    refused_from(&d, |d| attacked(d, &|_, p| p.reverse()));
    refused_from(&d, |d| attacked(d, &|_, p| p.truncate(1)));
    refused_from(&d, |d| attacked(d, &|c, _| c.index -= 1));
    refused_from(&d, |d| choose(d, &|n| n.labels.reverse()));
    // The trigger is not on top of mettle-core's stack, or another is.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.stack.pop();
        }
    });
    refused_from(&d, |d| {
        if let Some(t) = d.new_summary.as_mut().and_then(|s| s.stack.last_mut()) {
            t.controller = 1;
        }
    });
    // A state divergence with a token that attacks no one.
    refused_from(&d, |d| d.kind = DivergenceKind::Summary);
}

#[test] // CR 608.2h, CR 113.7a, CR 508.4, CR 103.1: in another seat
fn kd_31_reproduces_in_a_later_seat() {
    // The same with the Blossom's player in seat 1 (P2) and the Bolt's in
    // seat 0: mettle-core lists P2's opponents in turn order from P2, the
    // active player (seen with Najeela in the E4g real-card gate, Task 9).
    let d = divergence_of(
        blossom_game_at(Bolt::TheBlossom, 3, 1, 0).0,
        DivergenceKind::Decision,
        "KD-31",
    );
    let (Some(old), Some(n)) = (&d.old_summary, &d.new_decision) else {
        panic!("{d:#?}")
    };
    assert_eq!(
        (old.active, n.player, &n.labels[..]),
        (
            1,
            1,
            &[
                format!("{BLOSSOM_TOKEN} attacks P3"),
                format!("{BLOSSOM_TOKEN} attacks P1")
            ][..]
        )
    );
    assert!(
        matches!(&n.detail, DecisionDetail::ChooseAttacked { players, .. } if *players == [2, 0]),
        "{n:#?}"
    );
    refused_outside_kd_31(&d);
    // In seat order instead.
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision
            && let DecisionDetail::ChooseAttacked { players, .. } = &mut n.detail
        {
            players.reverse();
            n.labels.reverse();
        }
    });
}

/// Changes to the KD-31 divergence `d` that no known difference may explain.
fn refused_outside_kd_31(d: &Divergence) {
    let token = |d: &mut Divergence, f: &dyn Fn(&mut mettle_parity::snapshot::PermanentSummary)| {
        if let Some(t) = d
            .new_summary
            .as_mut()
            .and_then(|s| s.battlefield.last_mut())
        {
            f(t);
        }
    };
    // P1 answered no, or something else was asked.
    refused_from(d, |d| d.last_input = Some(Input::Choose(0)));
    refused_from(d, |d| {
        if let Some(DecisionDetail::Optional { kind, .. }) =
            d.previous.as_mut().map(|p| &mut p.detail)
        {
            "IfDoes".clone_into(kind);
        }
    });
    // The source is still where it was.
    refused_from(d, |d| {
        if let Some(DecisionDetail::Optional { source, .. }) =
            d.previous.as_mut().map(|p| &mut p.detail)
        {
            "Battlefield".clone_into(&mut source.zone);
        }
    });
    // The ability is another one, or another card's, or another player's.
    let top = |d: &mut Divergence, f: &dyn Fn(&mut mettle_parity::snapshot::StackSummary)| {
        if let Some(t) = d.previous_summary.as_mut().and_then(|s| s.stack.last_mut()) {
            f(t);
        }
    };
    refused_from(d, |d| top(d, &|t| t.ability = Some(1)));
    refused_from(d, |d| top(d, &|t| t.triggered = false));
    refused_from(d, |d| {
        top(d, &|t| "Test Mirror Breaker".clone_into(&mut t.name));
    });
    refused_from(d, |d| top(d, &|t| t.controller ^= 1));
    // The extra permanent is not that token, or is not the controller's, or
    // does not attack an opponent.
    refused_from(d, |d| token(d, &|t| t.token = false));
    refused_from(d, |d| {
        token(d, &|t| "Test Mountain".clone_into(&mut t.name));
    });
    refused_from(d, |d| token(d, &|t| t.controller ^= 1));
    refused_from(d, |d| token(d, &|t| t.owner ^= 1));
    if d.kind == DivergenceKind::Summary {
        refused_from(d, |d| token(d, &|t| t.attacking = None));
        refused_from(d, |d| token(d, &|t| t.attacking = Some(0)));
        // A third player still in the game: with two opponents, mettle-core
        // asks which one the token attacks (CR 508.4), so a token attacking
        // one unasked is no KD-31.
        refused_from(d, |d| {
            for s in [&mut d.old_summary, &mut d.new_summary]
                .into_iter()
                .flatten()
            {
                let mut third = s.players[1].clone();
                third.in_game = true;
                s.players.push(third);
            }
        });
        // Not a state divergence.
        refused_from(d, |d| d.kind = DivergenceKind::Decision);
    }
    refused_from(d, |d| token(d, &|t| t.tapped = false));
    refused_from(d, |d| token(d, &|t| t.power = Some(2)));
    refused_from(d, |d| token(d, &|t| t.damage = 1));
    // Two extra permanents, or one in the old engine, or none.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary
            && let Some(t) = s.battlefield.last().cloned()
        {
            s.battlefield.push(t);
        }
    });
    refused_from(d, |d| {
        std::mem::swap(&mut d.old_summary, &mut d.new_summary);
    });
    refused_from(d, |d| d.new_summary.clone_from(&d.old_summary));
    // Something else differs too.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[1].life -= 1;
        }
    });
    // Neither a state nor a decision divergence.
    refused_from(d, |d| d.kind = DivergenceKind::Ending);
}

#[test] // CR 608.2h, plan E4h decided 4: what KD-31 is not
fn kd_31_negatives() {
    // The Blossom stays: both engines make the token.
    let (kept, _) = blossom_game(Bolt::Keep, 2);
    assert!(kept.entered_attacking > 0, "{kept:#?}");
    agrees(&kept);
    // A Warrior that is not the source leaves: neither makes one for its
    // trigger (decided 4 of plan E4h), and both make one for the Blossom's.
    let (token, at_tokens) = blossom_game(Bolt::TheToken, 2);
    assert!(at_tokens > 0);
    agrees(&token);
}

/// The cards of `cards` and `cards/defs` with a triggered ability on a
/// creature's attack that makes a token attacking under the triggering
/// creature's controller, each with that ability's place among its
/// abilities.
fn blossoms(cards: &CardSets) -> BTreeSet<(String, u8)> {
    let at = |abilities: &[Ability]| -> Vec<u8> {
        (0..abilities.len())
            .filter(|i| {
                let Ability::Triggered(x) = &abilities[*i] else {
                    return false;
                };
                let v = serde_json::to_value(x).unwrap_or_else(|e| panic!("{e}"));
                let token = v.pointer("/effect/may/create_token");
                v.pointer("/trigger/attacks").is_some()
                    && token.and_then(|t| t.get("attacking")) == Some(&serde_json::json!(true))
                    && token.and_then(|t| t.pointer("/controller/controller_of"))
                        == Some(&serde_json::json!("triggering"))
            })
            .filter_map(|i| u8::try_from(i).ok())
            .collect()
    };
    let mut out = BTreeSet::new();
    for (_, def) in cards.old.iter() {
        for i in at(&def.abilities) {
            out.insert((def.name.clone(), i));
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files =
        mettle_cards::defs::load_dir(&root.join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    for file in &files {
        for face in &file.faces {
            for i in at(&face.abilities) {
                out.insert((file.card.clone(), i));
            }
        }
    }
    out
}

#[test] // CR 608.2h, the card list KD-31 names
fn the_blossoms_are_the_synthetic_and_real_ones() {
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let listed: BTreeSet<(String, u8)> = BLOSSOMS
        .iter()
        .map(|(n, i)| ((*n).to_owned(), *i))
        .collect();
    assert_eq!(listed, blossoms(&cards));
    // The token is the E4h pool's Warrior Token, a 1/1, in both pools.
    assert!(cards.new.by_name(BLOSSOM_TOKEN).is_some());
    let made: Vec<(Option<i32>, Option<i32>)> = cards
        .old
        .iter()
        .filter(|(_, d)| d.token && d.name == BLOSSOM_TOKEN)
        .map(|(_, d)| (d.power, d.toughness))
        .collect();
    assert_eq!(made, [(Some(1), Some(1))]);
}

/// P1 (seat 0) plays a deck of one Test Mastermind, Test Petals, Test
/// Wastes and Test Orchards, and P2 one of Test Swamps and Test Caverns,
/// whose Caverns has no luck counter. P1 casts its Mastermind with a Petal's
/// {U}, and plays its Orchard once P2 controls a Swamp and a Caverns and P1
/// three Wastes; P2 plays one Swamp and one Caverns. `seed` is one in which
/// P1's opening hand has the Mastermind, a Petal and a Wastes.
fn mastermind_game() -> GameReport {
    let mut p1: Vec<&str> = vec![MASTERMIND, "Test Petal", "Test Petal", "Test Petal"];
    p1.extend([ORCHARD; 8]);
    p1.extend(["Test Wastes"; 28]);
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let seed = (1..1000)
        .find(|seed| {
            let g = old_game_with(
                &cards,
                &spec(*seed, 2),
                &[deck(&cards, &p1), deck(&cards, &["Test Swamp", CAVERNS])],
            );
            let hand = &PublicSummary::of_old(&g).players[0].hand;
            [MASTERMIND, "Test Petal", "Test Wastes"]
                .iter()
                .all(|c| hand.iter().any(|h| h == c))
        })
        .unwrap_or_else(|| panic!("no seed"));
    e4h_game(&[&p1, &["Test Swamp", CAVERNS]], seed, &mut |d, s| {
        let held = s.players[0].hand.iter().any(|h| h == MASTERMIND);
        let wastes = s
            .battlefield
            .iter()
            .filter(|p| p.controller == 0 && p.name == "Test Wastes")
            .count();
        let ready = controls(s, 1, "Test Swamp") && controls(s, 1, CAVERNS) && wastes >= 3;
        match d.player {
            0 if own_main(d, s) => (held && s.players[0].mana_pool[1] > 0)
                .then(|| labelled(d, "Cast Test Mastermind"))
                .flatten()
                .or_else(|| {
                    (held && wastes > 0)
                        .then(|| labelled(d, "Activate Test Petal for mana"))
                        .flatten()
                })
                .or_else(|| {
                    (held && !controls(s, 0, "Test Petal"))
                        .then(|| labelled(d, "Cast Test Petal"))
                        .flatten()
                })
                .or_else(|| {
                    (ready && !held)
                        .then(|| labelled(d, "Play Test Orchard"))
                        .flatten()
                })
                .or_else(|| labelled(d, "Play Test Wastes")),
            0 if d.tag == "ChooseMana" => labelled(d, "Add {U}"),
            1 if own_main(d, s) => (!controls(s, 1, "Test Swamp"))
                .then(|| labelled(d, "Play Test Swamp"))
                .flatten()
                .or_else(|| {
                    (!controls(s, 1, CAVERNS))
                        .then(|| labelled(d, "Play Test Caverns"))
                        .flatten()
                }),
            _ => None,
        }
    })
}

#[test] // CR 106.7, CR 602.2, ruling R-6b: a test that reproduces it
fn kd_26_an_ability_of_a_permanent_payable_with_an_orchards_color_is_explained() {
    // Test Mastermind's ability costs {3}{U}: the old engine counts {U} from
    // the Orchard (the Caverns' other branch), mettle-core only {B}.
    let d = divergence_of(mastermind_game(), DivergenceKind::Decision, "KD-26");
    let (Some(old), Some(o), Some(n)) = (&d.old_summary, &d.old_decision, &d.new_decision) else {
        panic!("{d:#?}")
    };
    let ability = "Activate Test Mastermind ability 4";
    assert!(!n.labels.contains(&ability.to_owned()), "{n:#?}");
    let extras: Vec<bool> = o.labels.iter().map(|l| l == ability).collect();
    assert!(extras.contains(&true), "{o:#?}");
    assert_eq!(d.old_colored_costs, extras);
    let at = extras.iter().position(|x| *x).unwrap_or_else(|| panic!());
    let DecisionDetail::Priority { actions } = &o.detail else {
        panic!("{o:#?}")
    };
    let ActionSnapshot::Activate { source, ability: 3 } = &actions[at] else {
        panic!("{:?}", actions[at])
    };
    assert_eq!(
        (source.name.as_str(), source.zone.as_str()),
        (MASTERMIND, "Battlefield")
    );
    assert_eq!(
        old.battlefield
            .get(source.index)
            .map(|p| (p.name.as_str(), p.controller)),
        Some((MASTERMIND, 0))
    );
    // The ability's permanent is another player's, or the place holds
    // another permanent, or the label names another ability.
    let edit = |f: fn(&mut ObjRef, &mut String)| {
        move |d: &mut Divergence| {
            if let Some(o) = &mut d.old_decision
                && let DecisionDetail::Priority { actions } = &mut o.detail
                && let ActionSnapshot::Activate { source, .. } = &mut actions[at]
            {
                f(source, &mut o.labels[at]);
            }
        }
    };
    refused_from(&d, |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[source.index].controller = 1;
        }
    });
    refused_from(&d, edit(|s, _| s.index += 1));
    refused_from(&d, edit(|s, _| "Test Wastes".clone_into(&mut s.name)));
    refused_from(&d, edit(|s, _| "Graveyard(P1)".clone_into(&mut s.zone)));
    refused_from(
        &d,
        edit(|_, l| "Activate Test Mastermind ability 3".clone_into(l)),
    );
    // Its mana cost has no colored mana symbol.
    refused_from(&d, |d| d.old_colored_costs[at] = false);
}

/// The 4-player E4h game of `seed` with random pilots (60 cards, 40 life,
/// 60 turns), as the lockstep test plays one.
fn pod_game(seed: u64) -> GameReport {
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let spec = GameSpec {
        players: 4,
        deck_size: 60,
        starting_life: 40,
        max_turns: 60,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        seed,
        deck: DeckKind::E4h { land_permille: 400 },
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 0,
    };
    run_game(&cards, &spec, &[])
}

#[test] // CR 702.26b, plan E4h Task 7: a game that reproduces it
fn kd_27_counts_a_phased_out_token() {
    // P3 phases out its permanents, a creature token among them, and then
    // taps its Test Cradle: the old engine counts the token and offers two
    // green spells more. The old pool lists its tokens apart from its card
    // names, which a count of phased-out creatures read by name missed.
    let d = divergence_of(pod_game(821), DivergenceKind::Decision, "KD-27");
    assert_eq!(d.new_phased_creatures, [0, 0, 1, 0]);
}

#[test] // CR 608.2h, CR 508.4: the game where KD-31's form in a pod was seen
fn kd_31_explains_its_pod_form_in_a_4_player_game() {
    // P3 destroys its own attacking Test Blossom while the trigger of its
    // attack is on the stack (seed 318).
    let d = divergence_of(pod_game(318), DivergenceKind::Decision, "KD-31");
    assert_eq!(
        d.new_decision.map(|n| (n.tag, n.player)),
        Some(("ChooseAttacked".to_owned(), 2))
    );
}

/// What attacks P2's Test Paladin in [`mimic_game`].
#[derive(Clone, Copy)]
enum Attacker {
    /// A Test Mimic that entered as a copy of P1's Test Echo Mage, a red
    /// creature: the copy is red (CR 707.2).
    RedCopy,
    /// The Test Echo Mage itself (no Mimic is cast).
    RedCard,
    /// A Test Mimic that entered as a copy of P1's Test Bear, a green
    /// creature.
    GreenCopy,
}

const PALADIN: &str = "Test Paladin";
const MIMIC: &str = "Test Mimic";

/// P1 (seat 0) casts a Test Echo Mage (a red 2/2) or a Test Bear (a green
/// 2/2) and then, unless `attacker` is that card itself, a Test Mimic that
/// enters as a copy of it (CR 707.2); then P2 casts a Test Paladin (a 2/2
/// with protection from red, CR 702.16), and nobody plays a land any more:
/// the Paladin is the last permanent on the battlefield. Once P2 has its
/// Paladin, P1 attacks P2 with `attacker` alone (the last creature of its
/// name P1 controls) and the Paladin blocks it: each deals the other lethal
/// damage, but damage that a red source would deal the Paladin is prevented
/// (CR 702.16e). Nobody else attacks or blocks. With how many times the
/// Paladin blocked in the game the pilot played on the old engine.
fn mimic_game(attacker: Attacker) -> (GameReport, u32) {
    let (creature, mimic) = match attacker {
        Attacker::RedCopy => ("Test Echo Mage", true),
        Attacker::RedCard => ("Test Echo Mage", false),
        Attacker::GreenCopy => ("Test Bear", true),
    };
    let land = match attacker {
        Attacker::GreenCopy => "Test Forest",
        _ => "Test Mountain",
    };
    let p1: &[&str] = &[land, "Test Island", land, creature, MIMIC];
    let p2: &[&str] = &["Test Plains", "Test Plains", PALADIN];
    let mut blocks = 0;
    let r = e4h_game(&[p1, p2], 1, &mut |d, s| {
        let mine = |s: &PublicSummary, at: usize| {
            s.battlefield
                .iter()
                .enumerate()
                .filter(|(_, p)| p.controller == 0 && p.name == creature)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
                .last()
                == Some(&at)
        };
        let count = s
            .battlefield
            .iter()
            .filter(|p| p.controller == 0 && p.name == creature)
            .count();
        let ready = count == if mimic { 2 } else { 1 };
        let paladin = controls(s, 1, PALADIN);
        let play = || (!paladin).then(|| labelled(d, "Play ")).flatten();
        match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) && d.player == 0 => play()
                .or_else(|| {
                    (count == 0)
                        .then(|| labelled(d, &format!("Cast {creature}")))
                        .flatten()
                })
                .or_else(|| {
                    (mimic && count == 1)
                        .then(|| labelled(d, &format!("Cast {MIMIC}")))
                        .flatten()
                }),
            DecisionDetail::Priority { .. } if own_main(d, s) => play().or_else(|| {
                (ready && !paladin)
                    .then(|| labelled(d, &format!("Cast {PALADIN}")))
                    .flatten()
            }),
            DecisionDetail::ChooseCard { purpose, .. } if purpose == "Copy" => d
                .labels
                .iter()
                .position(|l| l.starts_with(&format!("Copy {creature}")))
                .and_then(|i| u32::try_from(i).ok()),
            DecisionDetail::DeclareAttacker {
                creature: c,
                targets,
            } if d.player == 0 && paladin && ready && mine(s, c.index) => targets
                .iter()
                .position(Option::is_some)
                .and_then(|i| u32::try_from(i).ok()),
            DecisionDetail::DeclareBlocker {
                creature: c,
                attackers,
            } if c.name == PALADIN => {
                let at = attackers.iter().position(Option::is_some);
                blocks += u32::from(at.is_some());
                at.and_then(|i| u32::try_from(i).ok())
            }
            _ => None,
        }
    });
    (r, blocks)
}

#[test] // CR 702.16e, CR 707.2, ruling R-7a: a test that reproduces it
fn kd_13_a_red_copy_that_is_no_token_kills_the_paladin_in_the_old_engine() {
    let (r, blocks) = mimic_game(Attacker::RedCopy);
    assert!(blocks >= 1);
    let d = divergence_of(r, DivergenceKind::Summary, "KD-13");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    // The copy and the Paladin dealt each other 2 damage: the copy died in
    // both engines (its card, a Test Mimic, is in P1's graveyard), and the
    // Paladin only in the old engine, which judged the copy's color by its
    // own card, a blue Test Mimic.
    assert_eq!(d.step, "CombatDamage");
    assert_eq!(
        old.players[0].graveyard.last().map(String::as_str),
        Some(MIMIC)
    );
    assert_eq!(
        new.players[0].graveyard.last().map(String::as_str),
        Some(MIMIC)
    );
    assert_eq!(
        old.players[1].graveyard.last().map(String::as_str),
        Some(PALADIN)
    );
    assert!(controls(new, 1, PALADIN) && !controls(old, 1, PALADIN));
    refused_outside_kd_13_copy(&d);
}

/// Each change of `d`, a reproduced KD-13 copy death, that no known
/// difference may explain.
fn refused_outside_kd_13_copy(d: &Divergence) {
    let Some(before) = &d.previous_summary else {
        panic!("{d:?}")
    };
    let src = before
        .battlefield
        .iter()
        .position(|p| p.attacking.is_some())
        .unwrap_or_else(|| panic!("{before:?}"));
    let blocker = before
        .battlefield
        .iter()
        .position(|p| p.blocking.is_some())
        .unwrap_or_else(|| panic!("{before:?}"));
    let new_at = |d: &Divergence| {
        d.new_summary
            .as_ref()
            .and_then(|s| s.battlefield.iter().position(|p| p.name == PALADIN))
            .unwrap_or_else(|| panic!("{d:?}"))
    };
    let at = new_at(d);
    let each = |d: &mut Divergence, change: &dyn Fn(&mut PublicSummary)| {
        for s in [
            &mut d.old_summary,
            &mut d.new_summary,
            &mut d.previous_summary,
        ]
        .into_iter()
        .flatten()
        {
            change(s);
        }
    };
    // The source is the red card itself, not a Test Mimic: both engines
    // prevent that damage.
    refused_from(d, |d| {
        each(d, &|s| {
            if let Some(c) = s.players[0].graveyard.last_mut()
                && c == MIMIC
            {
                *c = "Test Echo Mage".into();
            }
        });
    });
    // A copy of a creature that is not red, or a token one.
    refused_from(d, |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[src].name = "Test Bear".into();
        }
    });
    refused_from(d, |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[src].token = true;
        }
    });
    // The copy did not attack the Paladin's controller, or the Paladin did
    // not block it, or the copy is still there.
    refused_from(d, |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[src].attacking = Some(0);
        }
    });
    refused_from(d, |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[blocker].blocking = None;
        }
    });
    refused_from(d, |d| {
        if let Some(b) = &mut d.previous_summary {
            let mut gone = b.battlefield[src].clone();
            gone.attacking = None;
            if let Some(s) = &mut d.new_summary {
                s.battlefield.push(gone.clone());
            }
            if let Some(s) = &mut d.old_summary {
                s.battlefield.push(gone);
            }
        }
    });
    // The permanent only mettle-core has is no protected one, or a token.
    refused_from(d, |d| {
        each(d, &|s| {
            for p in &mut s.battlefield {
                if p.name == PALADIN {
                    p.name = "Test Bear".into();
                }
            }
        });
    });
    refused_from(d, |d| {
        let at = new_at(d);
        if let Some(s) = &mut d.new_summary {
            s.battlefield[at].token = true;
        }
    });
    // The old engine's graveyard has another card, or none more (a
    // permanent missing for another reason).
    refused_from(d, |d| {
        if let Some(c) = d
            .old_summary
            .as_mut()
            .and_then(|s| s.players[1].graveyard.last_mut())
        {
            *c = "Test Bear".into();
        }
    });
    refused_from(d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.players[1].graveyard.pop();
        }
    });
    // The Paladin was dealt the damage in mettle-core too, or it differs in
    // another way, or anything else differs.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.battlefield[at].damage = 2;
        }
    });
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.battlefield[at].tapped = !s.battlefield[at].tapped;
        }
    });
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[1].life -= 1;
        }
    });
    refused_from(d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.players[0].graveyard.pop();
        }
    });
    // Not at combat damage, not a state divergence, or the other way round.
    refused_from(d, |d| d.step = "End".into());
    refused_from(d, |d| d.kind = DivergenceKind::Decision);
    refused_from(d, |d| {
        std::mem::swap(&mut d.old_summary, &mut d.new_summary);
    });
}

#[test] // CR 702.16e, CR 707.2, ruling R-7a: what KD-13's copy form is not
fn kd_13_a_red_card_or_a_copy_of_another_color_agrees() {
    // The red card itself: both engines prevent its damage to the Paladin.
    let (r, blocks) = mimic_game(Attacker::RedCard);
    assert!(blocks >= 1);
    agrees(&r);
    // A copy of a green creature: both engines deal it.
    let (r, blocks) = mimic_game(Attacker::GreenCopy);
    assert!(blocks >= 1);
    agrees(&r);
}

#[test] // CR 702.16e, CR 707.2: the game where KD-13's copy form was seen
fn kd_13_explains_its_copy_form_in_a_4_player_game() {
    // P3's Test Mimic, a copy of Test Partner Red, attacks P4 and is blocked
    // by P4's Test Mimic, a copy of Test Paladin (seed 973): both copies die
    // in the old engine, the attacker alone in mettle-core.
    let d = divergence_of(pod_game(973), DivergenceKind::Summary, "KD-13");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    assert_eq!((old.battlefield.len(), new.battlefield.len()), (29, 30));
    assert_eq!(
        old.players[3].graveyard.last().map(String::as_str),
        Some(MIMIC)
    );
}

const BREAKER: &str = "Test Mirror Breaker";
const OGRE: &str = "Test Ogre";

/// P1 (seat 0) plays a deck of Test Mirror Breaker, Test Ogre, Test Shelter,
/// Test Mountains and a Test Plains, with a Test Cradle if `cradle`; P2 one
/// of Test Swamps. P1 plays a land each turn, casts an Ogre and a Breaker
/// when it controls none, and copies its Ogre with the Breaker when it can.
/// If `shelter`, after its second copy it casts Test Shelter while it
/// controls the token, which phases out with P1's other permanents. The
/// second number is how many copies P1 made.
fn breaker_game(shelter: bool, cradle: bool) -> (GameReport, u32) {
    let mut copies = 0;
    let mut p1 = vec![
        BREAKER,
        OGRE,
        "Test Shelter",
        "Test Mountain",
        "Test Mountain",
        "Test Plains",
        "Test Mountain",
    ];
    if cradle {
        p1.push("Test Cradle");
    }
    let r = e4h_game(&[&p1, &["Test Swamp"]], 1, &mut |d, s| match d.player {
        0 if own_main(d, s) => labelled(d, "Play ")
            .or_else(|| {
                (!controls(s, 0, OGRE))
                    .then(|| labelled(d, "Cast Test Ogre"))
                    .flatten()
            })
            .or_else(|| {
                (!controls(s, 0, BREAKER))
                    .then(|| labelled(d, "Cast Test Mirror Breaker"))
                    .flatten()
            })
            .or_else(|| {
                let token = s
                    .battlefield
                    .iter()
                    .any(|p| p.controller == 0 && p.name == OGRE && p.token);
                (shelter && token && copies >= 2)
                    .then(|| labelled(d, "Cast Test Shelter"))
                    .flatten()
            })
            .or_else(|| {
                let copy = labelled(d, "Activate Test Mirror Breaker ability 2");
                copies += u32::from(copy.is_some());
                copy
            }),
        0 if d.tag == "ChooseTarget" => labelled(d, "Target Test Ogre"),
        0 => None,
        _ => (own_main(d, s)).then(|| labelled(d, "Play ")).flatten(),
    });
    (r, copies)
}

#[test] // CR 702.26b, CR 701.21a, CR 702.26d: a test that reproduces it
fn kd_32_reproduces() {
    // P1's second token is phased out when the Breaker's delayed trigger
    // resolves: the old engine sacrifices it, mettle-core can't, and it
    // phases in in P1's next untap step there only.
    let (r, copies) = breaker_game(true, false);
    assert!(copies >= 2);
    let d = divergence_of(r, DivergenceKind::Summary, "KD-32");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:#?}")
    };
    // The first token was sacrificed in both engines.
    assert_eq!(d.old_only_sacrificed, [(OGRE.to_owned(), 0)]);
    assert_eq!(new.battlefield.len(), old.battlefield.len() + 1);
    let at = (0..old.battlefield.len())
        .find(|i| old.battlefield[*i] != new.battlefield[*i])
        .unwrap_or(old.battlefield.len());
    let token = &new.battlefield[at];
    assert_eq!(
        (token.name.as_str(), token.token, token.controller),
        (OGRE, true, 0)
    );
    assert!(d.new_phased_in.contains(&at), "{d:#?}");
    assert_eq!((new.active, new.step.as_str()), (0, "Upkeep"));
    refused_outside_kd_32(&d, at);
    refused_from(&d, |d| d.kind = DivergenceKind::Decision);
}

#[test] // CR 702.26b, CR 701.21a, CR 702.26d: the form seen in the E4h gate
fn kd_32_reproduces_with_a_cradle() {
    // The same with a Test Cradle of P1's: it adds one {G} more in
    // mettle-core for the token, the decisions' only difference.
    let (r, _) = breaker_game(true, true);
    let d = divergence_of(r, DivergenceKind::Decision, "KD-32");
    let (Some(old), Some(o), Some(n)) = (&d.old_summary, &d.old_decision, &d.new_decision) else {
        panic!("{d:#?}")
    };
    let differ: Vec<(&str, &str)> = o
        .labels
        .iter()
        .zip(&n.labels)
        .filter(|(a, b)| a != b)
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(differ.len(), 1, "{differ:?}");
    let (a, b) = differ[0];
    assert!(
        a.starts_with("Tap Test Cradle for ") && b == format!("{a}{{G}}"),
        "{differ:?}"
    );
    let at = old.battlefield.len();
    refused_outside_kd_32(&d, at);
    // Another label differs too, or the Cradle adds another number.
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision
            && let Some(l) = n.labels.first_mut()
        {
            l.push('!');
        }
    });
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision
            && let Some(l) = n
                .labels
                .iter_mut()
                .find(|l| l.starts_with("Tap Test Cradle"))
        {
            l.push_str("{G}");
        }
    });
    // Another option, or another asker.
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision
            && let DecisionDetail::Priority { actions } = &mut n.detail
        {
            actions.push(ActionSnapshot::Pass);
            n.labels.push("Pass".to_owned());
        }
    });
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision {
            n.id += 1;
        }
    });
    // The token is no creature.
    refused_from(&d, |d| {
        if let Some(t) = d
            .new_summary
            .as_mut()
            .and_then(|s| s.battlefield.last_mut())
        {
            t.power = None;
            t.toughness = None;
        }
    });
}

/// Changes to the KD-32 divergence `d` (its token at `at` in mettle-core's
/// battlefield) that no known difference may explain.
fn refused_outside_kd_32(d: &Divergence, at: usize) {
    // The old engine's log shows no such sacrifice, or another, or two.
    refused_from(d, |d| d.old_only_sacrificed.clear());
    refused_from(d, |d| {
        "Test Wolf".clone_into(&mut d.old_only_sacrificed[0].0);
    });
    refused_from(d, |d| d.old_only_sacrificed[0].1 = 1);
    refused_from(d, |d| {
        let x = d.old_only_sacrificed[0].clone();
        d.old_only_sacrificed.push(x);
    });
    // It did not phase in since the last decision both engines agreed on.
    refused_from(d, |d| d.new_phased_in.retain(|i| *i != at));
    // It is no token, or another permanent is the extra one.
    refused_from(d, |d| {
        if let Some(t) = d
            .new_summary
            .as_mut()
            .and_then(|s| s.battlefield.get_mut(at))
        {
            t.token = false;
        }
    });
    refused_from(d, |d| {
        if let Some(t) = d
            .new_summary
            .as_mut()
            .and_then(|s| s.battlefield.get_mut(at))
        {
            "Test Wolf".clone_into(&mut t.name);
        }
    });
    // Two extra tokens, or the other way round.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary
            && let Some(t) = s.battlefield.get(at).cloned()
        {
            s.battlefield.push(t);
        }
    });
    refused_from(d, |d| {
        std::mem::swap(&mut d.old_summary, &mut d.new_summary);
    });
    // Something else differs too.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[0].life -= 1;
        }
    });
    refused_from(d, |d| {
        if let Some(t) = d
            .new_summary
            .as_mut()
            .and_then(|s| s.battlefield.get_mut(at))
        {
            t.tapped = !t.tapped;
            t.damage += 1;
        }
        if let Some(s) = &mut d.new_summary
            && let Some(x) = s.battlefield.first_mut()
        {
            x.tapped = !x.tapped;
        }
    });
    // Neither a state nor a decision divergence.
    refused_from(d, |d| d.kind = DivergenceKind::Ending);
}

#[test] // CR 701.21a, CR 603.7b: what KD-32 is not
fn kd_32_negatives() {
    // No Shelter: both engines sacrifice each token at the end step.
    let (r, copies) = breaker_game(false, true);
    assert!(copies >= 2);
    agrees(&r);
}

const STRONGBOX: &str = "Test Strongbox";

/// P1 (seat 0) plays a deck of Test Strongbox, Test Kitten, Test Scry and
/// Test Islands, P2 one of Test Swamps, with Test Blood if `blood`. P1
/// plays a land each turn, casts a Kitten and a Strongbox when it controls
/// none, taps its Strongbox for mana when it is untapped and never pays to
/// untap it. With the Strongbox's draw-step trigger on top of the stack, and
/// P2 controlling a Blood if `blood`, P1 casts a Scry, and its Kitten's
/// trigger flickers the Strongbox (CR 603.4). P2 casts a Blood when it
/// controls none.
fn strongbox_game(blood: bool) -> GameReport {
    let p1: &[&str] = &[
        STRONGBOX,
        "Test Kitten",
        "Test Scry",
        "Test Island",
        "Test Island",
        "Test Island",
    ];
    let p2: &[&str] = if blood {
        &["Test Blood", "Test Swamp", "Test Swamp", "Test Swamp"]
    } else {
        &["Test Swamp"]
    };
    e4h_game(&[p1, p2], 1, &mut |d, s| match d.player {
        0 if own_main(d, s) => labelled(d, "Play ")
            .or_else(|| {
                (!controls(s, 0, "Test Kitten"))
                    .then(|| labelled(d, "Cast Test Kitten"))
                    .flatten()
            })
            .or_else(|| {
                (!controls(s, 0, STRONGBOX))
                    .then(|| labelled(d, "Cast Test Strongbox"))
                    .flatten()
            })
            .or_else(|| labelled(d, "Tap Test Strongbox for ")),
        0 if d.tag == "Priority" => {
            let trigger = s
                .stack
                .last()
                .is_some_and(|t| t.triggered && t.name == STRONGBOX && t.controller == 0);
            let ready = s.active == 0
                && s.step == "Draw"
                && controls(s, 0, "Test Kitten")
                && (!blood || controls(s, 1, "Test Blood"));
            (trigger && ready)
                .then(|| labelled(d, "Cast Test Scry"))
                .flatten()
        }
        0 if d.tag == "ChooseTarget" => labelled(d, "Target Test Strongbox"),
        0 => match &d.detail {
            DecisionDetail::Optional { kind, .. } if kind == "IfDoes" => labelled(d, "No"),
            _ => None,
        },
        _ if own_main(d, s) => labelled(d, "Play ").or_else(|| {
            (!controls(s, 1, "Test Blood"))
                .then(|| labelled(d, "Cast Test Blood"))
                .flatten()
        }),
        _ => None,
    })
}

#[test] // CR 603.4, CR 608.2h, CR 603.2: a test that reproduces KD-29's widened form
fn kd_29_reproduces_with_a_trigger_on_the_loss_of_life() {
    // Without Test Blood: KD-29 as plan E4g found it.
    let d = divergence_of(strongbox_game(false), DivergenceKind::Summary, "KD-29");
    assert_eq!(d.new_departed_tapped, Some((STRONGBOX.to_owned(), 0, true)));
    // With P2's Test Blood: mettle-core's damage triggers it too, the one
    // more item on its stack (seen with Exquisite Blood in the E4g real-card
    // gate, Task 9).
    let d = divergence_of(strongbox_game(true), DivergenceKind::Summary, "KD-29");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:#?}")
    };
    assert!(old.stack.is_empty(), "{d:#?}");
    let [top] = &new.stack[..] else {
        panic!("{d:#?}")
    };
    assert_eq!(
        (
            top.name.as_str(),
            top.controller,
            top.ability,
            top.triggered
        ),
        ("Test Blood", 1, Some(0), true)
    );
    assert_eq!(new.players[0].life + 1, old.players[0].life);
    let watcher = |d: &mut Divergence, f: &dyn Fn(&mut mettle_parity::snapshot::StackSummary)| {
        if let Some(t) = d.new_summary.as_mut().and_then(|s| s.stack.last_mut()) {
            f(t);
        }
    };
    // Another card's trigger, or another ability, or P1's own, or of a
    // player out of the game, or with a target, or not triggered.
    refused_from(&d, |d| {
        watcher(d, &|t| "Test Mourner".clone_into(&mut t.name));
    });
    refused_from(&d, |d| watcher(d, &|t| t.ability = Some(1)));
    refused_from(&d, |d| watcher(d, &|t| t.controller = 0));
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[1].in_game = false;
        }
        if let Some(s) = &mut d.old_summary {
            s.players[1].in_game = false;
        }
    });
    refused_from(&d, |d| {
        watcher(d, &|t| t.targets.push(TargetRef::Player(0)));
    });
    refused_from(&d, |d| watcher(d, &|t| t.modes.push(0)));
    refused_from(&d, |d| watcher(d, &|t| t.triggered = false));
    // Two such items, or one under what the stack had.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary
            && let Some(t) = s.stack.last().cloned()
        {
            s.stack.push(t);
        }
    });
    // The old engine's stack has it too, or the life is the same.
    refused_from(&d, |d| d.old_summary.clone_from(&d.new_summary));
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[0].life += 1;
        }
    });
    // The source untapped when it left.
    refused_from(&d, |d| {
        d.new_departed_tapped = Some((STRONGBOX.to_owned(), 0, false));
    });
}

/// The cards of `cards` and `cards/defs` with a triggered ability on an
/// opponent of its controller losing life, each with that ability's place
/// among its abilities.
fn life_loss_watchers(cards: &CardSets) -> BTreeSet<(String, u8)> {
    let at = |abilities: &[Ability]| -> Vec<u8> {
        (0..abilities.len())
            .filter(|i| {
                matches!(&abilities[*i], Ability::Triggered(x)
                    if serde_json::to_value(x).ok().and_then(|v| v.pointer("/trigger/loses_life/by").cloned())
                        == Some(serde_json::json!("opponent")))
            })
            .filter_map(|i| u8::try_from(i).ok())
            .collect()
    };
    let mut out = BTreeSet::new();
    for (_, def) in cards.old.iter() {
        for i in at(&def.abilities) {
            out.insert((def.name.clone(), i));
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files =
        mettle_cards::defs::load_dir(&root.join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    for file in &files {
        for face in &file.faces {
            for i in at(&face.abilities) {
                out.insert((file.card.clone(), i));
            }
        }
    }
    out
}

#[test] // CR 603.2, the card list KD-29 names
fn the_life_loss_watchers_are_the_synthetic_and_real_ones() {
    let found = life_loss_watchers(&card_sets_e4h().unwrap_or_else(|e| panic!("{e}")));
    let listed: BTreeSet<(String, u8)> = LIFE_LOSS_WATCHERS
        .iter()
        .map(|(n, i)| ((*n).to_owned(), *i))
        .collect();
    assert_eq!(listed, found);
}

const METAL_MOX: &str = "Test Metal Mox";

/// P1 (seat 0) plays a deck of Test Petals, Test Vaults, Test Shelter, Test
/// Metal Mox, Test Scry, Test Plains and Test Islands, P2 one of Test
/// Swamps. P1 plays a land each turn and casts each Petal and Vault it can;
/// once it controls `artifacts` of them it casts a Shelter, which phases
/// them out with its other permanents, and then its Metal Mox. The second
/// value is whether P1 cast the Metal Mox.
fn metal_mox_game(seed: u64, artifacts: usize) -> (GameReport, bool) {
    let mut sheltered = false;
    let mut cast = false;
    let p1: &[&str] = &[
        "Test Petal",
        "Test Vault",
        "Test Shelter",
        METAL_MOX,
        "Test Scry",
        "Test Plains",
        "Test Island",
        "Test Plains",
    ];
    let r = e4h_game(&[p1, &["Test Swamp"]], seed, &mut |d, s| match d.player {
        0 if own_main(d, s) => {
            let mine = s
                .battlefield
                .iter()
                .filter(|p| {
                    p.controller == 0 && ["Test Petal", "Test Vault"].contains(&p.name.as_str())
                })
                .count();
            labelled(d, "Play ")
                .or_else(|| {
                    (!sheltered)
                        .then(|| labelled(d, "Cast Test Petal"))
                        .flatten()
                })
                .or_else(|| {
                    (!sheltered)
                        .then(|| labelled(d, "Cast Test Vault"))
                        .flatten()
                })
                .or_else(|| {
                    let shelter = (mine >= artifacts && !sheltered)
                        .then(|| labelled(d, "Cast Test Shelter"))
                        .flatten();
                    sheltered |= shelter.is_some();
                    shelter
                })
                .or_else(|| {
                    let mox = sheltered
                        .then(|| labelled(d, "Cast Test Metal Mox"))
                        .flatten();
                    cast |= mox.is_some();
                    mox
                })
        }
        _ => (own_main(d, s)).then(|| labelled(d, "Play ")).flatten(),
    });
    (r, cast)
}

#[test] // CR 702.26b: a test that reproduces KD-27's Metal Mox form
fn kd_27_reproduces_with_a_metal_mox() {
    // P1's Petals and Vault are phased out when it casts its Metal Mox: the
    // old engine counts them, so it lets P1 tap the Mox for mana and cast
    // the Scry in its hand with it (seen in the E4h gate, Task 9).
    let (r, cast) = metal_mox_game(1, 2);
    assert!(cast);
    let d = divergence_of(r, DivergenceKind::Decision, "KD-27");
    assert_eq!(d.new_artifact_counts, [(1, 3), (0, 0)]);
    let extras = old_extras(&d);
    let labels: Vec<&str> = extras.iter().map(|(_, l)| *l).collect();
    assert_eq!(labels, ["Cast Test Scry", "Tap Test Metal Mox for mana"]);
    let bound: Vec<usize> = (0..d.old_mox_bound.len())
        .filter(|i| d.old_mox_bound[*i])
        .collect();
    assert_eq!(bound, [extras[0].0], "{d:#?}");
    // Too few artifacts phased out to make three, or three phased in, or
    // none phased out.
    refused_from(&d, |d| d.new_artifact_counts[0] = (1, 1));
    refused_from(&d, |d| d.new_artifact_counts[0] = (3, 3));
    refused_from(&d, |d| d.new_artifact_counts[0] = (1, 0));
    // The Scry payable some other way, or the Mox's ability not among the
    // extras.
    refused_from(&d, |d| d.old_mox_bound.iter_mut().for_each(|b| *b = false));
    refused_from(&d, |d| {
        let at = old_extras(d)[1].0;
        let Some(o) = &mut d.old_decision else { return };
        let DecisionDetail::Priority { actions } = &mut o.detail else {
            return;
        };
        actions.remove(at);
        o.labels.remove(at);
        d.old_mox_bound.remove(at);
    });
    // The Mox tapped, or another player's, or labelled otherwise.
    let mox = |d: &mut Divergence, f: &dyn Fn(&mut mettle_parity::snapshot::PermanentSummary)| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            if let Some(p) = s.battlefield.iter_mut().find(|p| p.name == METAL_MOX) {
                f(p);
            }
        }
    };
    refused_from(&d, |d| mox(d, &|p| p.tapped = true));
    refused_from(&d, |d| mox(d, &|p| p.controller = 1));
    refused_from(&d, |d| {
        let at = old_extras(d)[1].0;
        if let Some(o) = &mut d.old_decision {
            "Activate Test Metal Mox for mana".clone_into(&mut o.labels[at]);
        }
    });
    // The states differ too.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[0].life -= 1;
        }
    });
}

#[test] // CR 702.26b: what KD-27's Metal Mox form is not
fn kd_27_a_metal_mox_short_of_three_agrees() {
    // One artifact phased out with the Mox: two, too few in both engines.
    let (r, cast) = metal_mox_game(4, 1);
    assert!(cast);
    agrees(&r);
}

#[test] // CR 702.26b, the card list KD-27 names
fn the_artifact_count_moxes_are_the_synthetic_and_real_ones() {
    let counted = |a: &Ability| -> Option<u32> {
        let Ability::Activated(x) = a else {
            return None;
        };
        let v = serde_json::to_value(x).ok()?;
        let c = v.pointer("/condition/at_least")?;
        (c.pointer("/0/count")
            == Some(&serde_json::json!({ "types": ["artifact"], "controller": "you" })))
        .then(|| c.get(1)?.as_u64())
        .flatten()
        .and_then(|n| u32::try_from(n).ok())
    };
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let mut found: BTreeSet<(String, u32)> = BTreeSet::new();
    for (_, def) in cards.old.iter() {
        for n in def.abilities.iter().filter_map(counted) {
            found.insert((def.name.clone(), n));
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files =
        mettle_cards::defs::load_dir(&root.join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    for file in &files {
        for n in file
            .faces
            .iter()
            .flat_map(|f| &f.abilities)
            .filter_map(counted)
        {
            found.insert((file.card.clone(), n));
        }
    }
    let listed: BTreeSet<(String, u32)> = ARTIFACT_COUNT_MOXES
        .iter()
        .map(|(n, k)| ((*n).to_owned(), *k))
        .collect();
    assert_eq!(listed, found);
}

/// P1 (seat 0) plays a deck of Test Frost Orb, Test Opal, Test Enchantment
/// and Test Plains, P2 one of Test Shimmer and Test Mountains. P1 casts each
/// of the three when it controls none; P2 casts a Shimmer at P1's
/// Enchantment, a creature by the Opal, once P1 controls both.
fn opal_token_game(seed: u64) -> GameReport {
    let p1: &[&str] = &[
        "Test Frost Orb",
        "Test Opal",
        "Test Enchantment",
        "Test Plains",
        "Test Plains",
        "Test Plains",
    ];
    let p2: &[&str] = &["Test Shimmer", "Test Mountain", "Test Mountain"];
    e4h_game(&[p1, p2], seed, &mut |d, s| match d.player {
        0 if own_main(d, s) => labelled(d, "Play ").or_else(|| {
            ["Test Frost Orb", "Test Opal", "Test Enchantment"]
                .into_iter()
                .filter(|n| !controls(s, 0, n))
                .find_map(|n| labelled(d, &format!("Cast {n}")))
        }),
        1 if own_main(d, s) => labelled(d, "Play ").or_else(|| {
            (controls(s, 0, "Test Opal") && controls(s, 0, "Test Enchantment"))
                .then(|| labelled(d, "Cast Test Shimmer"))
                .flatten()
        }),
        1 if d.tag == "ChooseTarget" => labelled(d, "Target Test Enchantment"),
        _ => None,
    })
}

#[test] // CR 111.2, CR 614.1d, CR 614.12, CR 613.1d: a test that reproduces KD-11's widened form
fn kd_11_reproduces_with_a_token_an_opal_animates() {
    // P2's Shimmer copies P1's Test Enchantment, a creature by P1's Opal:
    // the token, a creature as it enters, enters tapped under P1's Frost
    // Orb in mettle-core, untapped in the old engine. It prints no power or
    // toughness (seen with a Parity Bloom in the E4h gate, Task 9).
    let d = divergence_of(opal_token_game(2), DivergenceKind::Summary, "KD-11");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:#?}")
    };
    let at = (0..old.battlefield.len())
        .find(|i| old.battlefield[*i] != new.battlefield[*i])
        .unwrap_or_else(|| panic!("{d:#?}"));
    let (o, n) = (&old.battlefield[at], &new.battlefield[at]);
    assert_eq!(
        (
            n.name.as_str(),
            n.token,
            n.controller,
            n.power,
            o.tapped,
            n.tapped
        ),
        ("Test Enchantment", true, 1, None, false, true)
    );
    let both = |d: &mut Divergence, f: &dyn Fn(&mut PublicSummary)| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            f(s);
        }
    };
    // No Opal on the battlefield, or a token of a card no Opal animates.
    refused_from(&d, |d| {
        both(d, &|s| s.battlefield.retain(|p| p.name != "Test Opal"));
    });
    refused_from(&d, |d| {
        both(d, &|s| "Test Rock".clone_into(&mut s.battlefield[at].name));
    });
    // The Frost Orb's controller's own token, or no Frost Orb.
    refused_from(&d, |d| both(d, &|s| s.battlefield[at].controller = 0));
    refused_from(&d, |d| {
        both(d, &|s| s.battlefield.retain(|p| p.name != "Test Frost Orb"));
    });
}

/// What makes the dies triggers differ in [`mourner_game`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// P1's Test Opal makes its Test Enchantment a creature: mettle-core's
    /// Mourners trigger on it too.
    Opal,
    /// P1's Test Humbler takes the Mourners' and Martyr's abilities:
    /// the old engine's trigger anyway.
    Humbler,
}

/// P1 (seat 0) plays a deck of Test Mourner, Test Reckoning, Test Bear,
/// Test Plains and Test Swamps, with Test Opal and Test Enchantment or Test
/// Humbler (`look`); P2 one of Test Mourner and Test Swamps, or of Test
/// Martyr with the Humbler. P1 casts each of its permanents when it controls
/// none, and a Reckoning once it controls them all and P2 its creature.
fn mourner_game(look: Look, seed: u64) -> GameReport {
    let mut p1 = vec![
        "Test Mourner",
        "Test Reckoning",
        "Test Plains",
        "Test Swamp",
        "Test Plains",
    ];
    let mine: &[&str] = match look {
        Look::Opal => &["Test Mourner", "Test Opal", "Test Enchantment"],
        Look::Humbler => &["Test Mourner", "Test Humbler", "Test Bear"],
    };
    p1.extend(&mine[1..]);
    if look == Look::Humbler {
        p1.push("Test Forest");
    }
    let theirs = match look {
        Look::Opal => "Test Mourner",
        Look::Humbler => "Test Martyr",
    };
    let p2: &[&str] = &[theirs, "Test Swamp"];
    e4h_game(&[&p1, p2], seed, &mut |d, s| match d.player {
        0 if own_main(d, s) => labelled(d, "Play ")
            .or_else(|| {
                mine.iter()
                    .filter(|n| !controls(s, 0, n))
                    .find_map(|n| labelled(d, &format!("Cast {n}")))
            })
            .or_else(|| {
                (mine.iter().all(|n| controls(s, 0, n)) && controls(s, 1, theirs))
                    .then(|| labelled(d, "Cast Test Reckoning"))
                    .flatten()
            }),
        1 if own_main(d, s) => labelled(d, "Play ").or_else(|| {
            (!controls(s, 1, theirs))
                .then(|| labelled(d, &format!("Cast {theirs}")))
                .flatten()
        }),
        _ => None,
    })
}

#[test] // CR 603.10a, CR 603.3b: a test that reproduces KD-14's order of the active player's triggers
fn kd_14_reproduces_with_the_other_players_triggers_waiting() {
    // P1's Reckoning destroys both Mourners and P1's Test Enchantment, a
    // creature by P1's Opal. In mettle-core each Mourner triggers twice:
    // P1, the active player, orders its two first, and P2's wait (CR
    // 603.3b). In the old engine each triggers once, both are put on the
    // stack, and P1 gets priority.
    let d = divergence_of(
        mourner_game(Look::Opal, 1),
        DivergenceKind::Decision,
        "KD-14",
    );
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        panic!("{d:#?}")
    };
    let stack = |s: &PublicSummary| -> Vec<(String, u8)> {
        s.stack
            .iter()
            .map(|i| (i.name.clone(), i.controller))
            .collect()
    };
    let mourner = |p: u8| ("Test Mourner".to_owned(), p);
    assert_eq!(stack(old), [mourner(0), mourner(1)]);
    assert!(new.stack.is_empty());
    assert_eq!((o.tag.as_str(), o.player, n.player), ("Priority", 0, 0));
    assert_eq!(
        n.detail,
        DecisionDetail::OrderTriggers {
            triggers: vec![
                ("Test Mourner".to_owned(), 1),
                ("Test Mourner".to_owned(), 1)
            ]
        }
    );
    let mut extras: Vec<u8> = d.trigger_extras.iter().map(|x| x.controller).collect();
    extras.sort_unstable();
    assert_eq!(extras, [0, 1]);
    type Triggers = Vec<(String, u16)>;
    let order = |d: &mut Divergence, f: &dyn Fn(&mut Triggers)| {
        if let Some(DecisionDetail::OrderTriggers { triggers }) =
            d.new_decision.as_mut().map(|n| &mut n.detail)
        {
            f(triggers);
        }
    };
    // One trigger more or fewer for P1 to order.
    refused_from(&d, |d| order(d, &|t| t.truncate(1)));
    refused_from(&d, |d| {
        order(d, &|t| t.push(("Test Mourner".to_owned(), 1)));
    });
    // Not the active player's order, or not at its priority in the old
    // engine.
    refused_from(&d, |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.active = 1;
        }
    });
    refused_from(&d, |d| {
        if let Some(o) = &mut d.old_decision {
            "ChooseTarget".clone_into(&mut o.tag);
        }
    });
    // Two of P2's on the old engine's stack (it would have asked P2 to
    // order them), or P1's put there twice.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary
            && let Some(t) = s.stack.last().cloned()
        {
            s.stack.push(t);
        }
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary
            && let Some(t) = s.stack.first().cloned()
        {
            s.stack.insert(0, t);
        }
    });
    // A watcher's trigger on mettle-core's stack that the old engine's lacks.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary
            && let Some(t) = d.old_summary.as_ref().and_then(|o| o.stack.last().cloned())
        {
            s.stack.push(t);
        }
    });
    // No logged cause: the extra triggers are not P1's.
    refused_from(&d, |d| {
        d.trigger_extras.iter_mut().for_each(|x| x.controller = 1);
    });
}

/// Game `index` of the E4h gate's configuration `name`, which must stop at a
/// divergence that `id` explains.
fn gate_divergence(name: &str, index: u64, id: &str) -> Divergence {
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let c = select(e4h(), Some(name), Some(index)).unwrap_or_else(|e| panic!("{e}"));
    let r = run_game(&cards, &c[0].spec(0), &[]);
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some(id), "{d:#?}");
    d
}

#[test] // CR 603.10a, CR 603.3b, CR 702.26b, CR 701.21a, CR 111.2: the E4h gate's games (Task 9)
fn the_e4h_gate_games_task_9_found_are_explained() {
    // KD-14: the active player orders its Mourners' triggers while the
    // others wait, in mettle-core and in the old engine.
    let d = gate_divergence("p5-x100-land400-concede0-greedy", 26, "KD-14");
    assert_eq!(
        d.new_decision.as_ref().map(|n| n.tag.as_str()),
        Some("OrderTriggers")
    );
    let d = gate_divergence("p3-x100-land400-concede0-greedy", 41, "KD-14");
    assert_eq!(
        d.old_decision.as_ref().map(|o| o.tag.as_str()),
        Some("OrderTriggers")
    );
    // KD-32: a Test Mirror Breaker's token, phased out by a Test Shelter.
    let d = gate_divergence("p5-x100-land400-concede0-greedy", 49, "KD-32");
    assert_eq!(d.old_only_sacrificed, [("Test Overseer".to_owned(), 4)]);
    // KD-27: a Test Metal Mox with two artifacts phased out.
    let d = gate_divergence(
        "p5-x100-land400-pass300-keep700-concede0-random",
        18,
        "KD-27",
    );
    assert_eq!(d.new_artifact_counts.get(1), Some(&(1, 2)));
    // KD-11: a Test Shimmer's copy of a Parity Bloom.
    let d = gate_divergence("p2-x100-land400-concede0-greedy", 40, "KD-11");
    assert_eq!(d.kind, DivergenceKind::Summary);
}

#[test] // CR 106.7, CR 601.2h: KD-26's sixth form with a permanent mettle-core needs for one color (Task 9)
fn kd_26_a_permanent_mettle_core_needs_for_one_color_is_explained() {
    // P3 pays a Test Ogre's {2}{R} by hand. P4's Test Caverns has no luck
    // counter: for the old engine, P3's Test Orchard could add {R}, so P3's
    // own Caverns may add any of its mana; mettle-core needs the Caverns'
    // {R}, the only {R} there, and offers it alone.
    let d = gate_divergence("p4-c40-land400-concede0-greedy", 31, "KD-26");
    let at = |steps: &[StepSnapshot], name: &str| -> Vec<[u8; 6]> {
        steps
            .iter()
            .filter_map(|s| match s {
                StepSnapshot::Activate { source, bag, .. } if source.name == name => Some(*bag),
                _ => None,
            })
            .collect()
    };
    let red = [0, 0, 0, 1, 0, 0];
    assert_eq!(at(&d.new_manual_steps, CAVERNS), [red]);
    assert_eq!(at(&d.old_manual_steps, CAVERNS).len(), 6);
    assert!(at(&d.old_manual_steps, ORCHARD).contains(&red));
    assert!(!at(&d.new_manual_steps, ORCHARD).contains(&red));
    // mettle-core taps the Caverns for another mana too, or the old engine's
    // Orchard adds no {R}.
    refused_from(&d, |d| {
        let i = d
            .new_manual_steps
            .iter()
            .position(
                |s| matches!(s, StepSnapshot::Activate { source, .. } if source.name == CAVERNS),
            )
            .unwrap_or_else(|| panic!("no Caverns step"));
        let mut other = d.new_manual_steps[i].clone();
        if let StepSnapshot::Activate { bag, .. } = &mut other {
            *bag = [0, 0, 0, 0, 1, 0];
        }
        d.new_manual_steps.insert(i, other.clone());
        d.old_manual_steps.retain(|s| *s != other);
        let j = d
            .old_manual_steps
            .iter()
            .position(
                |s| matches!(s, StepSnapshot::Activate { source, .. } if source.name == CAVERNS),
            )
            .unwrap_or_else(|| panic!("no Caverns step"));
        d.old_manual_steps.insert(j, other);
    });
    refused_from(&d, |d| {
        d.old_manual_steps.retain(|s| {
            !matches!(s, StepSnapshot::Activate { source, bag, .. }
                if source.name == ORCHARD && *bag == [0, 0, 0, 1, 0, 0])
        });
    });
    // The old engine's other Caverns step is for colorless mana, which no
    // reader color makes up for.
    refused_from(&d, |d| {
        for s in &mut d.old_manual_steps {
            if let StepSnapshot::Activate { source, bag, .. } = s
                && source.name == CAVERNS
                && *bag == [0, 0, 0, 0, 1, 0]
            {
                *bag = [0, 0, 0, 0, 0, 1];
            }
        }
    });
}
