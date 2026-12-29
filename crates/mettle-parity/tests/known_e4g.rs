//! The known differences of the verified decks' mana and lands (plan E4g):
//! KD-26 (an opponent's land with a conditional mana ability, which the old
//! engine reads with both of its branches for a Test Orchard, Exotic Orchard
//! or Fellwar Stone) and those the E4g gate found (Task 8a): KD-27 (a Cradle
//! that counts phased-out creatures), KD-28 (an Abolisher that stops an
//! ability working from a hand) and KD-29 (a Mana Vault's trigger after it
//! left the battlefield), and a shape of KD-14 it found. Each is recognised
//! as exactly its shapes and nothing else, and reproduced by E4g games on
//! made-up cards against the old engine (spec §5.9). A scripted game's
//! inputs come from a pilot played on the old engine alone
//! ([`common::pilot_to_end`]).

mod common;

use std::collections::BTreeSet;

use common::{
    deck, e3_spec, labelled, obj, old_commander_game, permanent, pilot_to_end, plan_label,
    refused_from, script_of,
};
use mettle_cards::defs::CardFile;
use mettle_cards::ir::{Ability, Condition, Effect, ManaSpec};
use mettle_parity::cards::{CardSets, card_sets_e4g, card_sets_e4h};
use mettle_parity::decks::e4f_commanders;
use mettle_parity::known::{
    ABOLISHERS, CONDITIONAL_MANA_LANDS, CREATURE_COUNT_LANDS, HAND_ABILITY_CARDS, MOON,
    OPPONENT_LAND_COLOR_SOURCES, TAPPED_TRIGGERS, explain,
};
use mettle_parity::run::{
    DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input, TriggerCause, run_game,
    run_game_with_decks,
};
use mettle_parity::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, ObjRef, PlanSnapshot, PublicSummary,
    StepSnapshot, TargetRef,
};
use mettle_parity::suite::{e4g, select};
use mettle_types::CardType;

const ORCHARD: &str = "Test Orchard";
const CAVERNS: &str = "Test Caverns";

/// A 2-player E4g game (40 turns) of these decks in which P1 (seat 0) has
/// the commanders `commanders` and P2 none, and P1 is the starting player, so
/// P2 may begin the game with a Test Caverns (CR 103.6).
fn e4g_spec(cards: &CardSets, decks: &[Vec<u32>; 2], commanders: &[u32]) -> GameSpec {
    let spec = |seed| GameSpec {
        players: 2,
        deck: DeckKind::E4g { land_permille: 400 },
        ..e3_spec(seed)
    };
    (1..1000)
        .map(spec)
        .find(|s| {
            let seats = seat_commanders(s.seed);
            let g = old_commander_game(cards, s, decks, &seats);
            seats[0] == commanders && seats[1].is_empty() && PublicSummary::of_old(&g).active == 0
        })
        .unwrap_or_else(|| panic!("no seed"))
}

/// Each seat's commanders in a 2-player game of this seed.
fn seat_commanders(seed: u64) -> [Vec<u32>; 2] {
    [e4f_commanders(seed, 0), e4f_commanders(seed, 1)]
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

/// P1 (seat 0) plays a deck cycling through `p1` and P2 (seat 1) one cycling
/// through `p2` and Test Caverns. P2 plays each land of `p2` once, then its
/// Caverns, which has no luck counter unless `lucky`: then P2 begins the
/// game with it (CR 103.6). P1 plays Test Wastes until P2 controls all of
/// them, then a Test Orchard, and from then on `act` picks its options. Every
/// other option is the first one.
fn orchard_game(
    p1: &[&str],
    p2: &[&'static str],
    lucky: bool,
    act: fn(&DecisionSnapshot, &PublicSummary) -> Option<u32>,
) -> GameReport {
    commander_orchard_game(&[], p1, p2, lucky, act)
}

/// [`orchard_game`] in which P1 has the commanders `commanders`.
fn commander_orchard_game(
    commanders: &[u32],
    p1: &[&str],
    p2: &[&'static str],
    lucky: bool,
    act: fn(&DecisionSnapshot, &PublicSummary) -> Option<u32>,
) -> GameReport {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let p2_cycle: Vec<&str> = p2.iter().copied().chain([CAVERNS]).collect();
    let decks = [deck(&cards, p1), deck(&cards, &p2_cycle)];
    let spec = e4g_spec(&cards, &decks, commanders);
    let old = old_commander_game(&cards, &spec, &decks, &seat_commanders(spec.seed));
    let trace = pilot_to_end(old, |d, s| {
        let ready = controls(s, 1, CAVERNS) && p2.iter().all(|l| controls(s, 1, l));
        let choice = match d.player {
            1 if lucky && d.tag == "ChooseCard" && !controls(s, 1, CAVERNS) => {
                labelled(d, "Begin the game with Test Caverns")
            }
            1 if own_main(d, s) => p2
                .iter()
                .find(|l| !controls(s, 1, l))
                .and_then(|l| labelled(d, &format!("Play {l}")))
                .or_else(|| {
                    (!controls(s, 1, CAVERNS))
                        .then(|| labelled(d, "Play Test Caverns"))
                        .flatten()
                }),
            0 if controls(s, 0, ORCHARD) => act(d, s),
            0 if own_main(d, s) && ready => labelled(d, "Play Test Orchard"),
            0 if own_main(d, s) => labelled(d, "Play Test Wastes"),
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    });
    run_game_with_decks(&cards, &spec, &decks, &script_of(&trace))
}

fn pass(_: &DecisionSnapshot, _: &PublicSummary) -> Option<u32> {
    None
}

fn tap_orchard(d: &DecisionSnapshot, s: &PublicSummary) -> Option<u32> {
    own_main(d, s)
        .then(|| labelled(d, "Tap Test Orchard"))
        .flatten()
}

fn cast_strongbox(d: &DecisionSnapshot, s: &PublicSummary) -> Option<u32> {
    own_main(d, s)
        .then(|| labelled(d, "Cast Test Strongbox"))
        .flatten()
}

/// The divergence of `r`, with the kind and explanation asserted.
fn first_divergence(r: GameReport, id: &str) -> Divergence {
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some(id)),
        "{d:#?}"
    );
    d
}

/// Changes both engines' states now, which the shapes need to be the same,
/// and the state before the last input, which the form where mettle-core
/// adds no mana compares with them.
fn both_now(d: &mut Divergence, f: impl Fn(&mut PublicSummary)) {
    for s in [
        &mut d.old_summary,
        &mut d.new_summary,
        &mut d.previous_summary,
    ]
    .into_iter()
    .flatten()
    {
        f(s);
    }
}

/// Changes the old engine's decision.
fn old_now(d: &mut Divergence, f: impl Fn(&mut DecisionSnapshot)) {
    if let Some(o) = &mut d.old_decision {
        f(o);
    }
}

/// Changes mettle-core's decision.
fn new_now(d: &mut Divergence, f: impl Fn(&mut DecisionSnapshot)) {
    if let Some(n) = &mut d.new_decision {
        f(n);
    }
}

/// Changes the decision the last input answered.
fn then_now(d: &mut Divergence, f: impl Fn(&mut DecisionSnapshot)) {
    if let Some(x) = &mut d.previous {
        f(x);
    }
}

/// Changes the permanents named `name` in both states.
fn each_named(d: &mut Divergence, name: &'static str, f: impl Fn(&mut PublicSummary, usize)) {
    both_now(d, |s| {
        let places: Vec<usize> = (0..s.battlefield.len())
            .filter(|i| s.battlefield[*i].name == name)
            .collect();
        for i in places {
            f(s, i);
        }
    });
}

/// The negative cases every form of KD-26 shares: the land must be an
/// opponent's, with no luck counter, its controller still in the game, no
/// Test Moon (CR 305.7), the reading permanent the deciding player's, and the
/// states and the decisions' asker the same, with their kind and rule as
/// the form has them.
fn refused_outside_the_shape(d: &Divergence) {
    let (Some(o), Some(s)) = (&d.old_decision, &d.old_summary) else {
        panic!("{d:#?}")
    };
    // The deciding player, and the opponent whose Caverns is read.
    let p = o.player;
    let q = s
        .battlefield
        .iter()
        .find(|x| x.name == CAVERNS && x.controller != p)
        .map_or_else(|| panic!("{s:#?}"), |x| x.controller);
    // A luck counter (CR 122.1): mettle-core counts any color too.
    refused_from(d, |d| {
        each_named(d, CAVERNS, |s, i| {
            s.battlefield[i].counters.push(("luck".to_owned(), 1));
        });
    });
    // Another opponent's land with a luck counter gives every color as well.
    refused_from(d, |d| {
        both_now(d, |s| {
            let mut lucky = permanent(CAVERNS, q);
            lucky.counters.push(("luck".to_owned(), 1));
            s.battlefield.push(lucky);
        });
    });
    // The land is the deciding player's own.
    refused_from(d, |d| {
        each_named(d, CAVERNS, |s, i| s.battlefield[i].controller = p);
    });
    // Its controller has left the game.
    refused_from(d, |d| {
        both_now(d, |s| {
            let gone: Vec<u8> = s
                .battlefield
                .iter()
                .filter(|x| x.name == CAVERNS && x.controller != p)
                .map(|x| x.controller)
                .collect();
            for c in gone {
                s.players[usize::from(c)].in_game = false;
            }
        });
    });
    // A land with no conditional mana ability.
    refused_from(d, |d| {
        each_named(d, CAVERNS, |s, i| {
            s.battlefield[i].name = "Test Island".to_owned();
        });
    });
    // A Test Moon makes it a Mountain with no ability of its own (CR 305.7).
    refused_from(d, |d| {
        both_now(d, |s| s.battlefield.push(permanent("Test Moon", q)));
    });
    // The reading permanent is the opponent's.
    refused_from(d, |d| {
        each_named(d, ORCHARD, |s, i| s.battlefield[i].controller = q);
    });
    // The states differ.
    refused_from(d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[usize::from(p)].life -= 1;
        }
    });
    // Another asker, kind or rule.
    refused_from(d, |d| new_now(d, |n| (n.player, n.decider) = (q, q)));
    refused_from(d, |d| new_now(d, |n| "Other".clone_into(&mut n.tag)));
    refused_from(d, |d| new_now(d, |n| "117.1a".clone_into(&mut n.cr)));
    // mettle-core offering more than the old engine.
    refused_from(d, |d| {
        std::mem::swap(&mut d.old_decision, &mut d.new_decision);
    });
    // A state divergence.
    refused_from(d, |d| d.kind = DivergenceKind::Summary);
}

/// The game of a reproduction with P2's Test Caverns given a luck counter as
/// it begins the game (CR 103.6): both engines count every color, so they
/// agree to the end.
fn agrees_when_lucky(r: &GameReport) {
    assert_eq!(r.opening_hand_actions, 1);
    assert!(r.divergence.is_none(), "{:#?}", r.divergence);
    assert!(r.end.is_some());
}

/// A change to a `ChooseMana`'s options and labels.
type ManaEdit = dyn Fn(&mut Vec<[u8; 6]>, &mut Vec<String>);

/// The five one-color bags, W U B R G.
fn five() -> Vec<[u8; 6]> {
    (0..5)
        .map(|i| {
            let mut bag = [0; 6];
            bag[i] = 1;
            bag
        })
        .collect()
}

