//! The commander rules on set-up boards (plan E4f): the command zone, its
//! tax and identity (CR 903.8, CR 903.4), and the two ways back there (CR
//! 903.9a, CR 903.9b). `state/commander.rs` tests the table alone, and
//! `tests/commander.rs` what can be played through the public API.

use crate::card::ManaType;
use crate::cost::ManaSym;
use crate::decision::DecisionKind;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{
    CastCost, Commander, GameObject, LossReason, PlayerRule, PlayerState, PlayerStatus, RuleEnd,
    Step, Target, ZoneId,
};
use crate::testing::{
    BOLT, FOREST, INSIGHT, ISLAND, MOUNTAIN, MURDER, PLAINS, cast, choose, commander_main,
    commander_table, def_cmd, pass_until, pass_until_resolved, put, zone_names,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);

/// Who is asked about which commander, and the rule.
fn asked(g: &Game) -> Option<(PlayerId, ObjectId, ZoneId, String)> {
    let d = g.pending()?;
    match d.kind {
        DecisionKind::CommanderZone { commander, to } => {
            Some((d.player, commander, to, d.cr.to_string()))
        }
        _ => None,
    }
}

fn tag(g: &Game) -> Option<(&'static str, PlayerId)> {
    g.pending().map(|d| (d.kind.tag(), d.player))
}

fn zone_of_commander(g: &Game, p: PlayerId) -> Option<ZoneId> {
    g.state().zone_of(commander_of(g, p))
}

/// Puts `p`'s commander into its graveyard by a rule, then checks
/// state-based actions.
fn die(g: &mut Game, p: PlayerId) {
    move_commander(g, p, ZoneId::Graveyard(p), p);
}

/// Moves `p`'s commander to `zone` without asking the pending decision
/// again: nothing has checked state-based actions yet. Into its owner's
/// hand or library, its owner is taken to have said no to the command zone
/// (CR 903.9b), so the move is not one made unasked.
fn move_unchecked(g: &mut Game, p: PlayerId, zone: ZoneId) {
    let id = commander_of(g, p);
    decline_command_zone(g, id, zone);
    g.move_object(MoveRequest::new(id, zone))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
}

/// Records its owner's "no" for the set-up move of commander `id` to
/// `zone`, if CR 903.9b would ask about it.
fn decline_command_zone(g: &mut Game, id: ObjectId, zone: ZoneId) {
    let Some(from) = g.state().zone_of(id) else {
        return;
    };
    let owner = g
        .state()
        .object(id)
        .map(GameObject::owner)
        .unwrap_or_else(|| panic!("no object"));
    if g.state().commanders().choice_needed(id, from, zone, owner) {
        g.state_mut().commanders_mut().answer(id, false);
    }
}

/// `p` puts `card` into hand with `lands` to pay for it, then casts it at
/// `targets`.
fn play(g: &mut Game, p: PlayerId, card: &str, lands: &[crate::ids::DefId], targets: &[&str]) {
    for &land in lands {
        put(g, land, p, ZoneId::Battlefield);
    }
    put(g, def_cmd(card), p, ZoneId::Hand(p));
    cast(g, card, targets);
}

fn sound(g: &Game) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// The zone changes of the commander cards logged from `from` on, as (owner,
/// zone).
fn commander_moves(g: &Game, from: usize) -> Vec<(PlayerId, ZoneId)> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            Event::ZoneChange { new, owner, to, .. }
                if g.state().commanders().is_commander(*new) =>
            {
                Some((*owner, *to))
            }
            _ => None,
        })
        .collect()
}

/// The object of the first commander `p` owns.
fn commander_of(g: &Game, p: PlayerId) -> ObjectId {
    g.state()
        .commanders()
        .list()
        .iter()
        .find(|c| c.owner() == p)
        .and_then(Commander::object)
        .unwrap_or_else(|| panic!("no commander"))
}

fn casts_of(g: &Game, p: PlayerId) -> u32 {
    g.state()
        .commanders()
        .list()
        .iter()
        .find(|c| c.owner() == p)
        .map_or(0, Commander::casts)
}

fn offered(g: &Game, label: &str) -> bool {
    g.option_labels().iter().any(|l| l == label)
}

/// Moves `p`'s commander to `zone` under `controller` and asks again.
fn move_commander(g: &mut Game, p: PlayerId, zone: ZoneId, controller: PlayerId) {
    let id = commander_of(g, p);
    decline_command_zone(g, id, zone);
    g.move_object(MoveRequest::new(id, zone).controller(controller))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    g.ask_again();
}

// ---- CR 903.9a --------------------------------------------------------------

