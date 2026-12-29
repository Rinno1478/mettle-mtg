//! Forking a game, and the pinned state hash (decision 10).

mod common;

use common::*;
use mettle_cards::ir::{self, Ability};
use mettle_core::{
    CardInput, DecisionKind, DefId, Event, Game, GameLimits, GameObject, ManaPool, OptionalKind,
    PlayerState, Step, ZoneId,
};

#[test]
fn fork_copies_the_state_but_not_the_events() {
    let g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        None,
        GameLimits::default(),
    ));
    let f = g.fork();
    assert_eq!(f.state_hash(), g.state_hash());
    assert!(f.events().is_empty() && !g.events().is_empty());
    assert_eq!(f.decisions_applied(), g.decisions_applied());
}

#[test]
fn forks_evolve_independently_and_deterministically() {
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        None,
        GameLimits::default(),
    ));
    until(&mut g, priority_in(mettle_core::Step::Upkeep, 2));
    let before = g.state_hash();
    let (mut f1, mut f2) = (g.fork(), g.fork());
    passive(&mut f1);
    passive(&mut f2);
    assert!(f1.result().is_some());
    assert_eq!(f1.state_hash(), f2.state_hash());
    assert_eq!(g.state_hash(), before);
    assert!(g.result().is_none());
    assert!(f1.check_invariants().is_ok());
}

#[test]
fn state_hash_of_a_fixed_game_is_pinned() {
    // Two players, mixed(40) each, no first player, seed 7, no limits, passive,
    // at the first decision of turn 3. If GameState changes shape, raise
    // STATE_HASH_VERSION and rewrite this value (decision 10).
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        None,
        GameLimits::default(),
    ));
    until(&mut g, |g| g.state().turn().number() == 3);
    assert_eq!(g.state_hash(), 4_748_193_352_761_094_512);
}

// More pinned hashes, each over parts the first one leaves at their defaults,
// so a layout change there also forces a STATE_HASH_VERSION bump.

#[test]
fn state_hash_after_a_concession_is_pinned() {
    // Three players, mixed(40) each, P1 first, seed 7, passive; P2 concedes
    // at the first priority of turn 2's upkeep (CR 104.3a, CR 800.4a): the
    // elimination record, the status and the emptied seat are hashed.
    let mut g = new_game(&setup(vec![mixed(40); 3], Some(P1), GameLimits::default()));
    until(&mut g, priority_in(Step::Upkeep, 2));
    assert!(g.concede(P2));
    assert_eq!(g.eliminations().len(), 1);
    assert!(g.state().zone(ZoneId::Library(P2)).is_empty());
    assert_eq!(g.state_hash(), PINNED_AFTER_CONCESSION);
}

#[test]
fn state_hash_at_a_pending_discard_is_pinned() {
    // Two players, mixed(40) each, P1 first, seed 7, passive, at the first
    // cleanup discard (CR 514.1): the pending decision is hashed.
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    until(&mut g, |g| {
        g.pending()
            .is_some_and(|d| matches!(d.kind, DecisionKind::Discard { .. }))
    });
    assert!(g.pending().is_some());
    assert_eq!(g.state_hash(), PINNED_AT_DISCARD);
}

#[test]
fn state_hash_with_mana_in_a_pool_and_a_tapped_land_is_pinned() {
    // Two players, mixed(40) each, P1 first, seed 7: in turn 1's first main
    // phase P1 plays their first land (CR 305.1) and taps it for mana
    // (CR 605.3b); the pool and the tapped permanent are hashed.
    let mut g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose(&mut g, "Play ");
    choose(&mut g, "Tap ");
    let land = g.state().zone(ZoneId::Battlefield)[0];
    assert!(g.state().object(land).is_some_and(GameObject::tapped));
    assert_ne!(
        g.state().player(P1).map(PlayerState::mana_pool),
        Some(ManaPool::default())
    );
    assert_eq!(g.state_hash(), PINNED_WITH_MANA);
}

#[test]
fn state_hash_with_cast_and_tap_actions_pending_is_pinned() {
    // P1 opens with exactly Test Mountain and Test Bolt (a two-card deck, a
    // two-card hand), then plays the land in turn 1's main phase (CR 305.1):
    // the pending Priority offers a cast (CR 601.2) and a mana ability
    // (CR 605.3b), which the hash includes.
    let mut g = spell_game(vec![vec![MOUNTAIN, BOLT], vec![PLAINS; 4]], 2);
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose_label(&mut g, "Play Test Mountain");
    assert_eq!(
        labels(&g),
        ["Pass", "Cast Test Bolt", "Tap Test Mountain for {R}"]
    );
    assert_eq!(g.state_hash(), PINNED_WITH_ACTIONS);
}