#[test] // CR 106.7, CR 106.4, spec §5.9: a test that reproduces it
fn kd_26_the_colors_an_orchard_adds_are_explained() {
    let d = first_divergence(
        orchard_game(
            &[ORCHARD, "Test Wastes"],
            &["Test Island", "Test Swamp"],
            false,
            tap_orchard,
        ),
        "KD-26",
    );
    let (Some(o), Some(n), Some(s)) = (&d.old_decision, &d.new_decision, &d.new_summary) else {
        panic!("{d:?}")
    };
    let (
        DecisionDetail::ChooseMana {
            source,
            options: more,
        },
        DecisionDetail::ChooseMana { options: fewer, .. },
    ) = (&o.detail, &n.detail)
    else {
        panic!("{d:#?}")
    };
    assert_eq!(source.name, ORCHARD);
    assert_eq!(*more, five());
    assert_eq!(*fewer, [five()[1], five()[2]]);
    assert!(
        s.battlefield
            .iter()
            .any(|p| p.name == CAVERNS && p.controller == 1 && p.counters.is_empty())
    );
    refused_outside_the_shape(&d);
    let mana = |d: &mut Divergence, old: bool, f: &ManaEdit| {
        let x = if old {
            &mut d.old_decision
        } else {
            &mut d.new_decision
        };
        if let Some(x) = x
            && let DecisionDetail::ChooseMana { options, .. } = &mut x.detail
        {
            f(options, &mut x.labels);
        }
    };
    // The old engine offers fewer than the five colors.
    refused_from(&d, |d| {
        mana(d, true, &|o, l| {
            o.remove(3);
            l.remove(3);
        });
    });
    // An extra option that is no color.
    refused_from(&d, |d| {
        mana(d, true, &|o, l| {
            o.push([0, 0, 0, 0, 0, 1]);
            l.push("Add {C}".to_owned());
        });
    });
    // mettle-core's options are not some of the old engine's.
    refused_from(&d, |d| {
        mana(d, false, &|o, l| {
            o.push([0, 0, 0, 0, 0, 1]);
            l.push("Add {C}".to_owned());
        });
    });
    // mettle-core asks with one option, or none: it adds a single outcome
    // without asking (CR 106.4), so such a question would be its own error
    // (M6b-1).
    for keep in [1, 0] {
        refused_from(&d, |d| {
            mana(d, false, &move |o, l| {
                o.truncate(keep);
                l.truncate(keep);
            });
        });
    }
    // The labels are not those of the options.
    refused_from(&d, |d| mana(d, false, &|_, l| l[0] = "Add {W}".to_owned()));
    // Another source, on one side or both.
    let source = |name: &'static str, old_only: bool| {
        move |d: &mut Divergence| {
            for (i, x) in [&mut d.old_decision, &mut d.new_decision]
                .into_iter()
                .enumerate()
            {
                if let Some(x) = x
                    && let DecisionDetail::ChooseMana { source, .. } = &mut x.detail
                    && (i == 0 || !old_only)
                {
                    name.clone_into(&mut source.name);
                }
            }
        }
    };
    // mettle-core asks about another source than the old engine (M6b-3).
    refused_from(&d, |d| {
        new_now(d, |n| {
            if let DecisionDetail::ChooseMana { source, .. } = &mut n.detail {
                source.index += 1;
            }
        });
    });
    refused_from(&d, source("Test Prism Bird", false));
    refused_from(&d, source("Exotic Orchard", true));
    // Without the Caverns' luck counter both engines count every color.
    agrees_when_lucky(&orchard_game(
        &[ORCHARD, "Test Wastes"],
        &["Test Island", "Test Swamp"],
        true,
        tap_orchard,
    ));
}

#[test] // CR 106.7, CR 106.4, spec §5.9: a test that reproduces it
fn kd_26_an_orchard_that_adds_one_color_is_explained() {
    let d = first_divergence(
        orchard_game(&[ORCHARD, "Test Wastes"], &["Test Island"], false, pass),
        "KD-26",
    );
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert_eq!(o.tag, "Priority");
    assert_eq!(o.detail, n.detail);
    let at = o
        .labels
        .iter()
        .position(|l| l == "Tap Test Orchard for mana")
        .unwrap_or_else(|| panic!("{o:#?}"));
    assert_eq!(n.labels[at], "Tap Test Orchard for {U}");
    refused_outside_the_shape(&d);
    let label = |text: &'static str| {
        move |d: &mut Divergence| new_now(d, |n| text.clone_into(&mut n.labels[at]))
    };
    // No one color: colorless mana, or more than one.
    refused_from(&d, label("Tap Test Orchard for {C}"));
    refused_from(&d, label("Tap Test Orchard for {U}{B}"));
    refused_from(&d, label("Tap Test Orchard for {U} "));
    // The old engine's label names one color.
    refused_from(&d, |d| {
        old_now(d, |o| {
            "Tap Test Orchard for {G}".clone_into(&mut o.labels[at]);
        });
    });
    // The ability is not the Orchard's own.
    refused_from(&d, |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            if let DecisionDetail::Priority { actions } = &mut x.detail
                && let ActionSnapshot::ActivateMana { ability, .. } = &mut actions[at]
            {
                *ability = 1;
            }
        }
    });
    // Another permanent's label.
    refused_from(&d, |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            if let DecisionDetail::Priority { actions } = &mut x.detail
                && let ActionSnapshot::ActivateMana { source, .. } = &mut actions[at]
            {
                "Test Wastes".clone_into(&mut source.name);
            }
        }
        each_named(d, ORCHARD, |s, i| {
            s.battlefield[i].name = "Test Wastes".to_owned();
        });
        old_now(d, |o| {
            "Tap Test Wastes for mana".clone_into(&mut o.labels[at]);
        });
        new_now(d, |n| {
            "Tap Test Wastes for {U}".clone_into(&mut n.labels[at]);
        });
    });
    // Without the Caverns' luck counter both engines count every color.
    agrees_when_lucky(&orchard_game(
        &[ORCHARD, "Test Wastes"],
        &["Test Island"],
        true,
        pass,
    ));
}

/// The decision of `d` with an extra option `label` for `action` on the old
/// side, before its last option, whose mana cost has a colored mana symbol
/// ([`Divergence::old_colored_costs`]).
fn extra_option(label: &'static str, action: ActionSnapshot) -> impl Fn(&mut Divergence) {
    extra_option_of(label, action, true)
}

/// [`extra_option`], with `colored` telling whether its mana cost has a
/// colored mana symbol.
fn extra_option_of(
    label: &'static str,
    action: ActionSnapshot,
    colored: bool,
) -> impl Fn(&mut Divergence) {
    move |d| {
        let Some(DecisionDetail::Priority { actions }) = d.old_decision.as_ref().map(|o| &o.detail)
        else {
            return;
        };
        let at = actions.len() - 1;
        d.old_colored_costs.insert(at, colored);
        old_now(d, |o| {
            if let DecisionDetail::Priority { actions } = &mut o.detail {
                actions.insert(at, action.clone());
                o.labels.insert(at, label.to_owned());
            }
        });
    }
}

/// The place of the old engine's option labelled `label` in `d`.
fn old_option(d: &Divergence, label: &str) -> usize {
    d.old_decision
        .as_ref()
        .and_then(|o| o.labels.iter().position(|l| l == label))
        .unwrap_or_else(|| panic!("no {label:?}: {d:#?}"))
}

#[test] // CR 106.7, CR 601.2h, spec §5.9: a test that reproduces it
fn kd_26_a_spell_payable_with_an_orchards_color_is_explained() {
    let d = first_divergence(
        orchard_game(
            &[ORCHARD, "Test Wastes", "Test Renewal"],
            &["Test Island", "Test Swamp"],
            false,
            pass,
        ),
        "KD-26",
    );
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert!(o.labels.contains(&"Cast Test Renewal".to_owned()), "{o:#?}");
    assert!(
        !n.labels.contains(&"Cast Test Renewal".to_owned()),
        "{n:#?}"
    );
    assert!(
        n.labels.contains(&"Tap Test Orchard for mana".to_owned()),
        "{n:#?}"
    );
    // The old engine's fact: the extras' mana cost (each Test Renewal in the
    // hand) has a colored symbol; the other options cast or activate nothing
    // (ruling R-6b-3).
    let renewal = old_option(&d, "Cast Test Renewal");
    let casts: Vec<bool> = o.labels.iter().map(|l| l == "Cast Test Renewal").collect();
    assert_eq!(d.old_colored_costs, casts);
    refused_outside_the_shape(&d);
    let cast = |name: &str, zone: &str| ActionSnapshot::Cast(obj(name, zone, 0));
    // An extra whose mana cost has no colored mana symbol (CR 202.2; Test
    // Strongbox costs {1}): the colors cannot have made it castable.
    refused_from(&d, |d| d.old_colored_costs[renewal] = false);
    refused_from(&d, |d| d.old_colored_costs.clear());
    refused_from(
        &d,
        extra_option_of(
            "Cast Test Strongbox",
            cast("Test Strongbox", "Hand(P1)"),
            false,
        ),
    );
    // A KD-25 extra mixed with a KD-26 one: a cast of a card whose cost needs
    // "you control a commander" (CR 903.3d), even with a phased-out commander
    // that KD-25 needs, stays unexplained (it fails closed).
    let guardianship = extra_option(
        "Cast Test Guardianship",
        cast("Test Guardianship", "Hand(P1)"),
    );
    refused_from(&d, &guardianship);
    refused_from(&d, |d| {
        guardianship(d);
        d.new_phased_commander = vec![0];
    });
    // A cast from the command zone of a card that is no commander of the
    // player's there (no seat has one), or from another player's hand.
    refused_from(
        &d,
        extra_option("Cast Test Bolt", cast("Test Bolt", "Command")),
    );
    refused_from(
        &d,
        extra_option("Cast Test Bolt", cast("Test Bolt", "Hand(P2)")),
    );
    // A cast whose label is another card's.
    refused_from(
        &d,
        extra_option("Cast Test Insight", cast("Test Bolt", "Hand(P1)")),
    );
    // Other kinds of option.
    refused_from(&d, extra_option("Pass", ActionSnapshot::Pass));
    refused_from(
        &d,
        extra_option(
            "Play Test Forest",
            ActionSnapshot::PlayLand(obj("Test Forest", "Hand(P1)", 0)),
        ),
    );
    let mana = ActionSnapshot::ActivateMana {
        source: obj("Test Wastes", "Battlefield", 0),
        ability: 0,
    };
    refused_from(&d, extra_option("Tap Test Wastes for {C}", mana));
    let ability = |zone: &str, n: u8| ActionSnapshot::Activate {
        source: obj("Test Channel Grove", zone, 0),
        ability: n,
    };
    refused_from(
        &d,
        extra_option(
            "Activate Test Channel Grove ability 2",
            ability("Battlefield", 1),
        ),
    );
    refused_from(
        &d,
        extra_option(
            "Activate Test Channel Grove ability 1",
            ability("Hand(P1)", 1),
        ),
    );
    // An activation from the player's hand is one.
    let mut grove = d.clone();
    extra_option(
        "Activate Test Channel Grove ability 2",
        ability("Hand(P1)", 1),
    )(&mut grove);
    assert_eq!(explain(&grove), Some("KD-26"), "{grove:#?}");
    // No Orchard of the player's to tap for its mana in either engine.
    refused_from(&d, |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            let at = x
                .labels
                .iter()
                .position(|l| l.starts_with("Tap Test Orchard"));
            if let (Some(at), DecisionDetail::Priority { actions }) = (at, &mut x.detail) {
                actions.remove(at);
                x.labels.remove(at);
            }
        }
    });
    // The Orchard's label names one color in the old engine.
    refused_from(&d, |d| {
        old_now(d, |o| {
            for l in &mut o.labels {
                if l == "Tap Test Orchard for mana" {
                    "Tap Test Orchard for {W}".clone_into(l);
                }
            }
        });
    });
    // Without the Caverns' luck counter both engines offer it.
    agrees_when_lucky(&orchard_game(
        &[ORCHARD, "Test Wastes", "Test Renewal"],
        &["Test Island", "Test Swamp"],
        true,
        pass,
    ));
}

#[test] // CR 106.7, CR 602.2b, ruling R-6b-3: a test that reproduces it
fn kd_26_a_hand_ability_payable_with_an_orchards_color_is_explained() {
    // Test Channel Grove's channel ability costs {1}{G} (CR 113.6m): the old
    // engine counts {G} from the Orchard, mettle-core only {U} and {B}.
    let d = first_divergence(
        orchard_game(
            &[ORCHARD, "Test Wastes", "Test Channel Grove"],
            &["Test Island", "Test Swamp"],
            false,
            pass,
        ),
        "KD-26",
    );
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    let channel = "Activate Test Channel Grove ability 2";
    assert!(!n.labels.contains(&channel.to_owned()), "{n:#?}");
    let extras: Vec<bool> = o.labels.iter().map(|l| l == channel).collect();
    assert!(extras.contains(&true), "{o:#?}");
    assert_eq!(d.old_colored_costs, extras);
    refused_outside_the_shape(&d);
    // The fact says the ability's mana cost has no colored mana symbol.
    let at = old_option(&d, channel);
    refused_from(&d, |d| d.old_colored_costs[at] = false);
    // Without the Caverns' luck counter both engines offer it.
    agrees_when_lucky(&orchard_game(
        &[ORCHARD, "Test Wastes", "Test Channel Grove"],
        &["Test Island", "Test Swamp"],
        true,
        pass,
    ));
}

