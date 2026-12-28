//! Combat damage to a player triggers (CR 510.3a, CR 603.2c), the turn's
//! record of the players dealt combat damage (CR 510.2), targets in a
//! graveyard (CR 115.1, CR 608.2b) and permission to cast a card from a
//! graveyard this turn (CR 601.3, CR 514.2, CR 400.7, CR 305.9): decided 6,
//! 7 and 14 of plan E4h, S4 to S6. Test Weaver has Tymna the Weaver's
//! abilities and Test Seeker Silas Renn, Seeker Adept's; the artifact land
//! is made up here. Every decision answered is checked to be asked the same
//! again (Q55).

use std::sync::{Arc, OnceLock};

use crate::card::CardPool;
use crate::decision::{Action, DecisionKind, OptionalKind};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::procs::priority::Refusal;
use crate::state::{Step, Target, ZoneId};
use crate::testing::{
    PLAINS, WASTES, answer, asked, asks, cast, commander_main_in, e4h_with, life, made_up,
    main_phase_in, named, offered, pass_until, pass_until_resolved, permanent, priority_in, put,
    wubrg, zone_names,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);
const P4: PlayerId = PlayerId(3);

const SEEKER_ATTACKS: &str = "Test Seeker attacks P2";
const CAST_LENS: &str = "Cast Test Lens";

/// A made-up artifact land (CR 305.9): a card Test Seeker can target that
/// is never cast.
const CARDS: &str = r#"
- name: Test Foundry
  types: Artifact Land
  abilities:
    - activated: { cost: [tap], effect: { add_mana: { mana: { fixed: "{C}" } } } }
"#;

/// The E4h pool with [`CARDS`], built once.
fn pool() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| e4h_with(made_up(CARDS, "combat_damage_tests.rs")))
        .clone()
}

/// `players` players with 20 Test Wastes each, at P1's first priority in
/// turn 1's precombat main phase.
fn game(players: usize) -> Game {
    main_phase_in(pool(), players, vec![WASTES; 20])
}

/// Puts cards of these names into `owner`'s graveyard, oldest first.
fn bury(g: &mut Game, owner: PlayerId, names: &[&str]) -> Vec<ObjectId> {
    names
        .iter()
        .map(|name| {
            let card = named(g, name);
            put(g, card, owner, ZoneId::Graveyard(owner))
        })
        .collect()
}

/// A game of `players` with P1's Test Seeker ready to attack and these
/// cards in P1's graveyard, oldest first.
fn seeker_game(players: usize, graveyard: &[&str]) -> (Game, ObjectId, Vec<ObjectId>) {
    let mut g = game(players);
    let seeker = permanent(&mut g, "Test Seeker", P1, true);
    let cards = bury(&mut g, P1, graveyard);
    (g, seeker, cards)
}

/// Test Seeker attacks P2 (nothing else attacks).
fn seeker_attacks(g: &mut Game) {
    pass_until(g, asks("DeclareAttacker"));
    answer(g, SEEKER_ATTACKS);
}

/// Passes until P1's priority in `step` of turn 1, checking that no
/// decision but priority is asked on the way.
fn only_priority_until(g: &mut Game, step: Step) {
    pass_until(g, |g| !asks("Priority")(g) || priority_in(1, step, P1)(g));
    assert_eq!(
        (asked(g), g.state().turn().step()),
        (("Priority", P1, "117.1".to_owned()), step)
    );
}

/// Test Seeker deals combat damage to P2 and its trigger targets `target`
/// and resolves: P1's first priority in turn 1's postcombat main phase.
fn permitted(players: usize, graveyard: &[&str], target: &str) -> (Game, Vec<ObjectId>) {
    let (mut g, _, cards) = seeker_game(players, graveyard);
    seeker_attacks(&mut g);
    pass_until(&mut g, asks("ChooseTarget"));
    answer(&mut g, target);
    pass_until_resolved(&mut g);
    pass_until(&mut g, priority_in(1, Step::PostcombatMain, P1));
    (g, cards)
}

fn triggered_by(g: &Game, from: usize, source: ObjectId) -> usize {
    g.events()[from..]
        .iter()
        .filter(|e| matches!(e, Event::Triggered { source: s, .. } if *s == source))
        .count()
}

fn combat_damaged(g: &Game) -> Vec<PlayerId> {
    g.state().turn().combat_damaged().to_vec()
}

fn hand_size(g: &Game, p: PlayerId) -> usize {
    g.state().zone(ZoneId::Hand(p)).len()
}

