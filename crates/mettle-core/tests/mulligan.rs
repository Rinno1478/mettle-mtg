//! The London mulligan and the multiplayer free mulligan (F3, CR 103.5),
//! then the actions from an opening hand (CR 103.6; plan E4g, Task 4).

mod common;

use common::*;
use mettle_core::{
    DecisionKind, DefId, Event, Game, GameLimits, GameObject, ObjectId, PendingDecision, PlayerId,
    PlayerSet, PlayerState, Purpose, Step, ZoneId,
};

/// Answers every decision with `f` until the game ends.
fn script(g: &mut Game, mut f: impl FnMut(&PendingDecision) -> u32) {
    while let Some(d) = g.pending() {
        let option = f(d);
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
}

fn pending(g: &Game) -> (&'static str, mettle_core::PlayerId) {
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    (d.kind.tag(), d.player)
}

#[test]
fn declarations_go_in_turn_order_from_the_starting_player() {
    let mut g = new_game(&setup(vec![mixed(40); 3], Some(P2), GameLimits::default()));
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    // CR 103.5
    assert_eq!(
        (d.kind.tag(), d.player, d.cr.to_string()),
        ("Mulligan", P2, "103.5".to_owned())
    );
    assert_eq!(labels(&g), vec!["Keep", "Mulligan"]);
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending(&g), ("Mulligan", P3));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending(&g), ("Mulligan", P1));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending(&g), ("Priority", P2));
}

#[test]
fn first_mulligan_is_free_in_multiplayer() {
    // CR 103.5c
    let mut g = new_game(&setup(vec![mixed(40); 4], Some(P1), GameLimits::default()));
    g.apply_option(1).unwrap_or_else(|e| panic!("{e}")); // P1 mulligans
    for _ in 0..3 {
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // P2, P3, P4 keep
    }
    // No BottomCard; round two is P1 alone.
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!(
        (d.kind.clone(), d.player),
        (DecisionKind::Mulligan { mulligans_taken: 1 }, P1)
    );
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), 7);
    assert!(g.events().contains(&Event::Mulligan {
        player: P1,
        count: 1
    }));
}

#[test]
fn two_player_mulligan_bottoms_one_card() {
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.player, d.cr.to_string()), (P1, "103.5".to_owned()));
    let DecisionKind::BottomCard { remaining, cards } = &d.kind else {
        panic!("{:?}", d.kind);
    };
    assert_eq!(
        (*remaining, cards.as_slice()),
        (1, g.state().zone(ZoneId::Hand(P1)))
    );
    let expected: Vec<String> = hand_names(&g, P1)
        .iter()
        .map(|n| format!("Bottom {n}"))
        .collect();
    assert_eq!(expected.len(), 7);
    assert_eq!(labels(&g), expected);
    let chosen_name = hand_names(&g, P1)[3].clone();
    g.apply_option(3).unwrap_or_else(|e| panic!("{e}"));
    let bottom = g.state().zone(ZoneId::Library(P1))[0];
    let o = g.state().object(bottom).unwrap_or_else(|| panic!("gone"));
    assert_eq!(g.pool().card_name(o.card()), chosen_name);
    let only_p1 = PlayerSet::empty().with(P1);
    assert_eq!(
        (o.knowledge().identity, o.knowledge().position),
        (only_p1, only_p1)
    );
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), 6);
}

#[test]
fn bottoms_come_after_every_declaration() {
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    let mut seen = Vec::new();
    for _ in 0..6 {
        seen.push(pending(&g));
        // The first four decisions: both mulligan, then both bottom the first card.
        let option = u32::from(seen.len() <= 2);
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        seen,
        vec![
            ("Mulligan", P1),
            ("Mulligan", P2),
            ("BottomCard", P1),
            ("BottomCard", P2),
            ("Mulligan", P1),
            ("Mulligan", P2),
        ]
    );
}

#[test]
fn mulligans_continue_until_the_hand_would_be_empty() {
    // CR 103.5, CR 103.5c
    for (seats, asked) in [(2usize, 7u32), (4, 8)] {
        let mut g = new_game(&setup(
            vec![mixed(40); seats],
            Some(P1),
            GameLimits {
                max_turns: Some(1),
                ..GameLimits::default()
            },
        ));
        let mut mulligans = 0;
        let mut bottoms = 0;
        script(&mut g, |d| match (&d.kind, d.player) {
            (DecisionKind::Mulligan { .. }, p) if p == P1 => {
                mulligans += 1;
                1
            }
            (DecisionKind::BottomCard { .. }, p) if p == P1 => {
                bottoms += 1;
                0
            }
            _ => 0,
        });
        assert_eq!((mulligans, bottoms), (asked, 28), "{seats} seats");
        assert_eq!(
            g.state().player(P1).map(PlayerState::mulligans),
            Some(asked)
        );
        // The starting player of a two-player game skips the first draw (CR 103.8a).
        let expected_hand = if seats == 2 { 0 } else { 1 };
        assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), expected_hand);
    }
}