#[test] // CR 903.9a
fn a_dead_commander_is_offered_to_its_owner() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    play(&mut g, P1, "Test Reckoning", &[PLAINS; 4], &[]);
    pass_until_resolved(&mut g);
    let id = commander_of(&g, P1);
    assert_eq!(
        asked(&g),
        Some((P1, id, ZoneId::Graveyard(P1), "903.9a".to_owned()))
    );
    assert_eq!(
        g.option_labels(),
        [
            "Leave Test Commander in graveyard",
            "Put Test Commander into the command zone"
        ]
    );
    sound(&g);
    choose(&mut g, "Put Test Commander into the command zone");
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Command));
    assert_eq!(tag(&g), Some(("Priority", P1)));
    sound(&g);
}

#[test] // CR 903.9a
fn an_exiled_commander_is_offered_too() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_commander(&mut g, P1, ZoneId::Exile, P1);
    assert_eq!(asked(&g).map(|a| a.2), Some(ZoneId::Exile));
    assert_eq!(
        g.option_labels(),
        [
            "Leave Test Commander in exile",
            "Put Test Commander into the command zone"
        ]
    );
}

#[test] // CR 903.9a
fn a_declined_commander_stays_and_is_not_asked_again() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    die(&mut g, P1);
    choose(&mut g, "Leave Test Commander in graveyard");
    assert_eq!(tag(&g), Some(("Priority", P1)));
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Graveyard(P1)));
    sound(&g);
    g.ask_again();
    pass_until(&mut g, |g| {
        asked(g).is_some() || g.state().turn().number() == 3
    });
    assert_eq!(asked(&g), None);
}

/// Three players: P1's Test Commander and P2's Test Titan die to P3's Test
/// Reckoning, the Titan first: it is first on the battlefield.
fn two_die() -> Game {
    let mut g = commander_table(&[&["Test Commander"], &["Test Titan"], &[]]);
    move_commander(&mut g, P2, ZoneId::Battlefield, P2);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    pass_until(&mut g, |g| {
        g.state().turn().active() == P3
            && g.state().turn().step() == Step::PrecombatMain
            && tag(g) == Some(("Priority", P3))
    });
    play(&mut g, P3, "Test Reckoning", &[PLAINS; 4], &[]);
    pass_until_resolved(&mut g);
    g
}

#[test] // CR 903.9a, Review Focus: two commanders die together
fn simultaneous_deaths_offer_in_move_order_and_once() {
    let mut g = two_die();
    // The order they were put there, not APNAP order from P3 (decided 13).
    assert_eq!(asked(&g).map(|a| a.0), Some(P2));
    sound(&g);
    choose(&mut g, "Leave Test Titan in graveyard");
    assert_eq!(asked(&g).map(|a| a.0), Some(P1));
    let from = g.events().len();
    sound(&g);
    choose(&mut g, "Put Test Commander into the command zone");
    assert_eq!(commander_moves(&g, from), [(P1, ZoneId::Command)]);
    assert_eq!(tag(&g), Some(("Priority", P3)));
    assert_eq!(zone_of_commander(&g, P2), Some(ZoneId::Graveyard(P2)));
    // Neither is asked again.
    g.ask_again();
    assert_eq!(tag(&g), Some(("Priority", P3)));
}

#[test] // CR 903.9a, CR 101.4: nothing moves until the last answer
fn accepted_commanders_move_after_the_last_answer() {
    let mut g = two_die();
    choose(&mut g, "Put Test Titan into the command zone");
    assert_eq!(zone_of_commander(&g, P2), Some(ZoneId::Graveyard(P2)));
    choose(&mut g, "Put Test Commander into the command zone");
    assert_eq!(zone_of_commander(&g, P2), Some(ZoneId::Command));
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Command));
    sound(&g);
}

#[test] // CR 903.9a, CR 800.4a, Review Focus, decided 6
fn a_concession_does_not_drop_another_owners_offer() {
    // The one asked leaves.
    let mut g = two_die();
    assert!(g.concede(P2));
    assert_eq!(asked(&g).map(|a| a.0), Some(P1));
    sound(&g);
    choose(&mut g, "Put Test Commander into the command zone");
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Command));

    // One not yet asked leaves: the answer given stands, and nobody else is
    // asked.
    let mut g = two_die();
    assert!(g.concede(P1));
    assert_eq!(asked(&g).map(|a| a.0), Some(P2));
    choose(&mut g, "Put Test Titan into the command zone");
    assert_eq!(asked(&g), None);
    assert_eq!(zone_of_commander(&g, P2), Some(ZoneId::Command));
    sound(&g);
}