#[test] // CR 106.7, CR 601.2h
fn kd_26_a_spell_and_an_orchards_one_color_at_once_are_explained() {
    let d = first_divergence(
        orchard_game(
            &[ORCHARD, "Test Wastes", "Test Renewal"],
            &["Test Island"],
            false,
            pass,
        ),
        "KD-26",
    );
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert!(o.labels.contains(&"Cast Test Renewal".to_owned()), "{o:#?}");
    assert!(
        o.labels.contains(&"Tap Test Orchard for mana".to_owned()),
        "{o:#?}"
    );
    assert!(
        n.labels.contains(&"Tap Test Orchard for {U}".to_owned()),
        "{n:#?}"
    );
    refused_outside_the_shape(&d);
}

#[test] // CR 106.7, CR 601.2h, spec §5.9: a test that reproduces it
fn kd_26_a_payment_with_an_orchards_color_is_explained() {
    let d = first_divergence(
        orchard_game(
            &[ORCHARD, "Test Wastes", "Test Strongbox"],
            &["Test Island", "Test Swamp"],
            false,
            cast_strongbox,
        ),
        "KD-26",
    );
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    let (DecisionDetail::PayMana { plans: more, .. }, DecisionDetail::PayMana { plans: fewer, .. }) =
        (&o.detail, &n.detail)
    else {
        panic!("{d:#?}")
    };
    let colors = |plans: &[PlanSnapshot]| -> Vec<[u8; 6]> {
        plans
            .iter()
            .filter(|p| p.activations.len() == 1 && p.activations[0].0.name == ORCHARD)
            .map(|p| p.activations[0].2)
            .collect()
    };
    assert_eq!(colors(more), five());
    assert_eq!(colors(fewer), [five()[1], five()[2]]);
    refused_outside_the_shape(&d);
    // The old engine's extra plan that taps the Orchard for {W}, changed by
    // `f`.
    let extra = |f: fn(&mut PlanSnapshot, &mut String)| {
        move |d: &mut Divergence| {
            old_now(d, |o| {
                if let DecisionDetail::PayMana { plans, .. } = &mut o.detail
                    && let Some(i) = plans.iter().position(|p| {
                        p.activations
                            .first()
                            .is_some_and(|a| a.0.name == ORCHARD && a.2 == five()[0])
                    })
                {
                    f(&mut plans[i], &mut o.labels[i]);
                }
            });
        }
    };
    // Two activations, the Orchard's among them.
    refused_from(
        &d,
        extra(|p, l| {
            p.activations
                .push((obj("Test Wastes", "Battlefield", 0), 0, [0, 0, 0, 0, 0, 1]));
            p.spend = [1, 0, 0, 0, 0, 1];
            "Pay with Test Orchard, Test Wastes".clone_into(l);
        }),
    );
    // A bag of no color, of two mana, or of another ability.
    refused_from(
        &d,
        extra(|p, _| {
            p.activations[0].2 = [0, 0, 0, 0, 0, 1];
            p.spend = [0, 0, 0, 0, 0, 1];
        }),
    );
    refused_from(
        &d,
        extra(|p, _| {
            p.activations[0].2 = [2, 0, 0, 0, 0, 0];
            p.spend = [2, 0, 0, 0, 0, 0];
        }),
    );
    refused_from(&d, extra(|p, _| p.activations[0].1 = 1));
    // Spending other mana than the Orchard's.
    refused_from(&d, extra(|p, _| p.spend = [1, 0, 0, 0, 0, 1]));
    // A label that is not that plan's.
    refused_from(&d, extra(|_, l| "Pay with Test Wastes".clone_into(l)));
    // Another source.
    refused_from(
        &d,
        extra(|p, l| {
            "Test Prism Bird".clone_into(&mut p.activations[0].0.name);
            "Pay with Test Prism Bird".clone_into(l);
        }),
    );
    // The spells differ, or the last labels do.
    refused_from(&d, |d| {
        old_now(d, |o| {
            if let DecisionDetail::PayMana { spell, .. } = &mut o.detail {
                spell.index += 1;
            }
        });
    });
    refused_from(&d, |d| {
        old_now(d, |o| {
            if let Some(l) = o.labels.last_mut() {
                "Pay with Test Wastes".clone_into(l);
            }
        });
    });
    // Without the Caverns' luck counter both engines offer the same plans.
    agrees_when_lucky(&orchard_game(
        &[ORCHARD, "Test Wastes", "Test Strongbox"],
        &["Test Island", "Test Swamp"],
        true,
        cast_strongbox,
    ));
}

/// The basic lands P1 plays after its Test Orchard, before it casts a Test
/// Signet: with its Test Wastes and the Orchard they give more ways to pay
/// {2} than either engine lists (CR 601.2h).
const BASICS: [&str; 5] = [
    "Test Plains",
    "Test Island",
    "Test Swamp",
    "Test Mountain",
    "Test Forest",
];

fn lands_then_signet(d: &DecisionSnapshot, s: &PublicSummary) -> Option<u32> {
    signet_after(&BASICS, d, s)
}

/// P1 plays each of `basics` once, then casts a Test Signet.
fn signet_after(basics: &[&str], d: &DecisionSnapshot, s: &PublicSummary) -> Option<u32> {
    if !own_main(d, s) {
        return None;
    }
    let missing: Vec<&str> = basics
        .iter()
        .copied()
        .filter(|l| !controls(s, 0, l))
        .collect();
    if missing.is_empty() {
        labelled(d, "Cast Test Signet")
    } else {
        missing
            .iter()
            .find_map(|l| labelled(d, &format!("Play {l}")))
    }
}

/// The game of [`lands_then_signet`]: P2's Test Island, Test Swamp and Test
/// Mountain give P1's Orchard {U}, {B} and {R} in mettle-core, and the old
/// engine adds {W} and {G} for P2's Caverns with no luck counter.
fn capped_game(lucky: bool) -> GameReport {
    let mut p1 = vec![ORCHARD, "Test Wastes", "Test Signet"];
    p1.extend(BASICS);
    orchard_game(
        &p1,
        &["Test Island", "Test Swamp", "Test Mountain"],
        lucky,
        lands_then_signet,
    )
}

/// The mana `plan`'s activations add, by type.
fn produced(plan: &PlanSnapshot) -> [u32; 6] {
    let mut out = [0; 6];
    for a in &plan.activations {
        for (o, n) in out.iter_mut().zip(a.2) {
            *o += u32::from(n);
        }
    }
    out
}

/// The plans of a `PayMana` and its labels, "Pay manually" the last one.
fn plans_of(x: &mut DecisionSnapshot) -> (&mut Vec<PlanSnapshot>, &mut Vec<String>) {
    let DecisionDetail::PayMana { plans, .. } = &mut x.detail else {
        panic!("not a payment: {}", x.tag)
    };
    (plans, &mut x.labels)
}

/// The places in `a` of the plans `b` does not list.
fn only_in(a: &[PlanSnapshot], b: &[PlanSnapshot]) -> Vec<usize> {
    (0..a.len()).filter(|i| !b.contains(&a[*i])).collect()
}

#[test] // CR 106.7, CR 601.2h, spec §5.9: a test that reproduces it
fn kd_26_a_capped_payment_with_an_orchards_color_is_explained() {
    let d = first_divergence(capped_game(false), "KD-26");
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    let (DecisionDetail::PayMana { plans: more, .. }, DecisionDetail::PayMana { plans: fewer, .. }) =
        (&o.detail, &n.detail)
    else {
        panic!("{d:#?}")
    };
    // Both engines cut the list at the most plans they offer.
    let cap = kiln_engine::mana::MAX_PLANS;
    assert_eq!((more.len(), fewer.len()), (cap, cap));
    // P1's pool is empty: each plan spends what its activations add.
    assert_eq!(
        d.old_summary.as_ref().map(|s| s.players[0].mana_pool),
        Some([0; 6])
    );
    assert!(more.iter().chain(fewer).all(|p| p.spend == produced(p)));
    let colors = |plans: &[PlanSnapshot]| -> BTreeSet<[u8; 6]> {
        plans
            .iter()
            .flat_map(|p| &p.activations)
            .filter(|a| a.0.name == ORCHARD)
            .map(|a| a.2)
            .collect()
    };
    assert_eq!(colors(more), five().into_iter().collect());
    assert_eq!(colors(fewer), five()[1..4].iter().copied().collect());
    let (old_only, new_only) = (only_in(more, fewer), only_in(fewer, more));
    // The old engine's plans that mettle-core's list lacks tap the Orchard
    // for {W} or {G}; mettle-core's that the old engine's lacks tap lands.
    assert!(!old_only.is_empty());
    assert!(old_only.iter().all(|i| {
        more[*i]
            .activations
            .iter()
            .any(|a| a.0.name == ORCHARD && [five()[0], five()[4]].contains(&a.2))
    }));
    assert!(!new_only.is_empty());
    assert!(
        new_only
            .iter()
            .all(|i| fewer[*i].activations.iter().all(|a| a.0.name != ORCHARD))
    );
    refused_outside_the_shape(&d);
    let (first_old, first_new) = (old_only[0], new_only[0]);
    // A list below the cap: both without a plan they share, or one engine's
    // without one of its own. mettle-core's list below the cap is the sixth
    // form's (plan E4g, Task 8a) when the steps by hand are known, and stays
    // unexplained without them.
    refused_from(&d, |d| {
        let shared = more
            .iter()
            .rposition(|p| fewer.contains(p))
            .unwrap_or_else(|| panic!("{more:#?}"));
        let theirs = fewer
            .iter()
            .position(|p| *p == more[shared])
            .unwrap_or_else(|| panic!("{fewer:#?}"));
        old_now(d, |x| {
            let (plans, labels) = plans_of(x);
            plans.remove(shared);
            labels.remove(shared);
        });
        new_now(d, |x| {
            let (plans, labels) = plans_of(x);
            plans.remove(theirs);
            labels.remove(theirs);
        });
    });
    let without_its_own = |d: &mut Divergence| {
        new_now(d, |x| {
            let (plans, labels) = plans_of(x);
            plans.remove(first_new);
            labels.remove(first_new);
        });
    };
    let mut shorter = d.clone();
    without_its_own(&mut shorter);
    assert_eq!(explain(&shorter), Some("KD-26"));
    refused_from(&d, |d| {
        without_its_own(d);
        d.old_manual_steps.clear();
    });
    refused_from(&d, |d| {
        old_now(d, |x| {
            let (plans, labels) = plans_of(x);
            plans.remove(first_old);
            labels.remove(first_old);
        });
    });
    // The old engine's plans do not all spend the same: the last one both
    // list also takes {C} from the pool.
    refused_from(&d, |d| {
        let shared = more
            .iter()
            .rposition(|p| fewer.contains(p))
            .unwrap_or_else(|| panic!("{more:#?}"));
        let theirs = fewer
            .iter()
            .position(|p| *p == more[shared])
            .unwrap_or_else(|| panic!("{fewer:#?}"));
        let take_c = |at: usize| {
            move |x: &mut DecisionSnapshot| {
                let (plans, labels) = plans_of(x);
                plans[at].spend[5] += 1;
                labels[at] = plan_label(&plans[at]);
            }
        };
        old_now(d, take_c(shared));
        new_now(d, take_c(theirs));
    });
    // An old plan mettle-core's list lacks whose Orchard activation is of
    // another permanent, ability or bag.
    let old_orchard = |f: fn(&mut (ObjRef, u8, [u8; 6]))| {
        move |d: &mut Divergence| {
            old_now(d, |x| {
                let (plans, labels) = plans_of(x);
                let plan = &mut plans[first_old];
                for a in &mut plan.activations {
                    if a.0.name == ORCHARD {
                        f(a);
                    }
                }
                labels[first_old] = plan_label(plan);
            });
        }
    };
    refused_from(
        &d,
        old_orchard(|a| "Test Prism Bird".clone_into(&mut a.0.name)),
    );
    refused_from(&d, old_orchard(|a| a.1 = 1));
    refused_from(&d, old_orchard(|a| a.2 = [0, 0, 0, 0, 0, 1]));
    // mettle-core's list gets those colors from the Orchard too: two plans
    // only it lists tap the Orchard for {G} and {W} instead of their second
    // land, and spend what they tap for.
    refused_from(&d, |d| {
        new_now(d, |x| {
            let (plans, labels) = plans_of(x);
            for (k, color) in [five()[4], five()[0]].into_iter().enumerate() {
                let plan = &mut plans[new_only[k]];
                plan.activations[1] = more
                    .iter()
                    .flat_map(|p| &p.activations)
                    .find(|a| a.0.name == ORCHARD && a.2 == color)
                    .cloned()
                    .unwrap_or_else(|| panic!("{more:#?}"));
                plan.spend = produced(plan);
                labels[new_only[k]] = plan_label(plan);
            }
        });
    });
    // A plan only mettle-core lists, changed by `f`, its label its own.
    let new_plan = |f: fn(&mut PlanSnapshot, &[PlanSnapshot])| {
        move |d: &mut Divergence| {
            new_now(d, |x| {
                let (plans, labels) = plans_of(x);
                f(&mut plans[first_new], more);
                labels[first_new] = plan_label(&plans[first_new]);
            });
        }
    };
    // It taps a source the old engine's plans never tap.
    refused_from(
        &d,
        new_plan(|p, _| "Test Prism Bird".clone_into(&mut p.activations[0].0.name)),
    );
    // It does not pay the cost: without its second land it takes a mana
    // from P1's empty pool (CR 601.2h, 118.3), or with a third land (not the
    // Orchard, whose colors the old plans' extras need) it pays more than
    // every other plan.
    refused_from(
        &d,
        new_plan(|p, _| {
            p.activations.pop();
        }),
    );
    refused_from(
        &d,
        new_plan(|p, more| {
            let third = more
                .iter()
                .flat_map(|q| &q.activations)
                .find(|a| {
                    a.0.name != ORCHARD && p.activations.iter().all(|b| b.0.index != a.0.index)
                })
                .cloned()
                .unwrap_or_else(|| panic!("{more:#?}"));
            p.activations.push(third);
            p.spend = produced(p);
        }),
    );
    // It taps one permanent twice (CR 107.5).
    refused_from(
        &d,
        new_plan(|p, _| {
            p.activations[1] = p.activations[0].clone();
            p.spend = produced(p);
        }),
    );
    // The plans both list in another order.
    refused_from(&d, |d| {
        new_now(d, |x| {
            let (plans, labels) = plans_of(x);
            let shared: Vec<usize> = (0..plans.len())
                .filter(|i| more.contains(&plans[*i]))
                .collect();
            plans.swap(shared[0], shared[1]);
            labels.swap(shared[0], shared[1]);
        });
    });
    // A label that is not its plan's, on either side.
    refused_from(&d, |d| {
        old_now(d, |x| {
            "Pay with Test Wastes".clone_into(&mut x.labels[first_old]);
        });
    });
    refused_from(&d, |d| {
        new_now(d, |x| {
            "Pay with Test Wastes".clone_into(&mut x.labels[first_new]);
        });
    });
    // The spells differ.
    refused_from(&d, |d| {
        old_now(d, |o| {
            if let DecisionDetail::PayMana { spell, .. } = &mut o.detail {
                spell.index += 1;
            }
        });
    });
    // Without the Caverns' luck counter both engines offer the same plans.
    agrees_when_lucky(&capped_game(true));
}