/// The life lost and the cards drawn since event `from`, in order: `None`
/// for a card drawn, the amount for life lost.
fn lost_and_drawn(g: &Game, from: usize, p: PlayerId) -> Vec<Option<u32>> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            Event::LifeLost { player, amount } if *player == p => Some(Some(*amount)),
            Event::Drew { player, .. } if *player == p => Some(None),
            _ => None,
        })
        .collect()
}

/// Three players; P1's Test Weaver, with Test Bear and Test Ogre ready:
/// the Bear attacks P2 and the Ogre P3. Returns the game after the
/// declaration, and the Weaver.
fn weaver_game() -> (Game, ObjectId) {
    let mut g = game(3);
    let weaver = permanent(&mut g, "Test Weaver", P1, false);
    permanent(&mut g, "Test Bear", P1, true);
    permanent(&mut g, "Test Ogre", P1, true);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear attacks P2");
    answer(&mut g, "Test Ogre attacks P3");
    (g, weaver)
}

/// Passes to the Weaver's trigger resolving: its question, if it asks one,
/// or P1's priority in the postcombat main phase with the stack empty (the
/// trigger is on the stack at the phase's first priority).
fn to_weaver(g: &mut Game) {
    pass_until(g, |g| {
        asks("Optional")(g)
            || (priority_in(1, Step::PostcombatMain, P1)(g) && g.state().stack().is_empty())
    });
}

fn is_if_does(g: &Game) -> bool {
    g.pending().is_some_and(|d| {
        matches!(
            d.kind,
            DecisionKind::Optional {
                kind: OptionalKind::IfDoes,
                ..
            }
        )
    })
}

#[test] // CR 510.3a, CR 603.2c, CR 115.1, CR 601.2c, CR 603.3d, decided 6 and 7
fn seeker_triggers_on_combat_damage_to_a_player() {
    // Two artifact cards in P1's graveyard, and a card that is not one.
    let (mut g, seeker, cards) = seeker_game(2, &["Test Lens", "Test Bolt", "Test Rock"]);
    seeker_attacks(&mut g);
    let from = g.events().len();
    pass_until(&mut g, asks("ChooseTarget"));
    assert!(g.events()[from..].contains(&Event::Damage {
        source: seeker,
        target: Target::Player(P2),
        amount: 2,
        combat: true,
    }));
    assert_eq!(triggered_by(&g, from, seeker), 1);
    // The artifact cards, in the graveyard's order (oldest first).
    assert_eq!(asked(&g), ("ChooseTarget", P1, "601.2c".to_owned()));
    assert_eq!(g.option_labels(), ["Target Test Lens", "Target Test Rock"]);
    answer(&mut g, "Target Test Rock");
    assert_eq!(asked(&g), ("Priority", P1, "117.1".to_owned()));
    pass_until_resolved(&mut g);
    assert!(g.may_cast_this_turn(cards[2], P1));
    assert!(!g.may_cast_this_turn(cards[0], P1));
    // Only P1 may: P2 has no permission for P1's card.
    assert!(!g.may_cast_this_turn(cards[2], P2));

    // One candidate is still asked about.
    let (mut g, _, _) = seeker_game(2, &["Test Lens"]);
    seeker_attacks(&mut g);
    pass_until(&mut g, asks("ChooseTarget"));
    assert_eq!(asked(&g), ("ChooseTarget", P1, "601.2c".to_owned()));
    assert_eq!(g.option_labels(), ["Target Test Lens"]);

    // No candidate: the trigger is removed and nothing is asked.
    let (mut g, seeker, _) = seeker_game(2, &["Test Bolt"]);
    seeker_attacks(&mut g);
    let from = g.events().len();
    only_priority_until(&mut g, Step::PostcombatMain);
    assert_eq!(triggered_by(&g, from, seeker), 1);
    assert!(
        g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::TriggerRemoved { source, .. } if *source == seeker))
    );
    assert_eq!(life(&g, P2), 18);

    // Blocked: its damage goes to a creature only, and it doesn't trigger.
    let (mut g, seeker, _) = seeker_game(2, &["Test Lens"]);
    permanent(&mut g, "Test Wall", P2, false);
    seeker_attacks(&mut g);
    pass_until(&mut g, asks("DeclareBlocker"));
    answer(&mut g, "Test Wall blocks Test Seeker (P1)");
    let from = g.events().len();
    only_priority_until(&mut g, Step::PostcombatMain);
    assert!(g.events()[from..].iter().any(|e| matches!(
        e,
        Event::Damage {
            source,
            target: Target::Object(_),
            combat: true,
            ..
        } if *source == seeker
    )));
    assert_eq!(triggered_by(&g, from, seeker), 0);
    assert_eq!(life(&g, P2), 20);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 115.1, decided 7: "you control" judges a graveyard card by its owner, as the old engine (CR 109.4 gives it no controller)