// ---- actions from an opening hand (CR 103.6; plan E4g, decided 8) ---------

/// Test Caverns (plan E4g, decided 2), after the nine cards of `spells`.
const CAVERNS: DefId = DefId(9);

/// A game over `spells` and Test Caverns with `first` starting, whose decks
/// are the opening hands: every deck has `decks[0].len()` cards, the size of
/// a hand, so each opens with all of its cards (in no known order) and an
/// empty library.
fn caverns_game(decks: Vec<Vec<DefId>>, first: PlayerId) -> Game {
    let pool = spells_with(vec![mana_card("Test Caverns")]);
    let mut s = setup(decks, Some(first), GameLimits::default());
    s.rules.starting_hand_size = u32::try_from(s.decks[0].len()).unwrap_or(u32::MAX);
    Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"))
}

/// Answers the pending decision with `option`, once it has been checked to
/// be askable again (Q48).
fn answer(g: &mut Game, option: u32) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
}

/// Keeps every hand: option 0 while a mulligan is declared.
fn keep_all(g: &mut Game) {
    while g.pending().is_some_and(|d| d.kind.tag() == "Mulligan") {
        answer(g, 0);
    }
}

/// The pending decision's tag, player and rule.
fn asked(g: &Game) -> (&'static str, PlayerId, String) {
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    (d.kind.tag(), d.player, d.cr.to_string())
}

/// The pending `ChooseCard`'s source, purpose and cards.
fn card_choice(g: &Game) -> (ObjectId, Purpose, Vec<Option<ObjectId>>) {
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    let DecisionKind::ChooseCard {
        source,
        purpose,
        cards,
    } = &d.kind
    else {
        panic!("not a card choice: {:?}", d.kind);
    };
    (*source, *purpose, cards.clone())
}

/// The objects named `name` in `zone`, in its order.
fn named(g: &Game, zone: ZoneId, name: &str) -> Vec<ObjectId> {
    g.state()
        .zone(zone)
        .iter()
        .copied()
        .filter(|id| {
            g.state()
                .object(*id)
                .is_some_and(|o| g.pool().card_name(o.card()) == name)
        })
        .collect()
}

/// Whether the pending decision is `starting`'s priority in the first
/// turn's upkeep: the game's first priority (CR 117.3a).
fn at_first_priority(g: &Game, starting: PlayerId) -> bool {
    let turn = g.state().turn();
    g.pending()
        .is_some_and(|d| d.kind.tag() == "Priority" && d.player == starting)
        && (turn.number(), turn.step()) == (1, Step::Upkeep)
}

#[test] // CR 103.6, CR 103.6a, CR 608.2d
fn a_non_starting_player_may_begin_with_caverns() {
    let mut g = caverns_game(
        vec![vec![PLAINS; 4], vec![CAVERNS, PLAINS, ISLAND, SWAMP]],
        P1,
    );
    keep_all(&mut g);
    assert_eq!(asked(&g), ("ChooseCard", P2, "103.6".to_owned()));
    let caverns = named(&g, ZoneId::Hand(P2), "Test Caverns");
    let (source, purpose, cards) = card_choice(&g);
    assert_eq!(
        (vec![source], purpose, cards),
        (
            caverns.clone(),
            Purpose::BeginOnBattlefield,
            vec![None, Some(caverns[0])]
        )
    );
    assert_eq!(labels(&g), ["Stop", "Begin the game with Test Caverns"]);
    let before = g.events().len();
    answer(&mut g, 1);
    // On the battlefield, untapped, with a luck counter: not played.
    let [permanent] = g.state().zone(ZoneId::Battlefield) else {
        panic!("{:?}", g.state().zone(ZoneId::Battlefield));
    };
    let permanent = *permanent;
    let o = g
        .state()
        .object(permanent)
        .unwrap_or_else(|| panic!("gone"));
    assert_eq!(g.pool().card_name(o.card()), "Test Caverns");
    assert_eq!((o.controller(), o.tapped()), (P2, false));
    let counters: Vec<(&str, u32)> = o.counters().iter().map(|(k, n)| (k.name(), *n)).collect();
    assert_eq!(counters, [("luck", 1)]);
    // The counter is put on after the move (decided 8).
    let events = &g.events()[before..];
    let moved = events.iter().position(|e| {
        matches!(e, Event::ZoneChange { to: ZoneId::Battlefield, new, .. } if *new == permanent)
    });
    let counted = events.iter().position(
        |e| matches!(e, Event::CountersPut { object, amount: 1, .. } if *object == permanent),
    );
    assert!(moved.is_some() && moved < counted, "{events:?}");
    assert!(
        !g.events()
            .iter()
            .any(|e| matches!(e, Event::LandPlayed { .. }))
    );
    assert_eq!(g.state().player(P2).map(PlayerState::lands_played), Some(0));
    // Then a card of the hand is exiled; the player must choose one.
    assert_eq!(asked(&g), ("ChooseCard", P2, "608.2d".to_owned()));
    let (source, purpose, cards) = card_choice(&g);
    assert_eq!((source, purpose), (permanent, Purpose::Exile));
    let hand: Vec<Option<ObjectId>> = g
        .state()
        .zone(ZoneId::Hand(P2))
        .iter()
        .copied()
        .map(Some)
        .collect();
    assert_eq!(cards, hand);
    let expected: Vec<String> = hand_names(&g, P2)
        .iter()
        .map(|n| format!("Exile {n}"))
        .collect();
    assert_eq!(labels(&g), expected);
    let exiled = hand_names(&g, P2)[1].clone();
    answer(&mut g, 1);
    let exile: Vec<String> = g
        .state()
        .zone(ZoneId::Exile)
        .iter()
        .filter_map(|id| g.state().object(*id))
        .map(|o| g.pool().card_name(o.card()).to_owned())
        .collect();
    assert_eq!(exile, [exiled]);
    assert_eq!(g.state().zone(ZoneId::Hand(P2)).len(), 2);
    // P2 has nothing more to begin with: the first turn begins.
    assert!(at_first_priority(&g, P1), "{:?}", g.pending());
    assert!(g.check_invariants().is_ok());
}