/// The fewer basic lands of [`capped_old_game`].
fn four_lands_then_signet(d: &DecisionSnapshot, s: &PublicSummary) -> Option<u32> {
    signet_after(&BASICS[..4], d, s)
}

/// [`capped_game`] with one basic land fewer: the old engine, with the five
/// colors, still has more ways to pay {2} than it lists, mettle-core fewer.
fn capped_old_game(lucky: bool) -> GameReport {
    let mut p1 = vec![ORCHARD, "Test Wastes", "Test Signet"];
    p1.extend(&BASICS[..4]);
    orchard_game(
        &p1,
        &["Test Island", "Test Swamp", "Test Mountain"],
        lucky,
        four_lands_then_signet,
    )
}

#[test] // CR 106.7, CR 601.2h, plan E4g Task 8a (M8a-3): a built game
fn kd_26_a_payment_capped_in_the_old_engine_alone_is_explained() {
    let d = first_divergence(capped_old_game(false), "KD-26");
    let (more, fewer) = plans(&d);
    let cap = kiln_engine::mana::MAX_PLANS;
    assert_eq!(more.len(), cap);
    assert!(fewer.len() < cap, "{}", fewer.len());
    // By hand the old engine also taps the Orchard for {W} and {G}; each
    // plan only it lists taps the Orchard for one of those, and some plan
    // only mettle-core lists was cut from the old engine's list.
    let extra = extra_steps(&d);
    let [w, g] = [five()[0], five()[4]];
    assert!(
        extra.len() == 2
            && extra.iter().all(|s| matches!(s,
                StepSnapshot::Activate { source, ability: 0, bag }
                    if source.name == ORCHARD && [w, g].contains(bag))),
        "{extra:#?}"
    );
    let old_only = only_in(more, fewer);
    assert!(!old_only.is_empty());
    assert!(old_only.iter().all(|i| {
        more[*i]
            .activations
            .iter()
            .any(|a| a.0.name == ORCHARD && [w, g].contains(&a.2))
    }));
    assert!(!only_in(fewer, more).is_empty());
    refused_outside_the_shape(&d);
    // Only the sixth form takes it, which reads the steps by hand.
    refused_from(&d, |d| d.old_manual_steps.clear());
    refused_from(&d, |d| d.new_manual_steps.clear());
    agrees_when_lucky(&capped_old_game(true));
}

/// Game `index` of the E4g gate's configuration `name`, which must stop at a
/// divergence that `id` explains.
fn gate_divergence(name: &str, index: u64, id: &str) -> Divergence {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let c = select(e4g(), Some(name), Some(index)).unwrap_or_else(|e| panic!("{e}"));
    let r = run_game(&cards, &c[0].spec(0), &[]);
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some(id), "{d:#?}");
    d
}

/// Both engines' plans of a payment divergence, the old engine's first.
fn plans(d: &Divergence) -> (&[PlanSnapshot], &[PlanSnapshot]) {
    match (
        d.old_decision.as_ref().map(|o| &o.detail),
        d.new_decision.as_ref().map(|n| &n.detail),
    ) {
        (
            Some(DecisionDetail::PayMana { plans: more, .. }),
            Some(DecisionDetail::PayMana { plans: fewer, .. }),
        ) => (more, fewer),
        _ => panic!("{d:#?}"),
    }
}

/// The steps by hand only the old engine offers, when mettle-core's are the
/// old engine's with some taken out, in order.
fn extra_steps(d: &Divergence) -> Vec<StepSnapshot> {
    let mut kept = d.new_manual_steps.iter().peekable();
    let mut out = Vec::new();
    for s in &d.old_manual_steps {
        if kept.peek() == Some(&s) {
            kept.next();
        } else {
            out.push(s.clone());
        }
    }
    assert!(kept.next().is_none(), "{d:#?}");
    out
}

/// The step that taps a Test Orchard for its first mana ability for one
/// mana of the color `bag`.
fn orchard_step(at: usize, bag: [u8; 6]) -> StepSnapshot {
    StepSnapshot::Activate {
        source: obj(ORCHARD, "Battlefield", at),
        ability: 0,
        bag,
    }
}

/// `plan` with its activations in the other order: a plan of the same
/// sources and mana that neither engine lists.
fn reversed(plan: &PlanSnapshot) -> PlanSnapshot {
    let mut p = plan.clone();
    p.activations.reverse();
    p
}

/// Adds `plan` with its label at the end of the plans of `x`, before "Pay
/// manually".
fn push_plan(x: &mut DecisionSnapshot, plan: PlanSnapshot) {
    let label = plan_label(&plan);
    let (plans, labels) = plans_of(x);
    let at = plans.len();
    plans.push(plan);
    labels.insert(at, label);
}

#[test] // CR 106.7, CR 601.2h, plan E4g Task 8a: a gate game that reproduces it
fn kd_26_a_payment_with_other_mana_is_explained_by_the_steps_by_hand() {
    let d = gate_divergence(
        "p4-c40-land400-pass300-keep700-concede0-random",
        31,
        "KD-26",
    );
    let (more, fewer) = plans(&d);
    // Below the cap the old engine lists every plan, mettle-core's among them.
    assert_eq!((more.len(), fewer.len()), (6, 4));
    assert!(only_in(fewer, more).is_empty());
    // By hand the old engine also taps P2's Orchard (place 8) for {W} and
    // {G}, which only P4's Caverns with no luck counter gives it.
    let (w, g) = (five()[0], five()[4]);
    assert_eq!(extra_steps(&d), [orchard_step(8, g), orchard_step(8, w)]);
    // The plans only the old engine lists tap a Test Crypt and the Orchard
    // for one of those: they spend other mana than the Orchard's.
    let old_only = only_in(more, fewer);
    assert_eq!(old_only, [1, 5]);
    for (i, color) in old_only.iter().zip([w, g]) {
        let names: Vec<&str> = more[*i]
            .activations
            .iter()
            .map(|a| a.0.name.as_str())
            .collect();
        assert_eq!(names, ["Test Crypt", ORCHARD]);
        assert_eq!(more[*i].activations[1].2, color);
    }
    refused_outside_the_shape(&d);
    // Without the steps by hand no form takes it: those plans spend other
    // mana, and the lists are below the cap.
    refused_from(&d, |d| d.old_manual_steps.clear());
    // The old engine's steps without the {W} one: its plan does not pay from
    // them.
    refused_from(&d, |d| {
        d.old_manual_steps.retain(|s| *s != orchard_step(8, w));
    });
    // An extra step of another permanent, or for {C}, or of another ability.
    for change in [
        |s: &mut StepSnapshot| {
            if let StepSnapshot::Activate { source, .. } = s {
                "Test Prism Bird".clone_into(&mut source.name);
            }
        },
        |s: &mut StepSnapshot| {
            if let StepSnapshot::Activate { bag, .. } = s {
                *bag = [0, 0, 0, 0, 0, 1];
            }
        },
        |s: &mut StepSnapshot| {
            if let StepSnapshot::Activate { ability, .. } = s {
                *ability = 2;
            }
        },
    ] {
        refused_from(&d, |d| {
            for s in &mut d.old_manual_steps {
                if *s == orchard_step(8, w) {
                    change(s);
                }
            }
        });
    }
    // mettle-core's steps the old engine's with others taken out: not a
    // subsequence.
    refused_from(&d, |d| {
        std::mem::swap(&mut d.old_manual_steps, &mut d.new_manual_steps);
    });
    // A plan only the old engine lists that makes none of those activations.
    let shared = more[2].clone();
    refused_from(&d, |d| old_now(d, |x| push_plan(x, reversed(&shared))));
    // A plan only mettle-core lists while the old engine's list is below the
    // cap: the old engine lists every plan it can find.
    refused_from(&d, |d| new_now(d, |x| push_plan(x, reversed(&shared))));
}

#[test] // CR 106.7, CR 601.2h, plan E4g Task 8a: a gate game that reproduces it
fn kd_26_a_capped_payment_is_explained_by_the_steps_by_hand() {
    let d = gate_divergence("p2-c40-land400-concede0-greedy", 22, "KD-26");
    let (more, fewer) = plans(&d);
    let cap = kiln_engine::mana::MAX_PLANS;
    assert_eq!((more.len(), fewer.len()), (cap, cap));
    // By hand the old engine also taps P2's Orchard (place 2) for {R}.
    assert_eq!(extra_steps(&d), [orchard_step(2, five()[3])]);
    // A plan only mettle-core lists makes an activation that no plan of the
    // old engine's makes, so the fifth form does not take it.
    let ours: Vec<&(ObjRef, u8, [u8; 6])> = more.iter().flat_map(|p| &p.activations).collect();
    let new_only = only_in(fewer, more);
    assert!(
        new_only
            .iter()
            .any(|i| fewer[*i].activations.iter().any(|a| !ours.contains(&a)))
    );
    refused_outside_the_shape(&d);
    refused_from(&d, |d| d.new_manual_steps.clear());
    // A plan only mettle-core lists that makes an activation its steps do not
    // offer: the Orchard's for {R}.
    let (at, k) = new_only
        .iter()
        .find_map(|i| {
            let k = fewer[*i]
                .activations
                .iter()
                .position(|a| a.0.name == ORCHARD)?;
            Some((*i, k))
        })
        .unwrap_or_else(|| panic!("{fewer:#?}"));
    refused_from(&d, |d| {
        new_now(d, |x| {
            let (plans, labels) = plans_of(x);
            plans[at].activations[k].2 = five()[3];
            plans[at].spend = produced(&plans[at]);
            labels[at] = plan_label(&plans[at]);
        });
    });
    // With a step that only the old engine offers and is not the Orchard's,
    // as the capped list does not show every plan it is in.
    refused_from(&d, |d| {
        let last = d.new_manual_steps.len() - 1;
        d.new_manual_steps.remove(last);
    });
}