#[test]
fn state_hash_with_a_bolt_on_the_stack_and_a_damaged_wall_is_pinned() {
    // P1 (Mountain x3, Bolt x2) and P2 (Plains x3, Wall x3) have seen their
    // whole decks by turn 4. P2 casts Test Wall (CR 601.2) and P1 bolts it for
    // 3 (CR 120.3e: the damage stays marked, the Wall has toughness 4). Then
    // P1 casts a second Bolt at P2 and P2's priority is pending: a spell with
    // its chosen target on the stack (CR 405.1) and a damaged permanent are
    // hashed.
    let mut g = spell_game(
        vec![
            vec![MOUNTAIN, MOUNTAIN, MOUNTAIN, BOLT, BOLT],
            vec![PLAINS, PLAINS, PLAINS, WALL, WALL, WALL],
        ],
        4,
    );
    passive_playing_lands(&mut g, |g| {
        g.state().turn().number() == 4
            && g.state().turn().step() == Step::PrecombatMain
            && g.pending()
                .is_some_and(|d| d.player == P2 && d.kind.tag() == "Priority")
    });
    choose_label(&mut g, "Play Test Plains");
    choose_label(&mut g, "Cast Test Wall");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay with the two Plains
    // Everyone passes: the Wall resolves, and P1 gets priority with it in play.
    let p1_with_an_empty_stack =
        |g: &Game| g.state().stack().is_empty() && g.pending().is_some_and(|d| d.player == P1);
    passive_playing_lands(&mut g, p1_with_an_empty_stack);
    choose_label(&mut g, "Cast Test Bolt");
    choose_label(&mut g, "Target Test Wall (P2)");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay with a Mountain
    passive_playing_lands(&mut g, p1_with_an_empty_stack);
    let wall = g
        .state()
        .zone(ZoneId::Battlefield)
        .iter()
        .copied()
        .find(|id| g.state().object(*id).is_some_and(|o| o.card() == WALL))
        .unwrap_or_else(|| panic!("no Wall"));
    assert_eq!(g.state().object(wall).map(GameObject::damage), Some(3));
    choose_label(&mut g, "Cast Test Bolt");
    choose_label(&mut g, "Target P2");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay with the other Mountain
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // P1 passes
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.kind.tag(), d.player), ("Priority", P2));
    assert_eq!(g.state().stack().len(), 1);
    assert_eq!(g.state_hash(), PINNED_WITH_STACK);
}

#[test]
fn state_hash_in_the_middle_of_a_manual_payment_is_pinned() {
    // P1 (Mountain x5, Blast) plays a Mountain in each of turns 1, 3 and 5,
    // then in turn 5 casts Test Blast at P2 and pays manually (CR 601.2g):
    // after one step (a Mountain is tapped, CR 605.3b) the pending ManaStep is
    // hashed, with its mana in the pool and a payment half done.
    let mut g = spell_game(
        vec![
            vec![MOUNTAIN, MOUNTAIN, MOUNTAIN, MOUNTAIN, MOUNTAIN, BLAST],
            vec![PLAINS; 8],
        ],
        4,
    );
    passive_playing_lands(&mut g, |g| {
        g.state().turn().number() == 5
            && g.state().turn().step() == Step::PrecombatMain
            && g.pending()
                .is_some_and(|d| d.player == P1 && d.kind.tag() == "Priority")
    });
    choose_label(&mut g, "Play Test Mountain");
    choose_label(&mut g, "Cast Test Blast");
    choose_label(&mut g, "Target P2");
    choose_label(&mut g, "Pay manually");
    choose_label(&mut g, "Tap Test Mountain for {R}");
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ManaStep"));
    assert_eq!(g.state_hash(), PINNED_MID_PAYMENT);
}

#[test]
fn state_hash_with_an_effect_question_pending_is_pinned() {
    // P1 opens with exactly Test Island and Test Maybe ("You may draw a
    // card."), plays the land in turn 1's main phase and casts Maybe
    // (CR 601.2); both players pass, and as it resolves P1 is asked whether
    // to draw (CR 608.2d): the effect task, its frames and its context are
    // hashed, with the spell still on the stack.
    let mut s = setup(
        vec![vec![ISLAND, MAYBE], vec![PLAINS; 4]],
        Some(P1),
        GameLimits::default(),
    );
    s.rules.starting_hand_size = 2;
    let mut g = Game::new(spells_with(vec![maybe()]), &s).unwrap_or_else(|e| panic!("{e}"));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose_label(&mut g, "Play Test Island");
    choose_label(&mut g, "Cast Test Maybe");
    choose_label(&mut g, "Pay with Test Island");
    choose_label(&mut g, "Pass");
    choose_label(&mut g, "Pass");
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!(d.player, P1);
    assert!(
        matches!(
            d.kind,
            DecisionKind::Optional {
                kind: OptionalKind::May,
                ..
            }
        ),
        "{d:?}"
    );
    assert_eq!(g.state().stack().len(), 1);
    assert_eq!(g.state_hash(), PINNED_AT_MAY);
}

