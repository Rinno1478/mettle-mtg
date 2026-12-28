//! Attack triggers (CR 508.3a), tokens put onto the battlefield attacking
//! (CR 508.4), the in-combat condition (CR 506.1), the attacking filter
//! and additional combat phases (CR 500.8): decided 3 to 5 of plan E4h,
//! S1 to S3. Test Blossom has Najeela, the Blade-Blossom's abilities; the
//! other cards are made up here. Every decision answered is checked to be
//! asked the same again (Q55).

use std::sync::{Arc, OnceLock};

use mettle_cards::defs::parse_synthetic;
use mettle_types::{Color, Colors};

use crate::card::{CardInput, CardPool, Keywords};
use crate::decision::{DecisionKind, OptionalKind};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{Attacker, GameObject, Step, ZoneId};
use crate::testing::{
    FOREST, ISLAND, MOUNTAIN, PLAINS, SWAMP, WASTES, answer, asked, cast, e4h_with, life,
    main_phase_in, offered, pass_until, pass_until_resolved, priority_in, put, ready, steps_began,
    synthetic_input, tapped,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);
const P4: PlayerId = PlayerId(3);
const BF: ZoneId = ZoneId::Battlefield;

/// Test Blossom's activated ability (ability 1, numbered from 1).
const ACTIVATE: &str = "Activate Test Blossom ability 2";

/// Made-up cards: a Warrior with no abilities; a creature that puts an
/// attacking token onto the battlefield at the beginning of its
/// controller's combat (CR 508.4) before any creature is declared; an
/// instant that adds a combat phase (CR 500.8).
const CARDS: &str = r#"
- name: Test Brawler
  cost: "{1}{R}"
  types: Creature — Human Warrior
  pt: [2, 2]
- name: Test Vanguard
  cost: "{2}{W}"
  types: Creature — Human Soldier
  pt: [1, 1]
  abilities:
    - triggered:
        trigger: { beginning_of: { step: beginning_of_combat, whose: you } }
        effect:
          create_token:
            token: { creature: { power: 1, toughness: 1, colors: W, subtypes: [Soldier] } }
            count: 1
            controller: you
            attacking: true
- name: Test Fray
  cost: "{R}"
  types: Instant
  abilities:
    - spell: { effect: additional_combat_phase }
"#;

/// The made-up cards of `yaml`, as pool inputs.
fn made_up(yaml: &str) -> Vec<CardInput> {
    let cards = parse_synthetic(yaml, "attack_tests.rs").unwrap_or_else(|e| panic!("{e}"));
    cards.iter().map(synthetic_input).collect()
}

/// The E4h pool with [`CARDS`], built once.
fn pool() -> Arc<CardPool> {
    static POOL: OnceLock<Arc<CardPool>> = OnceLock::new();
    POOL.get_or_init(|| e4h_with(made_up(CARDS))).clone()
}

/// `players` players with 20 Test Wastes each, at P1's first priority in
/// turn 1's precombat main phase.
fn game(players: usize) -> Game {
    main_phase_in(pool(), players, vec![WASTES; 20])
}

fn card(name: &str) -> DefId {
    pool()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?} in the pool"))
}

/// `owner`'s permanent named `name`; one that can attack this turn if
/// `ready_to_attack` (CR 302.6).
fn permanent(g: &mut Game, name: &str, owner: PlayerId, ready_to_attack: bool) -> ObjectId {
    let id = put(g, card(name), owner, BF);
    if ready_to_attack {
        ready(g, id);
        g.ask_again();
    }
    id
}

/// `times` lands of each color for `p` (Test Blossom's cost is {W}{U}{B}{R}{G}).
fn wubrg(g: &mut Game, p: PlayerId, times: usize) {
    for _ in 0..times {
        for land in [PLAINS, ISLAND, SWAMP, MOUNTAIN, FOREST] {
            put(g, land, p, BF);
        }
    }
}

fn asks(tag: &'static str) -> impl Fn(&Game) -> bool {
    move |g| g.pending().is_some_and(|d| d.kind.tag() == tag)
}

/// Activates Test Blossom's ability 1 and pays with the first plan.
fn activate(g: &mut Game) {
    answer(g, ACTIVATE);
    assert_eq!(asked(g).0, "PayMana");
    let plan = g.option_labels()[0].clone();
    answer(g, &plan);
}

/// The tokens created since event `from`.
fn tokens_since(g: &Game, from: usize) -> Vec<ObjectId> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            Event::TokenCreated { object, .. } => Some(*object),
            _ => None,
        })
        .collect()
}