#[test] // CR 903.9a, CR 800.4a: a legend-rule chooser who leaves ends the check
fn an_offer_not_yet_asked_is_lost_with_a_legend_rule_chooser_who_leaves() {
    let mut g = commander_table(&[&["Test Commander"], &[], &[]]);
    for _ in 0..2 {
        let champion = def_cmd("Test Champion");
        g.runtime_mut().add_card(champion, P2);
        g.create_object(champion, P2, ZoneId::Battlefield, crate::state::Place::Top);
    }
    die(&mut g, P1);
    assert_eq!(tag(&g), Some(("LegendRule", P2)));
    assert!(g.concede(P2));
    sound(&g);
    // The check that asked is over, and the next one starts its own list, as
    // the old engine's: the offer it had not asked yet is not made. CR 903.9a
    // would still give the owner the choice; Q55 records the gap, to be
    // closed after the switch.
    assert_eq!(tag(&g), Some(("Priority", P1)));
    choose(&mut g, "Pass");
    assert_eq!(asked(&g), None);
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Graveyard(P1)));
    sound(&g);
}

#[test] // CR 800.4a, CR 903.9a, CR 117.5 (the gap, Q55)
fn a_commander_exiled_with_the_legend_rule_chooser_is_offered_at_the_next_check() {
    let mut g = commander_table(&[&["Test Commander"], &[], &[]]);
    for _ in 0..2 {
        let champion = def_cmd("Test Champion");
        g.runtime_mut().add_card(champion, P2);
        g.create_object(champion, P2, ZoneId::Battlefield, crate::state::Place::Top);
    }
    // P2 controls P1's commander outright, not through a control effect.
    move_commander(&mut g, P1, ZoneId::Battlefield, P2);
    assert_eq!(tag(&g), Some(("LegendRule", P2)));
    assert!(g.concede(P2));
    // The commander is exiled after the check was dropped, and P1 receives
    // priority with no new check, as in the old engine.
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Exile));
    assert_eq!(tag(&g), Some(("Priority", P1)));
    sound(&g);
    // The next check makes the offer.
    choose(&mut g, "Pass");
    assert_eq!(asked(&g).map(|a| (a.0, a.2)), Some((P1, ZoneId::Exile)));
    sound(&g);
}

#[test] // CR 704.5j, CR 903.9a
fn the_legend_rule_is_asked_before_the_offers() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    for _ in 0..2 {
        let champion = def_cmd("Test Champion");
        g.runtime_mut().add_card(champion, P2);
        g.create_object(champion, P2, ZoneId::Battlefield, crate::state::Place::Top);
    }
    die(&mut g, P1);
    assert_eq!(tag(&g), Some(("LegendRule", P2)));
    sound(&g);
    choose(&mut g, "Keep Test Champion [1]");
    assert_eq!(asked(&g).map(|a| a.0), Some(P1));
    sound(&g);
    choose(&mut g, "Leave Test Commander in graveyard");
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Champion"]);
    assert_eq!(tag(&g), Some(("Priority", P1)));
}

#[test] // CR 514.3a, CR 903.9a
fn an_offer_left_repeats_the_cleanup() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_unchecked(&mut g, P1, ZoneId::Hand(P1));
    g.ask_again();
    // Over the hand size at cleanup, P1 discards the commander.
    pass_until(&mut g, |g| tag(g) == Some(("Discard", P1)));
    choose(&mut g, "Discard Test Commander");
    assert_eq!(g.state().turn().step(), Step::Cleanup);
    assert_eq!(asked(&g).map(|a| a.2), Some(ZoneId::Graveyard(P1)));
    sound(&g);
    choose(&mut g, "Leave Test Commander in graveyard");
    assert_eq!(
        (g.state().turn().step(), tag(&g)),
        (Step::Cleanup, Some(("Priority", P1)))
    );
    // Both pass: another cleanup step, then P2's turn.
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(g.state().turn().number(), 2);
}

// ---- CR 903.9b --------------------------------------------------------------

/// P1's Test Commander on the battlefield, targeted by P2's Test Tuck, which
/// resolves: its owner P1 is asked.
fn tucked() -> Game {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    choose(&mut g, "Pass");
    play(
        &mut g,
        P2,
        "Test Tuck",
        &[ISLAND],
        &["Target Test Commander (P1)"],
    );
    pass_until_resolved(&mut g);
    g
}