#[test] // CR 106.7, CR 601.2h, plan E4g Task 8a: a gate game that reproduces it
fn kd_26_a_step_only_the_orchards_colors_complete_is_explained() {
    let d = gate_divergence("p3-x100-land400-concede0-greedy", 10, "KD-26");
    let (more, fewer) = plans(&d);
    assert_eq!((more.len(), fewer.len()), (9, 2));
    // P3 has a Test Caverns with a luck counter (place 0), which adds any
    // color in both engines, and its Orchard (place 6). Only the old engine
    // has the Orchard add {B}, {R} or {G} (P2's Caverns has no luck counter),
    // so only it can tap the Caverns for another color than {B} and still
    // pay the cost.
    let caverns = |bag| StepSnapshot::Activate {
        source: obj(CAVERNS, "Battlefield", 0),
        ability: 0,
        bag,
    };
    let [w, u, b, r, g] = [0, 1, 2, 3, 4].map(|i| five()[i]);
    assert_eq!(
        extra_steps(&d),
        [
            caverns(g),
            caverns(r),
            caverns(u),
            caverns(w),
            orchard_step(6, g),
            orchard_step(6, r),
            orchard_step(6, b),
        ]
    );
    refused_outside_the_shape(&d);
    refused_from(&d, |d| d.old_manual_steps.clear());
    // A step of the Caverns that no plan makes.
    refused_from(&d, |d| {
        d.old_manual_steps.push(caverns([0, 0, 0, 0, 0, 1]));
    });
    // A plan both engines list that taps the Caverns for {W} and the Orchard
    // for {U}: that color of the Caverns does not need the Orchard's extra
    // ones, so mettle-core would have offered the step.
    let plan = PlanSnapshot {
        activations: vec![
            (obj(CAVERNS, "Battlefield", 0), 0, w),
            (obj(ORCHARD, "Battlefield", 6), 0, u),
        ],
        spend: [1, 1, 0, 0, 0, 0],
    };
    refused_from(&d, |d| {
        old_now(d, |x| push_plan(x, plan.clone()));
        new_now(d, |x| push_plan(x, plan.clone()));
    });
    // The same with the old engine's list at the cap, where a step need not
    // be in a listed plan.
    refused_from(&d, |d| {
        let filler = more[2].clone();
        old_now(d, |x| {
            while plans_of(x).0.len() < kiln_engine::mana::MAX_PLANS {
                push_plan(x, reversed(&filler));
            }
        });
    });
}

#[test] // CR 106.7, CR 601.2h, plan E4g Task 8a (M6b-7): a gate game that reproduces it
fn kd_26_a_spell_of_no_color_and_an_orchard_that_adds_no_mana_are_explained() {
    let d = gate_divergence("p5-x100-land400-concede3-greedy", 1, "KD-26");
    // P2's Orchard (place 2) adds no mana in mettle-core: its opponents'
    // lands are a Test Wastes, a Test Cradle with no creature and a Test
    // Caverns with no luck counter. The old engine has that Caverns give it
    // the five colors, one mana more, so P2 can also cast its Test Shroud
    // Bear, whose mana cost has a colored symbol (KD-26's priority form), and
    // its Test Scepter, whose mana cost has none (M6b-7).
    assert_eq!(d.new_dry_readers, [2]);
    let bear = old_option(&d, "Cast Test Shroud Bear");
    let scepter = old_option(&d, "Cast Test Scepter");
    assert_eq!(d.old_colored_costs.get(bear), Some(&true));
    assert_eq!(d.old_colored_costs.get(scepter), Some(&false));
    refused_outside_the_shape(&d);
    // Without that fact the extra of no color stays unexplained (M6b-7), as
    // with a reader at another place or no colors read at all.
    refused_from(&d, |d| d.new_dry_readers.clear());
    refused_from(&d, |d| d.new_dry_readers = vec![0]);
    refused_from(&d, |d| d.old_colored_costs.clear());
    // The Orchard labelled for one color in mettle-core: it adds mana there.
    refused_from(&d, |d| {
        new_now(d, |n| {
            for l in &mut n.labels {
                if l == "Tap Test Orchard for mana" {
                    "Tap Test Orchard for {G}".clone_into(l);
                }
            }
        });
    });
}

/// The labels of both engines' decisions, the old engine's first.
fn labels(d: &Divergence) -> (Vec<&str>, Vec<&str>) {
    fn of(x: Option<&DecisionSnapshot>) -> Vec<&str> {
        x.map(|x| x.labels.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }
    (of(d.old_decision.as_ref()), of(d.new_decision.as_ref()))
}

#[test] // CR 702.26b, CR 106.7, plan E4g Task 8a: gate games that reproduce it
fn kd_27_a_cradle_that_counts_phased_out_creatures_is_explained() {
    // P1's two creatures are phased out: its Cradle (place 10) adds no mana in
    // mettle-core, {G}{G} in the old engine.
    let d = gate_divergence(
        "p2-x100-land600-pass300-keep700-concede0-random",
        24,
        "KD-27",
    );
    assert_eq!(d.new_phased_creatures, [2, 0]);
    assert_eq!(
        labels(&d),
        (
            vec!["Pass", "Tap Test Cradle for {G}{G}"],
            vec!["Pass", "Tap Test Cradle for mana"]
        )
    );
    // No phased-out creature, one, or three: the counts do not differ by
    // that many.
    for k in [0, 1, 3] {
        refused_from(&d, |d| d.new_phased_creatures[0] = k);
    }
    refused_from(&d, |d| d.new_phased_creatures.clear());
    // The Cradle is P2's, or another card.
    refused_from(&d, |d| {
        each_named(d, "Test Cradle", |s, i| s.battlefield[i].controller = 1);
    });
    refused_from(&d, |d| {
        each_named(d, "Test Cradle", |s, i| {
            "Test Tower".clone_into(&mut s.battlefield[i].name);
        });
    });
    // Its first mana ability but another one, or a label of another number.
    refused_from(&d, |d| {
        old_now(d, |o| {
            if let DecisionDetail::Priority { actions } = &mut o.detail
                && let Some(ActionSnapshot::ActivateMana { ability, .. }) = actions.get_mut(1)
            {
                *ability = 1;
            }
        });
        new_now(d, |n| {
            if let DecisionDetail::Priority { actions } = &mut n.detail
                && let Some(ActionSnapshot::ActivateMana { ability, .. }) = actions.get_mut(1)
            {
                *ability = 1;
            }
        });
    });
    refused_from(&d, |d| {
        old_now(d, |o| {
            "Tap Test Cradle for {G}{G}{G}".clone_into(&mut o.labels[1]);
        });
    });
    refused_from(&d, |d| {
        new_now(d, |n| {
            "Tap Test Cradle for {G}".clone_into(&mut n.labels[1]);
        });
    });
    // mettle-core offers an option the old engine does not (M8a-4).
    refused_from(&d, |d| {
        new_now(d, |n| {
            if let DecisionDetail::Priority { actions } = &mut n.detail {
                actions.push(ActionSnapshot::PlayLand(obj("Test Forest", "Hand(P1)", 0)));
                n.labels.push("Play Test Forest".to_owned());
            }
        });
    });
    // The states differ, another asker, or another kind of divergence.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[0].life -= 1;
        }
    });
    refused_from(&d, |d| new_now(d, |n| (n.player, n.decider) = (1, 1)));
    refused_from(&d, |d| d.kind = DivergenceKind::Summary);
    // With one creature phased in, mettle-core names the {G} it adds; and the
    // old engine has P2 cast its commander from the command zone with the
    // extra mana.
    let d = gate_divergence("p4-x100-land400-concede0-greedy", 9, "KD-27");
    assert_eq!(d.new_phased_creatures, [0, 1, 0, 0]);
    assert_eq!(
        labels(&d),
        (
            vec!["Pass", "Cast Test Titan", "Tap Test Cradle for {G}"],
            vec!["Pass", "Tap Test Cradle for mana"]
        )
    );
    // The extra is a card the player does not hold, an action of another
    // kind, or a KD-25 card.
    let extra = |f: fn(&mut ActionSnapshot, &mut String)| {
        move |d: &mut Divergence| {
            old_now(d, |o| {
                if let DecisionDetail::Priority { actions } = &mut o.detail {
                    f(&mut actions[1], &mut o.labels[1]);
                }
            });
        }
    };
    refused_from(
        &d,
        extra(|a, _| {
            if let ActionSnapshot::Cast(c) = a {
                "Graveyard(P2)".clone_into(&mut c.zone);
            }
        }),
    );
    refused_from(
        &d,
        extra(|a, l| {
            *a = ActionSnapshot::PlayLand(obj("Test Forest", "Hand(P2)", 0));
            "Play Test Forest".clone_into(l);
        }),
    );
    refused_from(
        &d,
        extra(|a, l| {
            *a = ActionSnapshot::Cast(obj("Test Guardianship", "Hand(P2)", 0));
            "Cast Test Guardianship".clone_into(l);
        }),
    );
    refused_from(&d, extra(|_, l| "Cast Test Brute".clone_into(l)));
    // No option taps the Cradle (M8a-4): the extra cast alone does not show
    // the count of creatures.
    refused_from(&d, |d| {
        for (x, at) in [(&mut d.old_decision, 2), (&mut d.new_decision, 1)] {
            if let Some(x) = x
                && let DecisionDetail::Priority { actions } = &mut x.detail
            {
                actions.remove(at);
                x.labels.remove(at);
            }
        }
    });
}

/// The cards of `cards` and of `cards/defs` whose mana ability adds mana for
/// each creature its controller controls.
fn per_creature_lands(cards: &CardSets) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (_, def) in cards.old.iter() {
        for a in &def.mana_abilities {
            if let Some(Ability::Activated(x)) = def.abilities.get(usize::from(a.ability))
                && counts_creatures(&x.effect)
            {
                out.insert(def.name.clone());
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files =
        mettle_cards::defs::load_dir(&root.join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    for file in &files {
        for ability in file.faces.iter().flat_map(|f| &f.abilities) {
            if let Ability::Activated(x) = ability
                && counts_creatures(&x.effect)
            {
                out.insert(file.card.clone());
            }
        }
    }
    out
}

/// Whether `effect` adds mana in an amount that counts creatures anywhere in
/// its tree.
fn counts_creatures(effect: &Effect) -> bool {
    fn creatures(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => {
                o.get("count")
                    .and_then(|c| c.get("types"))
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|t| t.iter().any(|x| x == "creature"))
                    || o.values().any(creatures)
            }
            serde_json::Value::Array(a) => a.iter().any(creatures),
            _ => false,
        }
    }
    fn holds(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => {
                o.get("add_mana").is_some_and(creatures) || o.values().any(holds)
            }
            serde_json::Value::Array(a) => a.iter().any(holds),
            _ => false,
        }
    }
    holds(&tree(effect))
}

#[test] // CR 702.26b, the card list KD-27 names
fn the_cradles_are_the_synthetic_and_real_ones() {
    let found = per_creature_lands(&card_sets_e4h().unwrap_or_else(|e| panic!("{e}")));
    let listed: BTreeSet<String> = CREATURE_COUNT_LANDS
        .iter()
        .map(|n| (*n).to_owned())
        .collect();
    assert_eq!(listed, found);
}

