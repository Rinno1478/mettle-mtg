//! Shock lands (decided 11 of plan E4f): a land's own "instead", as it is
//! played (CR 614.1c, CR 614.12) or put onto the battlefield by an effect,
//! and the 2 life it may cost (CR 119.4). `tests/replacement.rs` puts an
//! ordinary land onto the battlefield tapped.

use crate::decision::{DecisionKind, OptionalKind};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{GameObject, PlayerState, ZoneId};
use crate::testing::{
    FOREST, MURDER, PLAINS, cast, choose, main_phase_in, pass_until_resolved, put, shock_pool,
    stack_library,
};

const P1: PlayerId = PlayerId(0);

/// P1 in their first main phase, with `life` life.
fn table(life: i64) -> Game {
    let mut g = main_phase_in(shock_pool(), 2, vec![MURDER; 20]);
    let now = g.state().player(P1).map_or(0, PlayerState::life);
    g.state_mut().player_mut(P1).add_life(life - now);
    g
}

/// Puts the card `name` into P1's `zone`.
fn give(g: &mut Game, name: &str, zone: ZoneId) -> ObjectId {
    let card = g
        .pool()
        .by_name(name)
        .unwrap_or_else(|| panic!("no {name:?}"));
    put(g, card, P1, zone)
}

/// Who is asked the "if you do", about what, and the rule.
fn asked(g: &Game) -> Option<(PlayerId, ObjectId, String)> {
    let d = g.pending()?;
    match d.kind {
        DecisionKind::Optional {
            source,
            kind: OptionalKind::IfDoes,
        } => Some((d.player, source, d.cr.to_string())),
        _ => None,
    }
}

fn life(g: &Game) -> i64 {
    g.state().player(P1).map_or(0, PlayerState::life)
}

fn lands_played(g: &Game) -> u32 {
    g.state().player(P1).map_or(0, PlayerState::lands_played)
}

/// The permanents named `name` and whether each is tapped.
fn on_battlefield(g: &Game, name: &str) -> Vec<(ObjectId, bool)> {
    g.state()
        .zone(ZoneId::Battlefield)
        .iter()
        .filter_map(|&id| g.state().object(id).map(|o| (id, o)))
        .filter(|(_, o)| g.pool().card_name(o.card()) == name)
        .map(|(id, o)| (id, GameObject::tapped(o)))
        .collect()
}

/// The source of each `Replaced` in `events`.
fn replaced(events: &[Event]) -> Vec<ObjectId> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Replaced { source, .. } => Some(*source),
            _ => None,
        })
        .collect()
}