#[test]
fn state_hash_at_an_artifacts_own_instead_question_is_pinned() {
    // P1 opens with exactly Test Forest and Test Diamond ("If this would
    // enter, you may discard a land card. If you do, it enters; if you don't,
    // it goes to the graveyard instead."), casts the Diamond in turn 1's main
    // phase (CR 601.2) and both players pass. As it resolves, its own
    // replacement effect asks P1 whether to discard (CR 614.1a, CR 608.2d):
    // the effect task runs under a replacement choice, with the replacement
    // that has applied in its context (CR 614.5, plan E4c's `applied`), and
    // the spell is still on the stack. Q55: no other pin has either.
    let mut s = setup(
        vec![vec![FOREST, DIAMOND], vec![PLAINS; 4]],
        Some(P1),
        GameLimits::default(),
    );
    s.rules.starting_hand_size = 2;
    let mut g = Game::new(spells_with(vec![diamond()]), &s).unwrap_or_else(|e| panic!("{e}"));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose_label(&mut g, "Cast Test Diamond");
    choose_label(&mut g, "Pass");
    choose_label(&mut g, "Pass");
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!(d.player, P1);
    assert!(
        matches!(
            d.kind,
            DecisionKind::Optional {
                kind: OptionalKind::IfDoes,
                ..
            }
        ),
        "{d:?}"
    );
    assert_eq!(g.state().stack().len(), 1);
    assert_eq!(g.state_hash(), PINNED_AT_DIAMOND);
}

#[test]
fn a_commander_game_is_pinned() {
    // Three players with 40 Plains each, seed 7, P1 first, passive, at the
    // first decision of turn 3. P1 has Test Commander and P3 the two Test
    // Partners (CR 903.6): the commander table and the command zone are
    // hashed.
    let pool = spells_with(
        ["Test Commander", "Test Partner Red", "Test Partner Blue"]
            .map(synthetic)
            .to_vec(),
    );
    let mut s = setup(vec![vec![PLAINS; 40]; 3], Some(P1), GameLimits::default());
    s.commanders = vec![vec![DefId(9)], Vec::new(), vec![DefId(10), DefId(11)]];
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    until(&mut g, |g| g.state().turn().number() == 3);
    assert_eq!(g.state().zone(ZoneId::Command).len(), 3);
    assert_eq!(g.state().commanders().list().len(), 3);
    assert!(g.check_invariants().is_ok());
    assert_eq!(g.state_hash(), PINNED_COMMANDERS);
}

#[test]
fn a_draw_task_under_a_choose_replacement_is_pinned() {
    // P1 gets two Test Thieves onto the battlefield; then P2 casts Test Maybe
    // and draws. Both Thieves would replace that draw (CR 616.1), so P2 is
    // asked which applies first: the draw task waits under the question,
    // inside the effect of the spell on the stack. Q55: no other pin has it.
    const THIEF: DefId = DefId(9);
    const MAYBE_HERE: DefId = DefId(10);
    let pool = spells_with(vec![synthetic("Test Thief"), maybe()]);
    let mut p1 = vec![ISLAND; 8];
    p1.extend(vec![SWAMP; 8]);
    p1.extend(vec![THIEF; 8]);
    let mut p2 = vec![ISLAND; 12];
    p2.extend(vec![MAYBE_HERE; 12]);
    let s = setup(vec![p1, p2], Some(P1), GameLimits::default());
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    let can = |g: &Game, who, label: &str| {
        g.state().stack().is_empty()
            && g.pending()
                .is_some_and(|d| d.player == who && d.kind.tag() == "Priority")
            && labels(g).iter().any(|l| l == label)
    };
    for _ in 0..2 {
        passive_playing_lands(&mut g, |g| can(g, P1, "Cast Test Thief"));
        choose_label(&mut g, "Cast Test Thief");
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay
        passive_playing_lands(&mut g, |g| g.state().stack().is_empty());
    }
    assert_eq!(
        g.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter(|id| { g.state().object(**id).is_some_and(|o| o.card() == THIEF) })
            .count(),
        2
    );
    passive_playing_lands(&mut g, |g| can(g, P2, "Cast Test Maybe"));
    choose_label(&mut g, "Cast Test Maybe");
    choose(&mut g, "Pay with ");
    choose_label(&mut g, "Pass");
    choose_label(&mut g, "Pass");
    choose_label(&mut g, "Yes");
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.kind.tag(), d.player), ("ChooseReplacement", P2));
    assert_eq!(g.state().stack().len(), 1);
    assert_eq!(g.state_hash(), PINNED_AT_DRAW_REPLACEMENT);
}

