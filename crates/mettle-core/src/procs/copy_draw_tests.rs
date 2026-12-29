//! Token copies that the ability making them remembers (CR 707.9a, CR
//! 603.7b, CR 603.7c), copy exceptions with a triggered ability (CR 707.9a,
//! CR 707.9b), and the turn's count of the cards each player draws with a
//! trigger on a player's second card each turn (CR 121.2, CR 121.2c):
//! decided 12 and 13 of plan E4h, S10 and S11. Test Mirror Breaker has
//! Kiki-Jiki, Mirror Breaker's abilities, Test Shimmer Heat Shimmer's and
//! Test Mastermind Faerie Mastermind's. Every decision answered is checked
//! to be asked the same again (Q55).

use crate::card::{AbilityRef, AbilitySlot, Keywords};
use crate::decision::DecisionKind;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{GameObject, StackItemKind, Step, Target, ZoneId};
use crate::testing::{
    INSIGHT, ISLAND, MOUNTAIN, WASTES, answer, asked, asks, cast, commander_main_in, commander_of,
    e4h, main_phase_in, move_unchecked, named, pass_until, pass_until_resolved, permanent,
    priority_in, put,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);

const BF: ZoneId = ZoneId::Battlefield;
const ACTIVATE_BREAKER: &str = "Activate Test Mirror Breaker ability 2";
const ACTIVATE_MASTERMIND: &str = "Activate Test Mastermind ability 4";
const PUT_BREAKER: &str = "Put Test Mirror Breaker ability 2 on the stack";
const PUT_SHIMMER: &str = "Put Test Shimmer ability 3 on the stack";

/// `players` players with 20 Test Wastes each, at P1's first priority in
/// turn 1's precombat main phase.
fn game(players: usize) -> Game {
    main_phase_in(e4h(), players, vec![WASTES; 20])
}

/// Puts the card `name` into `owner`'s `zone`.
fn give(g: &mut Game, name: &str, owner: PlayerId, zone: ZoneId) -> ObjectId {
    let card = named(g, name);
    put(g, card, owner, zone)
}

/// Puts these lands onto the battlefield under `p`'s control.
fn lands(g: &mut Game, p: PlayerId, cards: &[crate::ids::DefId]) {
    for &land in cards {
        put(g, land, p, BF);
    }
}

/// Answers the pending target choice with `id`, checking first that it is
/// asked the same again.
fn target(g: &mut Game, id: ObjectId) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    let Some(DecisionKind::ChooseTarget { targets, .. }) = g.pending().map(|d| &d.kind) else {
        panic!("no target asked: {:?}", g.pending());
    };
    let i = targets
        .iter()
        .position(|t| *t == Some(Target::Object(id)))
        .unwrap_or_else(|| panic!("{id:?} is not offered among {targets:?}"));
    let option = u32::try_from(i).unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
}

/// The tokens created since event `from`, in order.
fn created(g: &Game, from: usize) -> Vec<ObjectId> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            Event::TokenCreated { object, .. } => Some(*object),
            _ => None,
        })
        .collect()
}

/// P1 activates Test Mirror Breaker, targeting `of`; everyone passes until the
/// ability has made its token, which it returns.
fn breaker_copies(g: &mut Game, of: ObjectId) -> ObjectId {
    let from = g.events().len();
    answer(g, ACTIVATE_BREAKER);
    target(g, of);
    pass_until(g, |g| !created(g, from).is_empty());
    let [token] = created(g, from)[..] else {
        panic!("{:?}", created(g, from));
    };
    token
}

/// The number of times `source`'s abilities triggered since event `from`.
fn triggered_by(g: &Game, from: usize, source: ObjectId) -> usize {
    g.events()[from..]
        .iter()
        .filter(|e| matches!(e, Event::Triggered { source: s, .. } if *s == source))
        .count()
}

/// The objects sacrificed since event `from`, in order.
fn sacrificed(g: &Game, from: usize) -> Vec<ObjectId> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            Event::Sacrificed { object } => Some(*object),
            _ => None,
        })
        .collect()
}

/// The players who drew since event `from`, a card each, in order.
fn drew(g: &Game, from: usize) -> Vec<PlayerId> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect()
}

fn drawn(g: &Game, p: PlayerId) -> u32 {
    g.state().turn().drawn(p)
}