fn sound(g: &Game) {
    g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

/// P1 with `life` life plays Test Cinder Vent from hand. The game, the card
/// in hand's id and where the events of the play begin.
fn played(life: i64) -> (Game, ObjectId, usize) {
    let mut g = table(life);
    let card = give(&mut g, "Test Cinder Vent", ZoneId::Hand(P1));
    let from = g.events().len();
    choose(&mut g, "Play Test Cinder Vent");
    (g, card, from)
}

#[test] // CR 305.1, CR 608.2d, CR 614.1c, CR 119.4
fn a_played_shock_asks_to_pay_two_life() {
    for (answer, tapped, left) in [("Yes", false, 18), ("No", true, 20)] {
        let (mut g, card, from) = played(20);
        assert!(
            matches!(
                g.events()[from..],
                [
                    Event::Replaced { source, .. },
                    Event::LandPlayed { player: P1, object },
                ] if source == card && object == card
            ),
            "{:?}",
            &g.events()[from..]
        );
        assert_eq!(asked(&g), Some((P1, card, "608.2d".to_owned())));
        assert_eq!(g.option_labels(), ["No", "Yes"]);
        assert_eq!(lands_played(&g), 1);
        sound(&g);

        let from = g.events().len();
        choose(&mut g, answer);
        let events = &g.events()[from..];
        let moved = |e: &Event| matches!(e, Event::ZoneChange { old, to: ZoneId::Battlefield, .. } if *old == card);
        if answer == "Yes" {
            assert!(
                matches!(events, [Event::LifeLost { player: P1, amount: 2 }, e] if moved(e)),
                "{events:?}"
            );
        } else {
            // No `Tapped`: it never was untapped there.
            assert!(matches!(events, [e] if moved(e)), "{events:?}");
        }
        let vents = on_battlefield(&g, "Test Cinder Vent");
        assert_eq!(vents.iter().map(|v| v.1).collect::<Vec<_>>(), [tapped]);
        assert_eq!((life(&g), lands_played(&g)), (left, 1));
        sound(&g);
    }
}

/// The play was replaced and counted, nothing was asked or paid, and the
/// land is in tapped.
fn entered_tapped_unasked(g: &Game, card: ObjectId, from: usize, left: i64) {
    let events = &g.events()[from..];
    assert!(
        matches!(
            events,
            [
                Event::Replaced { .. },
                Event::LandPlayed { object, .. },
                Event::ZoneChange { old, .. },
            ] if *object == card && *old == card
        ),
        "{events:?}"
    );
    assert_eq!(asked(g), None);
    let vents = on_battlefield(g, "Test Cinder Vent");
    assert_eq!(vents.iter().map(|v| v.1).collect::<Vec<_>>(), [true]);
    assert_eq!((life(g), lands_played(g)), (left, 1));
    sound(g);
}

#[test] // CR 119.4, CR 119.8
fn a_shock_without_life_to_pay_enters_tapped() {
    let (g, card, from) = played(1);
    entered_tapped_unasked(&g, card, from, 1);

    // Test Shelter: the life total can't change.
    let mut g = table(20);
    give(&mut g, "Test Shelter", ZoneId::Hand(P1));
    put(&mut g, PLAINS, P1, ZoneId::Battlefield);
    cast(&mut g, "Test Shelter", &[]);
    pass_until_resolved(&mut g);
    let card = give(&mut g, "Test Cinder Vent", ZoneId::Hand(P1));
    let from = g.events().len();
    choose(&mut g, "Play Test Cinder Vent");
    entered_tapped_unasked(&g, card, from, 20);
}

/// P1 casts `seeker` with the two shock lands on top of the library and
/// finds `find`; the game and where the events begin.
fn searched(seeker: &str, find: &str) -> (Game, usize) {
    let mut g = table(20);
    stack_library(&mut g, P1, &["Test Cinder Vent", "Test Tide Gate"]);
    give(&mut g, seeker, ZoneId::Hand(P1));
    put(&mut g, FOREST, P1, ZoneId::Battlefield);
    cast(&mut g, seeker, &[]);
    let from = g.events().len();
    pass_until_resolved(&mut g);
    choose(&mut g, find);
    (g, from)
}

#[test] // CR 614.12, CR 608.2d
fn a_shock_put_by_an_effect_is_asked_after_the_effect() {
    let (mut g, from) = searched("Test Twin Seeker", "Find Test Cinder Vent");
    choose(&mut g, "Find Test Tide Gate");
    let events = &g.events()[from..];
    let [vent, gate] = replaced(events)[..] else {
        panic!("two replaced moves: {events:?}");
    };
    // The whole effect ran first, its shuffle included.
    let at = |f: &dyn Fn(&Event) -> bool| events.iter().position(f);
    let shuffled = at(&|e| matches!(e, Event::Shuffled { .. }));
    let second = at(&|e| matches!(e, Event::Replaced { source, .. } if *source == gate));
    assert!(second.is_some() && second < shuffled, "{events:?}");
    assert!(on_battlefield(&g, "Test Cinder Vent").is_empty());
    // The later one is asked first. Neither is a land play.
    assert_eq!(asked(&g), Some((P1, gate, "608.2d".to_owned())));
    sound(&g);
    choose(&mut g, "Yes");
    assert_eq!(asked(&g), Some((P1, vent, "608.2d".to_owned())));
    choose(&mut g, "No");
    let tapped = |name| {
        on_battlefield(&g, name)
            .iter()
            .map(|v| v.1)
            .collect::<Vec<_>>()
    };
    assert_eq!(tapped("Test Tide Gate"), [false]);
    assert_eq!(tapped("Test Cinder Vent"), [true]);
    assert_eq!((life(&g), lands_played(&g)), (18, 0));
    sound(&g);
}

#[test] // CR 614.1c, CR 616.1f, decided 11 of plan E4f
fn an_outer_tapped_move_keeps_the_shock_tapped() {
    for (answer, left) in [("Yes", 18), ("No", 20)] {
        let (mut g, _) = searched("Test Sunken Seeker", "Find Test Cinder Vent");
        assert!(asked(&g).is_some(), "{:?}", g.option_labels());
        let from = g.events().len();
        choose(&mut g, answer);
        let vents = on_battlefield(&g, "Test Cinder Vent");
        assert_eq!(vents.iter().map(|v| v.1).collect::<Vec<_>>(), [true]);
        assert!(
            !g.events()[from..]
                .iter()
                .any(|e| matches!(e, Event::Tapped { .. }))
        );
        assert_eq!(life(&g), left);
        sound(&g);
    }
}