/// Test Diamond (`{0}` artifact), after the nine cards of `spells`.
const DIAMOND: DefId = DefId(9);

fn diamond() -> CardInput {
    let this = ir::ObjectFilter {
        this: true,
        ..ir::ObjectFilter::default()
    };
    let land = ir::ObjectFilter {
        types: vec!["land".to_owned()],
        ..ir::ObjectFilter::default()
    };
    let to = |destination| {
        Box::new(ir::Effect::Move {
            what: ir::ObjectSet::One(ir::ObjectRef::This),
            to: destination,
            under_owners: false,
        })
    };
    let replacement = Ability::Replacement(ir::ReplacementAbility {
        event: ir::ReplaceEvent::WouldEnter(this),
        instead: ir::Effect::IfDoes {
            who: ir::PlayerRef::You,
            action: Box::new(ir::Effect::Pay {
                who: ir::PlayerRef::You,
                cost: vec![ir::CostPart::Discard(ir::DiscardSpec::Chosen {
                    count: ir::Quantity::Fixed(1),
                    filter: land,
                })],
            }),
            then: to(ir::Destination::Battlefield),
            otherwise: Some(to(ir::Destination::Graveyard)),
        },
        condition: None,
    });
    spell_card("Test Diamond", "{0}", "Artifact", None, vec![replacement])
}

/// Test Maybe (`{U}` instant, "You may draw a card."), after the nine cards
/// of `spells`.
const MAYBE: DefId = DefId(9);

fn maybe() -> CardInput {
    let effect = ir::Effect::May(Box::new(ir::Effect::Draw {
        who: ir::PlayerRef::You,
        amount: ir::Quantity::Fixed(1),
    }));
    let spell = Ability::Spell(ir::SpellAbility {
        targets: Vec::new(),
        effect,
        alternative_costs: Vec::new(),
        additional_costs: Vec::new(),
        per_extra_target: Vec::new(),
        cost_reduction: None,
    });
    spell_card("Test Maybe", "{U}", "Instant", None, vec![spell])
}

/// The card `name` of the synthetic IR cards, as a pool input.
fn synthetic(name: &str) -> CardInput {
    card_from(
        include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml"),
        "synthetic-ir-cards.yaml",
        name,
    )
}

#[test]
fn state_hash_after_a_shelter_resolved_is_pinned() {
    // P1 opens with exactly Test Plains and Test Shelter, plays the land in
    // turn 1's main phase (CR 305.1) and casts Shelter (CR 601.2). As it
    // resolves P1 gets two rules until their next turn (CR 611.2a), the
    // Plains phases out (CR 702.26) and the spell is exiled: the rules and
    // the phased-out permanent are hashed.
    let pool = spells_with(vec![synthetic("Test Shelter")]);
    let mut s = setup(
        vec![vec![PLAINS, DefId(9)], vec![PLAINS; 4]],
        Some(P1),
        GameLimits::default(),
    );
    s.rules.starting_hand_size = 2;
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose_label(&mut g, "Play Test Plains");
    choose_label(&mut g, "Cast Test Shelter");
    choose_label(&mut g, "Pay with Test Plains");
    choose_label(&mut g, "Pass");
    choose_label(&mut g, "Pass");
    assert!(g.state().stack().is_empty());
    assert!(g.state().zone(ZoneId::Battlefield).is_empty());
    assert_eq!(g.state().zone(ZoneId::Exile).len(), 1);
    assert_eq!(g.state_hash(), PINNED_AFTER_SHELTER);
}