/// The top of the stack: its object and kind.
fn top_of_stack(g: &Game) -> (ObjectId, StackItemKind) {
    let item = g
        .state()
        .stack()
        .last()
        .unwrap_or_else(|| panic!("the stack is empty"));
    (item.object(), item.kind())
}

/// Option 0 until the stack is empty and someone has priority.
fn settle(g: &mut Game) {
    pass_until(g, |g| asks("Priority")(g) && g.state().stack().is_empty());
}

fn controller(g: &Game, id: ObjectId) -> Option<PlayerId> {
    g.state().object(id).map(GameObject::controller)
}

/// What each delayed trigger remembers: (name, objects) in its context.
fn remembered(g: &Game) -> Vec<Vec<(u8, Vec<ObjectId>)>> {
    g.state()
        .delayed_triggers()
        .iter()
        .map(|d| {
            d.ctx
                .remembered
                .iter()
                .map(|(n, ids)| (*n, ids.to_vec()))
                .collect()
        })
        .collect()
}

fn token_name(g: &Game) -> u8 {
    g.pool()
        .remember_name("token")
        .unwrap_or_else(|| panic!("no remembered name token"))
}

/// Test Mirror Breaker's activated ability, as its triggered delayed ability names
/// it.
fn breaker_ability(g: &Game) -> AbilityRef {
    AbilityRef {
        card: named(g, "Test Mirror Breaker"),
        face: 0,
        slot: AbilitySlot::Printed(1),
    }
}