fn seeker_targets_only_its_controllers_graveyard() {
    let (mut g, _, _) = seeker_game(3, &["Test Rock"]);
    bury(&mut g, P2, &["Test Lens"]);
    bury(&mut g, P3, &["Test Golem"]);
    seeker_attacks(&mut g);
    pass_until(&mut g, asks("ChooseTarget"));
    assert_eq!(g.option_labels(), ["Target Test Rock"]);

    // Only an opponent's graveyard has an artifact card: nothing to target.
    let (mut g, seeker, _) = seeker_game(2, &[]);
    bury(&mut g, P2, &["Test Lens"]);
    seeker_attacks(&mut g);
    let from = g.events().len();
    only_priority_until(&mut g, Step::PostcombatMain);
    assert!(
        g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::TriggerRemoved { source, .. } if *source == seeker))
    );
}

#[test] // CR 601.3, CR 301.1, CR 903.8, CR 601.2g, S5: Review Focus
fn a_permitted_graveyard_card_is_cast_at_its_usual_time() {
    let mut g = commander_main_in(pool(), &[&["Test Weaver"], &[]]);
    permanent(&mut g, "Test Seeker", P1, true);
    wubrg(&mut g, P1, 1);
    let bolt = named(&g, "Test Bolt");
    put(&mut g, bolt, P1, ZoneId::Hand(P1));
    let [lens] = bury(&mut g, P1, &["Test Lens"])[..] else {
        panic!("no Test Lens");
    };
    seeker_attacks(&mut g);
    pass_until(&mut g, asks("ChooseTarget"));
    answer(&mut g, "Target Test Lens");
    pass_until_resolved(&mut g);
    assert!(g.may_cast_this_turn(lens, P1));
    // Not during combat: an artifact is cast in a main phase (CR 301.1).
    assert_eq!(g.state().turn().step(), Step::CombatDamage);
    assert!(!offered(&g, CAST_LENS));
    pass_until(&mut g, priority_in(1, Step::EndCombat, P1));
    assert!(!offered(&g, CAST_LENS));
    // In the postcombat main phase: after the hand's cards and the
    // commander in the command zone, before the battlefield's abilities.
    pass_until(&mut g, priority_in(1, Step::PostcombatMain, P1));
    let labels = g.option_labels();
    let Some(i) = labels.iter().position(|l| l == "Cast Test Bolt") else {
        panic!("no Cast Test Bolt in {labels:?}");
    };
    assert!(
        labels[..i]
            .iter()
            .all(|l| l == "Pass" || l == "Play Test Wastes"),
        "{labels:?}"
    );
    assert_eq!(
        labels[i..i + 4],
        [
            "Cast Test Bolt",
            "Cast Test Weaver",
            CAST_LENS,
            "Tap Test Plains for {W}"
        ]
    );
    // Cast as from a hand: its mana cost ({0}) needs no payment (CR 601.2g).
    let from = g.events().len();
    answer(&mut g, CAST_LENS);
    assert_eq!(asked(&g), ("Priority", P1, "117.1".to_owned()));
    assert!(g.events()[from..].iter().any(|e| matches!(
        e,
        Event::SpellCast { player, .. } if *player == P1
    )));
    pass_until_resolved(&mut g);
    assert_eq!(
        zone_names(&g, ZoneId::Battlefield)
            .iter()
            .filter(|n| *n == "Test Lens")
            .count(),
        1
    );
    assert!(!offered(&g, CAST_LENS));

    // A card with a mana cost to pay: Test Rock ({1}), paid with PayMana.
    let (mut g, cards) = permitted(2, &["Test Rock"], "Target Test Rock");
    put(&mut g, WASTES, P1, ZoneId::Battlefield);
    assert!(g.may_cast_this_turn(cards[0], P1));
    cast(&mut g, "Test Rock", &[]);
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Rock"]);
    pass_until_resolved(&mut g);
    assert!(zone_names(&g, ZoneId::Battlefield).contains(&"Test Rock".to_owned()));
    assert!(zone_names(&g, ZoneId::Graveyard(P1)).is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 514.2, CR 400.7: Review Focus
fn the_permission_ends_with_the_turn_or_a_move() {
    // The turn ends.
    let (mut g, cards) = permitted(2, &["Test Lens"], "Target Test Lens");
    let lens = cards[0];
    assert!(offered(&g, CAST_LENS));
    pass_until(&mut g, priority_in(1, Step::End, P1));
    assert!(g.may_cast_this_turn(lens, P1));
    pass_until(&mut g, priority_in(2, Step::Upkeep, P2));
    assert!(!g.may_cast_this_turn(lens, P1));
    pass_until(&mut g, priority_in(3, Step::PrecombatMain, P1));
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Lens"]);
    assert!(!offered(&g, CAST_LENS));

    // The card leaves the graveyard and comes back: a new object, with no
    // permission (CR 400.7).
    let (mut g, cards) = permitted(2, &["Test Lens"], "Target Test Lens");
    let in_hand = g
        .move_object(MoveRequest::new(cards[0], ZoneId::Hand(P1)))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    assert!(!g.may_cast_this_turn(cards[0], P1));
    let back = g
        .move_object(MoveRequest::new(in_hand, ZoneId::Graveyard(P1)))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    g.ask_again();
    assert!(!g.may_cast_this_turn(back, P1));
    assert_eq!(
        g.check_action(
            P1,
            &Action::Cast {
                card: back,
                face: 0
            }
        ),
        [Refusal::NotInHand]
    );
    assert!(!offered(&g, CAST_LENS));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 733.1, KD-2: the reversal keeps it the same card, as for a cast from exile
fn a_reversed_cast_keeps_its_permission() {
    // P1 has nothing to pay Test Rock's {1} with: begun as the engine would
    // not offer it, the cast is reversed.
    let (mut g, cards) = permitted(2, &["Test Rock"], "Target Test Rock");
    g.state_mut().procedure_mut().take_pending();
    g.begin_cast(P1, cards[0], 0);
    g.run();
    assert!(
        g.events()
            .iter()
            .any(|e| matches!(e, Event::CastRewound { player: P1, .. }))
    );
    let [back] = g.state().zone(ZoneId::Graveyard(P1))[..] else {
        panic!("{:?}", zone_names(&g, ZoneId::Graveyard(P1)));
    };
    assert_ne!(back, cards[0]);
    assert!(g.may_cast_this_turn(back, P1));
    assert_eq!(g.state().turn().cast_permissions(), [(back, P1)]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 305.9, CR 115.1: Review Focus
fn an_artifact_land_is_targeted_but_not_cast() {
    let (g, cards) = permitted(2, &["Test Foundry"], "Target Test Foundry");
    let foundry = cards[0];
    // The permission is there, but a land is never cast, and the
    // permission is no permission to play it.
    assert!(g.may_cast_this_turn(foundry, P1));
    assert!(!offered(&g, "Cast Test Foundry"));
    assert!(!offered(&g, "Play Test Foundry"));
    assert_eq!(
        g.check_action(
            P1,
            &Action::Cast {
                card: foundry,
                face: 0
            }
        ),
        [Refusal::IsALand]
    );
    assert_eq!(
        g.check_action(P1, &Action::PlayLand(foundry)),
        [Refusal::NotInHand]
    );
}

#[test] // CR 510.2, CR 702.16e, CR 702.16j, decided 6 and 14 of plan E4h, S4
fn combat_damage_marks_each_player_once_a_turn() {
    let mut g = game(4);
    permanent(&mut g, "Test Blossom", P1, false);
    permanent(&mut g, "Test Bear", P1, true);
    permanent(&mut g, "Test Ogre", P1, true);
    permanent(&mut g, "Test Golem", P1, true);
    permanent(&mut g, "Test Wall", P4, false);
    wubrg(&mut g, P1, 2);
    let bolt = named(&g, "Test Bolt");
    put(&mut g, bolt, P1, ZoneId::Hand(P1));
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear attacks P2");
    answer(&mut g, "Test Ogre attacks P3");
    answer(&mut g, "Test Golem attacks P4");
    pass_until(&mut g, asks("DeclareBlocker"));
    // P4's Wall blocks the Golem: combat damage to a creature only.
    answer(&mut g, "Test Wall blocks Test Golem (P1)");
    pass_until(&mut g, priority_in(1, Step::CombatDamage, P1));
    assert_eq!(combat_damaged(&g), [P2, P3]);
    // Another combat (Test Blossom untaps the attackers); the Bear attacks
    // P2 again, who is recorded once.
    answer(&mut g, "Activate Test Blossom ability 2");
    let plan = g.option_labels()[0].clone();
    answer(&mut g, &plan);
    pass_until_resolved(&mut g);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear attacks P2");
    pass_until(&mut g, priority_in(1, Step::PostcombatMain, P1));
    assert_eq!(life(&g, P2), 16);
    assert_eq!(combat_damaged(&g), [P2, P3]);
    // Damage that is not combat damage is not recorded.
    cast(&mut g, "Test Bolt", &["Target P4"]);
    pass_until_resolved(&mut g);
    assert_eq!(life(&g, P4), 17);
    assert_eq!(combat_damaged(&g), [P2, P3]);
    pass_until(&mut g, priority_in(1, Step::End, P1));
    assert_eq!(combat_damaged(&g), [P2, P3]);
    // Cleared as the next turn begins.
    pass_until(&mut g, priority_in(2, Step::Upkeep, P2));
    assert_eq!(combat_damaged(&g), []);

    // Damage prevented by protection from everything is not recorded.
    let mut g = game(2);
    permanent(&mut g, "Test Bear", P1, true);
    put(&mut g, PLAINS, P2, ZoneId::Battlefield);
    let shelter = named(&g, "Test Shelter");
    put(&mut g, shelter, P2, ZoneId::Hand(P2));
    pass_until(&mut g, priority_in(1, Step::BeginCombat, P2));
    cast(&mut g, "Test Shelter", &[]);
    pass_until_resolved(&mut g);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear attacks P2");
    let from = g.events().len();
    pass_until(&mut g, priority_in(1, Step::PostcombatMain, P1));
    assert!(
        g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::DamagePrevented { .. }))
    );
    assert_eq!(life(&g, P2), 20);
    assert_eq!(combat_damaged(&g), []);
}

#[test] // CR 119.4, CR 608.2d, CR 121.2, decided 6, S6
fn weaver_draws_for_each_opponent_dealt_damage() {
    let (mut g, _) = weaver_game();
    to_weaver(&mut g);
    assert_eq!(combat_damaged(&g), [P2, P3]);
    assert!(is_if_does(&g));
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    assert_eq!(g.option_labels(), ["No", "Yes"]);
    let hand = hand_size(&g, P1);
    let from = g.events().len();
    answer(&mut g, "Yes");
    assert_eq!(lost_and_drawn(&g, from, P1), [Some(2), None, None]);
    assert_eq!(life(&g, P1), 18);
    assert_eq!(hand_size(&g, P1), hand + 2);
}

#[test] // CR 119.4, CR 608.2d, S6: Review Focus
fn tymna_asks_even_when_no_opponent_was_dealt_damage() {
    let mut g = game(2);
    let weaver = permanent(&mut g, "Test Weaver", P1, false);
    let from = g.events().len();
    to_weaver(&mut g);
    assert_eq!(triggered_by(&g, from, weaver), 1);
    assert_eq!(combat_damaged(&g), []);
    // X is 0: paying 0 life is possible, so the question is asked.
    assert!(is_if_does(&g));
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    let hand = hand_size(&g, P1);
    let from = g.events().len();
    answer(&mut g, "Yes");
    // Nothing lost (no event for 0 life), nothing drawn.
    assert_eq!(lost_and_drawn(&g, from, P1), []);
    assert_eq!(life(&g, P1), 20);
    assert_eq!(hand_size(&g, P1), hand);
}

#[test] // CR 119.4, CR 608.2d, S6: Review Focus
fn tymna_does_not_ask_when_the_life_is_short() {
    let (mut g, weaver) = weaver_game();
    g.lose_life(P1, 19);
    g.ask_again();
    assert_eq!(life(&g, P1), 1);
    let from = g.events().len();
    to_weaver(&mut g);
    // X is 2 and P1 has 1 life: the cost can't be paid, so nothing is
    // asked and nothing is drawn.
    assert_eq!(combat_damaged(&g), [P2, P3]);
    assert_eq!(triggered_by(&g, from, weaver), 1);
    assert_eq!(asked(&g), ("Priority", P1, "117.1".to_owned()));
    assert_eq!(g.state().turn().step(), Step::PostcombatMain);
    assert!(g.state().stack().is_empty());
    assert_eq!(lost_and_drawn(&g, from, P1), []);
    assert_eq!(life(&g, P1), 1);
}

#[test] // CR 800.4a, decided 6: as the old engine counts: Review Focus
fn a_departed_opponent_still_counts() {
    let (mut g, _) = weaver_game();
    pass_until(&mut g, priority_in(1, Step::EndCombat, P1));
    assert_eq!(combat_damaged(&g), [P2, P3]);
    assert!(g.concede(P3));
    to_weaver(&mut g);
    assert_eq!(combat_damaged(&g), [P2, P3]);
    assert!(is_if_does(&g));
    let from = g.events().len();
    answer(&mut g, "Yes");
    assert_eq!(lost_and_drawn(&g, from, P1), [Some(2), None, None]);
    assert_eq!(life(&g, P1), 18);
}
