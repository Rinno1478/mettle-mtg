//! Revealing the top card of a library and its condition (CR 701.20a),
//! tap and tap-or-untap (CR 701.26a, CR 608.2d), modal triggered abilities
//! (CR 700.2b, CR 603.3c) and flicker under the owner's control (CR 400.7,
//! CR 111.8): decided 8 to 11 of plan E4h, S7 to S9. Test Triton has
//! Thrasios, Triton Hero's abilities, Test Pester Pestermite's, Test Exarch
//! Deceiver Exarch's and Test Kitten Displacer Kitten's; Test Double Hex,
//! Test Tether and Test Aura Recall are made up here. An Aura put onto the
//! battlefield by an effect gets its host chosen as it enters (CR 303.4f,
//! CR 303.4g; ruling R-5a). Every decision answered is checked to be asked
//! the same again (Q55).

use std::sync::{Arc, OnceLock};

use crate::card::CardPool;
use crate::decision::{DecisionKind, OptionalKind, Purpose};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{GameObject, GameResult, LossReason, PlayerState, Target, ZoneId};
use crate::testing::{
    FOREST, ISLAND, MOUNTAIN, MURDER, PLAINS, WASTES, answer, asked, asks, cast, commander_main_in,
    commander_of, e4h_with, life, made_up, main_phase_in, move_unchecked, named, pass_until,
    pass_until_resolved, permanent, put, stack_library, tapped, zone_names,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);

const BF: ZoneId = ZoneId::Battlefield;
const ACTIVATE_TRITON: &str = "Activate Test Triton ability 1";

/// A made-up creature with a modal enters trigger whose two modes each
/// need a permanent of an opponent's (CR 700.2b, CR 603.3c); an Aura that
/// enchants a creature its controller controls; and a sorcery that returns
/// its caster's Auras from their graveyard to the battlefield (CR 303.4f).
const CARDS: &str = r#"
- name: Test Double Hex
  cost: "{U}"
  types: Creature — Faerie
  pt: [1, 1]
  abilities:
    - triggered:
        trigger: { enters: { this: true } }
        targets:
          - { what: { object: { controller: opponent } } }
          - { what: { object: { controller: opponent, types: [creature] } } }
        effect:
          modal:
            min: 1
            max: 1
            modes:
              - { tap: { one: { target: 0 } } }
              - { untap: { one: { target: 1 } } }

- name: Test Tether
  cost: "{U}"
  types: Enchantment — Aura
  abilities:
    - keyword: { enchant: { object: { types: [creature], controller: you } } }

- name: Test Aura Recall
  cost: "{1}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          move:
            what: { all: { subtypes: [Aura], zone: graveyard, owner: you } }
            to: battlefield
"#;

/// The E4h pool with [`CARDS`], built once.
fn pool() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| e4h_with(made_up(CARDS, "permanent_tests.rs")))
        .clone()
}

/// `players` players with 20 Test Murders each (no land in a hand or a
/// library), at P1's first priority in turn 1's precombat main phase.
fn game(players: usize) -> Game {
    main_phase_in(pool(), players, vec![MURDER; 20])
}

/// Puts the card `name` into `owner`'s `zone`.
fn give(g: &mut Game, name: &str, owner: PlayerId, zone: ZoneId) -> ObjectId {
    let card = named(g, name);
    put(g, card, owner, zone)
}

/// The top card of `p`'s library.
fn top_of_library(g: &Game, p: PlayerId) -> ObjectId {
    g.state()
        .zone(ZoneId::Library(p))
        .last()
        .copied()
        .unwrap_or_else(|| panic!("{p}'s library is empty"))
}

fn lands_played(g: &Game, p: PlayerId) -> u32 {
    g.state().player(p).map_or(0, PlayerState::lands_played)
}

fn controller(g: &Game, id: ObjectId) -> Option<PlayerId> {
    g.state().object(id).map(GameObject::controller)
}

/// The pending decision's kind; panics if the game is over.
fn kind(g: &Game) -> &DecisionKind {
    &g.pending()
        .unwrap_or_else(|| panic!("the game is over"))
        .kind
}

/// The object `old` became by moving from `from` to `to` since event
/// `since`, if it did.
fn moved(g: &Game, since: usize, old: ObjectId, from: ZoneId, to: ZoneId) -> Option<ObjectId> {
    g.events()[since..].iter().find_map(|e| match *e {
        Event::ZoneChange {
            old: o,
            from: f,
            to: t,
            new,
            ..
        } if o == old && f == from && t == to => Some(new),
        _ => None,
    })
}