#[test]
fn state_hash_after_a_scepter_imprinted_is_pinned() {
    // P1 (Mountain x5, Test Scepter, Test Bolt; a six-card hand) has every
    // card by their second turn: a Mountain on turn 1, another on turn 3,
    // then Test Scepter (CR 601.2). Its enters ability exiles the Bolt
    // (CR 607.2a): the link is hashed.
    let pool = spells_with(vec![synthetic("Test Scepter")]);
    let mut deck = vec![MOUNTAIN; 5];
    deck.extend([DefId(9), BOLT]);
    let mut s = setup(
        vec![deck, vec![PLAINS; 12]],
        Some(P1),
        GameLimits::default(),
    );
    s.rules.starting_hand_size = 6;
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    choose_label(&mut g, "Play Test Mountain");
    until(&mut g, priority_in(Step::PrecombatMain, 3));
    choose_label(&mut g, "Play Test Mountain");
    choose_label(&mut g, "Cast Test Scepter");
    choose(&mut g, "Pay with ");
    for _ in 0..4 {
        choose_label(&mut g, "Pass");
    }
    choose_label(&mut g, "Yes");
    assert!(g.state().stack().is_empty());
    assert_eq!(g.state().zone(ZoneId::Battlefield).len(), 3);
    assert_eq!(g.state().zone(ZoneId::Exile).len(), 1);
    assert_eq!(g.state_hash(), PINNED_AFTER_IMPRINT);
}

#[test]
fn state_hash_with_an_equipped_creature_and_a_pump_is_pinned() {
    // P1 (Test Forest x8, Test Bear, Test Sword, Test Growth) has all 11
    // cards by turn 9's main phase and plays its fifth land. It casts the
    // Bear (CR 601.2), casts the Sword, equips the Bear (CR 702.6a: the
    // Sword is attached, CR 701.3a) and casts Growth on it ("Target gets
    // +3/+3 until end of turn", CR 611.2a). With Growth resolved, the
    // Sword's attachment (CR 303.4, 301.5) and the saved continuous effect
    // (CR 611, 613.7b) are hashed.
    let bear = spell_card(
        "Test Bear",
        "{1}{G}",
        "Creature — Bear",
        Some((2, 2)),
        vec![],
    );
    let pool = spells_with(vec![
        bear,
        synthetic("Test Sword"),
        synthetic("Test Growth"),
    ]);
    let mut deck = vec![FOREST; 8];
    deck.extend([DefId(9), DefId(10), DefId(11)]);
    let mut s = setup(
        vec![deck, vec![PLAINS; 11]],
        Some(P1),
        GameLimits::default(),
    );
    s.rules.starting_hand_size = 7;
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    passive_playing_lands(&mut g, |g| {
        g.state().turn().number() == 9
            && g.state().turn().step() == Step::PrecombatMain
            && g.pending()
                .is_some_and(|d| d.player == P1 && d.kind.tag() == "Priority")
    });
    let p1_with_an_empty_stack =
        |g: &Game| g.state().stack().is_empty() && g.pending().is_some_and(|d| d.player == P1);
    choose_label(&mut g, "Play Test Forest");
    choose_label(&mut g, "Cast Test Bear");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay
    passive_playing_lands(&mut g, p1_with_an_empty_stack);
    choose_label(&mut g, "Cast Test Sword");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    passive_playing_lands(&mut g, p1_with_an_empty_stack);
    choose_label(&mut g, "Activate Test Sword ability 3");
    choose_label(&mut g, "Target Test Bear (P1)");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    passive_playing_lands(&mut g, p1_with_an_empty_stack);
    choose_label(&mut g, "Cast Test Growth");
    choose_label(&mut g, "Target Test Bear (P1)");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    passive_playing_lands(&mut g, p1_with_an_empty_stack);
    // The Sword was attached to the Bear (CR 701.3a), and Growth resolved.
    let attached = g
        .events()
        .iter()
        .filter(|e| matches!(e, Event::Attached { .. }))
        .count();
    assert_eq!(attached, 1);
    assert!(g.events().iter().any(
        |e| matches!(e, Event::Resolved { card, .. } if g.pool().card_name(*card) == "Test Growth")
    ));
    assert_eq!(g.state_hash(), PINNED_WITH_EFFECTS);
}

#[test]
fn state_hash_with_restricted_mana_in_a_pool_is_pinned() {
    // P1 (Test Forest x7, Test Burrower) plays lands, casts the Burrower as
    // soon as it can (CR 601.2) and, once it is no longer summoning sick
    // (CR 302.6), activates its second ability for {G} with priority: mana
    // that can be spent only on legendary spells (CR 106.6). The pool and
    // its mark are hashed.
    const BURROWER: DefId = DefId(9);
    let pool = spells_with(vec![mana_card("Test Burrower")]);
    let mut deck = vec![FOREST; 7];
    deck.push(BURROWER);
    let mut s = setup(
        vec![deck, vec![PLAINS; 12]],
        Some(P1),
        GameLimits::default(),
    );
    s.rules.starting_hand_size = 4;
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    let can = |g: &Game, label: &str| {
        g.pending()
            .is_some_and(|d| d.player == P1 && d.kind.tag() == "Priority")
            && labels(g).iter().any(|l| l == label)
    };
    passive_playing_lands(&mut g, |g| can(g, "Cast Test Burrower"));
    choose_label(&mut g, "Cast Test Burrower");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay
    passive_playing_lands(&mut g, |g| can(g, "Activate Test Burrower for mana"));
    choose_label(&mut g, "Activate Test Burrower for mana");
    choose_label(&mut g, "Add {G}");
    assert_eq!(
        g.state().player(P1).map(PlayerState::mana_pool),
        Some(ManaPool([0, 0, 0, 0, 1, 0]))
    );
    assert!(g.check_invariants().is_ok());
    assert_eq!(g.state_hash(), PINNED_WITH_RESTRICTED_MANA);
}

