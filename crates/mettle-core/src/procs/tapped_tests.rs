//! A trigger when a permanent becomes tapped (CR 603.2e; decided 9 of plan
//! E4g, S9) and an intervening "if this is tapped" (CR 603.4; decided 10,
//! S10), on set-up boards: Test Brass (City of Brass's abilities), Test
//! Strongbox (Mana Vault's) and made-up creatures with Test Brass's
//! trigger. Every decision answered is checked to be asked the same again
//! (Q55).

use std::sync::Arc;

use mettle_cards::defs::parse_synthetic;

use crate::card::effect::Cond;
use crate::card::filter::Filter;
use crate::card::{AbilityRef, AbilitySlot, CardPool, TriggerWhen};
use crate::decision::{DecisionKind, OptionalKind};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{GameObject, PlayerState, StackItemKind, Step, Target, ZoneId};
use crate::testing::{
    ISLAND, WASTES, brass_creature, choose, def_e4g, e4g, e4g_with, main_phase_in, put, ready,
    stack_library, synthetic_input, zone_names,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const BF: ZoneId = ZoneId::Battlefield;

/// Two players with 20 Test Wastes each, at P1's first priority in turn 1's
/// precombat main phase.
fn game() -> Game {
    main_phase_in(e4g(), 2, vec![WASTES; 20])
}

/// Checks that the pending decision asks the same when asked again (Q55),
/// then applies the option with this label.
fn answer(g: &mut Game, label: &str) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    choose(g, label);
}

/// Checks the pending decision as [`answer`] does, then applies the first
/// option whose label starts with `prefix`.
fn answer_starting(g: &mut Game, prefix: &str) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    let labels = g.option_labels();
    let i = labels
        .iter()
        .position(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no option {prefix}… among {labels:?}"));
    let option = u32::try_from(i).unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
}

/// Option 0 until `stop` holds (or the game ends), checking every decision
/// on the way as [`answer`] does.
fn pass_until(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    while g.pending().is_some() && !stop(g) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// The pending decision's tag, player and rule.
fn asked(g: &Game) -> (&'static str, PlayerId, String) {
    let d = g.pending().unwrap_or_else(|| panic!("the game is over"));
    (d.kind.tag(), d.player, d.cr.to_string())
}

fn life(g: &Game, p: PlayerId) -> i64 {
    g.state().player(p).map_or(0, PlayerState::life)
}

fn mana_pool(g: &Game, p: PlayerId) -> [u32; 6] {
    g.state().player(p).map_or([0; 6], |s| s.mana_pool().0)
}

fn tapped(g: &Game, id: ObjectId) -> bool {
    g.state().object(id).is_some_and(GameObject::tapped)
}

/// Puts a card named `name` for `owner` in `zone`.
fn put_named(g: &mut Game, name: &str, owner: PlayerId, zone: ZoneId) -> ObjectId {
    put(g, def_e4g(name), owner, zone)
}

/// The triggered abilities `Triggered` names since event `from`: source
/// and ability slot, in the order they triggered.
fn triggered_since(g: &Game, from: usize) -> Vec<(ObjectId, AbilitySlot)> {
    g.events()[from..]
        .iter()
        .filter_map(|e| match e {
            Event::Triggered {
                source, ability, ..
            } => Some((*source, ability.slot)),
            _ => None,
        })
        .collect()
}

/// The stack, bottom first: each item's object and kind.
fn stack(g: &Game) -> Vec<(ObjectId, StackItemKind)> {
    g.state()
        .stack()
        .iter()
        .map(|i| (i.object(), i.kind()))
        .collect()
}

/// The triggered ability `slot` of the card `name`, as a stack item's kind.
fn triggered(name: &str, slot: u16) -> StackItemKind {
    StackItemKind::Triggered {
        ability: AbilityRef {
            card: def_e4g(name),
            face: 0,
            slot: AbilitySlot::Printed(slot),
        },
    }
}

/// `p`'s priority in `step` of turn `turn`.
fn priority_in(turn: u32, step: Step, p: PlayerId) -> impl Fn(&Game) -> bool {
    move |g| {
        g.state().turn().number() == turn
            && g.state().turn().step() == step
            && g.pending()
                .is_some_and(|d| d.player == p && d.kind.tag() == "Priority")
    }
}

#[test] // decided 2 of plan E4g: DefIds 154 and 155, the IR of the defs
fn brass_and_strongbox_lower() {
    let pool = e4g();
    assert_eq!(def_e4g("Test Brass"), DefId(154));
    assert_eq!(def_e4g("Test Strongbox"), DefId(155));
    let brass = pool.get(DefId(154)).front();
    let [t] = brass.triggered.as_slice() else {
        panic!("{:?}", brass.triggered);
    };
    let this = Filter {
        this: true,
        ..Filter::default()
    };
    assert_eq!(t.when, TriggerWhen::BecomesTapped(this));
    assert_eq!((t.slot, &t.cond), (AbilitySlot::Printed(0), &None));
    let strongbox = pool.get(DefId(155)).front();
    let [upkeep, draw] = strongbox.triggered.as_slice() else {
        panic!("{:?}", strongbox.triggered);
    };
    assert_eq!(upkeep.cond, None);
    assert_eq!(
        (draw.slot, &draw.cond),
        (AbilitySlot::Printed(2), &Some(Cond::ThisTapped))
    );
}

#[test] // CR 603.2e, CR 605.3b, CR 117.5, CR 603.3: Review Focus, decided 9
fn brass_tapped_at_priority_triggers_before_priority_returns() {
    let mut g = game();
    let brass = put_named(&mut g, "Test Brass", P1, BF);
    let from = g.events().len();
    answer(&mut g, "Tap Test Brass for mana");
    assert_eq!(asked(&g).0, "ChooseMana");
    answer(&mut g, "Add {R}");
    // The mana is added, the trigger goes on the stack, and only then does
    // P1 get priority back.
    assert_eq!(asked(&g), ("Priority", P1, "117.1".to_owned()));
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 1, 0, 0]);
    assert_eq!(stack(&g), [(brass, triggered("Test Brass", 0))]);
    assert_eq!(life(&g, P1), 20);
    assert_eq!(
        triggered_since(&g, from),
        [(brass, AbilitySlot::Printed(0))]
    );
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    assert!(g.state().stack().is_empty());
    assert_eq!(life(&g, P1), 19);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 601.2g, CR 601.2h, CR 603.3, CR 117.5: Review Focus, decided 9