#[test] // CR 707.9a, CR 603.7b, CR 701.21a; decided 12 of plan E4h, S10
fn breaker_copies_and_sacrifices_at_the_next_end_step() {
    let mut g = game(2);
    let breaker = permanent(&mut g, "Test Mirror Breaker", P1, true);
    let bear = permanent(&mut g, "Test Bear", P1, false);
    let from = g.events().len();
    let token = breaker_copies(&mut g, bear);
    // A copy of Test Bear under P1, with haste (CR 707.9a).
    let c = g.chars(token).unwrap_or_else(|| panic!("no token"));
    assert_eq!(c.name(), "Test Bear");
    assert!(c.keywords().has(Keywords::HASTE));
    assert!(c.granted().is_empty());
    assert_eq!(controller(&g, token), Some(P1));
    assert!(!g.tap_sick(token));
    // The delayed trigger is made with nothing logged, remembering the
    // token in its own context, not in a link (S10).
    assert_eq!(triggered_by(&g, from, breaker), 0);
    assert_eq!(remembered(&g), [[(token_name(&g), vec![token])]]);
    assert!(g.state().links().is_empty());
    // At the beginning of turn 1's end step it triggers (CR 603.7b), its
    // source and ability Test Mirror Breaker's, and its controller sacrifices the
    // token.
    pass_until(&mut g, priority_in(1, Step::End, P1));
    assert_eq!(
        top_of_stack(&g),
        (
            breaker,
            StackItemKind::Triggered {
                ability: breaker_ability(&g)
            }
        )
    );
    assert!(g.state().delayed_triggers().is_empty());
    let from = g.events().len();
    pass_until_resolved(&mut g);
    assert_eq!(sacrificed(&g, from), [token]);
    assert_eq!(g.state().zone_of(token), None);
    // Once only: nothing at turn 2's end step.
    let from = g.events().len();
    pass_until(&mut g, priority_in(2, Step::End, P2));
    assert_eq!(triggered_by(&g, from, breaker), 0);
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 603.7b, CR 603.2b; decided 12 of plan E4h, S10
fn breaker_activated_in_the_end_step_waits_for_the_next_one() {
    let mut g = game(2);
    let breaker = permanent(&mut g, "Test Mirror Breaker", P1, true);
    let bear = permanent(&mut g, "Test Bear", P1, false);
    pass_until(&mut g, priority_in(1, Step::End, P1));
    let from = g.events().len();
    let token = breaker_copies(&mut g, bear);
    // The end step had begun: it triggers at the next one, P2's.
    pass_until(&mut g, priority_in(2, Step::PrecombatMain, P2));
    assert_eq!(triggered_by(&g, from, breaker), 0);
    assert_eq!(g.state().zone_of(token), Some(BF));
    assert_eq!(g.state().delayed_triggers().len(), 1);
    pass_until(&mut g, priority_in(2, Step::End, P2));
    assert_eq!(triggered_by(&g, from, breaker), 1);
    let from = g.events().len();
    pass_until_resolved(&mut g);
    assert_eq!(sacrificed(&g, from), [token]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// Whether Test Mirror Breaker's delayed trigger resolved since event `from`.
fn breaker_resolved(g: &Game, from: usize, breaker: ObjectId) -> bool {
    let card = named(g, "Test Mirror Breaker");
    g.events()[from..].contains(&Event::Resolved {
        object: breaker,
        card,
    })
}

#[test] // CR 400.7, CR 111.8, CR 701.21a, CR 603.7b, CR 603.7c; decided 12 of plan E4h, S10
fn breaker_leaves_a_flickered_or_stolen_token_alone() {
    // Flickered by Test Kitten's trigger (Test Petal is a noncreature
    // spell): a token can't come back (CR 111.8), and what returns of an
    // object is a new one anyway (CR 400.7).
    let mut g = game(2);
    let breaker = permanent(&mut g, "Test Mirror Breaker", P1, true);
    let bear = permanent(&mut g, "Test Bear", P1, false);
    permanent(&mut g, "Test Kitten", P1, false);
    let token = breaker_copies(&mut g, bear);
    give(&mut g, "Test Petal", P1, ZoneId::Hand(P1));
    answer(&mut g, "Cast Test Petal");
    target(&mut g, token);
    settle(&mut g);
    assert_eq!(g.state().zone_of(token), None);
    // The delayed trigger still triggers and resolves; it sacrifices
    // nothing.
    pass_until(&mut g, priority_in(1, Step::End, P1));
    let from = g.events().len();
    pass_until_resolved(&mut g);
    assert!(breaker_resolved(&g, from, breaker));
    assert_eq!(sacrificed(&g, from), []);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

    // Stolen until end of turn by P2's Test Usurper (CR 613.1b): its
    // controller is not the ability's, so it is not sacrificed (CR
    // 701.21a).
    let mut g = game(2);
    let breaker = permanent(&mut g, "Test Mirror Breaker", P1, true);
    let bear = permanent(&mut g, "Test Bear", P1, false);
    let token = breaker_copies(&mut g, bear);
    give(&mut g, "Test Usurper", P2, ZoneId::Stack);
    pass_until(&mut g, asks("ChooseTarget"));
    assert_eq!(asked(&g).1, P2);
    target(&mut g, token);
    settle(&mut g);
    assert_eq!(controller(&g, token), Some(P2));
    pass_until(&mut g, priority_in(1, Step::End, P1));
    let from = g.events().len();
    pass_until_resolved(&mut g);
    assert!(breaker_resolved(&g, from, breaker));
    assert_eq!(sacrificed(&g, from), []);
    assert_eq!(g.state().zone_of(token), Some(BF));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 702.26b, CR 702.26d, CR 701.21a, CR 502.1: plan E4h Task 9a
fn breaker_leaves_a_phased_out_token_alone() {
    // The token phases out before the end step: treated as though it does
    // not exist, it can't be sacrificed (CR 702.26b), and nothing says it
    // was (the e4h gate, `p5-x100-land400-concede0-greedy` game 49).
    let mut g = game(2);
    let breaker = permanent(&mut g, "Test Mirror Breaker", P1, true);
    let bear = permanent(&mut g, "Test Bear", P1, false);
    let token = breaker_copies(&mut g, bear);
    g.phase_out_all(&[token]);
    g.ask_again();
    pass_until(&mut g, priority_in(1, Step::End, P1));
    let from = g.events().len();
    pass_until_resolved(&mut g);
    assert!(breaker_resolved(&g, from, breaker));
    assert_eq!(sacrificed(&g, from), []);
    assert_eq!(g.state().zone_of(token), Some(BF));
    assert!(g.state().phased_out().iter().any(|p| p.id == token));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    // It phases in at P1's next untap step, the same object (CR 702.26d),
    // and stays: the delayed trigger has triggered its once (CR 603.7b).
    pass_until(&mut g, priority_in(3, Step::Upkeep, P1));
    assert!(g.state().phased_out().is_empty());
    assert!(g.state().zone(BF).contains(&token));
    pass_until(&mut g, priority_in(3, Step::End, P1));
    assert!(g.state().zone(BF).contains(&token));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 603.7b, CR 603.7c; decided 12 of plan E4h, S10
fn breaker_twice_remembers_each_token_apart() {
    let mut g = game(2);
    let breaker = permanent(&mut g, "Test Mirror Breaker", P1, true);
    let bear = permanent(&mut g, "Test Bear", P1, false);
    let first = breaker_copies(&mut g, bear);
    // Untapped for a second activation (set up directly: no untap effect
    // is under test here).
    g.state_mut().set_tapped(breaker, false);
    g.ask_again();
    let second = breaker_copies(&mut g, bear);
    // Each delayed trigger remembers its own token; no link holds either.
    let name = token_name(&g);
    assert_eq!(
        remembered(&g),
        [[(name, vec![first])], [(name, vec![second])]]
    );
    assert!(g.state().links().is_empty());
    // Both trigger at the end step, for P1 to order (CR 603.3b).
    pass_until(&mut g, asks("OrderTriggers"));
    assert_eq!(asked(&g).1, P1);
    assert_eq!(g.option_labels(), [PUT_BREAKER, PUT_BREAKER]);
    answer(&mut g, PUT_BREAKER);
    pass_until(&mut g, priority_in(1, Step::End, P1));
    assert_eq!(g.state().stack().len(), 2);
    // Each sacrifices its own token: one, then the other.
    let from = g.events().len();
    pass_until(&mut g, |g| {
        g.state().stack().len() < 2 && asks("Priority")(g)
    });
    let one = sacrificed(&g, from);
    assert!(one == [first] || one == [second], "{one:?}");
    pass_until_resolved(&mut g);
    let mut both = sacrificed(&g, from);
    both.sort_unstable();
    assert_eq!(both, [first, second]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 707.9a, CR 707.9b, CR 603.2b, CR 603.3b; decided 12 of plan E4h, S10
fn shimmer_token_exiles_itself_at_each_end_step() {
    let mut g = game(2);
    let breaker = permanent(&mut g, "Test Mirror Breaker", P1, true);
    let bear = permanent(&mut g, "Test Bear", P2, false);
    give(&mut g, "Test Shimmer", P1, ZoneId::Hand(P1));
    lands(&mut g, P1, &[MOUNTAIN, WASTES, WASTES]);
    let from = g.events().len();
    cast(&mut g, "Test Shimmer", &["Target Test Bear (P2)"]);
    pass_until_resolved(&mut g);
    let [shimmered] = created(&g, from)[..] else {
        panic!("{:?}", created(&g, from));
    };
    // A copy of P2's Test Bear under P1, with haste and the trigger Test
    // Shimmer grants, ability 3 of Test Shimmer's (CR 707.9a).
    let granted = AbilityRef {
        card: named(&g, "Test Shimmer"),
        face: 0,
        slot: AbilitySlot::Granted(2),
    };
    let c = g.chars(shimmered).unwrap_or_else(|| panic!("no token"));
    assert_eq!(c.name(), "Test Bear");
    assert!(c.keywords().has(Keywords::HASTE));
    assert_eq!(c.granted(), [granted]);
    assert_eq!(controller(&g, shimmered), Some(P1));
    // At the beginning of P1's end step it triggers, its source the token.
    let from = g.events().len();
    pass_until(&mut g, priority_in(1, Step::End, P1));
    assert!(g.events()[from..].contains(&Event::Triggered {
        source: shimmered,
        ability: granted,
        controller: P1,
    }));
    assert_eq!(
        top_of_stack(&g),
        (shimmered, StackItemKind::Triggered { ability: granted })
    );
    // In response, Test Mirror Breaker copies the token: the copy has both
    // granted abilities, haste and the trigger, as the token's copiable
    // values (CR 707.9b), and Test Mirror Breaker's haste.
    let copy = breaker_copies(&mut g, shimmered);
    let c = g.chars(copy).unwrap_or_else(|| panic!("no copy"));
    assert_eq!(c.name(), "Test Bear");
    assert!(c.keywords().has(Keywords::HASTE));
    assert_eq!(c.granted(), [granted]);
    // The token exiles itself; the copy came after the step began, so it
    // waits.
    let from = g.events().len();
    pass_until_resolved(&mut g);
    assert!(g.events()[from..].iter().any(|e| matches!(
        e,
        Event::ZoneChange { old, from: BF, to: ZoneId::Exile, .. } if *old == shimmered
    )));
    assert_eq!(g.state().zone_of(copy), Some(BF));
    assert_eq!(triggered_by(&g, from, copy), 0);
    // At P2's end step, the copy's trigger (any player's end step) and
    // Test Mirror Breaker's delayed one trigger for P1: the copy's first (S10).
    let from = g.events().len();
    pass_until(&mut g, asks("OrderTriggers"));
    assert_eq!(
        (g.state().turn().number(), g.state().turn().step()),
        (2, Step::End)
    );
    assert_eq!(g.option_labels(), [PUT_SHIMMER, PUT_BREAKER]);
    assert!(g.events()[from..].contains(&Event::Triggered {
        source: copy,
        ability: granted,
        controller: P1,
    }));
    assert_eq!(triggered_by(&g, from, breaker), 1);
    answer(&mut g, PUT_SHIMMER);
    // Test Mirror Breaker's resolves first and sacrifices the copy; the copy's
    // own then finds nothing to exile.
    pass_until(&mut g, priority_in(2, Step::End, P2));
    let from = g.events().len();
    pass_until_resolved(&mut g);
    assert_eq!(sacrificed(&g, from), [copy]);
    assert!(!g.events()[from..].iter().any(|e| matches!(
        e,
        Event::ZoneChange {
            to: ZoneId::Exile,
            ..
        }
    )));
    assert_eq!(g.state().zone_of(bear), Some(BF));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// P2 casts Test Insight with a Test Island and a Test Wastes; everyone
/// passes until the stack is empty.
fn p2_draws_two(g: &mut Game) {
    give(g, "Test Insight", P2, ZoneId::Hand(P2));
    lands(g, P2, &[ISLAND, WASTES]);
    cast(g, "Test Insight", &[]);
    settle(g);
}

#[test] // CR 121.2, CR 603.2; decided 13 of plan E4h, S11
fn mastermind_draws_on_an_opponents_second_card() {
    let mut g = game(2);
    // P2's first card this turn, in its draw step, before Test Mastermind
    // is on the battlefield: it counts all the same.
    pass_until(&mut g, priority_in(2, Step::Draw, P2));
    assert_eq!(drawn(&g, P2), 1);
    let mastermind = permanent(&mut g, "Test Mastermind", P1, false);
    // P2's second card triggers it, before that card's `Drew`; the third
    // does not. P1 draws a card as it resolves.
    let from = g.events().len();
    p2_draws_two(&mut g);
    assert_eq!(triggered_by(&g, from, mastermind), 1);
    assert_eq!(drew(&g, from), [P2, P2, P1]);
    let trigger = g.events()[from..]
        .iter()
        .position(|e| matches!(e, Event::Triggered { source, .. } if *source == mastermind));
    let second = g.events()[from..]
        .iter()
        .position(|e| matches!(e, Event::Drew { player: P2, .. }));
    assert!(trigger < second, "{trigger:?} {second:?}");
    assert_eq!((drawn(&g, P2), drawn(&g, P1)), (3, 1));
    // P1's own second card does not trigger it (an opponent's only).
    pass_until(&mut g, priority_in(3, Step::Draw, P1));
    assert_eq!(drawn(&g, P1), 1);
    give(&mut g, "Test Insight", P1, ZoneId::Hand(P1));
    lands(&mut g, P1, &[ISLAND, WASTES]);
    let from = g.events().len();
    cast(&mut g, "Test Insight", &[]);
    settle(&mut g);
    assert_eq!(drew(&g, from), [P1, P1]);
    assert_eq!(triggered_by(&g, from, mastermind), 0);
    assert_eq!(drawn(&g, P1), 3);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 121.2, CR 103.8a; decided 13 of plan E4h, S11
fn drawing_three_triggers_once() {
    let mut g = game(2);
    let mastermind = permanent(&mut g, "Test Mastermind", P2, false);
    // P1 skipped turn 1's draw step (CR 103.8a): Test Study's three cards
    // are its first this turn.
    assert_eq!(drawn(&g, P1), 0);
    give(&mut g, "Test Study", P1, ZoneId::Hand(P1));
    lands(&mut g, P1, &[ISLAND, WASTES, WASTES]);
    let from = g.events().len();
    cast(&mut g, "Test Study", &[]);
    settle(&mut g);
    // Each card is its own draw (CR 121.2): only the second triggers it.
    assert_eq!(triggered_by(&g, from, mastermind), 1);
    assert_eq!(drew(&g, from), [P1, P1, P1, P2]);
    assert_eq!((drawn(&g, P1), drawn(&g, P2)), (3, 1));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 614.6, CR 121.4; decided 13 of plan E4h, S11
fn a_replaced_or_empty_draw_does_not_count() {
    // P1's Test Thief has P1 draw instead of P2, past P2's draw step's
    // first card (CR 614.6): P2 drew one card, P1 two, and Test Mastermind
    // sees no second card of P2's.
    let mut g = game(2);
    permanent(&mut g, "Test Thief", P1, false);
    let mastermind = permanent(&mut g, "Test Mastermind", P1, false);
    pass_until(&mut g, priority_in(2, Step::Draw, P2));
    assert_eq!(drawn(&g, P2), 1);
    let from = g.events().len();
    p2_draws_two(&mut g);
    assert_eq!(drew(&g, from), [P1, P1]);
    assert_eq!((drawn(&g, P2), drawn(&g, P1)), (1, 2));
    assert_eq!(triggered_by(&g, from, mastermind), 0);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

    // From an empty library (every card is in an opening hand): no card is
    // drawn, and nothing is counted (CR 121.4).
    let mut g = main_phase_in(e4h(), 2, vec![INSIGHT; 7]);
    assert!(g.state().zone(ZoneId::Library(P1)).is_empty());
    lands(&mut g, P1, &[ISLAND, WASTES]);
    let from = g.events().len();
    cast(&mut g, "Test Insight", &[]);
    pass_until_resolved(&mut g);
    assert_eq!(drew(&g, from), []);
    assert_eq!(drawn(&g, P1), 0);
}

#[test] // CR 903.9b, CR 121.1; decided 13 of plan E4h (Q55)
fn a_command_zone_draw_counts() {
    let mut g = commander_main_in(e4h(), &[&[], &["Test Commander"]]);
    let mastermind = permanent(&mut g, "Test Mastermind", P1, false);
    move_unchecked(&mut g, P2, ZoneId::Library(P2));
    g.ask_again();
    let commander = commander_of(&g, P2);
    // P2 draws its commander in its draw step and puts it into the command
    // zone instead (CR 903.9b): counted as a draw, as the old engine does.
    pass_until(&mut g, asks("CommanderZone"));
    assert_eq!(asked(&g), ("CommanderZone", P2, "903.9b".to_owned()));
    let from = g.events().len();
    answer(&mut g, "Put Test Commander into the command zone");
    assert_eq!(drew(&g, from), [P2]);
    assert_eq!(g.state().zone_of(commander), None);
    assert_eq!(drawn(&g, P2), 1);
    // So P2's next card is its second this turn.
    pass_until(&mut g, priority_in(2, Step::Draw, P2));
    let from = g.events().len();
    p2_draws_two(&mut g);
    assert_eq!(triggered_by(&g, from, mastermind), 1);
    assert_eq!(drawn(&g, P2), 3);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 121.2c, CR 101.4; decided 13 of plan E4h, S11
fn each_player_draws_in_turn_order_from_the_active_player() {
    let mut g = game(3);
    let mastermind = permanent(&mut g, "Test Mastermind", P1, false);
    lands(&mut g, P1, &[ISLAND, WASTES, WASTES, WASTES]);
    // P1 activates it in P2's turn: P2, the active player, draws first,
    // then P3 and P1 in turn order (CR 121.2c).
    pass_until(&mut g, priority_in(2, Step::PrecombatMain, P1));
    let from = g.events().len();
    answer(&mut g, ACTIVATE_MASTERMIND);
    settle(&mut g);
    // P2's card was its second this turn (it drew in its draw step, CR
    // 103.8c): P1 draws one more as the trigger resolves.
    assert_eq!(drew(&g, from), [P2, P3, P1, P1]);
    assert_eq!(triggered_by(&g, from, mastermind), 1);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}