#[test] // CR 103.6: "and you're not the starting player"
fn the_starting_player_cant_use_caverns() {
    let mut g = caverns_game(
        vec![vec![CAVERNS, PLAINS, PLAINS, PLAINS], vec![PLAINS; 4]],
        P1,
    );
    keep_all(&mut g);
    assert!(at_first_priority(&g, P1), "{:?}", g.pending());
    assert_eq!(named(&g, ZoneId::Hand(P1), "Test Caverns").len(), 1);
    // The same hand, with P2 starting: P1 is asked.
    let mut g = caverns_game(
        vec![vec![CAVERNS, PLAINS, PLAINS, PLAINS], vec![PLAINS; 4]],
        P2,
    );
    keep_all(&mut g);
    assert_eq!(asked(&g), ("ChooseCard", P1, "103.6".to_owned()));
    answer(&mut g, 0);
    assert!(at_first_priority(&g, P2), "{:?}", g.pending());
    assert!(g.check_invariants().is_ok());
}

#[test] // CR 103.6: any such actions, in any order
fn two_caverns_are_offered_one_after_another() {
    let mut g = caverns_game(
        vec![vec![PLAINS; 4], vec![CAVERNS, CAVERNS, PLAINS, ISLAND]],
        P1,
    );
    keep_all(&mut g);
    let both = named(&g, ZoneId::Hand(P2), "Test Caverns");
    assert_eq!(both.len(), 2);
    let (_, _, cards) = card_choice(&g);
    assert_eq!(cards, [None, Some(both[0]), Some(both[1])]);
    answer(&mut g, 1);
    // Exile a card that is not the other Test Caverns.
    let plains = hand_names(&g, P2)
        .iter()
        .position(|n| n == "Test Plains")
        .unwrap_or_else(|| panic!("no Test Plains in hand"));
    answer(&mut g, u32::try_from(plains).unwrap_or(u32::MAX));
    // Asked again, with the one left.
    assert_eq!(asked(&g), ("ChooseCard", P2, "103.6".to_owned()));
    let (source, purpose, cards) = card_choice(&g);
    assert_eq!(
        (source, purpose, cards),
        (
            both[1],
            Purpose::BeginOnBattlefield,
            vec![None, Some(both[1])]
        )
    );
    assert_eq!(labels(&g), ["Stop", "Begin the game with Test Caverns"]);
    answer(&mut g, 0);
    assert!(at_first_priority(&g, P1), "{:?}", g.pending());
    assert_eq!(named(&g, ZoneId::Battlefield, "Test Caverns").len(), 1);
    assert_eq!(named(&g, ZoneId::Hand(P2), "Test Caverns"), [both[1]]);
    assert!(g.check_invariants().is_ok());
}