#[test] // CR 903.9b: decided 11 of plan E4g, the old engine's invariant 9
fn unasked_counts_a_commander_moved_without_an_answer() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    let id = commander_of(&g, P1);
    g.move_object(MoveRequest::new(id, ZoneId::Hand(P1)))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    assert_eq!(g.state().commanders().unasked(), 1);
    let err = g
        .check_invariants()
        .err()
        .unwrap_or_else(|| panic!("no error"));
    assert!(err.contains("unasked"), "{err}");

    // Asked by Test Tuck's move, then moved: nothing is counted.
    let mut g = tucked();
    assert_eq!(asked(&g).map(|a| a.2), Some(ZoneId::Library(P1)));
    choose(&mut g, "Put Test Commander into library");
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Library(P1)));
    assert_eq!(g.state().commanders().unasked(), 0);
    sound(&g);
    // So is a move to the zone it is in.
    let id = commander_of(&g, P1);
    g.move_object(MoveRequest::new(id, ZoneId::Library(P1)));
    assert_eq!(g.state().commanders().unasked(), 0);
}

#[test] // CR 903.9b
fn a_bounced_commander_is_asked_before_it_moves() {
    let mut g = tucked();
    let id = commander_of(&g, P1);
    assert_eq!(
        asked(&g),
        Some((P1, id, ZoneId::Library(P1), "903.9b".to_owned()))
    );
    assert_eq!(
        g.option_labels(),
        [
            "Put Test Commander into library",
            "Put Test Commander into the command zone"
        ]
    );
    assert_eq!(g.state().zone_of(id), Some(ZoneId::Battlefield));
    sound(&g);
    let from = g.events().len();
    choose(&mut g, "Put Test Commander into the command zone");
    assert_eq!(commander_moves(&g, from), [(P1, ZoneId::Command)]);
    assert!(!g.state().commanders().has_answers());
    // Not put away: no CR 903.9a offer follows.
    assert_eq!(tag(&g), Some(("Priority", P1)));
    sound(&g);
}

#[test] // CR 903.9b: each time it would go there; Review Focus
fn a_tucked_commander_is_asked_again_when_drawn() {
    let drawn = |g: &mut Game| {
        choose(g, "Put Test Commander into library");
        assert_eq!(zone_of_commander(g, P1), Some(ZoneId::Library(P1)));
        pass_until(g, |g| asked(g).is_some());
        let turn = g.state().turn();
        assert_eq!((turn.number(), turn.step()), (3, Step::Draw));
        assert_eq!(asked(g).map(|a| a.2), Some(ZoneId::Hand(P1)));
        assert_eq!(
            g.option_labels(),
            [
                "Put Test Commander into hand",
                "Put Test Commander into the command zone"
            ]
        );
        sound(g);
        g.state().zone(ZoneId::Hand(P1)).len()
    };
    let mut g = tucked();
    let hand = drawn(&mut g);
    choose(&mut g, "Put Test Commander into the command zone");
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Command));
    // The move was instead of the draw of one card.
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), hand);
    assert_eq!(
        (g.state().turn().step(), tag(&g)),
        (Step::Draw, Some(("Priority", P1)))
    );
    sound(&g);

    let mut g = tucked();
    let hand = drawn(&mut g);
    choose(&mut g, "Put Test Commander into hand");
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Hand(P1)));
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), hand + 1);
}

/// P1 casts Test Insight ("Draw two cards.") with the commander on top of
/// their library.
fn insight_over_commander(setup: impl FnOnce(&mut Game)) -> Game {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_unchecked(&mut g, P1, ZoneId::Library(P1));
    setup(&mut g);
    for _ in 0..2 {
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
    }
    put(&mut g, INSIGHT, P1, ZoneId::Hand(P1));
    cast(&mut g, "Test Insight", &[]);
    pass_until_resolved(&mut g);
    g
}

#[test] // CR 903.9b, CR 121.2
fn a_draw_by_an_effect_asks_before_each_card() {
    let mut g = insight_over_commander(|_| {});
    assert_eq!(asked(&g).map(|a| a.2), Some(ZoneId::Hand(P1)));
    let hand = g.state().zone(ZoneId::Hand(P1)).len();
    sound(&g);
    choose(&mut g, "Put Test Commander into the command zone");
    // The second card is drawn all the same.
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), hand + 1);
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Command));
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Insight"]);
    assert_eq!(tag(&g), Some(("Priority", P1)));
    sound(&g);
}

#[test] // CR 614.11, CR 903.9b: a replaced draw draws nothing
fn a_replaced_draw_asks_nothing() {
    let g = insight_over_commander(|g| {
        put(g, def_cmd("Test Thief"), P2, ZoneId::Battlefield);
    });
    assert_eq!(tag(&g), Some(("Priority", P1)));
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Library(P1)));
}