fn brass_tapped_to_pay_triggers_above_the_spell() {
    let mut g = game();
    let brass = put_named(&mut g, "Test Brass", P1, BF);
    for _ in 0..2 {
        put(&mut g, WASTES, P1, BF);
    }
    put_named(&mut g, "Test Ogre", P1, ZoneId::Hand(P1));
    answer(&mut g, "Cast Test Ogre");
    let ogre = g.state().zone(ZoneId::Stack)[0];
    assert_eq!(asked(&g).0, "PayMana");
    let from = g.events().len();
    answer_starting(&mut g, "Pay with Test Brass");
    assert!(tapped(&g, brass));
    // The trigger waited while the spell was cast (CR 601.2i), then went on
    // the stack above it as P1 would get priority.
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(asked(&g).1, P1);
    assert_eq!(
        stack(&g),
        [
            (ogre, StackItemKind::Spell),
            (brass, triggered("Test Brass", 0))
        ]
    );
    assert_eq!(
        triggered_since(&g, from),
        [(brass, AbilitySlot::Printed(0))]
    );
    // The trigger resolves first.
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    assert_eq!(life(&g, P1), 19);
    assert_eq!(stack(&g), [(ogre, StackItemKind::Spell)]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// A made-up `{C}` sorcery: "Search your library for a land card, put it
/// onto the battlefield tapped, then shuffle."
fn tapped_seeker() -> crate::card::CardInput {
    let yaml = r#"
- name: Test Tapped Seeker
  cost: "{C}"
  types: Sorcery
  abilities:
    - spell:
        effect:
          seq:
            - search: { who: you, filter: { types: [land] }, count: 1, to: battlefield_tapped, reveal: false }
            - shuffle: you
"#;
    let cards = parse_synthetic(yaml, "tapped_tests.rs").unwrap_or_else(|e| panic!("{e}"));
    let [card] = cards.as_slice() else {
        panic!("one card, not {}", cards.len());
    };
    synthetic_input(card)
}

#[test] // CR 603.2e, CR 110.5b: Review Focus, decided 9
fn brass_entering_tapped_does_not_trigger() {
    let mut g = main_phase_in(e4g_with(vec![tapped_seeker()]), 2, vec![WASTES; 20]);
    put(&mut g, WASTES, P1, BF);
    let seeker = g
        .pool()
        .by_name("Test Tapped Seeker")
        .unwrap_or_else(|| panic!("no Test Tapped Seeker"));
    put(&mut g, seeker, P1, ZoneId::Hand(P1));
    stack_library(&mut g, P1, &["Test Brass"]);
    answer(&mut g, "Cast Test Tapped Seeker");
    assert_eq!(asked(&g).0, "PayMana");
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    let from = g.events().len();
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    answer_starting(&mut g, "Find Test Brass");
    let brass = g
        .state()
        .zone(BF)
        .iter()
        .copied()
        .find(|&id| g.state().object(id).map(GameObject::card) == Some(def_e4g("Test Brass")))
        .unwrap_or_else(|| panic!("no Test Brass on the battlefield"));
    assert!(tapped(&g, brass));
    assert!(triggered_since(&g, from).is_empty());
    assert!(
        !g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::Tapped { .. }))
    );
    assert!(g.pending_triggers().is_empty());
    assert!(g.state().stack().is_empty());
    assert_eq!(life(&g, P1), 20);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 508.1f, CR 603.2e, CR 702.20b: decided 9
fn a_becomes_tapped_creature_triggers_when_it_attacks() {
    let pool: Arc<CardPool> = e4g_with(vec![
        brass_creature("Test Hot Golem", false),
        brass_creature("Test Watchful Golem", true),
    ]);
    let card = |name: &str| {
        pool.by_name(name)
            .unwrap_or_else(|| panic!("no {name:?} in the pool"))
    };
    let mut g = main_phase_in(Arc::clone(&pool), 2, vec![WASTES; 20]);
    let hot = put(&mut g, card("Test Hot Golem"), P1, BF);
    let watchful = put(&mut g, card("Test Watchful Golem"), P1, BF);
    ready(&mut g, hot);
    ready(&mut g, watchful);
    g.ask_again();
    pass_until(&mut g, |g| asked(g).0 == "DeclareAttacker");
    let from = g.events().len();
    answer(&mut g, "Test Hot Golem attacks P2");
    answer(&mut g, "Test Watchful Golem attacks P2");
    // CR 508.1f: the declaration taps the one without vigilance, and that
    // triggers; the vigilant one doesn't become tapped (CR 702.20b).
    assert_eq!((tapped(&g, hot), tapped(&g, watchful)), (true, false));
    assert_eq!(triggered_since(&g, from), [(hot, AbilitySlot::Printed(0))]);
    assert_eq!(
        g.events()[from..]
            .iter()
            .filter(|e| matches!(e, Event::Tapped { .. }))
            .collect::<Vec<_>>(),
        [&Event::Tapped { object: hot }]
    );
    assert_eq!(
        asked(&g).0,
        "Priority",
        "the declaration is whole: {:?}",
        g.option_labels()
    );
    assert_eq!(g.state().turn().step(), Step::DeclareAttackers);
    let [(source, StackItemKind::Triggered { ability })] = stack(&g)[..] else {
        panic!("{:?}", stack(&g));
    };
    assert_eq!((source, ability.slot), (hot, AbilitySlot::Printed(0)));
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    assert_eq!(life(&g, P1), 19);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// [`game`] with P1's Test Strongbox on the battlefield, tapped if
/// `is_tapped`, and `lands` Test Wastes of P1's there.
fn strongbox_game(is_tapped: bool, lands: usize) -> (Game, ObjectId) {
    let mut g = game();
    let strongbox = put_named(&mut g, "Test Strongbox", P1, BF);
    if is_tapped {
        g.state_mut().set_tapped(strongbox, true);
    }
    for _ in 0..lands {
        put(&mut g, WASTES, P1, BF);
    }
    g.ask_again();
    (g, strongbox)
}

#[test] // CR 502.3, CR 603.2b, CR 118.12, CR 608.2d, CR 601.2h: S10 (1), (2)
fn strongbox_does_not_untap_and_offers_to_pay_four() {
    let (mut g, strongbox) = strongbox_game(true, 4);
    pass_until(&mut g, priority_in(3, Step::Upkeep, P1));
    // CR 502.3: it stayed tapped through P1's untap step.
    assert!(tapped(&g, strongbox));
    assert_eq!(stack(&g), [(strongbox, triggered("Test Strongbox", 1))]);
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    // {4} can be paid: P1 is asked (CR 118.12, the old engine's 608.2d).
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    assert!(matches!(
        g.pending().map(|d| &d.kind),
        Some(DecisionKind::Optional {
            kind: OptionalKind::IfDoes,
            ..
        })
    ));
    let mut declined = g.fork();
    answer(&mut declined, "No");
    assert!(tapped(&declined, strongbox));
    assert_eq!(mana_pool(&declined, P1), [0; 6]);
    answer(&mut g, "Yes");
    assert_eq!(asked(&g), ("PayMana", P1, "601.2h".to_owned()));
    assert_eq!(
        g.option_labels().last().map(String::as_str),
        Some("Pay manually")
    );
    let from = g.events().len();
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    // Paid with the four Wastes, then it untaps (CR 701.26b).
    assert!(!tapped(&g, strongbox));
    assert!(g.events()[from..].contains(&Event::Untapped { object: strongbox }));
    assert_eq!(asked(&g).0, "Priority");
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

    // {4} can't be paid with three Wastes: nothing is asked, nothing happens.
    let (mut g, strongbox) = strongbox_game(true, 3);
    pass_until(&mut g, priority_in(3, Step::Upkeep, P1));
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    assert_eq!(asked(&g).0, "Priority");
    assert!(g.state().stack().is_empty());
    assert!(tapped(&g, strongbox));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 702.26b, CR 701.26b, CR 502.1, CR 502.3: Task 6c (e4g seed 281)
fn a_phased_out_strongbox_is_not_untapped() {
    let (mut g, strongbox) = strongbox_game(true, 4);
    pass_until(&mut g, priority_in(3, Step::Upkeep, P1));
    assert_eq!(stack(&g), [(strongbox, triggered("Test Strongbox", 1))]);
    // It phases out with its upkeep trigger waiting on the stack.
    g.phase_out_all(&[strongbox]);
    g.ask_again();
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    // The trigger resolves: {4} can still be paid, so P1 is asked, and pays.
    assert_eq!(asked(&g), ("Optional", P1, "608.2d".to_owned()));
    answer(&mut g, "Yes");
    assert_eq!(asked(&g), ("PayMana", P1, "601.2h".to_owned()));
    let from = g.events().len();
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    // CR 702.26b: "untap this" does not see it; it stays tapped.
    assert!(
        g.events()[from..]
            .iter()
            .all(|e| !matches!(e, Event::Untapped { .. })),
        "{:?}",
        &g.events()[from..]
    );
    assert!(tapped(&g, strongbox));
    assert_eq!(asked(&g).0, "Priority");
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    // CR 502.1: it phases in in P1's next untap step, still tapped, and
    // doesn't untap there (CR 502.3).
    pass_until(&mut g, priority_in(5, Step::Upkeep, P1));
    assert!(g.state().phased_out().is_empty());
    assert!(g.state().zone(BF).contains(&strongbox));
    assert!(tapped(&g, strongbox));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 603.2b, CR 603.4, CR 504.1: S10 (3)
fn strongbox_deals_damage_in_the_draw_step_if_tapped() {
    for is_tapped in [true, false] {
        // No lands: the upkeep trigger asks nothing.
        let (mut g, strongbox) = strongbox_game(is_tapped, 0);
        pass_until(&mut g, priority_in(3, Step::Upkeep, P1));
        let from = g.events().len();
        pass_until(&mut g, priority_in(3, Step::Draw, P1));
        let events = &g.events()[from..];
        let at = |f: &dyn Fn(&Event) -> bool| events.iter().position(f);
        let began = at(&|e| *e == Event::StepBegan { step: Step::Draw });
        let drew = at(&|e| matches!(e, Event::Drew { player: P1, .. }));
        let draw_trigger = at(&|e| {
            matches!(e, Event::Triggered { source, ability, .. }
                if *source == strongbox && ability.slot == AbilitySlot::Printed(2))
        });
        assert!(began.is_some() && drew.is_some(), "{events:?}");
        if is_tapped {
            // CR 603.4: it triggers as the step begins, before the draw
            // (`Triggered` is logged before the event that triggers it, L2).
            assert!(
                draw_trigger.is_some() && draw_trigger < began && began < drew,
                "{began:?} {draw_trigger:?} {drew:?}"
            );
            assert_eq!(stack(&g), [(strongbox, triggered("Test Strongbox", 2))]);
            answer(&mut g, "Pass");
            answer(&mut g, "Pass");
            assert_eq!(life(&g, P1), 19);
            let damage = Event::Damage {
                source: strongbox,
                target: Target::Player(P1),
                amount: 1,
                combat: false,
            };
            assert!(g.events().contains(&damage));
        } else {
            assert_eq!(draw_trigger, None, "{events:?}");
            assert!(g.state().stack().is_empty());
            assert_eq!(life(&g, P1), 20);
        }
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test] // CR 608.2h, CR 603.4, CR 113.7a: decided 10 (a KD candidate)
fn a_departed_strongbox_still_deals_damage() {
    let (mut g, strongbox) = strongbox_game(true, 0);
    pass_until(&mut g, priority_in(3, Step::Draw, P1));
    assert_eq!(stack(&g), [(strongbox, triggered("Test Strongbox", 2))]);
    for _ in 0..4 {
        put(&mut g, ISLAND, P2, BF);
    }
    put_named(&mut g, "Test Channel Shoal", P2, ZoneId::Hand(P2));
    answer(&mut g, "Pass");
    // P2 returns the tapped Strongbox to P1's hand with the trigger waiting.
    answer(&mut g, "Activate Test Channel Shoal ability 2");
    answer(&mut g, "Target Test Strongbox (P1)");
    assert_eq!(asked(&g).0, "PayMana");
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    assert_eq!(
        zone_names(&g, ZoneId::Hand(P1)).last().map(String::as_str),
        Some("Test Strongbox")
    );
    assert!(g.state().object(strongbox).is_none());
    assert_eq!(stack(&g), [(strongbox, triggered("Test Strongbox", 2))]);
    // CR 608.2h: what it last was on the battlefield is kept: tapped.
    let last = g.state().stack()[0].source_lki().map(|k| k.tapped);
    assert_eq!(last, Some(true));
    assert_eq!(asked(&g).1, P1);
    let from = g.events().len();
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    // CR 603.4 judged on that (the old engine removes the trigger instead).
    assert!(
        !g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::TriggerRemoved { .. }))
    );
    assert_eq!(life(&g, P1), 19);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 603.4, CR 608.2h, CR 113.7a: decided 10 (plan E4g Task 8a, KD-29)
fn a_strongbox_untapped_before_it_left_deals_no_damage() {
    let (mut g, strongbox) = strongbox_game(true, 0);
    pass_until(&mut g, priority_in(3, Step::Draw, P1));
    assert_eq!(stack(&g), [(strongbox, triggered("Test Strongbox", 2))]);
    for _ in 0..2 {
        put(&mut g, ISLAND, P1, BF);
    }
    put_named(&mut g, "Test Reversal", P1, ZoneId::Hand(P1));
    for _ in 0..4 {
        put(&mut g, ISLAND, P2, BF);
    }
    put_named(&mut g, "Test Channel Shoal", P2, ZoneId::Hand(P2));
    g.ask_again();
    // P1 untaps its nonland permanents with the trigger waiting.
    answer(&mut g, "Cast Test Reversal");
    assert_eq!(asked(&g).0, "PayMana");
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    let from = g.events().len();
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    assert!(g.events()[from..].contains(&Event::Untapped { object: strongbox }));
    assert!(!tapped(&g, strongbox));
    // Then P2 returns the untapped Strongbox to P1's hand.
    answer(&mut g, "Pass");
    answer(&mut g, "Activate Test Channel Shoal ability 2");
    answer(&mut g, "Target Test Strongbox (P1)");
    assert_eq!(asked(&g).0, "PayMana");
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    assert!(g.state().object(strongbox).is_none());
    assert_eq!(stack(&g), [(strongbox, triggered("Test Strongbox", 2))]);
    // CR 608.2h: what it last was on the battlefield is kept: untapped.
    let last = g.state().stack()[0].source_lki().map(|k| k.tapped);
    assert_eq!(last, Some(false));
    let from = g.events().len();
    answer(&mut g, "Pass");
    answer(&mut g, "Pass");
    // CR 603.4: the condition is false as it resolves, so it does nothing.
    assert!(g.state().stack().is_empty());
    assert!(
        !g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::Damage { .. })),
        "{:?}",
        &g.events()[from..]
    );
    assert_eq!(life(&g, P1), 20);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // decided 10: a static ability's "as long as this is tapped" is plan E4's
fn this_tapped_is_still_refused_as_a_static_condition() {
    let yaml = r#"
- name: Test Tapped Lock
  cost: "{1}"
  types: Artifact
  abilities:
    - static:
        condition: this_tapped
        effect: { cant_cast: { who: opponent, spells: {} } }
"#;
    let cards = parse_synthetic(yaml, "tapped_tests.rs").unwrap_or_else(|e| panic!("{e}"));
    let [card] = cards.as_slice() else {
        panic!("one card, not {}", cards.len());
    };
    let reason = CardPool::from_inputs(&[synthetic_input(card)])
        .err()
        .map(|e| e.reason)
        .unwrap_or_else(|| panic!("it lowered"));
    assert_eq!(
        reason,
        "ability 0: static ability condition this tapped (plan E4)"
    );
}