#[test]
fn state_hash_at_an_opening_hand_action_is_pinned() {
    // P1 starts; P2 opens with exactly Test Caverns and three Test Plains
    // (four-card decks, four-card hands). Once both keep, P2 is asked
    // whether to begin the game with Test Caverns on the battlefield (CR
    // 103.6): the pregame task waits under the question.
    const CAVERNS: DefId = DefId(9);
    let pool = spells_with(vec![mana_card("Test Caverns")]);
    let mut s = setup(
        vec![vec![PLAINS; 4], vec![CAVERNS, PLAINS, PLAINS, PLAINS]],
        Some(P1),
        GameLimits::default(),
    );
    s.rules.starting_hand_size = 4;
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    until(&mut g, |g| {
        g.pending().is_some_and(|d| d.kind.tag() == "ChooseCard")
    });
    assert_eq!(labels(&g), ["Stop", "Begin the game with Test Caverns"]);
    assert!(g.check_invariants().is_ok());
    assert_eq!(g.state_hash(), PINNED_AT_PREGAME);
}

#[test]
fn state_hash_with_a_departed_sources_trigger_on_the_stack_is_pinned() {
    // P1 (Island x10, Test Strongbox x3, Test Channel Shoal x3) plays only
    // Islands, casts one Strongbox as soon as it can (CR 601.2) and taps it
    // for {C}{C}{C} (CR 605.3b): it doesn't untap (CR 502.3), and P1 never
    // pays {4} at its upkeep trigger. Once P1 has four Islands, Strongbox's
    // draw step trigger (CR 603.4) is on the stack and P1 returns the
    // Strongbox to its hand with Channel Shoal's ability from the hand (CR
    // 113.6m). The trigger waits with what its source last was, tapped (CR
    // 608.2h): that last known information is hashed.
    const STRONGBOX: DefId = DefId(9);
    const SHOAL: DefId = DefId(10);
    let pool = spells_with(vec![
        mana_card("Test Strongbox"),
        mana_card("Test Channel Shoal"),
    ]);
    let mut deck = vec![ISLAND; 10];
    deck.extend([STRONGBOX; 3]);
    deck.extend([SHOAL; 3]);
    let s = setup(
        vec![deck, vec![PLAINS; 20]],
        Some(P1),
        GameLimits::default(),
    );
    let mut g = Game::new(pool, &s).unwrap_or_else(|e| panic!("{e}"));
    let can = |g: &Game, label: &str| {
        g.pending()
            .is_some_and(|d| d.player == P1 && d.kind.tag() == "Priority")
            && labels(g).iter().any(|l| l == label)
    };
    islands_only(&mut g, |g| {
        g.state().stack().is_empty() && can(g, "Cast Test Strongbox")
    });
    choose_label(&mut g, "Cast Test Strongbox");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay
    islands_only(&mut g, |g| can(g, "Tap Test Strongbox for {C}{C}{C}"));
    choose_label(&mut g, "Tap Test Strongbox for {C}{C}{C}");
    islands_only(&mut g, |g| {
        g.state().turn().step() == Step::Draw
            && g.state().stack().len() == 1
            && can(g, "Activate Test Channel Shoal ability 2")
    });
    choose_label(&mut g, "Activate Test Channel Shoal ability 2");
    choose_label(&mut g, "Target Test Strongbox (P1)");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // pay
    choose_label(&mut g, "Pass");
    choose_label(&mut g, "Pass");
    assert!(hand_names(&g, P1).iter().any(|n| n == "Test Strongbox"));
    let [item] = g.state().stack() else {
        panic!("{:?}", g.state().stack());
    };
    assert_eq!(item.source_lki_power(), Some(0));
    assert!(g.pending().is_some_and(|d| d.player == P1));
    assert!(g.check_invariants().is_ok());
    assert_eq!(g.state_hash(), PINNED_DEPARTED_SOURCE);
}