#[test] // CR 103.5: opening hands and mulligans ask nothing
fn opening_hands_never_ask() {
    let mut s = crate::testing::setup(vec![vec![MURDER; 7]; 2], Some(P1));
    s.commanders = vec![vec![def_cmd("Test Commander")], Vec::new()];
    let mut g = Game::new(crate::testing::commander_pool(), &s).unwrap_or_else(|e| panic!("{e}"));
    // Shuffled in among seven cards, it is drawn by a mulligan or left.
    move_unchecked(&mut g, P1, ZoneId::Library(P1));
    g.ask_again();
    let mut drawn = false;
    for _ in 0..5 {
        assert_eq!(tag(&g), Some(("Mulligan", P1)));
        choose(&mut g, "Mulligan");
        // P2 keeps and any card to bottom is the first.
        while tag(&g).is_some_and(|t| t != ("Mulligan", P1)) {
            assert_eq!(asked(&g), None);
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(asked(&g), None);
        drawn |= zone_of_commander(&g, P1) == Some(ZoneId::Hand(P1));
    }
    assert!(drawn, "no mulligan drew the commander");
}

#[test] // CR 903.9b: an answer is for the move that follows it
fn answers_are_cleared_at_priority() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    let id = commander_of(&g, P1);
    g.state_mut().commanders_mut().answer(id, true);
    g.ask_again();
    assert_eq!(tag(&g), Some(("Priority", P1)));
    assert!(!g.state().commanders().has_answers());
}

#[test] // S5: only hands, libraries and graveyards are the owner's
fn a_commander_put_into_the_command_zone_keeps_its_controller() {
    let mut g = commander_main([&[], &["Test Commander"]]);
    move_commander(&mut g, P2, ZoneId::Battlefield, P1);
    move_unchecked(&mut g, P2, ZoneId::Command);
    let id = commander_of(&g, P2);
    assert_eq!(g.state().object(id).map(GameObject::controller), Some(P1));
    // Its owner still casts it (CR 903.8).
    assert!(g.is_own_commander_in_command_zone(P2, id));
}

#[test] // CR 800.4a: the entry stays, without its object
fn a_commander_leaves_the_game_with_its_owner() {
    let mut g = commander_table(&[&["Test Commander"], &["Test Titan"], &[]]);
    move_commander(&mut g, P2, ZoneId::Battlefield, P2);
    assert!(g.concede(P2));
    let list = g.state().commanders().list();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].object(), None);
    assert_eq!(asked(&g), None);
    sound(&g);
}

#[test] // CR 903.9b: one card to place is deferred until its owner answers
fn one_commander_move_is_deferred_until_answered() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_unchecked(&mut g, P1, ZoneId::Library(P1));
    let top = commander_of(&g, P1);
    let ability = crate::card::AbilityRef {
        card: def_cmd("Test Commander"),
        face: 0,
        slot: crate::card::AbilitySlot::Printed(0),
    };
    let ctx = crate::procs::effect::EffectCtx::new(top, P1, ability);
    let mut t = crate::procs::effect::EffectTask {
        ctx,
        frames: smallvec::SmallVec::new(),
    };
    g.place_or_defer(&mut t, top, crate::card::effect::Dest::Hand, P1);
    assert_eq!(t.frames.len(), 1, "deferred");
    assert_eq!(g.state().zone_of(top), Some(ZoneId::Library(P1)));
    g.state_mut().commanders_mut().answer(top, false);
    g.place_or_defer(&mut t, top, crate::card::effect::Dest::Hand, P1);
    assert_eq!(t.frames.len(), 1, "answered: placed at once");
    assert_eq!(zone_of_commander(&g, P1), Some(ZoneId::Hand(P1)));
}

// ---- commander damage (CR 903.10a, CR 704.6c) -------------------------------

fn damage_to(g: &Game, commander: usize, p: PlayerId) -> u32 {
    g.state().commanders().list()[commander].damage_to(p)
}

fn status(g: &Game, p: PlayerId) -> Option<PlayerStatus> {
    g.state().player(p).map(PlayerState::status)
}

fn life(g: &Game, p: PlayerId) -> i64 {
    g.state().player(p).map_or(0, PlayerState::life)
}

/// `p` gets 40 life more, so that 21 damage is not lethal by itself.
fn pad_life(g: &mut Game, p: PlayerId) {
    g.state_mut().player_mut(p).add_life(40);
}

/// Combat damage from `source` to `p`, without a combat.
fn hit(g: &mut Game, source: ObjectId, p: PlayerId, amount: u32) {
    g.deal_damage(source, None, Target::Player(p), amount, true);
}