#[test] // CR 109.2, CR 113.6m, plan E4g Task 8a: gate games that reproduce it
fn kd_28_an_ability_from_a_hand_under_an_abolisher_is_explained() {
    // P3's turn, and it controls a Test Abolisher: mettle-core lets P2
    // activate the Test Spirit Guide in its hand, the old engine does not.
    let d = gate_divergence("p4-c40-land400-concede0-greedy", 41, "KD-28");
    assert_eq!(
        labels(&d),
        (
            vec!["Pass"],
            vec!["Pass", "Activate Test Spirit Guide for {G}"]
        )
    );
    assert_eq!(d.old_summary.as_ref().map(|s| s.active), Some(2));
    // The Abolisher is P2's, or another card, or gone.
    refused_from(&d, |d| {
        each_named(d, "Test Abolisher", |s, i| s.battlefield[i].controller = 1);
    });
    refused_from(&d, |d| {
        each_named(d, "Test Abolisher", |s, i| {
            "Test Bear".clone_into(&mut s.battlefield[i].name);
        });
    });
    // P2 is the active player, with the Abolisher.
    refused_from(&d, |d| {
        both_now(d, |s| s.active = 1);
        each_named(d, "Test Abolisher", |s, i| s.battlefield[i].controller = 1);
    });
    // mettle-core's extra changed by `f`.
    let extra = |f: fn(&mut ActionSnapshot, &mut String)| {
        move |d: &mut Divergence| {
            new_now(d, |n| {
                if let DecisionDetail::Priority { actions } = &mut n.detail {
                    f(&mut actions[1], &mut n.labels[1]);
                }
            });
        }
    };
    // A card on the battlefield, in another hand, or of another name.
    refused_from(
        &d,
        extra(|a, _| {
            if let ActionSnapshot::ActivateMana { source, .. } = a {
                "Battlefield".clone_into(&mut source.zone);
            }
        }),
    );
    refused_from(
        &d,
        extra(|a, _| {
            if let ActionSnapshot::ActivateMana { source, .. } = a {
                "Hand(P3)".clone_into(&mut source.zone);
            }
        }),
    );
    refused_from(
        &d,
        extra(|a, l| {
            if let ActionSnapshot::ActivateMana { source, .. } = a {
                "Test Elf".clone_into(&mut source.name);
            }
            "Activate Test Elf for {G}".clone_into(l);
        }),
    );
    // A label that is not its own, an ability that is not a mana ability
    // (no hand ability card has one), or a cast of the card.
    refused_from(&d, extra(|_, l| "Activate Test Elf for {G}".clone_into(l)));
    refused_from(
        &d,
        extra(|a, l| {
            *a = ActionSnapshot::Activate {
                source: obj("Test Spirit Guide", "Hand(P2)", 0),
                ability: 0,
            };
            "Activate Test Spirit Guide ability 1".clone_into(l);
        }),
    );
    refused_from(
        &d,
        extra(|a, l| {
            *a = ActionSnapshot::Cast(obj("Test Spirit Guide", "Hand(P2)", 0));
            "Cast Test Spirit Guide".clone_into(l);
        }),
    );
    // The old engine offering it and mettle-core not, the states differing,
    // or another asker.
    refused_from(&d, |d| {
        std::mem::swap(&mut d.old_decision, &mut d.new_decision);
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[1].life -= 1;
        }
    });
    refused_from(&d, |d| new_now(d, |n| (n.player, n.decider) = (3, 3)));
    // Another game: P1 at the upkeep of P2, who controls a Test Abolisher,
    // with mana abilities that both engines offer.
    let d = gate_divergence("p2-c40-land400-concede0-greedy", 29, "KD-28");
    assert_eq!(
        labels(&d).1,
        [
            "Pass",
            "Activate Test Spirit Guide for {G}",
            "Activate Test Confluence for mana",
            "Tap Test Mountain for {R}"
        ]
    );
}

/// The names in `cards` and `cards/defs` of the cards with a static ability
/// that stops a player's opponents from activating the abilities of
/// artifacts, creatures and enchantments during that player's turn.
fn abolishers(cards: &CardSets) -> BTreeSet<String> {
    let stops = |a: &Ability| {
        let Ability::Static(x) = a else {
            return false;
        };
        let v = serde_json::to_value(x).unwrap_or_else(|e| panic!("{e}"));
        v.get("condition") == Some(&serde_json::json!("your_turn"))
            && v.pointer("/effect/cant_activate/who") == Some(&serde_json::json!("opponent"))
            && v.pointer("/effect/cant_activate/sources/types")
                == Some(&serde_json::json!(["artifact", "creature", "enchantment"]))
    };
    let mut out: BTreeSet<String> = cards
        .old
        .iter()
        .filter(|(_, def)| def.abilities.iter().any(stops))
        .map(|(_, def)| def.name.clone())
        .collect();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files =
        mettle_cards::defs::load_dir(&root.join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    for file in &files {
        if file.faces.iter().flat_map(|f| &f.abilities).any(stops) {
            out.insert(file.card.clone());
        }
    }
    out
}

/// The names of the artifact, creature and enchantment cards of `cards` with
/// an activated ability that works from a hand.
fn hand_ability_cards(cards: &CardSets) -> BTreeSet<String> {
    cards
        .old
        .iter()
        .filter(|(_, def)| {
            [
                CardType::Artifact,
                CardType::Creature,
                CardType::Enchantment,
            ]
            .into_iter()
            .any(|t| def.is(t))
                && def.abilities.iter().any(|a| {
                    matches!(a, Ability::Activated(x)
                        if x.zone == Some(mettle_cards::ir::ZoneName::Hand))
                })
        })
        .map(|(_, def)| def.name.clone())
        .collect()
}

#[test] // CR 109.2, CR 113.6m, the card lists KD-28 names
fn the_abolishers_and_hand_abilities_are_the_synthetic_and_real_ones() {
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let listed = |l: &[&str]| -> BTreeSet<String> { l.iter().map(|n| (*n).to_owned()).collect() };
    assert_eq!(abolishers(&cards), listed(ABOLISHERS));
    // The synthetic one, and the real ones the verified decks' pool has.
    let found = hand_ability_cards(&cards);
    assert_eq!(found, listed(&HAND_ABILITY_CARDS[..1]));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files =
        mettle_cards::defs::load_dir(&root.join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    for name in &HAND_ABILITY_CARDS[1..] {
        let file = files
            .iter()
            .find(|f| f.card == *name)
            .unwrap_or_else(|| panic!("no card file for {name}"));
        assert!(
            file.faces.iter().flat_map(|f| &f.abilities).any(|a| {
                matches!(a, Ability::Activated(x)
                    if x.zone == Some(mettle_cards::ir::ZoneName::Hand))
            }),
            "{name}"
        );
    }
    match mettle_parity::real::load_real_cards(&root).unwrap_or_else(|e| panic!("{e}")) {
        Some(real) => {
            let r = hand_ability_cards(&real.sets);
            assert!(r.is_subset(&listed(HAND_ABILITY_CARDS)), "{r:?}");
        }
        None => eprintln!("skipping the verified decks' pool: no card DB"),
    }
}

#[test] // CR 603.4, CR 608.2h, plan E4g Task 8a: gate games that reproduce it
fn kd_29_a_strongbox_that_left_tapped_is_explained() {
    // P3's Test Strongbox left the battlefield tapped with its draw-step
    // trigger on the stack: mettle-core deals the damage, the old engine not.
    let d = gate_divergence(
        "p3-x100-land600-pass700-keep700-concede0-random",
        32,
        "KD-29",
    );
    assert_eq!(
        d.new_departed_tapped,
        Some(("Test Strongbox".to_owned(), 2, true))
    );
    let life = |s: &Option<PublicSummary>| s.as_ref().map(|s| s.players[2].life);
    assert_eq!(life(&d.new_summary), life(&d.old_summary).map(|l| l - 1));
    assert_eq!(life(&d.previous_summary), life(&d.old_summary));
    // The source had not left, or the trigger is another player's.
    refused_from(&d, |d| d.new_departed_tapped = None);
    refused_from(&d, |d| {
        d.new_departed_tapped = Some(("Test Strongbox".to_owned(), 1, true));
    });
    // The source untapped when it left (or never seen tapped with the
    // trigger on top): by the CR the ability does nothing then, so
    // mettle-core's damage would be its own error (CR 603.4, 608.2h).
    refused_from(&d, |d| {
        d.new_departed_tapped = Some(("Test Strongbox".to_owned(), 2, false));
    });
    // Two damage, the old engine's life changed too, or another difference.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[2].life -= 1;
        }
    });
    refused_from(&d, |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.players[2].life -= 1;
        }
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[2].hand.push("Test Bear".to_owned());
        }
    });
    // The trigger then was another ability, another card's, or targeted.
    let then_top = |f: fn(&mut mettle_parity::snapshot::StackSummary)| {
        move |d: &mut Divergence| {
            if let Some(top) = d.previous_summary.as_mut().and_then(|s| s.stack.last_mut()) {
                f(top);
            }
        }
    };
    refused_from(&d, then_top(|t| t.ability = Some(1)));
    refused_from(&d, then_top(|t| "Test Tower".clone_into(&mut t.name)));
    refused_from(&d, then_top(|t| t.triggered = false));
    refused_from(&d, then_top(|t| t.modes.push(0)));
    refused_from(&d, then_top(|t| t.targets.push(TargetRef::Player(2))));
    refused_from(
        &d,
        then_top(|t| {
            t.targets
                .push(TargetRef::Object(obj("Test Bear", "Battlefield", 0)));
        }),
    );
    // The last input did not pass, or the trigger is still on a stack.
    refused_from(&d, |d| {
        then_now(d, |x| {
            "Tap Test Brass for mana".clone_into(&mut x.labels[0]);
        });
    });
    refused_from(&d, |d| {
        let top = d
            .previous_summary
            .as_ref()
            .and_then(|s| s.stack.last().cloned());
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.stack.extend(top.clone());
        }
    });
    refused_from(&d, |d| d.kind = DivergenceKind::Decision);
    // A Strongbox returned to its owner's hand with its trigger on the stack.
    let d = gate_divergence(
        "p5-x100-land600-pass700-keep700-concede0-random",
        27,
        "KD-29",
    );
    assert_eq!(
        d.new_departed_tapped,
        Some(("Test Strongbox".to_owned(), 4, true))
    );
}

/// The cards of `cards` and `cards/defs` with a triggered ability whose
/// intervening "if" asks whether the card is tapped, each with that
/// ability's place among its abilities.
fn tapped_triggers(cards: &CardSets) -> BTreeSet<(String, u8)> {
    let at = |abilities: &[Ability]| -> Vec<u8> {
        (0..abilities.len())
            .filter(|i| {
                matches!(&abilities[*i], Ability::Triggered(x)
                    if serde_json::to_value(x).ok().and_then(|v| v.get("condition").cloned())
                        == Some(serde_json::json!("this_tapped")))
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

#[test] // CR 603.4, the card list KD-29 names
fn the_tapped_triggers_are_the_synthetic_and_real_ones() {
    let found = tapped_triggers(&card_sets_e4h().unwrap_or_else(|e| panic!("{e}")));
    let listed: BTreeSet<(String, u8)> = TAPPED_TRIGGERS
        .iter()
        .map(|(n, i)| ((*n).to_owned(), *i))
        .collect();
    assert_eq!(listed, found);
}

#[test] // CR 603.10a, CR 603.3b, plan E4g Task 8a: a gate game that reproduces it
fn kd_14_an_order_against_a_trigger_put_on_the_stack_is_explained() {
    // An enchantment that Test Opal made a creature dies with another
    // creature that Test Blood watches: mettle-core has P1's Test Mourner
    // trigger too and asks P1 to order it with Test Blood's; the old engine,
    // with Test Blood's alone, put it on the stack and asks P2, the active
    // player.
    let d = gate_divergence("p4-x100-land400-concede0-greedy", 18, "KD-14");
    let (Some(o), Some(n), Some(old)) = (&d.old_decision, &d.new_decision, &d.old_summary) else {
        panic!("{d:#?}")
    };
    assert_eq!((o.tag.as_str(), o.player, old.active), ("Priority", 1, 1));
    assert_eq!(
        n.detail,
        DecisionDetail::OrderTriggers {
            triggers: vec![("Test Blood".to_owned(), 1), ("Test Mourner".to_owned(), 1)]
        }
    );
    let top = old
        .stack
        .last()
        .map(|t| (t.name.as_str(), t.ability, t.controller));
    assert_eq!(top, Some(("Test Blood", Some(0), 0)));
    // The old engine's stack top changed by `f`.
    let old_top = |f: fn(&mut mettle_parity::snapshot::StackSummary)| {
        move |d: &mut Divergence| {
            if let Some(t) = d.old_summary.as_mut().and_then(|s| s.stack.last_mut()) {
                f(t);
            }
        }
    };
    refused_from(&d, old_top(|t| t.ability = Some(1)));
    refused_from(&d, old_top(|t| t.controller = 1));
    refused_from(&d, old_top(|t| "Test Bond".clone_into(&mut t.name)));
    refused_from(
        &d,
        old_top(|t| {
            t.targets
                .push(mettle_parity::snapshot::TargetRef::Player(2));
        }),
    );
    // Without it, or with one more of it.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.stack.pop();
        }
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.stack.extend(s.stack.last().cloned());
        }
    });
    // The order shows another trigger no watcher's.
    refused_from(&d, |d| {
        new_now(d, |n| {
            if let DecisionDetail::OrderTriggers { triggers } = &mut n.detail {
                triggers.push(("Test Bond".to_owned(), 1));
                n.labels
                    .push("Put Test Bond ability 1 on the stack".to_owned());
            }
        });
    });
    // The old engine logged the extra trigger, or none at all.
    refused_from(&d, |d| d.trigger_extras[0].old_only = true);
    refused_from(&d, |d| d.trigger_extras.clear());
    // The same shape with KD-24's cause, a copy that left first: KD-24 does
    // not take an order against triggers put on a stack, which no gate
    // showed for it.
    refused_from(&d, |d| {
        for x in &mut d.trigger_extras {
            x.cause = Some(TriggerCause::Copy);
        }
    });
}