/// Where in the events since `since` the first one `is` matches.
fn position(g: &Game, since: usize, is: impl Fn(&Event) -> bool) -> Option<usize> {
    g.events()[since..].iter().position(is)
}

/// P1 activates Test Triton's ability with four Test Wastes and pays; then
/// everyone passes until it resolves or asks something.
fn activate_triton(g: &mut Game) {
    for _ in 0..4 {
        put(g, WASTES, P1, BF);
    }
    answer(g, ACTIVATE_TRITON);
    assert_eq!(asked(g).0, "PayMana");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    pass_until(g, |g| !asks("Priority")(g) || g.state().stack().is_empty());
}

/// Test Triton's scry asks about the one card on top of P1's library and
/// is answered "Stop": the card stays on top.
fn scry_keeps(g: &mut Game, triton: ObjectId, top: ObjectId, label: &str) {
    assert_eq!(
        kind(g),
        &DecisionKind::ChooseCard {
            source: triton,
            purpose: Purpose::PutOnBottom,
            cards: vec![None, Some(top)],
        }
    );
    assert_eq!(asked(g), ("ChooseCard", P1, "701.22a".to_owned()));
    assert_eq!(g.option_labels(), ["Stop", label]);
    answer(g, "Stop");
}

#[test] // CR 701.20a, CR 305.4, CR 110.5b; decided 8 of plan E4h, S7
fn triton_puts_a_land_from_the_top_tapped() {
    let mut g = game(2);
    let triton = permanent(&mut g, "Test Triton", P1, false);
    stack_library(&mut g, P1, &["Test Island"]);
    let island = top_of_library(&g, P1);
    activate_triton(&mut g);
    let since = g.events().len();
    let played = lands_played(&g, P1);
    scry_keeps(&mut g, triton, island, "Put on bottom Test Island");
    // The top card is revealed, then put onto the battlefield tapped: no
    // land is played (CR 305.4) and nothing taps it (it enters tapped).
    let revealed = position(
        &g,
        since,
        |e| matches!(e, Event::Revealed { player: P1, objects } if objects.as_slice() == [island]),
    );
    let entered = position(
        &g,
        since,
        |e| matches!(e, Event::ZoneChange { old, to: ZoneId::Battlefield, .. } if *old == island),
    );
    assert!(
        revealed.is_some() && revealed < entered,
        "{:?}",
        &g.events()[since..]
    );
    let new = moved(&g, since, island, ZoneId::Library(P1), BF)
        .unwrap_or_else(|| panic!("the land did not enter"));
    assert!(tapped(&g, new));
    assert!(!g.events()[since..].iter().any(|e| matches!(
        e,
        Event::Tapped { .. } | Event::LandPlayed { .. } | Event::Drew { .. }
    )));
    assert_eq!(lands_played(&g, P1), played);
    assert!(g.state().stack().is_empty());
    assert_eq!(
        g.pending().map(|d| (d.kind.tag(), d.player)),
        Some(("Priority", P1))
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 701.20a, CR 121.1; decided 8 of plan E4h, S7
fn triton_draws_a_nonland() {
    let mut g = game(2);
    let triton = permanent(&mut g, "Test Triton", P1, false);
    let murder = top_of_library(&g, P1);
    let hand = g.state().zone(ZoneId::Hand(P1)).len();
    activate_triton(&mut g);
    let since = g.events().len();
    scry_keeps(&mut g, triton, murder, "Put on bottom Test Murder");
    let revealed = position(
        &g,
        since,
        |e| matches!(e, Event::Revealed { player: P1, objects } if objects.as_slice() == [murder]),
    );
    let drew = position(&g, since, |e| matches!(e, Event::Drew { player: P1, .. }));
    assert!(
        revealed.is_some() && revealed < drew,
        "{:?}",
        &g.events()[since..]
    );
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), hand + 1);
    assert!(moved(&g, since, murder, ZoneId::Library(P1), BF).is_none());
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 701.22b, CR 121.4, CR 704.5b; decided 8 of plan E4h
fn triton_with_an_empty_library_reveals_nothing_and_draws() {
    let mut g = game(2);
    permanent(&mut g, "Test Triton", P1, false);
    for id in g.state().zone(ZoneId::Library(P1)).to_vec() {
        g.move_object(MoveRequest::new(id, ZoneId::Graveyard(P1)));
    }
    g.ask_again();
    let since = g.events().len();
    activate_triton(&mut g);
    // Nothing to scry or reveal; the draw from an empty library loses the
    // game at the next state-based actions (CR 704.5b).
    assert!(!g.events()[since..].iter().any(|e| matches!(
        e,
        Event::Scried { .. } | Event::Revealed { .. } | Event::Drew { .. }
    )));
    assert!(g.events()[since..].contains(&Event::PlayerLost {
        player: P1,
        reason: LossReason::DrewFromEmptyLibrary,
    }));
    assert_eq!(
        g.result(),
        Some(&GameResult::Win {
            winner: P2,
            turn: 1
        })
    );
}

/// P1's Test Triton with Test Shock Grave on top of P1's library, asked
/// about the Grave's own "instead" as Triton's ability puts it onto the
/// battlefield tapped.
fn triton_finds_a_shock() -> (Game, ObjectId) {
    let mut g = game(2);
    let triton = permanent(&mut g, "Test Triton", P1, false);
    stack_library(&mut g, P1, &["Test Shock Grave"]);
    let grave = top_of_library(&g, P1);
    activate_triton(&mut g);
    scry_keeps(&mut g, triton, grave, "Put on bottom Test Shock Grave");
    // CR 614.12, CR 608.2d: the Grave's replacement asks once Triton's
    // effect is done, with the ability still on the stack.
    assert_eq!(
        kind(&g),
        &DecisionKind::Optional {
            source: grave,
            kind: OptionalKind::IfDoes,
        }
    );
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    assert_eq!(g.state().zone_of(grave), Some(ZoneId::Library(P1)));
    assert_eq!(g.state().stack().len(), 1);
    (g, grave)
}

/// The one Test Shock Grave on the battlefield, which must be tapped.
fn shock_entered_tapped(g: &Game) {
    let graves: Vec<bool> = g
        .state()
        .zone(BF)
        .iter()
        .filter_map(|&id| g.state().object(id))
        .filter(|o| g.pool().card_name(o.card()) == "Test Shock Grave")
        .map(GameObject::tapped)
        .collect();
    assert_eq!(graves, [true]);
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 614.12, CR 616.1f, CR 119.4; decided 8 of plan E4h, KD-30
fn triton_keeps_a_shock_grave_tapped_when_life_is_paid() {
    // Paid: 2 life, and the Grave still enters tapped, as Triton's move
    // says (mettle-core; the old engine untaps it, KD-30).
    let (mut g, _) = triton_finds_a_shock();
    answer(&mut g, "Yes");
    assert_eq!(life(&g, P1), 18);
    shock_entered_tapped(&g);
    // Not paid: tapped, and no life lost.
    let (mut g, _) = triton_finds_a_shock();
    answer(&mut g, "No");
    assert_eq!(life(&g, P1), 20);
    shock_entered_tapped(&g);
}

#[test] // CR 903.9b, CR 121.1; decided 8 of plan E4h
fn triton_drawing_a_commander_asks_first() {
    let mut g = commander_main_in(pool(), &[&["Test Commander"], &[]]);
    let triton = permanent(&mut g, "Test Triton", P1, false);
    move_unchecked(&mut g, P1, ZoneId::Library(P1));
    g.ask_again();
    let commander = commander_of(&g, P1);
    assert_eq!(top_of_library(&g, P1), commander);
    activate_triton(&mut g);
    scry_keeps(&mut g, triton, commander, "Put on bottom Test Commander");
    // A creature: drawn, and its owner is asked before it goes to the hand.
    assert_eq!(
        kind(&g),
        &DecisionKind::CommanderZone {
            commander,
            to: ZoneId::Hand(P1),
        }
    );
    assert_eq!(asked(&g), ("CommanderZone", P1, "903.9b".to_owned()));
}

/// P1 casts Test Pester with a Test Island and two Test Wastes, targets
/// P2's Test Rock (tapped if `rock_tapped`) with its enters trigger, and
/// says yes to "you may"; the trigger then asks to tap or untap.
fn pester_asks(rock_tapped: bool) -> (Game, ObjectId) {
    let mut g = game(2);
    let rock = give(&mut g, "Test Rock", P2, BF);
    if rock_tapped {
        g.state_mut().set_tapped(rock, true);
    }
    give(&mut g, "Test Pester", P1, ZoneId::Hand(P1));
    for land in [ISLAND, WASTES, WASTES] {
        put(&mut g, land, P1, BF);
    }
    cast(&mut g, "Test Pester", &[]);
    pass_until_resolved(&mut g);
    // CR 603.3d: the target is chosen as the trigger goes on the stack.
    assert_eq!(asked(&g), ("ChooseTarget", P1, "601.2c".to_owned()));
    answer(&mut g, "Target Test Rock (P2)");
    pass_until(&mut g, asks("Optional"));
    answer(&mut g, "Yes");
    assert_eq!(
        kind(&g),
        &DecisionKind::Optional {
            source: rock,
            kind: OptionalKind::TapOrUntap,
        }
    );
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    assert_eq!(g.option_labels(), ["Tap", "Untap"]);
    (g, rock)
}

#[test] // CR 701.26a, CR 608.2d; decided 9 of plan E4h, S8
fn pester_taps_or_untaps_its_target() {
    // Tap an untapped one.
    let (mut g, rock) = pester_asks(false);
    let since = g.events().len();
    answer(&mut g, "Tap");
    assert!(tapped(&g, rock));
    assert!(g.events()[since..].contains(&Event::Tapped { object: rock }));
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    // Both are offered for a tapped one; tapping it again does nothing.
    let (mut g, rock) = pester_asks(true);
    let since = g.events().len();
    answer(&mut g, "Tap");
    assert!(tapped(&g, rock));
    assert!(
        !g.events()[since..]
            .iter()
            .any(|e| matches!(e, Event::Tapped { .. } | Event::Untapped { .. }))
    );
    // Untapping it untaps it.
    let (mut g, rock) = pester_asks(true);
    let since = g.events().len();
    answer(&mut g, "Untap");
    assert!(!tapped(&g, rock));
    assert!(g.events()[since..].contains(&Event::Untapped { object: rock }));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// P1 casts Test Exarch with a Test Island and two Test Wastes, P2 with
/// a Test Rock if `p2_rock`; everyone passes until it resolves and its
/// enters trigger asks something.
fn exarch_enters(p2_rock: bool) -> (Game, ObjectId, Option<ObjectId>) {
    let mut g = game(2);
    let rock = p2_rock.then(|| give(&mut g, "Test Rock", P2, BF));
    give(&mut g, "Test Exarch", P1, ZoneId::Hand(P1));
    for land in [ISLAND, WASTES, WASTES] {
        put(&mut g, land, P1, BF);
    }
    cast(&mut g, "Test Exarch", &[]);
    pass_until_resolved(&mut g);
    let exarch = g
        .state()
        .zone(BF)
        .iter()
        .copied()
        .find(|&id| controller(&g, id) == Some(P1) && named_is(&g, id, "Test Exarch"))
        .unwrap_or_else(|| panic!("no Test Exarch"));
    (g, exarch, rock)
}

fn named_is(g: &Game, id: ObjectId, name: &str) -> bool {
    g.state()
        .object(id)
        .is_some_and(|o| g.pool().card_name(o.card()) == name)
}

#[test] // CR 700.2b, CR 603.3c, CR 601.2c; decided 10 of plan E4h, S8
fn exarch_asks_the_mode_then_its_target() {
    let (mut g, exarch, rock) = exarch_enters(true);
    let rock = rock.unwrap_or_else(|| panic!("no rock"));
    // The mode is chosen as the trigger goes on the stack (CR 700.2b).
    assert_eq!(
        kind(&g),
        &DecisionKind::ChooseMode {
            spell: exarch,
            modes: vec![Some(0), Some(1)],
        }
    );
    assert_eq!(asked(&g), ("ChooseMode", P1, "700.2b".to_owned()));
    assert_eq!(g.option_labels(), ["Mode 1", "Mode 2"]);
    answer(&mut g, "Mode 2");
    // Only the chosen mode's target is asked: an opponent's permanent.
    assert_eq!(
        kind(&g),
        &DecisionKind::ChooseTarget {
            spell: exarch,
            slot: 1,
            targets: vec![Some(Target::Object(rock))],
        }
    );
    answer(&mut g, "Target Test Rock (P2)");
    let since = g.events().len();
    pass_until_resolved(&mut g);
    assert!(tapped(&g, rock));
    assert!(g.events()[since..].contains(&Event::Tapped { object: rock }));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 700.2b, CR 603.3c; decided 10 of plan E4h
fn exarch_offers_only_modes_with_a_target() {
    // P2 has no permanent: only the first mode can be chosen, and it is
    // still asked (CR 700.2b).
    let (mut g, exarch, _) = exarch_enters(false);
    assert_eq!(
        kind(&g),
        &DecisionKind::ChooseMode {
            spell: exarch,
            modes: vec![Some(0)],
        }
    );
    answer(&mut g, "Mode 1");
    // Slot 0: a permanent P1 controls, Test Exarch among them.
    let DecisionKind::ChooseTarget { slot, targets, .. } = kind(&g) else {
        panic!("{:?}", g.pending());
    };
    assert_eq!(*slot, 0);
    assert!(targets.contains(&Some(Target::Object(exarch))));
    assert!(!targets.contains(&None));
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 700.2b, CR 603.3c; decided 10 of plan E4h
fn a_modal_trigger_with_no_legal_mode_is_removed() {
    let mut g = game(2);
    give(&mut g, "Test Double Hex", P1, ZoneId::Hand(P1));
    put(&mut g, ISLAND, P1, BF);
    cast(&mut g, "Test Double Hex", &[]);
    let since = g.events().len();
    pass_until_resolved(&mut g);
    assert!(
        g.events()[since..]
            .iter()
            .any(|e| matches!(e, Event::TriggerRemoved { .. })),
        "{:?}",
        &g.events()[since..]
    );
    assert!(g.state().stack().is_empty());
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(asked(&g).1, P1);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// P1 casts Test Petal (a noncreature spell, {0}): Test Kitten's trigger
/// asks for its target.
fn cast_petal(g: &mut Game) {
    give(g, "Test Petal", P1, ZoneId::Hand(P1));
    answer(g, "Cast Test Petal");
    assert_eq!(asked(g), ("ChooseTarget", P1, "601.2c".to_owned()));
}

/// Everyone passes until Test Kitten's trigger has resolved: Test Petal
/// is left on the stack.
fn resolve_kitten(g: &mut Game) {
    pass_until(g, |g| !asks("Priority")(g) || g.state().stack().len() <= 1);
}

#[test] // CR 603.2, CR 400.7, CR 601.2c; decided 11 of plan E4h, S9
fn kitten_flickers_up_to_one_permanent() {
    let mut g = game(2);
    let kitten = permanent(&mut g, "Test Kitten", P1, false);
    let rock = give(&mut g, "Test Rock", P1, BF);
    g.state_mut().set_tapped(rock, true);
    put(&mut g, WASTES, P1, BF);
    cast_petal(&mut g);
    // Up to one target nonland permanent P1 controls, none first.
    assert_eq!(
        kind(&g),
        &DecisionKind::ChooseTarget {
            spell: kitten,
            slot: 0,
            targets: vec![
                None,
                Some(Target::Object(kitten)),
                Some(Target::Object(rock))
            ],
        }
    );
    assert_eq!(
        g.option_labels(),
        [
            "No more targets",
            "Target Test Kitten (P1)",
            "Target Test Rock (P1)"
        ]
    );
    answer(&mut g, "Target Test Rock (P1)");
    let since = g.events().len();
    resolve_kitten(&mut g);
    // Exiled, then back as a new object, untapped (CR 400.7).
    let exiled = moved(&g, since, rock, BF, ZoneId::Exile).unwrap_or_else(|| panic!("not exiled"));
    let back =
        moved(&g, since, exiled, ZoneId::Exile, BF).unwrap_or_else(|| panic!("not returned"));
    assert!(!tapped(&g, back));
    assert_eq!(controller(&g, back), Some(P1));
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

    // No target: nothing moves.
    let mut g = game(2);
    permanent(&mut g, "Test Kitten", P1, false);
    give(&mut g, "Test Rock", P1, BF);
    cast_petal(&mut g);
    answer(&mut g, "No more targets");
    let since = g.events().len();
    resolve_kitten(&mut g);
    assert!(
        !g.events()[since..]
            .iter()
            .any(|e| matches!(e, Event::ZoneChange { .. }))
    );
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);

    // A creature spell doesn't trigger it.
    let mut g = game(2);
    permanent(&mut g, "Test Kitten", P1, false);
    give(&mut g, "Test Flash Bear", P1, ZoneId::Hand(P1));
    put(&mut g, FOREST, P1, BF);
    put(&mut g, WASTES, P1, BF);
    let since = g.events().len();
    cast(&mut g, "Test Flash Bear", &[]);
    assert!(
        !g.events()[since..]
            .iter()
            .any(|e| matches!(e, Event::Triggered { .. }))
    );
    assert_eq!(asked(&g).0, "Priority");
}

#[test] // CR 400.7, CR 110.2; decided 11 of plan E4h, S9
fn kitten_returns_a_permanent_to_its_owner() {
    let mut g = game(2);
    permanent(&mut g, "Test Kitten", P1, false);
    // P1 gains control of P2's Test Rock with Test Usurper (a creature
    // spell: the Kitten doesn't trigger).
    let rock = give(&mut g, "Test Rock", P2, BF);
    give(&mut g, "Test Usurper", P1, ZoneId::Hand(P1));
    for land in [MOUNTAIN, WASTES, WASTES, WASTES, WASTES] {
        put(&mut g, land, P1, BF);
    }
    cast(&mut g, "Test Usurper", &[]);
    pass_until_resolved(&mut g);
    answer(&mut g, "Target Test Rock (P2)");
    pass_until_resolved(&mut g);
    assert_eq!(controller(&g, rock), Some(P1));
    cast_petal(&mut g);
    answer(&mut g, "Target Test Rock (P1)");
    let since = g.events().len();
    resolve_kitten(&mut g);
    let exiled = moved(&g, since, rock, BF, ZoneId::Exile).unwrap_or_else(|| panic!("not exiled"));
    let back =
        moved(&g, since, exiled, ZoneId::Exile, BF).unwrap_or_else(|| panic!("not returned"));
    assert_eq!(controller(&g, back), Some(P2));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 111.8, CR 704.5d; decided 11 of plan E4h, S9
fn kitten_cannot_return_a_token() {
    let mut g = game(2);
    permanent(&mut g, "Test Kitten", P1, false);
    give(&mut g, "Test Treasure Maker", P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, BF);
    put(&mut g, WASTES, P1, BF);
    cast(&mut g, "Test Treasure Maker", &[]);
    // The Kitten triggers on the sorcery too: no target this time.
    answer(&mut g, "No more targets");
    pass_until_resolved(&mut g);
    let treasures = |g: &Game| {
        zone_names(g, BF)
            .iter()
            .filter(|n| n.as_str() == "Treasure")
            .count()
    };
    assert_eq!(treasures(&g), 2);
    cast_petal(&mut g);
    answer(&mut g, "Target Treasure (P1)");
    let since = g.events().len();
    resolve_kitten(&mut g);
    // Exiled, not returned (CR 111.8), and gone at the state-based
    // actions (CR 704.5d).
    assert!(g.events()[since..].iter().any(|e| matches!(
        e,
        Event::ZoneChange {
            from: ZoneId::Battlefield,
            to: ZoneId::Exile,
            ..
        }
    )));
    assert!(!g.events()[since..].iter().any(|e| matches!(
        e,
        Event::ZoneChange {
            from: ZoneId::Exile,
            ..
        }
    )));
    assert_eq!(treasures(&g), 1);
    assert!(g.state().zone(ZoneId::Exile).is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// P1's Test Kitten flickers P1's Test Diamond with `lands` in P1's hand
/// (which holds Test Murders otherwise); returns the game once the
/// Diamond's own "instead" asks or Kitten's trigger has resolved.
fn kitten_flickers_diamond(lands: &[DefId]) -> (Game, usize) {
    let mut g = game(2);
    permanent(&mut g, "Test Kitten", P1, false);
    give(&mut g, "Test Diamond", P1, BF);
    for &land in lands {
        put(&mut g, land, P1, ZoneId::Hand(P1));
    }
    cast_petal(&mut g);
    answer(&mut g, "Target Test Diamond (P1)");
    let since = g.events().len();
    resolve_kitten(&mut g);
    (g, since)
}

/// The Diamond's question: asked after Kitten's effect, with the Diamond
/// in exile and Kitten's trigger still on the stack (CR 614.12).
fn diamond_asks(g: &Game, since: usize) {
    assert!(matches!(
        kind(g),
        DecisionKind::Optional {
            kind: OptionalKind::IfDoes,
            ..
        }
    ));
    assert_eq!(asked(g), ("Optional", P1, "608.2d".to_owned()));
    assert_eq!(zone_names(g, ZoneId::Exile), ["Test Diamond"]);
    assert_eq!(g.state().stack().len(), 2);
    assert!(
        g.events()[since..]
            .iter()
            .any(|e| matches!(e, Event::Replaced { .. }))
    );
}

fn diamond_on_battlefield(g: &Game) -> bool {
    zone_names(g, BF).iter().any(|n| n == "Test Diamond")
}

#[test] // CR 614.1c, CR 614.12, CR 608.2d; decided 11 of plan E4h, S9
fn kitten_flickering_a_diamond_runs_its_instead_after_the_effect() {
    // One land: discarded unasked, and the Diamond enters.
    let (mut g, since) = kitten_flickers_diamond(&[FOREST]);
    diamond_asks(&g, since);
    answer(&mut g, "Yes");
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Forest"]);
    assert!(diamond_on_battlefield(&g));
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    // Two lands: the one to discard is asked (CR 701.9a).
    let (mut g, since) = kitten_flickers_diamond(&[FOREST, ISLAND]);
    diamond_asks(&g, since);
    answer(&mut g, "Yes");
    assert_eq!(asked(&g), ("ChooseCard", P1, "701.9a".to_owned()));
    answer(&mut g, "Discard Test Island");
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Island"]);
    assert!(diamond_on_battlefield(&g));
    // Declined: to the graveyard.
    let (mut g, since) = kitten_flickers_diamond(&[FOREST]);
    diamond_asks(&g, since);
    answer(&mut g, "No");
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Diamond"]);
    assert!(!diamond_on_battlefield(&g));
    // No land: nobody is asked, to the graveyard.
    let (g, _) = kitten_flickers_diamond(&[]);
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Diamond"]);
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 903.9a, CR 400.7; decided 11 of plan E4h, S9
fn a_flickered_commander_returns_without_an_offer() {
    let mut g = commander_main_in(pool(), &[&["Test Commander"], &[]]);
    permanent(&mut g, "Test Kitten", P1, false);
    let commander = g
        .move_object(MoveRequest::new(commander_of(&g, P1), BF).controller(P1))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    g.ask_again();
    cast_petal(&mut g);
    answer(&mut g, "Target Test Commander (P1)");
    let since = g.events().len();
    resolve_kitten(&mut g);
    // Back on the battlefield before state-based actions look: nothing to
    // offer (CR 903.9a).
    let exiled =
        moved(&g, since, commander, BF, ZoneId::Exile).unwrap_or_else(|| panic!("not exiled"));
    let back =
        moved(&g, since, exiled, ZoneId::Exile, BF).unwrap_or_else(|| panic!("not returned"));
    assert_eq!(commander_of(&g, P1), back);
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// P1's Test Kitten, P1's Test Blessing cast on it (the Kitten's trigger on
/// the Blessing takes no target), and, if `bear`, P2's Test Flash Bear; then
/// P1 casts Test Petal and the Kitten's trigger targets the Blessing.
fn kitten_targets_blessing(bear: bool) -> (Game, ObjectId, Option<ObjectId>, ObjectId) {
    let mut g = game(2);
    let kitten = permanent(&mut g, "Test Kitten", P1, false);
    let bear = bear.then(|| permanent(&mut g, "Test Flash Bear", P2, false));
    give(&mut g, "Test Blessing", P1, ZoneId::Hand(P1));
    put(&mut g, PLAINS, P1, BF);
    cast(&mut g, "Test Blessing", &["Target Test Kitten (P1)"]);
    answer(&mut g, "No more targets");
    pass_until_resolved(&mut g);
    let blessing = attached_to(&g, kitten).unwrap_or_else(|| panic!("no Blessing on the Kitten"));
    cast_petal(&mut g);
    answer(&mut g, "Target Test Blessing (P1)");
    (g, kitten, bear, blessing)
}

/// The Aura attached to `host`, if one is.
fn attached_to(g: &Game, host: ObjectId) -> Option<ObjectId> {
    g.state()
        .zone(BF)
        .iter()
        .copied()
        .find(|&id| g.state().object(id).and_then(GameObject::attached_to) == Some(host))
}

#[test] // CR 303.4f, CR 400.7; ruling R-5a
fn a_flickered_aura_with_one_host_returns_attached_unasked() {
    let (mut g, kitten, _, blessing) = kitten_targets_blessing(false);
    let since = g.events().len();
    resolve_kitten(&mut g);
    let exiled =
        moved(&g, since, blessing, BF, ZoneId::Exile).unwrap_or_else(|| panic!("not exiled"));
    let back =
        moved(&g, since, exiled, ZoneId::Exile, BF).unwrap_or_else(|| panic!("not returned"));
    assert_eq!(attached_to(&g, kitten), Some(back));
    assert!(g.events()[since..].contains(&Event::Attached {
        object: back,
        to: kitten
    }));
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 303.4f, CR 608.2d; ruling R-5a
fn a_flickered_aura_with_two_hosts_asks_which() {
    let (mut g, kitten, bear, blessing) = kitten_targets_blessing(true);
    let bear = bear.unwrap_or_else(|| panic!("no bear"));
    let since = g.events().len();
    resolve_kitten(&mut g);
    // Asked of the player it enters under, once it is in exile and before
    // it moves: every legal host, in battlefield order, and no "Stop".
    let exiled =
        moved(&g, since, blessing, BF, ZoneId::Exile).unwrap_or_else(|| panic!("not exiled"));
    assert_eq!(
        kind(&g),
        &DecisionKind::ChooseCard {
            source: exiled,
            purpose: Purpose::Enchant,
            cards: vec![Some(kitten), Some(bear)],
        }
    );
    assert_eq!(asked(&g), ("ChooseCard", P1, "303.4f".to_owned()));
    assert_eq!(
        g.option_labels(),
        ["Enchant Test Kitten (P1)", "Enchant Test Flash Bear (P2)"]
    );
    assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Blessing"]);
    assert_eq!(g.state().stack().len(), 2);
    answer(&mut g, "Enchant Test Flash Bear (P2)");
    let back =
        moved(&g, since, exiled, ZoneId::Exile, BF).unwrap_or_else(|| panic!("not returned"));
    assert_eq!(attached_to(&g, bear), Some(back));
    assert_eq!(attached_to(&g, kitten), None);
    assert_eq!(controller(&g, back), Some(P1));
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 303.4g, CR 110.2; ruling R-5a
fn a_flickered_aura_with_no_host_stays_in_exile() {
    // P2's Test Tether ("enchant creature you control") enchants P1's
    // Kitten under P1's control: set up by a move, as no card of the pool
    // makes it so. It returns under P2's control, and P2 controls no
    // creature.
    let mut g = game(2);
    let kitten = permanent(&mut g, "Test Kitten", P1, false);
    let in_hand = give(&mut g, "Test Tether", P2, ZoneId::Hand(P2));
    let tether = g
        .move_object(MoveRequest::new(in_hand, BF).controller(P1).host(kitten))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    g.ask_again();
    assert_eq!(attached_to(&g, kitten), Some(tether));
    cast_petal(&mut g);
    answer(&mut g, "Target Test Tether (P1)");
    let since = g.events().len();
    resolve_kitten(&mut g);
    let exiled =
        moved(&g, since, tether, BF, ZoneId::Exile).unwrap_or_else(|| panic!("not exiled"));
    assert_eq!(g.state().zone_of(exiled), Some(ZoneId::Exile));
    assert!(moved(&g, since, exiled, ZoneId::Exile, BF).is_none());
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Petal"]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 303.4f; ruling R-5a: the same choice when an effect moves a set
fn an_aura_returned_from_a_graveyard_asks_its_host() {
    // No card of the pool puts an Aura onto the battlefield but by
    // flickering it; Test Aura Recall (made up) moves a set.
    let mut g = game(2);
    let mine = permanent(&mut g, "Test Flash Bear", P1, false);
    let theirs = permanent(&mut g, "Test Flash Bear", P2, false);
    let blessing = give(&mut g, "Test Blessing", P1, ZoneId::Graveyard(P1));
    give(&mut g, "Test Aura Recall", P1, ZoneId::Hand(P1));
    put(&mut g, WASTES, P1, BF);
    cast(&mut g, "Test Aura Recall", &[]);
    pass_until_resolved(&mut g);
    assert_eq!(
        kind(&g),
        &DecisionKind::ChooseCard {
            source: blessing,
            purpose: Purpose::Enchant,
            cards: vec![Some(mine), Some(theirs)],
        }
    );
    assert_eq!(asked(&g), ("ChooseCard", P1, "303.4f".to_owned()));
    answer(&mut g, "Enchant Test Flash Bear (P2)");
    let back = attached_to(&g, theirs).unwrap_or_else(|| panic!("not attached"));
    assert_eq!(controller(&g, back), Some(P1));
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}