/// The player `id` attacks, if it is attacking.
fn attacking(g: &Game, id: ObjectId) -> Option<PlayerId> {
    g.state()
        .combat()
        .and_then(|c| c.attacker(id))
        .map(Attacker::defending)
}

fn triggered_since(g: &Game, from: usize) -> usize {
    g.events()[from..]
        .iter()
        .filter(|e| matches!(e, Event::Triggered { .. }))
        .count()
}

fn keywords(g: &Game, id: ObjectId) -> Keywords {
    g.chars(id).map_or(Keywords::NONE, |c| c.keywords())
}

fn extra_combats(g: &Game) -> u8 {
    g.state().turn().extra_combats()
}

#[test] // CR 508.3a, CR 603.2c, CR 603.3b, CR 608.2d, CR 508.4, decided 3 and 4
fn a_warrior_attacking_triggers_blossom() {
    let mut g = game(2);
    permanent(&mut g, "Test Blossom", P1, true);
    permanent(&mut g, "Test Brawler", P1, true);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Blossom attacks P2");
    answer(&mut g, "Test Brawler attacks P2");
    // One trigger for each attacking Warrior, Test Blossom's own too.
    assert_eq!(asked(&g), ("OrderTriggers", P1, "603.3b".to_owned()));
    assert_eq!(
        g.option_labels(),
        ["Put Test Blossom ability 1 on the stack"; 2]
    );
    answer(&mut g, "Put Test Blossom ability 1 on the stack");
    assert_eq!(g.state().stack().len(), 2);
    pass_until(&mut g, asks("Optional"));
    let d = g
        .pending()
        .cloned()
        .unwrap_or_else(|| panic!("no decision"));
    assert!(matches!(
        d.kind,
        DecisionKind::Optional {
            kind: OptionalKind::May,
            ..
        }
    ));
    assert_eq!((d.player, d.cr.to_string()), (P1, "608.2d".to_owned()));
    let from = g.events().len();
    answer(&mut g, "Yes");
    let [token] = tokens_since(&g, from)[..] else {
        panic!("{:?}", &g.events()[from..]);
    };
    // Created untapped, then tapped with no event, then attacking P2: with
    // one opponent nobody is asked.
    let logged: Vec<&Event> = g.events()[from..]
        .iter()
        .filter(|e| match e {
            Event::TokenCreated { .. } | Event::EnteredAttacking { .. } => true,
            Event::Tapped { object } => *object == token,
            _ => false,
        })
        .collect();
    let def = g.state().object(token).map(GameObject::card);
    assert_eq!(
        logged,
        [
            &Event::TokenCreated {
                player: P1,
                object: token,
                card: def.unwrap_or_else(|| panic!("no token")),
            },
            &Event::EnteredAttacking {
                object: token,
                defending: P2,
            },
        ]
    );
    assert!(tapped(&g, token));
    assert_eq!(attacking(&g, token), Some(P2));
    let c = g.chars(token).unwrap_or_else(|| panic!("no token"));
    assert_eq!(c.name(), "Warrior Token");
    assert_eq!((c.power(), c.toughness()), (Some(1), Some(1)));
    assert_eq!(c.colors(), Colors::single(Color::White));
    assert!(c.has_subtype(g.pool().subtype_id("Warrior")));
    assert_eq!(asked(&g), ("Priority", P1, "117.1".to_owned()));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 508.4, CR 802.3, CR 800.4a: Review Focus
fn a_token_entering_attacking_asks_which_player_in_a_pod() {
    let mut g = game(4);
    permanent(&mut g, "Test Blossom", P1, true);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Blossom attacks P2");
    pass_until(&mut g, asks("Optional"));
    let from = g.events().len();
    answer(&mut g, "Yes");
    let [token] = tokens_since(&g, from)[..] else {
        panic!("{:?}", &g.events()[from..]);
    };
    // The active player chooses among the opponents in turn order; the
    // token is not attacking until then.
    assert_eq!(asked(&g), ("ChooseAttacked", P1, "508.4".to_owned()));
    assert_eq!(
        g.option_labels(),
        [
            "Warrior Token attacks P2",
            "Warrior Token attacks P3",
            "Warrior Token attacks P4"
        ]
    );
    assert_eq!(attacking(&g, token), None);
    // One who leaves is no longer offered.
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    assert!(g.concede(P3));
    assert_eq!(asked(&g), ("ChooseAttacked", P1, "508.4".to_owned()));
    assert_eq!(
        g.option_labels(),
        ["Warrior Token attacks P2", "Warrior Token attacks P4"]
    );
    answer(&mut g, "Warrior Token attacks P4");
    assert_eq!(attacking(&g, token), Some(P4));
    assert!(g.events()[from..].contains(&Event::EnteredAttacking {
        object: token,
        defending: P4,
    }));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 508.3a, CR 508.4: Review Focus
fn a_token_entering_attacking_does_not_trigger_attacks() {
    let mut g = game(2);
    permanent(&mut g, "Test Blossom", P1, true);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Blossom attacks P2");
    pass_until(&mut g, asks("Optional"));
    let from = g.events().len();
    answer(&mut g, "Yes");
    let [token] = tokens_since(&g, from)[..] else {
        panic!("{:?}", &g.events()[from..]);
    };
    // The Warrior token attacks, but it was never declared: Test Blossom
    // doesn't trigger for it.
    assert_eq!(attacking(&g, token), Some(P2));
    assert_eq!(triggered_since(&g, from), 0);
    assert!(
        !g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::AttackerDeclared { .. }))
    );
    assert!(g.state().stack().is_empty());
    assert_eq!(asked(&g).0, "Priority");
    pass_until(&mut g, |g| g.state().turn().step() == Step::PostcombatMain);
    assert_eq!(triggered_since(&g, from), 0);
    // Both dealt combat damage: 3 and 1.
    assert_eq!(life(&g, P2), 16);
}

