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
use mettle_parity::known::{BLOSSOM_TOKEN, BLOSSOMS};
use mettle_parity::run::{
    DEFAULT_MAX_DECISIONS, DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input,
    Pilots, run_game, run_game_with_decks,
};
use mettle_parity::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, ObjRef, PublicSummary,
};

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
    let p1: &[&str] = &[TRITON, "Test Forest", "Test Island", SHOCK];
    e4h_game(&[p1, &["Test Swamp"]], 1, &mut |d, s| match d.player {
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
    let mut at_tokens = 0;
    let decks: [&[&str]; 3] = [
        &[BLOSSOM, "Test Mountain", "Test Mountain"],
        &["Test Bolt", "Test Mountain"],
        &["Test Mountain"],
    ];
    let r = e4h_game(&decks[..players], 1, &mut |d, s| {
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
            0 if own_main(d, s) => labelled(d, "Play ").or_else(|| {
                (!controls(s, 0, BLOSSOM))
                    .then(|| labelled(d, "Cast Test Blossom"))
                    .flatten()
            }),
            0 => match &d.detail {
                DecisionDetail::DeclareAttacker { creature, .. } => {
                    labelled(d, &format!("{} attacks", creature.name))
                }
                DecisionDetail::Optional { kind, .. } if kind == "May" => labelled(d, "Yes"),
                _ => None,
            },
            1 if own_main(d, s) => labelled(d, "Play "),
            1 if d.tag == "Priority" && trigger => match bolt {
                Bolt::TheBlossom => labelled(d, "Cast Test Bolt"),
                Bolt::TheToken if token && triggers > 1 => labelled(d, "Cast Test Bolt"),
                _ => None,
            },
            1 if d.tag == "ChooseTarget" => match bolt {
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
    refused_from(d, |d| top(d, &|t| t.controller = 1));
    // The extra permanent is not that token, or is not the controller's, or
    // does not attack an opponent.
    refused_from(d, |d| token(d, &|t| t.token = false));
    refused_from(d, |d| {
        token(d, &|t| "Test Mountain".clone_into(&mut t.name));
    });
    refused_from(d, |d| token(d, &|t| t.controller = 1));
    refused_from(d, |d| token(d, &|t| t.owner = 1));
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