#[test] // CR 903.10a, CR 702.16e
fn prevented_damage_is_not_counted() {
    let mut g = commander_main([&["Test Titan"], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    choose(&mut g, "Pass");
    play(&mut g, P2, "Test Shelter", &[PLAINS], &[]);
    pass_until_resolved(&mut g);
    let titan = commander_of(&g, P1);
    hit(&mut g, titan, P2, 21);
    assert!(
        matches!(g.events().last(), Some(Event::DamagePrevented { .. })),
        "{:?}",
        g.events().last()
    );
    assert_eq!(damage_to(&g, 0, P2), 0);
}

#[test] // CR 903.10a, CR 119.8: damage is dealt even if no life is lost
fn damage_that_costs_no_life_is_counted() {
    let mut g = commander_main([&["Test Titan"], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    g.state_mut()
        .player_mut(P2)
        .add_rule(PlayerRule::LifeCantChange, RuleEnd::EndOfTurn);
    let titan = commander_of(&g, P1);
    hit(&mut g, titan, P2, 5);
    assert_eq!(damage_to(&g, 0, P2), 5);
}

#[test] // CR 903.10a: combat damage only
fn noncombat_damage_is_not_counted() {
    let mut g = commander_main([&["Test Titan"], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    let titan = commander_of(&g, P1);
    g.deal_damage(titan, None, Target::Player(P2), 5, false);
    assert_eq!(damage_to(&g, 0, P2), 0);
}

#[test] // CR 903.3, CR 903.10a
fn damage_follows_the_commander_across_zones() {
    let mut g = commander_main([&["Test Partner Red"], &[]]);
    pad_life(&mut g, P2);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    let first = commander_of(&g, P1);
    hit(&mut g, first, P2, 10);
    die(&mut g, P1);
    choose(&mut g, "Put Test Partner Red into the command zone");
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    cast(&mut g, "Test Partner Red", &[]);
    pass_until_resolved(&mut g);
    assert_ne!(commander_of(&g, P1), first);
    assert_eq!(damage_to(&g, 0, P2), 10);
    let attack = "Test Partner Red attacks P2";
    pass_until(&mut g, |g| offered(g, attack));
    choose(&mut g, attack);
    pass_until(&mut g, |g| g.result().is_some());
    assert_eq!(damage_to(&g, 0, P2), 21);
    assert_eq!(life(&g, P2), 39);
    assert_eq!(
        status(&g, P2),
        Some(PlayerStatus::Lost(LossReason::CommanderDamage))
    );
}

#[test] // CR 903.3: a copy is no commander
fn a_token_copy_of_a_commander_deals_no_commander_damage() {
    let mut g = commander_main([&["Test Titan"], &[]]);
    pad_life(&mut g, P1);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    pass_until(&mut g, |g| {
        g.state().turn().active() == P2
            && g.state().turn().step() == Step::PrecombatMain
            && tag(g) == Some(("Priority", P2))
    });
    play(
        &mut g,
        P2,
        "Test Reflection",
        &[MOUNTAIN; 3],
        &["Target Test Titan (P1)"],
    );
    pass_until_resolved(&mut g);
    pass_until(&mut g, |g| offered(g, "Test Titan attacks P1"));
    choose(&mut g, "Test Titan attacks P1");
    pass_until(&mut g, |g| g.state().turn().step() == Step::PostcombatMain);
    assert_eq!(life(&g, P1), 39);
    assert_eq!(damage_to(&g, 0, P1), 0);
    assert_eq!(status(&g, P1), Some(PlayerStatus::Playing));
}

#[test] // CR 800.4a, CR 704.6c
fn a_player_who_left_keeps_the_damage_their_commander_dealt() {
    let mut g = commander_table(&[&["Test Titan"], &[], &[]]);
    pad_life(&mut g, P2);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    let titan = commander_of(&g, P1);
    // Dealt, and not yet looked at by state-based actions.
    hit(&mut g, titan, P2, 21);
    assert!(g.concede(P1));
    assert_eq!(g.state().commanders().list()[0].object(), None);
    assert_eq!(damage_to(&g, 0, P2), 21);
    assert_eq!(
        status(&g, P2),
        Some(PlayerStatus::Lost(LossReason::CommanderDamage))
    );
    sound(&g);
}

#[test] // CR 704.5a, CR 704.6c: one loss, by the rule found first
fn a_player_with_no_life_loses_for_that_first() {
    let mut g = commander_table(&[&["Test Titan"], &[], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    let titan = commander_of(&g, P1);
    hit(&mut g, titan, P2, 21);
    g.ask_again();
    assert_eq!(
        status(&g, P2),
        Some(PlayerStatus::Lost(LossReason::ZeroLife))
    );
    let lost = |e: &&Event| matches!(e, Event::PlayerLost { .. });
    assert_eq!(g.events().iter().filter(lost).count(), 1);
}

// ---- casting from the command zone (CR 903.8, CR 903.4) ---------------------

#[test] // CR 903.8, CR 601.2f: whatever cost is paid
fn the_tax_is_added_to_an_alternative_cost_and_a_free_cast() {
    let mut g = commander_main([&["Test Usurper"], &[]]);
    g.state_mut().commanders_mut().set_casts(0, 1);
    let card = commander_of(&g, P1);
    for cost in [CastCost::Alternative(0), CastCost::WithoutPaying] {
        let shape = g
            .spell_shape(card, cost, false)
            .unwrap_or_else(|| panic!("no cost"));
        assert_eq!(shape.mana.as_slice(), [ManaSym::Generic(2)], "{cost:?}");
    }
}

#[test] // CR 702.61a, CR 903.8
fn split_second_hides_the_commander() {
    let mut g = commander_main([&["Test Warlord"], &[]]);
    for _ in 0..2 {
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
    }
    assert!(offered(&g, "Cast Test Warlord"), "{:?}", g.option_labels());
    play(&mut g, P1, "Test Split Second", &[PLAINS], &[]);
    assert_eq!(tag(&g), Some(("Priority", P1)));
    assert!(!offered(&g, "Cast Test Warlord"), "{:?}", g.option_labels());
}

#[test] // CR 903.8, CR 601.2f
fn the_tax_is_two_for_each_earlier_cast() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    g.state_mut().commanders_mut().set_casts(0, 1);
    for _ in 0..3 {
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
    }
    assert!(
        !offered(&g, "Cast Test Commander"),
        "{:?}",
        g.option_labels()
    );
    put(&mut g, FOREST, P1, ZoneId::Battlefield);
    // After the hand's cards (CR 903.8).
    put(&mut g, FOREST, P1, ZoneId::Hand(P1));
    assert_eq!(
        g.option_labels()[..3],
        ["Pass", "Play Test Forest", "Cast Test Commander"]
    );
    choose(&mut g, "Cast Test Commander");
    let spell = g.state().zone(ZoneId::Stack)[0];
    let shape = g
        .spell_shape(spell, CastCost::Normal, false)
        .unwrap_or_else(|| panic!("no cost"));
    assert_eq!(
        shape.mana.as_slice(),
        [
            ManaSym::Generic(1),
            ManaSym::Colored(ManaType::Green),
            ManaSym::Generic(2)
        ]
    );
    assert_eq!(casts_of(&g, P1), 2);
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    pass_until_resolved(&mut g);
    assert_eq!(
        g.state().zone_of(commander_of(&g, P1)),
        Some(ZoneId::Battlefield)
    );
    // The tax went with the spell.
    assert_eq!(g.state().commanders().tax(spell), 0);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 903.8: the cast counts, whatever becomes of the spell
fn a_countered_commander_still_counts_its_cast() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    for _ in 0..2 {
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
        put(&mut g, ISLAND, P2, ZoneId::Battlefield);
    }
    put(&mut g, def_cmd("Test Counterspell"), P2, ZoneId::Hand(P2));
    cast(&mut g, "Test Commander", &[]);
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    cast(&mut g, "Test Counterspell", &["Target Test Commander"]);
    pass_until_resolved(&mut g);
    assert_eq!(
        g.state().zone_of(commander_of(&g, P1)),
        Some(ZoneId::Graveyard(P1))
    );
    assert_eq!(casts_of(&g, P1), 1);
}

#[test] // CR 903.8: only a cast from the command zone is taxed and counted
fn a_commander_from_hand_pays_no_tax() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    g.state_mut().commanders_mut().set_casts(0, 1);
    move_commander(&mut g, P1, ZoneId::Hand(P1), P1);
    for _ in 0..2 {
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
    }
    cast(&mut g, "Test Commander", &[]);
    let spell = g.state().zone(ZoneId::Stack)[0];
    assert_eq!(g.state().commanders().tax(spell), 0);
    assert_eq!(casts_of(&g, P1), 1);
}

#[test] // CR 733.1: a reversed cast is no cast
fn a_reversed_cast_from_the_command_zone_is_not_counted() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    let card = commander_of(&g, P1);
    g.begin_cast(P1, card, 0);
    assert_eq!(casts_of(&g, P1), 1);
    let spell = g.state().zone(ZoneId::Stack)[0];
    g.rewind_cast(spell, P1);
    assert_eq!(casts_of(&g, P1), 0);
    assert_eq!(
        g.state().zone_of(commander_of(&g, P1)),
        Some(ZoneId::Command)
    );
    assert_eq!(g.state().commanders().tax(spell), 0);
}

/// P2 casts Test Flare at P2 during P1's turn and passes: P1 has priority
/// with Test Guardianship in hand and no untapped land.
fn flare_then_p1(g: &mut Game) {
    put(g, MOUNTAIN, P2, ZoneId::Battlefield);
    put(g, def_cmd("Test Flare"), P2, ZoneId::Hand(P2));
    put(g, def_cmd("Test Guardianship"), P1, ZoneId::Hand(P1));
    choose(g, "Pass");
    cast(g, "Test Flare", &["Target P2"]);
    choose(g, "Pass");
    assert_eq!(g.pending().map(|d| d.player), Some(P1));
}

#[test] // CR 903.3d, CR 118.9
fn guardianship_is_free_while_you_control_a_commander() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    flare_then_p1(&mut g);
    choose(&mut g, "Cast Test Guardianship");
    // One payable cost: not asked, and there is nothing to pay.
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
    choose(&mut g, "Target Test Flare");
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    pass_until_resolved(&mut g);
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Flare"]);
    assert_eq!(g.state().player(P2).map(PlayerState::life), Some(20));
}

#[test] // CR 903.3d
fn guardianship_needs_the_commander_on_the_battlefield() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    flare_then_p1(&mut g);
    assert!(
        !offered(&g, "Cast Test Guardianship"),
        "{:?}",
        g.option_labels()
    );
}

#[test] // CR 903.3d: anyone's commander
fn control_of_an_opponents_commander_counts() {
    let mut g = commander_main([&[], &["Test Commander"]]);
    move_commander(&mut g, P2, ZoneId::Battlefield, P1);
    flare_then_p1(&mut g);
    assert!(
        offered(&g, "Cast Test Guardianship"),
        "{:?}",
        g.option_labels()
    );
}

#[test] // CR 702.26b
fn a_phased_out_commander_is_not_controlled() {
    let mut g = commander_main([&["Test Commander"], &[]]);
    move_commander(&mut g, P1, ZoneId::Battlefield, P1);
    assert!(g.controls_commander(P1));
    put(&mut g, PLAINS, P1, ZoneId::Battlefield);
    put(&mut g, def_cmd("Test Shelter"), P1, ZoneId::Hand(P1));
    cast(&mut g, "Test Shelter", &[]);
    pass_until_resolved(&mut g);
    let id = commander_of(&g, P1);
    assert_eq!(g.state().zone_of(id), Some(ZoneId::Battlefield));
    assert!(!g.on_battlefield(id) && !g.controls_commander(P1));
    flare_then_p1(&mut g);
    assert!(
        !offered(&g, "Cast Test Guardianship"),
        "{:?}",
        g.option_labels()
    );
}

#[test] // CR 903.4, CR 601.2g: the identity's mana pays costs
fn the_tower_pays_with_a_color_of_the_identity() {
    let mut g = commander_main([&["Test Partner Red", "Test Partner Blue"], &[]]);
    let tower = put(&mut g, def_cmd("Test Tower"), P1, ZoneId::Battlefield);
    // Sorted and without repeats, as the old engine's: {R} before {U}.
    let sources = g.mana_sources(P1);
    assert_eq!(sources[0].object, tower);
    assert_eq!(
        sources[0].abilities[0].1.as_slice(),
        [[0, 0, 0, 1, 0, 0], [0, 1, 0, 0, 0, 0]]
    );
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    cast(&mut g, "Test Bolt", &["Target P2"]);
    assert!(g.state().object(tower).is_some_and(GameObject::tapped));
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Bolt"]);
}

#[test] // CR 903.4f
fn a_tower_without_a_commander_is_no_payment_source() {
    let mut g = commander_main([&[], &[]]);
    put(&mut g, def_cmd("Test Tower"), P1, ZoneId::Battlefield);
    assert!(g.mana_sources(P1).is_empty());
    assert!(offered(&g, "Tap Test Tower for mana"));
}

#[test] // CR 903.8, CR 601.2f: the tax comes after the additional costs
fn the_tax_follows_the_kicker() {
    let mut g = commander_main([&["Test Warlord"], &[]]);
    g.state_mut().commanders_mut().set_casts(0, 1);
    for _ in 0..5 {
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
    }
    choose(&mut g, "Cast Test Warlord");
    choose(&mut g, "Kick");
    let spell = g.state().zone(ZoneId::Stack)[0];
    let shape = g
        .spell_shape(spell, CastCost::Normal, true)
        .unwrap_or_else(|| panic!("no cost"));
    assert_eq!(
        shape.mana.as_slice(),
        [
            ManaSym::Generic(1),
            ManaSym::Colored(ManaType::Green),
            ManaSym::Generic(1),
            ManaSym::Generic(2)
        ]
    );
}
