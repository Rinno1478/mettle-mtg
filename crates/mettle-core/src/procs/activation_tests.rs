//! Abilities that work from a hand (CR 113.6b, 113.6m), the cost reduction
//! of an activated ability, and mana abilities with a condition or activated
//! only as an instant (plan E4g, Task 2), on set-up boards. Every decision
//! asked is checked to be asked the same again (Q55).

use crate::card::{AbilityRef, AbilitySlot, ManaType};
use crate::cost::ManaSym;
use crate::decision::{Action, DecisionKind, OptionalKind};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::procs::priority::Refusal;
use crate::state::{Commander, GameObject, StackItemKind, Step, ZoneId};
use crate::testing::{
    FOREST, ISLAND, MOUNTAIN, WASTES, choose, def_e4g, e4g, e4g_commander_main, main_phase_in,
    pass_until, pass_until_resolved, put, stack_library, zone_names,
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const BF: ZoneId = ZoneId::Battlefield;

/// Two players with 20 Test Wastes each, at P1's first priority in turn 1's
/// precombat main phase, P1's hand emptied (its Wastes put back on top of
/// the library).
fn game() -> Game {
    let mut g = main_phase_in(e4g(), 2, vec![WASTES; 20]);
    empty_hand(&mut g, P1);
    g
}

/// Puts `p`'s hand on top of their library, then asks again.
fn empty_hand(g: &mut Game, p: PlayerId) {
    for id in g.state().zone(ZoneId::Hand(p)).to_vec() {
        g.move_object(MoveRequest::new(id, ZoneId::Library(p)));
    }
    g.ask_again();
}

/// Checks that the pending decision asks the same when asked again (Q55),
/// then applies the option with this label.
fn answer(g: &mut Game, label: &str) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    choose(g, label);
}

fn offered(g: &Game, label: &str) -> bool {
    g.option_labels().iter().any(|l| l == label)
}

fn mana_pool(g: &Game, p: PlayerId) -> [u32; 6] {
    g.state().player(p).map_or([0; 6], |s| s.mana_pool().0)
}

/// The pending decision's tag, player and rule.
fn asked(g: &Game) -> (&'static str, PlayerId, String) {
    let d = g.pending().unwrap_or_else(|| panic!("the game is over"));
    (d.kind.tag(), d.player, d.cr.to_string())
}

/// Puts a card named `name` for `owner` in `zone`.
fn put_named(g: &mut Game, name: &str, owner: PlayerId, zone: ZoneId) -> ObjectId {
    put(g, def_e4g(name), owner, zone)
}

/// Ability `slot` of the card `id` is.
fn ability_of(g: &Game, id: ObjectId, slot: u16) -> AbilityRef {
    let card = g
        .state()
        .object(id)
        .map(GameObject::card)
        .unwrap_or_else(|| panic!("no object {id}"));
    AbilityRef {
        card,
        face: 0,
        slot: AbilitySlot::Printed(slot),
    }
}

/// Whether `id` is among `p`'s payment sources (G4).
fn pays(g: &Game, p: PlayerId, id: ObjectId) -> bool {
    g.mana_sources(p).iter().any(|s| s.object == id)
}

/// P1's Test Channel Shoal in hand, with two Test Islands, a Test Forest
/// and a Test Mountain on the battlefield, and P2's Test Bear there to
/// target. The Shoal's and the Bear's ids.
fn shoal_board() -> (Game, ObjectId, ObjectId) {
    let mut g = game();
    for land in [ISLAND, ISLAND, FOREST, MOUNTAIN] {
        put(&mut g, land, P1, BF);
    }
    let bear = put_named(&mut g, "Test Bear", P2, BF);
    let shoal = put_named(&mut g, "Test Channel Shoal", P1, ZoneId::Hand(P1));
    (g, shoal, bear)
}

// ---- channel (CR 113.6m, CR 602.2) ------------------------------------------