/// P1 plays a Test Island, then casts Test Scry and chooses to pay by hand.
fn scry_by_hand(d: &DecisionSnapshot, s: &PublicSummary) -> Option<u32> {
    if d.tag == "PayMana" {
        return labelled(d, "Pay manually");
    }
    if !own_main(d, s) {
        return None;
    }
    if controls(s, 0, "Test Island") {
        labelled(d, "Cast Test Scry")
    } else {
        labelled(d, "Play Test Island")
    }
}

#[test] // CR 106.7, CR 601.2g, plan E4g Task 8a: a test that reproduces it
fn kd_26_a_step_by_hand_with_an_orchards_color_is_explained() {
    let p1 = [ORCHARD, "Test Wastes", "Test Island", "Test Scry"];
    let p2 = ["Test Island", "Test Swamp"];
    let d = first_divergence(orchard_game(&p1, &p2, false, scry_by_hand), "KD-26");
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    let (
        DecisionDetail::ManaStep { steps: more, .. },
        DecisionDetail::ManaStep { steps: fewer, .. },
    ) = (&o.detail, &n.detail)
    else {
        panic!("{d:#?}")
    };
    // Paying {U} by hand, either engine may tap any source as long as the
    // rest can still pay: the old engine has the Orchard add the five colors,
    // mettle-core {U} and {B} (P2's Test Island and Test Swamp).
    let orchard = |steps: &[StepSnapshot]| -> Vec<[u8; 6]> {
        steps
            .iter()
            .filter_map(|s| match s {
                StepSnapshot::Activate { source, bag, .. } if source.name == ORCHARD => Some(*bag),
                _ => None,
            })
            .collect()
    };
    let mut all = five();
    all.reverse();
    assert_eq!(orchard(more), all);
    assert_eq!(orchard(fewer), [five()[2], five()[1]]);
    refused_outside_the_shape(&d);
    // The old engine's extra step for {W}, changed by `f`.
    let extra = |f: fn(&mut StepSnapshot, &mut String)| {
        move |d: &mut Divergence| {
            old_now(d, |x| {
                if let DecisionDetail::ManaStep { steps, .. } = &mut x.detail
                    && let Some(i) = steps.iter().position(|s| {
                        matches!(s, StepSnapshot::Activate { source, bag, .. }
                            if source.name == ORCHARD && *bag == five()[0])
                    })
                {
                    f(&mut steps[i], &mut x.labels[i]);
                }
            });
        }
    };
    // Its label is not its step's.
    refused_from(&d, extra(|_, l| "Tap Test Orchard for {U}".clone_into(l)));
    // It taps another permanent, for {C}, for two mana or another ability.
    refused_from(
        &d,
        extra(|s, l| {
            if let StepSnapshot::Activate { source, .. } = s {
                "Test Wastes".clone_into(&mut source.name);
            }
            "Tap Test Wastes for {W}".clone_into(l);
        }),
    );
    refused_from(
        &d,
        extra(|s, l| {
            if let StepSnapshot::Activate { bag, .. } = s {
                *bag = [0, 0, 0, 0, 0, 1];
            }
            "Tap Test Orchard for {C}".clone_into(l);
        }),
    );
    refused_from(
        &d,
        extra(|s, l| {
            if let StepSnapshot::Activate { bag, .. } = s {
                *bag = [2, 0, 0, 0, 0, 0];
            }
            "Tap Test Orchard for {W}{W}".clone_into(l);
        }),
    );
    refused_from(
        &d,
        extra(|s, _| {
            if let StepSnapshot::Activate { ability, .. } = s {
                *ability = 1;
            }
        }),
    );
    // A step to spend mana from the pool.
    refused_from(
        &d,
        extra(|s, l| {
            *s = StepSnapshot::Spend("{W}".to_owned());
            "Spend {W}".clone_into(l);
        }),
    );
    // The spells differ.
    refused_from(&d, |d| {
        old_now(d, |x| {
            if let DecisionDetail::ManaStep { spell, .. } = &mut x.detail {
                spell.index += 1;
            }
        });
    });
    // Without the Caverns' luck counter both engines offer the same steps.
    agrees_when_lucky(&orchard_game(&p1, &p2, true, scry_by_hand));
}

const PARTNER: &str = "Test Partner Red";

/// The E4f commander list of the two partners (Test Partner Red and Blue).
const PARTNERS: [u32; 2] = [138, 139];

#[test] // CR 106.7, CR 903.8, ruling R-6b-1: built games that reproduce it
fn kd_26_a_commander_payable_with_an_orchards_color_is_explained() {
    // P1 has the two partners in its command zone. With P2's Island and Swamp
    // the Orchard adds {U} or {B} in mettle-core: the old engine alone lets
    // P1 cast the red partner. With P2's Island alone mettle-core names the
    // Orchard's one color, and a Test Renewal in P1's hand is an extra too.
    for (p1, p2, renewal) in [
        (
            &[ORCHARD, "Test Wastes"][..],
            &["Test Island", "Test Swamp"][..],
            false,
        ),
        (
            &[ORCHARD, "Test Wastes", "Test Renewal"][..],
            &["Test Island"][..],
            true,
        ),
    ] {
        let d = first_divergence(
            commander_orchard_game(&PARTNERS, p1, p2, false, pass),
            "KD-26",
        );
        let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
            panic!("{d:?}")
        };
        let DecisionDetail::Priority { actions } = &o.detail else {
            panic!("{d:#?}")
        };
        let cast = format!("Cast {PARTNER}");
        let at = o
            .labels
            .iter()
            .position(|l| *l == cast)
            .unwrap_or_else(|| panic!("{o:#?}"));
        let ActionSnapshot::Cast(card) = &actions[at] else {
            panic!("{o:#?}")
        };
        assert_eq!(card.zone, "Command");
        assert!(!n.labels.contains(&cast), "{n:#?}");
        assert_eq!(d.old_colored_costs.get(at), Some(&true));
        assert_eq!(o.labels.contains(&"Cast Test Renewal".to_owned()), renewal);
        assert_eq!(
            n.labels.contains(&"Tap Test Orchard for {U}".to_owned()),
            renewal
        );
        refused_outside_the_shape(&d);
        // A commander whose mana cost has no colored mana symbol.
        refused_from(&d, |d| d.old_colored_costs[at] = false);
        let p = o.player;
        // A commander of another player's (CR 903.8).
        refused_from(&d, |d| {
            both_now(d, |s| {
                for c in &mut s.commanders {
                    if c.name == PARTNER && c.owner == usize::from(p) {
                        c.owner = usize::from((p + 1) % 2);
                    }
                }
            });
        });
        // Another card at that place of the command zone.
        refused_from(&d, |d| {
            both_now(d, |s| {
                "Test Commander".clone_into(&mut s.command[card.index]);
            });
        });
        // A card in another zone.
        refused_from(&d, |d| {
            old_now(d, |o| {
                if let DecisionDetail::Priority { actions } = &mut o.detail
                    && let ActionSnapshot::Cast(c) = &mut actions[at]
                {
                    "Exile".clone_into(&mut c.zone);
                }
            });
        });
        // A label that is another card's.
        refused_from(&d, |d| {
            old_now(d, |o| {
                "Cast Test Partner Blue".clone_into(&mut o.labels[at]);
            });
        });
        // An ability of that commander activated there is one too, with its
        // label.
        let ability = |label: &'static str| {
            move |d: &mut Divergence| {
                old_now(d, |o| {
                    if let DecisionDetail::Priority { actions } = &mut o.detail {
                        actions[at] = ActionSnapshot::Activate {
                            source: card.clone(),
                            ability: 0,
                        };
                    }
                    label.clone_into(&mut o.labels[at]);
                });
            }
        };
        let mut activated = d.clone();
        ability("Activate Test Partner Red ability 1")(&mut activated);
        assert_eq!(explain(&activated), Some("KD-26"), "{activated:#?}");
        refused_from(&d, ability("Activate Test Partner Red ability 2"));
        refused_from(&d, |d| {
            ability("Activate Test Partner Red ability 1")(d);
            both_now(d, |s| {
                for c in &mut s.commanders {
                    if c.name == PARTNER && c.owner == usize::from(p) {
                        c.owner = usize::from((p + 1) % 2);
                    }
                }
            });
        });
        agrees_when_lucky(&commander_orchard_game(&PARTNERS, p1, p2, true, pass));
    }
}