#[test] // CR 508.3a, CR 603.3a, decided 3 and 4: the controller of the trigger and of the Warrior
fn blossom_on_an_opponents_side_triggers_for_its_controller() {
    let mut g = game(2);
    permanent(&mut g, "Test Blossom", P2, false);
    permanent(&mut g, "Test Brawler", P1, true);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Brawler attacks P2");
    pass_until(&mut g, asks("Optional"));
    assert_eq!(asked(&g), ("Optional", P2, "608.2d".to_owned()));
    let from = g.events().len();
    answer(&mut g, "Yes");
    let [token] = tokens_since(&g, from)[..] else {
        panic!("{:?}", &g.events()[from..]);
    };
    // The token is the Warrior's controller's, and attacks for them.
    assert_eq!(
        g.state().object(token).map(GameObject::controller),
        Some(P1)
    );
    assert_eq!(attacking(&g, token), Some(P2));
    assert!(tapped(&g, token));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // decided 4 of plan E4h (CR 608.2h is Q55's): no controller to name
fn a_departed_warrior_makes_no_token() {
    let mut g = game(2);
    permanent(&mut g, "Test Blossom", P1, false);
    let brawler = permanent(&mut g, "Test Brawler", P1, true);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Brawler attacks P2");
    assert_eq!(g.state().stack().len(), 1);
    g.move_object(MoveRequest::new(brawler, ZoneId::Graveyard(P1)))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    g.ask_again();
    pass_until(&mut g, asks("Optional"));
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    let from = g.events().len();
    answer(&mut g, "Yes");
    assert_eq!(tokens_since(&g, from), []);
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 608.2h, CR 113.7a: the source's last known information (plan E4e)
fn a_departed_blossom_that_attacked_still_makes_its_token() {
    let mut g = game(2);
    let blossom = permanent(&mut g, "Test Blossom", P1, true);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Blossom attacks P2");
    assert_eq!(g.state().stack().len(), 1);
    g.move_object(MoveRequest::new(blossom, ZoneId::Hand(P1)))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    g.ask_again();
    pass_until(&mut g, asks("Optional"));
    let from = g.events().len();
    answer(&mut g, "Yes");
    // The attacker that triggered it is its source: what the source last
    // was names the token's controller, as for any effect of a source that
    // left. The old engine reads no source's last known information and
    // makes no token (plan E4h, Task 3's report: a known-difference
    // candidate).
    let [token] = tokens_since(&g, from)[..] else {
        panic!("{:?}", &g.events()[from..]);
    };
    assert_eq!(
        g.state().object(token).map(GameObject::controller),
        Some(P1)
    );
    assert_eq!(attacking(&g, token), Some(P2));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 508.8, CR 508.4
fn blockers_are_declared_for_a_token_that_entered_attacking() {
    let mut g = game(2);
    permanent(&mut g, "Test Vanguard", P1, false);
    pass_until(&mut g, priority_in(1, Step::BeginCombat, P1));
    let from = g.events().len();
    pass_until(&mut g, |g| g.state().turn().step() == Step::PostcombatMain);
    let [token] = tokens_since(&g, from)[..] else {
        panic!("{:?}", &g.events()[from..]);
    };
    // No creature was declared as an attacker, and none was asked about:
    // the Vanguard is summoning sick and the token entered tapped. The
    // token was put onto the battlefield attacking, so the declare blockers
    // and combat damage steps are not skipped.
    assert!(
        g.events()[from..]
            .iter()
            .all(|e| !matches!(e, Event::AttackerDeclared { .. }))
    );
    assert!(g.events()[from..].contains(&Event::EnteredAttacking {
        object: token,
        defending: P2,
    }));
    assert_eq!(
        steps_began(&g, from),
        [
            Step::DeclareAttackers,
            Step::DeclareBlockers,
            Step::CombatDamage,
            Step::EndCombat,
            Step::PostcombatMain
        ]
    );
    assert_eq!(life(&g, P2), 19);
}

#[test] // CR 506.1, CR 602.5, decided 5
fn in_combat_limits_blossom() {
    let mut g = game(2);
    permanent(&mut g, "Test Blossom", P1, false);
    permanent(&mut g, "Test Bear", P1, true);
    wubrg(&mut g, P1, 1);
    // Not in a main phase.
    assert!(!offered(&g, ACTIVATE));
    pass_until(&mut g, priority_in(1, Step::BeginCombat, P1));
    assert!(offered(&g, ACTIVATE));
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear attacks P2");
    for step in [
        Step::DeclareAttackers,
        Step::DeclareBlockers,
        Step::CombatDamage,
        Step::EndCombat,
    ] {
        pass_until(&mut g, priority_in(1, step, P1));
        assert!(offered(&g, ACTIVATE), "{step:?}");
    }
    for step in [Step::PostcombatMain, Step::End] {
        pass_until(&mut g, priority_in(1, step, P1));
        assert!(!offered(&g, ACTIVATE), "{step:?}");
    }
    // In an opponent's combat too.
    pass_until(&mut g, priority_in(2, Step::PrecombatMain, P1));
    assert!(!offered(&g, ACTIVATE));
    for step in [Step::BeginCombat, Step::DeclareAttackers, Step::EndCombat] {
        pass_until(&mut g, priority_in(2, step, P1));
        assert!(offered(&g, ACTIVATE), "{step:?}");
    }
    pass_until(&mut g, priority_in(2, Step::PostcombatMain, P1));
    assert!(!offered(&g, ACTIVATE));
}

#[test] // CR 506.4, CR 611.2c, CR 514.2, decided 5
fn blossom_untaps_attackers_and_grants_keywords() {
    let mut g = game(2);
    let blossom = permanent(&mut g, "Test Blossom", P2, false);
    wubrg(&mut g, P2, 1);
    let bear = permanent(&mut g, "Test Bear", P1, true);
    let ogre = permanent(&mut g, "Test Ogre", P1, true);
    g.state_mut().set_tapped(ogre, true);
    g.ask_again();
    pass_until(&mut g, asks("DeclareAttacker"));
    assert_eq!(
        g.option_labels(),
        ["Test Bear doesn't attack", "Test Bear attacks P2"]
    );
    answer(&mut g, "Test Bear attacks P2");
    assert!(tapped(&g, bear));
    // P2 activates it in P1's combat: P1's attacker is affected.
    pass_until(&mut g, priority_in(1, Step::DeclareAttackers, P2));
    activate(&mut g);
    let from = g.events().len();
    pass_until_resolved(&mut g);
    let untapped: Vec<&Event> = g.events()[from..]
        .iter()
        .filter(|e| matches!(e, Event::Untapped { .. }))
        .collect();
    assert_eq!(untapped, [&Event::Untapped { object: bear }]);
    assert!(!tapped(&g, bear) && tapped(&g, ogre));
    let granted = Keywords::TRAMPLE
        .with(Keywords::LIFELINK)
        .with(Keywords::HASTE);
    assert!(keywords(&g, bear).has(granted));
    for other in [ogre, blossom] {
        for k in [Keywords::TRAMPLE, Keywords::LIFELINK, Keywords::HASTE] {
            assert!(!keywords(&g, other).has(k));
        }
    }
    // Lifelink: the Bear's 2 combat damage gains P1 2 life.
    pass_until(&mut g, priority_in(1, Step::CombatDamage, P1));
    assert_eq!((life(&g, P1), life(&g, P2)), (22, 18));
    // Until end of turn (CR 514.2).
    pass_until(&mut g, priority_in(2, Step::Upkeep, P2));
    for k in [Keywords::TRAMPLE, Keywords::LIFELINK, Keywords::HASTE] {
        assert!(!keywords(&g, bear).has(k));
    }
}

#[test] // CR 500.8, CR 506.1, CR 508.8, decided 5
fn an_extra_combat_follows_the_combat() {
    let mut g = game(2);
    permanent(&mut g, "Test Blossom", P1, false);
    permanent(&mut g, "Test Bear", P1, true);
    wubrg(&mut g, P1, 2);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear attacks P2");
    pass_until(&mut g, priority_in(1, Step::DeclareBlockers, P1));
    let from = g.events().len();
    for n in 1..=2 {
        activate(&mut g);
        pass_until_resolved(&mut g);
        assert_eq!(extra_combats(&g), n);
    }
    // The second combat: the Bear, untapped, attacks again.
    pass_until(&mut g, asks("DeclareAttacker"));
    assert_eq!(g.state().turn().step(), Step::DeclareAttackers);
    assert_eq!(extra_combats(&g), 1);
    answer(&mut g, "Test Bear attacks P2");
    // The third: nothing attacks (the Bear is tapped), so its blockers
    // and damage steps are skipped. Then one main phase.
    pass_until(&mut g, priority_in(1, Step::End, P1));
    assert_eq!(
        steps_began(&g, from),
        [
            Step::CombatDamage,
            Step::EndCombat,
            Step::BeginCombat,
            Step::DeclareAttackers,
            Step::DeclareBlockers,
            Step::CombatDamage,
            Step::EndCombat,
            Step::BeginCombat,
            Step::DeclareAttackers,
            Step::EndCombat,
            Step::PostcombatMain,
            Step::End
        ]
    );
    assert_eq!(extra_combats(&g), 0);
    assert_eq!(life(&g, P2), 16);
}

#[test] // CR 500.8, CR 508.8, decided 5: Review Focus
fn an_extra_combat_survives_a_combat_with_no_attackers() {
    let mut g = game(2);
    permanent(&mut g, "Test Blossom", P1, false);
    permanent(&mut g, "Test Bear", P1, true);
    wubrg(&mut g, P1, 1);
    pass_until(&mut g, priority_in(1, Step::BeginCombat, P1));
    let from = g.events().len();
    activate(&mut g);
    pass_until_resolved(&mut g);
    assert_eq!(extra_combats(&g), 1);
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear doesn't attack");
    // The extra combat has every step.
    pass_until(&mut g, asks("DeclareAttacker"));
    answer(&mut g, "Test Bear attacks P2");
    pass_until(&mut g, priority_in(1, Step::End, P1));
    assert_eq!(
        steps_began(&g, from),
        [
            Step::DeclareAttackers,
            Step::EndCombat,
            Step::BeginCombat,
            Step::DeclareAttackers,
            Step::DeclareBlockers,
            Step::CombatDamage,
            Step::EndCombat,
            Step::PostcombatMain,
            Step::End
        ]
    );
    assert_eq!(life(&g, P2), 18);
}

#[test] // CR 500.8, decided 5: no effect ends the turn yet
fn extra_combats_are_cleared_with_the_turn() {
    let mut g = game(2);
    put(&mut g, MOUNTAIN, P1, BF);
    put(&mut g, card("Test Fray"), P1, ZoneId::Hand(P1));
    pass_until(&mut g, priority_in(1, Step::End, P1));
    let from = g.events().len();
    cast(&mut g, "Test Fray", &[]);
    pass_until_resolved(&mut g);
    // Added after the last combat, it waits; the next turn starts with none.
    assert_eq!(extra_combats(&g), 1);
    pass_until(&mut g, priority_in(2, Step::Upkeep, P2));
    assert_eq!(extra_combats(&g), 0);
    assert!(!steps_began(&g, from).contains(&Step::BeginCombat));
    // mettle-core has no effect that ends the turn (CR 724.1): the old
    // engine's other reset has nothing to reset yet.
    let ends = made_up(
        "- name: Test Ending\n  cost: \"{1}\"\n  types: Instant\n  abilities:\n    - spell: { effect: end_the_turn }\n",
    );
    let reason = CardPool::from_inputs(&ends)
        .err()
        .map(|e| e.reason)
        .unwrap_or_else(|| panic!("it lowered"));
    assert_eq!(reason, "ability 0: effect end the turn (plan E4)");
}