/// Option 0 for every decision, except that a Test Island is played whenever
/// one can be, until `stop` holds or the game ends.
fn islands_only(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    while g.pending().is_some() && !stop(g) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let play = labels(g).iter().position(|l| l == "Play Test Island");
        let option = play.map_or(0, |i| u32::try_from(i).unwrap_or(u32::MAX));
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
}

// Plan E4a: version 5 hashes GameObject.control_since and TurnState.last_turn
// (task 1) and GameObject.counters (task 2). Task 3 (tokens) adds nothing to
// the hashed bytes: a token is an ordinary object of the state, so these
// games, which create none, keep their values. Task 4 adds
// GameObject.deathtouched (CR 702.2b, the mark of a deathtouch source's
// damage), which every object hashes, so every value here changed.
// Task 5 adds GameState.combat (CR 506, `Some` from the beginning of combat
// step to the end of the end of combat step) and GameObject.goaded_by
// (CR 701.15a, the players goading it): the state hashes the combat part
// (here always `None` or empty) and every object hashes its goad marks, so
// every value here changed again.
// Task 7 adds Combat.first_strikers and Combat.had_first_strike_step (CR 510.4,
// the combatants that dealt first strike damage and whether the step took
// place), hashed with the combat part; these games are never in combat, so
// their values are as at Task 5.
// Plan E4b: version 6 hashes the pending triggers (CR 603.3, the triggered
// abilities waiting to be put on the stack; task 3), which were an empty part
// before, and TurnState's mark of whether the active player has drawn in the
// draw step (CR 504.1, read by "except the first one you draw in each of your
// draw steps"; task 3). Every value here changed, the first one's too.
// Task 4 adds StackItem's trigger information (CR 603.2, what a triggered
// ability on the stack saw as it triggered; `None` for a spell or an
// activated ability), which every stack item hashes (decided 21: the version
// stays 6). The games with an item on the stack changed: at the effect
// question, with the Bolt on the stack and in the middle of the payment.
// Task 5 adds Triggers.delayed (CR 603.7, the delayed triggered abilities not
// yet triggered; L8), hashed with the pending triggers, and StackItem's
// delayed trigger (`None` but for a delayed triggered ability), which every
// stack item hashes (the version stays 6). Every value here changed, the
// first one's too.
// Task 8 adds Procedure's loop tracker (CR 732, decided 18: the grants of
// priority counted in the step, the loop points remembered, each player's
// choices, and whether the priority being asked was counted), which every
// state hashes (the version stays 6). Every value here changed, the first
// one's too.
// Plan E4c: version 7 (decided 18). Task 5 adds EffectCtx.applied (CR 614.5,
// the replacement effects that have applied to the event an effect replaces;
// empty for any other effect), which every effect task hashes. The version
// is part of every hash, so every value here changed, the first one's too.
// Plan E4d: version 8 (decided 17). Task 1 adds GameState.continuous's saved
// effects (CR 611, 613.7b), GameObject.attached_to (CR 303.4, 301.5) and
// GameObject.spell_copy (CR 707.10); every object hashes the last two, so
// every value here changed, the first one's too, with the version. The
// Diamond pin is new (Q55, Minor 7): the first over a non-empty
// EffectCtx.applied (Test Diamond's own "instead" question).
// Task 5 pins a game with an attachment and a saved effect (the Sword on the
// Bear, Growth resolved): new in this plan, no earlier value.
// Plan E4e: version 9 (decided 13). Task 1 adds PlayerState's rules
// (CR 611.2a), the phased-out permanents (CR 702.26b), GameState.links
// (CR 607.2a), TurnState's spells cast this turn, CastInfo's mana of any
// color (CR 609.4b), the last known information of a source (CR 608.2h,
// in StackItem and the pending triggers) and renames GameObject.spell_copy to
// `copy` (CR 707.12). Every state hashes the new parts and the version, so
// every value here changed, the first one's too.
// Task 4 adds PINNED_AFTER_SHELTER (the player rules and the phased-out
// permanent of a resolved Test Shelter): new in this plan, no earlier value.
// Task 5 adds PINNED_AFTER_IMPRINT (the link of a Test Scepter): new in this
// plan, no earlier value. It also adds EffectCtx.remembered (CR 607.2a; empty
// for every other effect), which every effect task and delayed trigger
// hashes (the version stays 9).
// Task 8 re-pins it: the turn's spells are now recorded in a game whose
// cards can trigger, so the Scepter cast is in the hashed TurnState (same
// layout, version 9).
// The E4e review fix plan's Task 1: version 10. The new hashed field is
// CastInfo.exiled_as (CR 733.1); with the version, every pinned value
// changed, the first one's too.
// Plan E4f: version 11 (decided 14). Task 1 adds GameState's commander table
// (CR 903), empty outside Commander games, which every state hashes; with the
// version every value changed, the first one's too. It adds
// PINNED_COMMANDERS (a game with three commanders) and
// PINNED_AT_DRAW_REPLACEMENT (Q55, Minor 7: a draw task under a replacement
// choice), new here. Task 6 adds EffectCtx's enters_tapped (decided 11),
// hashed with every effect task: PINNED_AT_DIAMOND and PINNED_AT_MAY changed.
// Plan E4g: version 12 (decided 14). Task 2 adds Commanders.unasked (CR
// 903.9b, the moves of a commander made without asking; 0 in a legal game),
// which every state hashes, and EffectCtx.moved_source (CR 400.7j, where an
// effect moved its source: any move of `place_as`, `sacrifice_all` or
// `discard_all`, a mana ability's cost among them), hashed with every effect
// task; with the version every value changed, the first one's too.
// Task 3 adds PlayerState's restricted mana (CR 106.6, the marks on the
// pool) and StackItem's uncounterable (CR 101.2), which every state and
// every stack item hashes (the version stays 12, decided 14): every value
// changed, the first one's too. It adds PINNED_WITH_RESTRICTED_MANA (a
// pool with a mark), new here.
// Task 4 adds Task::Pregame (CR 103.6, decided 8), which only a game whose
// pool has a card with an action from an opening hand pushes: no other
// game here has one, so no value changed (the version stays 12). It adds
// PINNED_AT_PREGAME (the task waiting under its question), new here.
// Task 5 adds Known.tapped (CR 608.2h, whether a source that left was
// tapped), hashed with every last known information a stack item or a
// waiting trigger keeps: no other game here keeps one, so no value changed
// (the version stays 12). It adds PINNED_DEPARTED_SOURCE (a draw step
// trigger whose tapped source left), new here.
// Plan E4h: version 13 (decided 14). Task 3 adds TurnState.extra_combats
// (CR 500.8, the additional combat phases still to come this turn; 0 in
// these games), which every state hashes; with the version every value
// changed, the first one's too. Task 4 adds TurnState.combat_damaged (CR
// 510.2, the players dealt combat damage this turn) and
// TurnState.cast_permissions (CR 601.3, the cards a player may cast from a
// graveyard this turn), empty in these games, which every state hashes, and
// CastInfo.by_permission (whether a spell was cast by one), which every
// stack item hashes (the version stays 13, decided 14): every value
// changed, the first one's too.
// Task 6 adds TurnState.drawn (CR 121.2, the cards each player has drawn
// this turn), which every state hashes (the version stays 13, decided 14):
// every value changed, the first one's too.
const PINNED_DEPARTED_SOURCE: u64 = 11_948_315_309_695_714_111;
const PINNED_AT_PREGAME: u64 = 10_573_592_990_891_611_940;
const PINNED_WITH_RESTRICTED_MANA: u64 = 8_549_671_335_488_457_356;
const PINNED_COMMANDERS: u64 = 1_498_098_714_726_797_628;
const PINNED_AT_DRAW_REPLACEMENT: u64 = 2_361_410_779_530_276_167;
const PINNED_AFTER_IMPRINT: u64 = 17_290_846_312_534_563_108;
const PINNED_AFTER_SHELTER: u64 = 8_403_953_652_478_152_694;
const PINNED_WITH_EFFECTS: u64 = 519_658_596_737_315_047;
const PINNED_AT_DIAMOND: u64 = 6_820_605_994_030_145_179;
const PINNED_AT_MAY: u64 = 3_786_942_039_186_753_196;
const PINNED_WITH_ACTIONS: u64 = 2_675_628_560_965_583_296;
const PINNED_WITH_STACK: u64 = 5_192_901_933_285_730_115;
const PINNED_MID_PAYMENT: u64 = 6_235_423_883_837_852_431;
const PINNED_AFTER_CONCESSION: u64 = 15_392_987_427_954_943_737;
const PINNED_AT_DISCARD: u64 = 3_624_577_493_562_092_504;
const PINNED_WITH_MANA: u64 = 8_279_525_623_069_107_108;

/// Answers the pending decision with its first option whose label starts with `prefix`.
fn choose(g: &mut Game, prefix: &str) {
    let i = labels(g)
        .iter()
        .position(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no option {prefix}…: {:?}", labels(g)));
    g.apply_option(u32::try_from(i).unwrap_or(u32::MAX))
        .unwrap_or_else(|e| panic!("{e}"));
}