#[test] // CR 106.7, CR 106.4, CR 117.3c, ruling R-6b-1: a built game that reproduces it
fn kd_26_an_orchard_that_adds_no_mana_is_explained() {
    // P2's lands are a Test Wastes and its Caverns, so no opponent's land of
    // P1's could produce a color in mettle-core.
    let d = first_divergence(
        orchard_game(
            &[ORCHARD, "Test Wastes"],
            &["Test Wastes"],
            false,
            tap_orchard,
        ),
        "KD-26",
    );
    let (Some(o), Some(n), Some(previous), Some(Input::Choose(i))) =
        (&d.old_decision, &d.new_decision, &d.previous, d.last_input)
    else {
        panic!("{d:#?}")
    };
    let i = usize::try_from(i).unwrap_or_else(|e| panic!("{e}"));
    let DecisionDetail::ChooseMana { source, options } = &o.detail else {
        panic!("{d:#?}")
    };
    assert_eq!(source.name, ORCHARD);
    assert_eq!(*options, five());
    assert_eq!(n.tag, "Priority");
    assert_eq!(previous.labels[i], "Tap Test Orchard for mana");
    assert!(!n.labels.contains(&previous.labels[i]), "{n:#?}");
    assert_eq!(d.old_summary, d.new_summary);
    refused_outside_the_shape(&d);
    let (p, at) = (usize::from(o.player), source.index);
    let other = (o.player + 1) % 2;
    // mettle-core added a color after all.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.new_summary {
            s.players[p].mana_pool[1] += 1;
        }
    });
    // The state then differs otherwise, or had the Orchard tapped already.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.previous_summary {
            s.players[p].life -= 1;
        }
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.previous_summary {
            s.battlefield[at].tapped = true;
        }
    });
    // Another option chosen, a concession, or no input.
    refused_from(&d, |d| d.last_input = Some(Input::Choose(0)));
    refused_from(&d, |d| d.last_input = Some(Input::Concede));
    refused_from(&d, |d| d.last_input = None);
    // The option chosen named a color, or was the Orchard's second ability.
    refused_from(&d, |d| {
        then_now(d, |x| {
            "Tap Test Orchard for {U}".clone_into(&mut x.labels[i]);
        });
    });
    refused_from(&d, |d| {
        then_now(d, |x| {
            if let DecisionDetail::Priority { actions } = &mut x.detail
                && let ActionSnapshot::ActivateMana { ability, .. } = &mut actions[i]
            {
                *ability = 1;
            }
        });
    });
    // The decision then was another player's, of another kind or rule, not
    // priority, or not known.
    refused_from(&d, |d| {
        then_now(d, |x| (x.player, x.decider) = (other, other));
    });
    refused_from(&d, |d| then_now(d, |x| "PayMana".clone_into(&mut x.tag)));
    refused_from(&d, |d| then_now(d, |x| "601.2h".clone_into(&mut x.cr)));
    refused_from(&d, |d| {
        let asked = d.old_decision.clone();
        if let (Some(x), Some(asked)) = (&mut d.previous, asked) {
            x.detail = asked.detail;
        }
    });
    refused_from(&d, |d| d.previous = None);
    // mettle-core's options: the Orchard's kept, another one missing, an
    // extra one, or another label.
    refused_from(&d, |d| {
        let orchard = ActionSnapshot::ActivateMana {
            source: source.clone(),
            ability: 0,
        };
        new_now(d, |n| {
            if let DecisionDetail::Priority { actions } = &mut n.detail {
                actions.push(orchard.clone());
                n.labels.push("Tap Test Orchard for mana".to_owned());
            }
        });
    });
    refused_from(&d, |d| {
        new_now(d, |n| {
            if let DecisionDetail::Priority { actions } = &mut n.detail {
                actions.remove(1);
                n.labels.remove(1);
            }
        });
    });
    refused_from(&d, |d| {
        new_now(d, |n| {
            if let DecisionDetail::Priority { actions } = &mut n.detail {
                actions.push(ActionSnapshot::Cast(obj("Test Rhino", "Hand(P4)", 1)));
                n.labels.push("Cast Test Rhino".to_owned());
            }
        });
    });
    refused_from(&d, |d| {
        new_now(d, |n| {
            "Tap Test Chrome for {C}".clone_into(&mut n.labels[1]);
        });
    });
    // The old engine's ask: fewer colors, another option or label, another
    // kind or rule.
    refused_from(&d, |d| {
        old_now(d, |o| {
            if let DecisionDetail::ChooseMana { options, .. } = &mut o.detail {
                options.remove(3);
                o.labels.remove(3);
            }
        });
    });
    refused_from(&d, |d| {
        old_now(d, |o| {
            if let DecisionDetail::ChooseMana { options, .. } = &mut o.detail {
                options[0] = [0, 0, 0, 0, 0, 1];
            }
        });
    });
    refused_from(&d, |d| {
        old_now(d, |o| "Add {C}".clone_into(&mut o.labels[0]));
    });
    refused_from(&d, |d| old_now(d, |o| "Other".clone_into(&mut o.tag)));
    refused_from(&d, |d| old_now(d, |o| "106.4a".clone_into(&mut o.cr)));
    // Without the Caverns' luck counter both engines ask for a color.
    agrees_when_lucky(&orchard_game(
        &[ORCHARD, "Test Wastes"],
        &["Test Wastes"],
        true,
        tap_orchard,
    ));
    // A permanent that reads no opponent's lands, tapped the same way.
    refused_from(&d, |d| {
        const BIRD: &str = "Test Prism Bird";
        each_named(d, ORCHARD, |s, i| {
            BIRD.clone_into(&mut s.battlefield[i].name);
        });
        old_now(d, |o| {
            if let DecisionDetail::ChooseMana { source, .. } = &mut o.detail {
                BIRD.clone_into(&mut source.name);
            }
        });
        then_now(d, |x| {
            if let DecisionDetail::Priority { actions } = &mut x.detail
                && let ActionSnapshot::ActivateMana { source, .. } = &mut actions[i]
            {
                BIRD.clone_into(&mut source.name);
            }
            format!("Tap {BIRD} for mana").clone_into(&mut x.labels[i]);
        });
    });
}

/// The cards of a parity pool whose mana ability adds one mana of a color a
/// land an opponent controls could produce (CR 106.7), and its lands whose
/// mana ability picks the mana it adds by a condition (an `if` among its
/// effects, plan E4g, decided 6).
fn readers_and_conditional_lands(cards: &CardSets) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut readers, mut lands) = (BTreeSet::new(), BTreeSet::new());
    for (_, def) in cards.old.iter() {
        for a in &def.mana_abilities {
            let Some(Ability::Activated(x)) = def.abilities.get(usize::from(a.ability)) else {
                continue;
            };
            if reads_opponents_lands(&x.effect) {
                readers.insert(def.name.clone());
            }
            if def.is(CardType::Land) && conditional(&x.effect) {
                lands.insert(def.name.clone());
            }
        }
    }
    (readers, lands)
}

/// The values of `effect`'s serialised tree, so that no kind of nesting is
/// left out.
fn tree(effect: &Effect) -> serde_json::Value {
    serde_json::to_value(effect).unwrap_or_else(|e| panic!("{e}"))
}

/// Whether `effect` adds mana of the colors a land an opponent controls could
/// produce anywhere in its tree.
fn reads_opponents_lands(effect: &Effect) -> bool {
    fn holds(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => {
                o.get("add_mana")
                    .and_then(|add| add.get("mana"))
                    .and_then(|m| serde_json::from_value::<ManaSpec>(m.clone()).ok())
                    == Some(ManaSpec::OpponentLandColors)
                    || o.values().any(holds)
            }
            serde_json::Value::Array(a) => a.iter().any(holds),
            _ => false,
        }
    }
    holds(&tree(effect))
}

/// Whether `effect` has an `if` that adds mana anywhere in its tree.
fn conditional(effect: &Effect) -> bool {
    !mana_conditions(effect).is_empty()
}

/// Whether `effect` has an `if` that adds mana, and each one asks whether the
/// source has a luck counter (CR 122.1).
fn luck_conditional(effect: &Effect) -> bool {
    let luck: Condition = serde_json::from_str(
        r#"{"at_least":[{"counters_on":{"what":"this","counter":"luck"}},1]}"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let luck = serde_json::to_value(luck).unwrap_or_else(|e| panic!("{e}"));
    let found = mana_conditions(effect);
    !found.is_empty() && found.iter().all(|c| *c == luck)
}

/// The condition of each `if` that adds mana anywhere in `effect`'s tree.
fn mana_conditions(effect: &Effect) -> Vec<serde_json::Value> {
    fn adds(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => o.contains_key("add_mana") || o.values().any(adds),
            serde_json::Value::Array(a) => a.iter().any(adds),
            _ => false,
        }
    }
    fn walk(v: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
        match v {
            serde_json::Value::Object(o) => {
                if let Some(branch) = o.get("if").filter(|b| adds(b)) {
                    out.push(branch.get("condition").cloned().unwrap_or_default());
                }
                o.values().for_each(|x| walk(x, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&tree(effect), &mut out);
    out
}

/// The lands of `cards` and the cards of `files` whose conditional mana
/// ability asks for a luck counter ([`luck_conditional`]).
fn luck_lands(cards: &CardSets, files: &[CardFile]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (_, def) in cards.old.iter() {
        for a in &def.mana_abilities {
            if let Some(Ability::Activated(x)) = def.abilities.get(usize::from(a.ability))
                && def.is(CardType::Land)
                && luck_conditional(&x.effect)
            {
                out.insert(def.name.clone());
            }
        }
    }
    for file in files {
        for ability in file.faces.iter().flat_map(|f| &f.abilities) {
            if let Ability::Activated(x) = ability
                && luck_conditional(&x.effect)
            {
                out.insert(file.card.clone());
            }
        }
    }
    out
}

/// The cards of `cards` with a static ability that replaces the land types of
/// the lands it affects (CR 305.7).
fn land_type_replacers(cards: &CardSets) -> Vec<&str> {
    fn replaces(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => {
                o.get("land_type")
                    .is_some_and(|t| t.get("replace") == Some(&serde_json::Value::Bool(true)))
                    || o.values().any(replaces)
            }
            serde_json::Value::Array(a) => a.iter().any(replaces),
            _ => false,
        }
    }
    cards
        .old
        .iter()
        .filter(|(_, def)| {
            def.abilities.iter().any(|a| {
                matches!(a, Ability::Static(x)
                    if replaces(&serde_json::to_value(x).unwrap_or_else(|e| panic!("{e}"))))
            })
        })
        .map(|(_, def)| def.name.as_str())
        .collect()
}

#[test] // CR 305.7, CR 106.7
fn moon_is_the_pools_only_card_that_replaces_land_types() {
    let e4h = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(land_type_replacers(&e4h), [MOON]);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match mettle_parity::real::load_real_cards(&root).unwrap_or_else(|e| panic!("{e}")) {
        Some(real) => {
            let found = land_type_replacers(&real.sets);
            assert!(found.is_empty(), "{found:?}");
        }
        None => eprintln!("skipping the verified decks' pool: no card DB"),
    }
}

#[test] // the walks the list test uses
fn the_walks_reach_nested_effects() {
    let parse = |s: &str| -> Effect { serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}")) };
    let reader = parse(r#"{"add_mana":{"mana":"opponent_land_colors"}}"#);
    assert!(reads_opponents_lands(&Effect::Seq(vec![reader.clone()])));
    assert!(!reads_opponents_lands(&parse(
        r#"{"add_mana":{"mana":{"any_color":1}}}"#
    )));
    let caverns = parse(
        r#"{"if":{"condition":{"at_least":[{"counters_on":{"what":"this","counter":"luck"}},1]},
            "then":{"add_mana":{"mana":{"any_color":1}}},
            "otherwise":{"add_mana":{"mana":{"fixed":"{C}"}}}}}"#,
    );
    assert!(luck_conditional(&Effect::Seq(vec![caverns.clone()])));
    assert!(conditional(&Effect::Seq(vec![caverns])));
    assert!(!conditional(&reader));
    let charged = parse(
        r#"{"if":{"condition":{"at_least":[{"counters_on":{"what":"this","counter":"charge"}},1]},
            "then":{"add_mana":{"mana":{"any_color":1}}}}}"#,
    );
    assert!(conditional(&charged) && !luck_conditional(&charged));
}

/// The cards KD-26 names are the E4h pool's and the real card files' (and,
/// with a local card database, the verified decks' pool's) with the shapes
/// [`readers_and_conditional_lands`] finds. A card file shows no type, so
/// every card of `cards/defs` with a conditional mana ability counts: a
/// nonland one would fail this test, to be looked at then.
#[test] // CR 106.7, the card lists KD-26 names
fn the_listed_cards_are_the_synthetic_and_real_ones() {
    let (mut readers, mut lands) =
        readers_and_conditional_lands(&card_sets_e4h().unwrap_or_else(|e| panic!("{e}")));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files =
        mettle_cards::defs::load_dir(&root.join("cards/defs")).unwrap_or_else(|e| panic!("{e}"));
    for file in &files {
        for ability in file.faces.iter().flat_map(|f| &f.abilities) {
            if let Ability::Activated(x) = ability {
                if reads_opponents_lands(&x.effect) {
                    readers.insert(file.card.clone());
                }
                if conditional(&x.effect) {
                    lands.insert(file.card.clone());
                }
            }
        }
    }
    let listed = |l: &[&str]| -> BTreeSet<String> { l.iter().map(|n| (*n).to_owned()).collect() };
    assert_eq!(listed(OPPONENT_LAND_COLOR_SOURCES), readers);
    assert_eq!(listed(CONDITIONAL_MANA_LANDS), lands);
    // The condition of each is a luck counter (CR 122.1), which KD-26 reads.
    assert_eq!(
        luck_lands(&card_sets_e4h().unwrap_or_else(|e| panic!("{e}")), &files),
        lands
    );
    match mettle_parity::real::load_real_cards(&root).unwrap_or_else(|e| panic!("{e}")) {
        Some(real) => {
            let (r, l) = readers_and_conditional_lands(&real.sets);
            assert!(r.is_subset(&readers), "{r:?}");
            assert!(l.is_subset(&lands), "{l:?}");
            assert!(!r.is_empty() && !l.is_empty());
        }
        None => eprintln!("skipping the verified decks' pool: no card DB"),
    }
}