#[test] // CR 113.6m, CR 117.1: decided 3 of plan E4g, S1
fn channel_is_offered_after_its_card() {
    let mut g = game();
    for land in [ISLAND, ISLAND, FOREST, MOUNTAIN] {
        put(&mut g, land, P1, BF);
    }
    put_named(&mut g, "Test Bear", P2, BF);
    put_named(&mut g, "Test Bear", P1, ZoneId::Hand(P1));
    let shoal = put_named(&mut g, "Test Channel Shoal", P1, ZoneId::Hand(P1));
    put_named(&mut g, "Test Ogre", P1, ZoneId::Hand(P1));
    let labels = g.option_labels();
    assert_eq!(
        labels[..5],
        [
            "Pass",
            "Cast Test Bear",
            "Play Test Channel Shoal",
            "Activate Test Channel Shoal ability 2",
            "Cast Test Ogre",
        ],
        "{labels:?}"
    );
    // Then the battlefield's mana abilities, and nothing more: the Shoal's
    // {T} ability works only on the battlefield (CR 113.6).
    assert!(
        labels[5..].iter().all(|l| l.starts_with("Tap Test ")),
        "{labels:?}"
    );
    assert!(!labels.iter().any(|l| l.contains("Tap Test Channel Shoal")));
    let tap = Action::ActivateMana {
        source: shoal,
        ability: ability_of(&g, shoal, 0),
    };
    assert_eq!(g.check_action(P1, &tap), [Refusal::NotYourPermanent]);
    // P2 can't activate it from P1's hand.
    let channel = Action::Activate {
        source: shoal,
        ability: ability_of(&g, shoal, 1),
    };
    assert!(
        g.check_action(P2, &channel)
            .contains(&Refusal::NotYourPermanent)
    );
    // Once played, the land's {T} is offered and its channel ability isn't.
    answer(&mut g, "Play Test Channel Shoal");
    assert!(
        offered(&g, "Tap Test Channel Shoal for {U}"),
        "{:?}",
        g.option_labels()
    );
    assert!(
        !g.option_labels()
            .iter()
            .any(|l| l.starts_with("Activate Test Channel Shoal"))
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 601.2f via CR 602.2b: decided 4 of plan E4g, S2
fn channel_costs_less_for_each_legendary_creature() {
    let (mut g, shoal, _) = shoal_board();
    let ability = ability_of(&g, shoal, 1);
    let total = |g: &Game| {
        g.ability_shape(ability, shoal)
            .map(|s| s.mana.to_vec())
            .unwrap_or_else(|| panic!("no shape"))
    };
    let blue = ManaSym::Colored(ManaType::Blue);
    assert_eq!(total(&g), [ManaSym::Generic(3), blue]);
    // P2's legendary creatures don't count.
    put_named(&mut g, "Test Titan", P2, BF);
    assert_eq!(total(&g), [ManaSym::Generic(3), blue]);
    put_named(&mut g, "Test Commander", P1, BF);
    assert_eq!(total(&g), [ManaSym::Generic(2), blue]);
    // Four: the generic part goes to nothing and is dropped; the colored
    // part is never reduced.
    for name in ["Test Titan", "Test Partner Red", "Test Partner Blue"] {
        put_named(&mut g, name, P1, BF);
    }
    assert_eq!(total(&g), [blue]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 602.2, CR 601.2c, CR 601.2h, CR 701.9a: S1
fn channel_discards_its_card_and_resolves() {
    let (mut g, shoal, bear) = shoal_board();
    answer(&mut g, "Activate Test Channel Shoal ability 2");
    assert_eq!(asked(&g), ("ChooseTarget", P1, "601.2c".to_owned()));
    answer(&mut g, "Target Test Bear (P2)");
    assert_eq!(asked(&g), ("PayMana", P1, "601.2h".to_owned()));
    let from = g.events().len();
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    // Paid: the card is discarded with no question (its only candidate).
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(
        zone_names(&g, ZoneId::Graveyard(P1)),
        ["Test Channel Shoal"]
    );
    assert!(zone_names(&g, ZoneId::Hand(P1)).is_empty());
    let discarded = g.events()[from..]
        .iter()
        .filter(|e| matches!(e, Event::Discarded { player: P1, .. }))
        .count();
    assert_eq!(discarded, 1);
    // The item names the ability and the card as it was in the hand.
    let [item] = g.state().stack() else {
        panic!("{:?}", g.state().stack());
    };
    assert_eq!(item.object(), shoal);
    assert_eq!(
        item.kind(),
        StackItemKind::Ability {
            ability: AbilityRef {
                card: def_e4g("Test Channel Shoal"),
                face: 0,
                slot: AbilitySlot::Printed(1),
            }
        }
    );
    let activated = g.events()[from..].iter().find_map(|e| match e {
        Event::AbilityActivated { source, .. } => Some(*source),
        _ => None,
    });
    assert_eq!(activated, Some(shoal));
    pass_until_resolved(&mut g);
    // CR 400.7: back to its owner's hand.
    assert_eq!(
        zone_names(&g, ZoneId::Hand(P2)).last().map(String::as_str),
        Some("Test Bear")
    );
    assert!(g.state().zone(BF).iter().all(|id| *id != bear));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 903.9b: decided 11 of plan E4g, through `Frame::Place`
fn channel_returning_a_commander_asks_first() {
    let mut g = e4g_commander_main([&["Test Commander"], &[]]);
    empty_hand(&mut g, P1);
    let commander = g
        .state()
        .commanders()
        .list()
        .first()
        .and_then(Commander::object)
        .unwrap_or_else(|| panic!("no commander"));
    let commander = g
        .move_object(MoveRequest::new(commander, BF).controller(P1))
        .moved()
        .unwrap_or_else(|| panic!("no move"));
    for land in [ISLAND, ISLAND, FOREST, MOUNTAIN] {
        put(&mut g, land, P1, BF);
    }
    put_named(&mut g, "Test Channel Shoal", P1, ZoneId::Hand(P1));
    answer(&mut g, "Activate Test Channel Shoal ability 2");
    answer(&mut g, "Target Test Commander (P1)");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    pass_until(&mut g, |g| asked(g).0 != "Priority");
    assert_eq!(asked(&g), ("CommanderZone", P1, "903.9b".to_owned()));
    let DecisionKind::CommanderZone {
        commander: asked_about,
        to,
    } = g
        .pending()
        .map(|d| d.kind.clone())
        .unwrap_or_else(|| panic!("over"))
    else {
        panic!("not a commander question");
    };
    assert_eq!((asked_about, to), (commander, ZoneId::Hand(P1)));
    answer(&mut g, "Put Test Commander into the command zone");
    assert_eq!(zone_names(&g, ZoneId::Command), ["Test Commander"]);
    assert_eq!(g.state().commanders().unasked(), 0);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 701.8a, CR 608.2d, CR 701.23a: S1
fn channel_grove_destroys_and_offers_a_search() {
    let mut g = game();
    for land in [FOREST, ISLAND] {
        put(&mut g, land, P1, BF);
    }
    put_named(&mut g, "Test Tapland", P2, BF);
    // A basic land of P2's is no legal target.
    put(&mut g, ISLAND, P2, BF);
    stack_library(&mut g, P2, &["Test Bear", "Test Island", "Test Ogre"]);
    put_named(&mut g, "Test Channel Grove", P1, ZoneId::Hand(P1));
    answer(&mut g, "Activate Test Channel Grove ability 2");
    assert_eq!(asked(&g).0, "ChooseTarget");
    assert_eq!(g.option_labels(), ["Target Test Tapland (P2)"]);
    answer(&mut g, "Target Test Tapland (P2)");
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    pass_until(&mut g, |g| asked(g).0 != "Priority");
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Tapland"]);
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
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
    assert_eq!((d.player, d.cr.to_string()), (P2, "608.2d".to_owned()));
    answer(&mut g, "Yes");
    assert_eq!(asked(&g).0, "ChooseCard");
    answer(&mut g, "Find Test Island");
    let lands: Vec<String> = g
        .state()
        .zone(BF)
        .iter()
        .filter_map(|id| g.state().object(*id))
        .filter(|o| o.controller() == P2)
        .map(|o| g.pool().card_name(o.card()).to_owned())
        .collect();
    assert_eq!(lands, ["Test Island", "Test Island"]);
    assert!(
        g.events()
            .iter()
            .any(|e| matches!(e, Event::Shuffled { player: P2 })),
        "no shuffle"
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

// ---- a mana ability that works from a hand (CR 113.6m, CR 605.1a) -----------

#[test] // CR 113.6m, CR 605.3b, CR 406.1: S1
fn spirit_guide_adds_mana_from_the_hand() {
    let mut g = game();
    let guide = put_named(&mut g, "Test Spirit Guide", P1, ZoneId::Hand(P1));
    assert_eq!(
        g.option_labels(),
        ["Pass", "Activate Test Spirit Guide for {G}"]
    );
    assert!(!pays(&g, P1, guide));
    let from = g.events().len();
    answer(&mut g, "Activate Test Spirit Guide for {G}");
    // Exiled with no question, the mana added, and P1 keeps priority.
    assert_eq!(asked(&g).0, "Priority");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 0, 1, 0]);
    assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Spirit Guide"]);
    let exiled = g.state().zone(ZoneId::Exile)[0];
    let events = &g.events()[from..];
    assert!(events.iter().any(|e| matches!(
        e,
        Event::ZoneChange { old, new, from: ZoneId::Hand(P1), to: ZoneId::Exile, .. }
            if *old == guide && *new == exiled
    )));
    // `ManaAdded` has no source in mettle-core; there is no {T}, so nothing
    // was tapped for mana.
    assert!(events.iter().any(|e| matches!(
        e,
        Event::ManaAdded {
            player: P1,
            mana: [0, 0, 0, 0, 1, 0]
        }
    )));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::TappedForMana { .. }))
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 605.3a, G4: no payment plan or manual step uses it
fn spirit_guide_is_no_payment_source() {
    let mut g = game();
    put(&mut g, FOREST, P1, BF);
    put_named(&mut g, "Test Spirit Guide", P1, ZoneId::Hand(P1));
    put_named(&mut g, "Test Bear", P1, ZoneId::Hand(P1));
    // {1}{G} needs the Guide's mana first (CR 605.3a), so it can't be cast.
    assert!(!offered(&g, "Cast Test Bear"), "{:?}", g.option_labels());
    answer(&mut g, "Activate Test Spirit Guide for {G}");
    answer(&mut g, "Cast Test Bear");
    assert_eq!(asked(&g).0, "PayMana");
    let labels = g.option_labels();
    assert!(
        !labels.iter().any(|l| l.contains("Spirit Guide")),
        "{labels:?}"
    );
    answer(&mut g, "Pay manually");
    let labels = g.option_labels();
    assert!(
        !labels.iter().any(|l| l.contains("Spirit Guide")),
        "{labels:?}"
    );
}

#[test] // CR 702.61a; decided 3 of plan E4g (CR 702.61b is plan E4i's)
fn spirit_guide_is_not_offered_under_split_second() {
    let mut g = game();
    let guide = put_named(&mut g, "Test Spirit Guide", P1, ZoneId::Hand(P1));
    put_named(&mut g, "Test Split Second", P2, ZoneId::Stack);
    assert_eq!(asked(&g).0, "Priority");
    assert!(!offered(&g, "Activate Test Spirit Guide for {G}"));
    let action = Action::ActivateMana {
        source: guide,
        ability: ability_of(&g, guide, 0),
    };
    assert_eq!(g.check_action(P1, &action), [Refusal::SplitSecond]);
}

#[test] // CR 101.2, CR 109.2: decided 3 of plan E4g (a card in a hand is no permanent)
fn a_hand_ability_is_not_stopped_by_cant_activate() {
    let mut g = main_phase_in(e4g(), 2, vec![WASTES; 20]);
    // P1 with priority in P2's upkeep.
    pass_until(&mut g, |g| {
        g.state().turn().active() == P2
            && g.state().turn().step() == Step::Upkeep
            && g.pending()
                .is_some_and(|d| d.player == P1 && d.kind.tag() == "Priority")
    });
    put_named(&mut g, "Test Abolisher", P2, BF);
    let rock = put_named(&mut g, "Test Rock", P1, BF);
    put_named(&mut g, "Test Spirit Guide", P1, ZoneId::Hand(P1));
    assert!(
        offered(&g, "Activate Test Spirit Guide for {G}"),
        "{:?}",
        g.option_labels()
    );
    assert!(!g.option_labels().iter().any(|l| l.contains("Test Rock")));
    let tap = Action::ActivateMana {
        source: rock,
        ability: ability_of(&g, rock, 0),
    };
    assert!(
        g.check_action(P1, &tap)
            .iter()
            .any(|r| matches!(r, Refusal::CantActivate { .. }))
    );
    answer(&mut g, "Activate Test Spirit Guide for {G}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 0, 1, 0]);
}

// ---- a mana ability with a condition (CR 602.5, CR 602.1b) ------------------

#[test] // CR 602.5, CR 602.1b: decided 5 of plan E4g, S3
fn metal_mox_needs_three_artifacts() {
    let mut g = game();
    let mox = put_named(&mut g, "Test Metal Mox", P1, BF);
    put_named(&mut g, "Test Rock", P1, BF);
    put_named(&mut g, "Test Bear", P1, ZoneId::Hand(P1));
    // Two artifacts: neither offered nor a payment source.
    assert!(!offered(&g, "Tap Test Metal Mox for mana"));
    assert!(!pays(&g, P1, mox));
    let action = Action::ActivateMana {
        source: mox,
        ability: ability_of(&g, mox, 0),
    };
    assert_eq!(g.check_action(P1, &action), [Refusal::ConditionFalse]);
    // Without the Mox, {1}{G} has no green.
    assert!(!offered(&g, "Cast Test Bear"));
    // A third artifact; the Mox counts itself.
    put_named(&mut g, "Test Petal", P1, BF);
    assert!(
        offered(&g, "Tap Test Metal Mox for mana"),
        "{:?}",
        g.option_labels()
    );
    assert!(pays(&g, P1, mox));
    answer(&mut g, "Cast Test Bear");
    assert_eq!(asked(&g).0, "PayMana");
    let labels = g.option_labels();
    assert!(
        labels.iter().any(|l| l.contains("Test Metal Mox")),
        "{labels:?}"
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

// ---- a mana ability activated only as an instant (CR 602.5e) ----------------

#[test] // CR 602.5e, CR 701.9a, CR 701.21a, CR 400.7j: S3, S4
fn lens_discards_the_hand_and_sacrifices_itself() {
    let mut g = game();
    let lens = put_named(&mut g, "Test Lens", P1, BF);
    put_named(&mut g, "Test Bear", P1, ZoneId::Hand(P1));
    put_named(&mut g, "Test Ogre", P1, ZoneId::Hand(P1));
    assert!(!pays(&g, P1, lens));
    let from = g.events().len();
    answer(&mut g, "Activate Test Lens for mana");
    assert_eq!(
        zone_names(&g, ZoneId::Graveyard(P1)),
        ["Test Bear", "Test Ogre", "Test Lens"]
    );
    let events = &g.events()[from..];
    let order: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded { .. } => Some("Discarded"),
            Event::Sacrificed { .. } => Some("Sacrificed"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["Discarded", "Discarded", "Sacrificed"]);
    // The color is asked of the Lens in the graveyard (CR 400.7j).
    assert_eq!(asked(&g), ("ChooseMana", P1, "106.4".to_owned()));
    let graveyard_lens = g.state().zone(ZoneId::Graveyard(P1))[2];
    let Some(DecisionKind::ChooseMana { source, .. }) = g.pending().map(|d| d.kind.clone()) else {
        panic!("no ChooseMana");
    };
    assert_eq!(source, graveyard_lens);
    assert_eq!(
        g.option_labels(),
        [
            "Add {W}{W}{W}",
            "Add {U}{U}{U}",
            "Add {B}{B}{B}",
            "Add {R}{R}{R}",
            "Add {G}{G}{G}",
        ]
    );
    answer(&mut g, "Add {R}{R}{R}");
    assert_eq!(mana_pool(&g, P1), [0, 0, 0, 3, 0, 0]);
    assert_eq!(asked(&g).0, "Priority");
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 602.5e, CR 702.61b, G4
fn lens_works_with_an_empty_hand_and_under_split_second() {
    let mut g = game();
    put_named(&mut g, "Test Lens", P1, BF);
    // An empty hand is discarded all the same (CR 701.9a).
    assert!(
        offered(&g, "Activate Test Lens for mana"),
        "{:?}",
        g.option_labels()
    );
    put_named(&mut g, "Test Split Second", P2, ZoneId::Stack);
    assert_eq!(g.option_labels(), ["Pass", "Activate Test Lens for mana"]);
    // Not a payment source: it is no {T}-only ability.
    for land in [ISLAND, FOREST] {
        put(&mut g, land, P1, BF);
    }
    pass_until_resolved(&mut g);
    put_named(&mut g, "Test Bear", P1, ZoneId::Hand(P1));
    answer(&mut g, "Cast Test Bear");
    let labels = g.option_labels();
    assert!(
        !labels.iter().any(|l| l.contains("Test Lens")),
        "{labels:?}"
    );
}