#[test] // CR 103.5, CR 103.6
fn pregame_runs_after_all_mulligans_in_turn_order() {
    // P2 starts; P1, P2 and P3 hold Test Caverns.
    let decks = || {
        vec![
            vec![CAVERNS, PLAINS, PLAINS, PLAINS],
            vec![CAVERNS, ISLAND, ISLAND, ISLAND],
            vec![CAVERNS, SWAMP, SWAMP, SWAMP],
        ]
    };
    let seen = |g: &Game| {
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        (d.kind.tag(), d.player)
    };
    // Everyone keeps: P3, then P1, are asked; the starting player P2 is not.
    let mut g = caverns_game(decks(), P2);
    let mut order = Vec::new();
    while !at_first_priority(&g, P2) {
        order.push(seen(&g));
        answer(&mut g, 0);
    }
    assert_eq!(
        order,
        [
            ("Mulligan", P2),
            ("Mulligan", P3),
            ("Mulligan", P1),
            ("ChooseCard", P3),
            ("ChooseCard", P1),
        ]
    );
    // P1 mulligans twice and puts Test Caverns on the bottom: P1 is not
    // asked, and only after P1's last mulligan is P3.
    let mut g = caverns_game(decks(), P2);
    let mut order = Vec::new();
    let mut p1_mulligans = 0;
    while !at_first_priority(&g, P2) {
        order.push(seen(&g));
        let option = match seen(&g) {
            ("Mulligan", p) if p == P1 && p1_mulligans < 2 => {
                p1_mulligans += 1;
                1
            }
            ("BottomCard", _) => {
                let i = labels(&g)
                    .iter()
                    .position(|l| l == "Bottom Test Caverns")
                    .unwrap_or_else(|| panic!("{:?}", labels(&g)));
                u32::try_from(i).unwrap_or(u32::MAX)
            }
            _ => 0,
        };
        answer(&mut g, option);
    }
    assert_eq!(
        order,
        [
            ("Mulligan", P2),
            ("Mulligan", P3),
            ("Mulligan", P1),
            ("Mulligan", P1),
            ("BottomCard", P1),
            ("Mulligan", P1),
            ("ChooseCard", P3),
        ]
    );
    let library = g.state().zone(ZoneId::Library(P1));
    let bottom = library.first().and_then(|id| g.state().object(*id));
    assert_eq!(bottom.map(GameObject::card), Some(CAVERNS));
    assert!(g.check_invariants().is_ok());
}

#[test] // CR 608.2d: no choice when one card or none is left
fn caverns_exiles_without_asking_when_one_card_is_left() {
    // Test Caverns and one more card: that card is exiled.
    let mut g = caverns_game(vec![vec![PLAINS; 2], vec![CAVERNS, ISLAND]], P1);
    keep_all(&mut g);
    assert_eq!(asked(&g), ("ChooseCard", P2, "103.6".to_owned()));
    answer(&mut g, 1);
    assert!(at_first_priority(&g, P1), "{:?}", g.pending());
    assert!(g.state().zone(ZoneId::Hand(P2)).is_empty());
    assert_eq!(named(&g, ZoneId::Exile, "Test Island").len(), 1);
    assert!(g.check_invariants().is_ok());
    // Test Caverns alone: nothing is exiled.
    let mut g = caverns_game(vec![vec![PLAINS], vec![CAVERNS]], P1);
    keep_all(&mut g);
    answer(&mut g, 1);
    assert!(at_first_priority(&g, P1), "{:?}", g.pending());
    assert_eq!(named(&g, ZoneId::Battlefield, "Test Caverns").len(), 1);
    assert!(g.state().zone(ZoneId::Exile).is_empty());
    assert!(g.check_invariants().is_ok());
}

#[test] // CR 103.6a, CR 106.7, CR 305.1
fn caverns_mana_depends_on_its_luck_counter() {
    let mut g = caverns_game(
        vec![
            vec![CAVERNS, PLAINS, PLAINS, PLAINS],
            vec![CAVERNS, ISLAND, ISLAND, ISLAND],
        ],
        P1,
    );
    keep_all(&mut g);
    answer(&mut g, 1); // P2 begins with Test Caverns
    answer(&mut g, 0); // and exiles a Test Island
    assert!(at_first_priority(&g, P1), "{:?}", g.pending());
    answer(&mut g, 0); // P1 passes; P2 has priority in P1's upkeep
    assert_eq!(asked(&g), ("Priority", P2, "117.1".to_owned()));
    assert_eq!(labels(&g), ["Pass", "Tap Test Caverns for mana"]);
    // P1 plays a Test Caverns in their first main phase: no luck counter.
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose_label(&mut g, "Play Test Caverns");
    assert_eq!(asked(&g), ("Priority", P1, "117.1".to_owned()));
    assert!(
        labels(&g).iter().any(|l| l == "Tap Test Caverns for {C}"),
        "{:?}",
        labels(&g)
    );
    assert!(g.check_invariants().is_ok());
}
