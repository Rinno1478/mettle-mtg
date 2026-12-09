//! What a player's view shows (design 5.7, 5.8), and the invariants through games.

mod common;

use common::*;
use mettle_core::{DecisionKind, GameLimits, ZoneId};

#[test]
fn other_hands_and_libraries_are_hidden() {
    let g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ));
    let v = g.view(P1);
    assert!(v.zone(ZoneId::Hand(P2)).is_none() && v.zone(ZoneId::Library(P1)).is_none());
    assert!(
        g.state()
            .zone(ZoneId::Hand(P2))
            .iter()
            .all(|id| !v.can_see(*id) && v.object(*id).is_none())
    );
    assert!(
        g.state()
            .zone(ZoneId::Hand(P1))
            .iter()
            .all(|id| v.can_see(*id) && v.object(*id).is_some())
    );
    assert_eq!(v.hand(), g.state().zone(ZoneId::Hand(P1)));
    assert!(
        g.state()
            .zone(ZoneId::Library(P1))
            .iter()
            .all(|id| !v.can_see(*id))
    );
    let p2 = v.player(P2).unwrap_or_else(|| panic!("no seat P2"));
    assert_eq!((p2.hand_count, p2.library_count), (7, 33));
    assert!(g.audit_view(P1).is_ok() && g.audit_view(P2).is_ok());
}

#[test]
fn a_views_debug_text_names_no_hidden_card() {
    // P1's deck is all Test Forest, P2's all Test Island: P2's hand and both
    // libraries hold cards P1 may not know (CR 400.2, CR 401.2), and Debug
    // must not print them, nor any other card of the pool.
    let g = new_game(&setup(
        vec![same(FOREST, 40), same(ISLAND, 40)],
        Some(P1),
        GameLimits::default(),
    ));
    let texts = [format!("{:?}", g.view(P1)), format!("{:?}", g.share(P1))];
    for text in &texts {
        for name in [
            "Test Plains",
            "Test Island",
            "Test Swamp",
            "Test Mountain",
            "Test Forest",
            "Test Wastes",
        ] {
            assert!(!text.contains(name), "{name} in {text}");
        }
        assert!(
            !text.contains("DefId") && !text.contains("knowledge"),
            "{text}"
        );
        // It still says whose view it is.
        assert!(text.contains("me: PlayerId(0)"), "{text}");
    }
}

#[test]
fn only_the_decider_gets_option_labels() {
    let g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ));
    assert_eq!(g.view(P1).option_label(1), Some("Mulligan".to_owned()));
    assert_eq!(g.view(P2).option_label(1), None);
}

#[test]
fn a_bottomed_card_is_known_to_its_owner_until_the_next_shuffle() {
    let mut g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ));
    g.apply_option(1).unwrap_or_else(|e| panic!("{e}")); // P1 mulligans
    g.apply_option(0).unwrap_or_else(|e| panic!("{e}")); // P2 keeps
    g.apply_option(3).unwrap_or_else(|e| panic!("{e}")); // P1 bottoms the fourth card
    let bottom = g.state().zone(ZoneId::Library(P1))[0];
    assert!(g.view(P1).can_see(bottom) && !g.view(P2).can_see(bottom));
    assert!(g.audit_view(P1).is_ok() && g.audit_view(P2).is_ok());

    // P1 mulligans again (the shuffle forgets the first card) and bottoms two.
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    assert_eq!(d.kind, DecisionKind::Mulligan { mulligans_taken: 1 });
    g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
    let mut bottomed = Vec::new();
    while g
        .pending()
        .is_some_and(|d| matches!(d.kind, DecisionKind::BottomCard { .. }))
    {
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        bottomed.push(g.state().zone(ZoneId::Library(P1))[0]);
    }
    assert_eq!(bottomed.len(), 2);
    let mut known: Vec<_> = g
        .state()
        .zone(ZoneId::Library(P1))
        .iter()
        .copied()
        .filter(|id| g.view(P1).can_see(*id))
        .collect();
    known.sort();
    bottomed.sort();
    assert_eq!(known, bottomed);
    assert!(
        g.state()
            .zone(ZoneId::Library(P1))
            .iter()
            .all(|id| !g.view(P2).can_see(*id))
    );
}

#[test]
fn shared_view_is_portable_and_reads_like_the_borrowed_view() {
    fn portable<T: Send + Sync + 'static>(_: &T) {}
    let g = new_game(&setup(
        vec![mixed(40), mixed(40)],
        Some(P1),
        GameLimits::default(),
    ));
    let s = g.share(P1);
    portable(&s);
    assert_eq!(s.me(), P1);
    assert_eq!(s.view().player(P2), g.view(P1).player(P2));
    assert_eq!(s.view().hand().len(), g.view(P1).hand().len());
    assert_eq!(s.view().pending(), g.view(P1).pending());
}

#[test]
fn invariants_hold_through_games() {
    for seats in 2..=5usize {
        let mut g = new_game(&setup(
            vec![mixed(40); seats],
            Some(P1),
            GameLimits::default(),
        ));
        let all: Vec<_> = (0..seats).map(|i| mettle_core::PlayerId(i as u8)).collect();
        let check = |g: &mettle_core::Game| {
            g.check_invariants()
                .unwrap_or_else(|e| panic!("{seats} seats: {e}"));
            for p in &all {
                g.audit_view(*p)
                    .unwrap_or_else(|e| panic!("{seats} seats: {e}"));
            }
        };
        check(&g);
        while let Some(d) = g.pending() {
            let option = (d.id.0 % d.option_count() as u64) as u32;
            g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
            check(&g);
        }
        assert!(g.result().is_some());
    }
}

#[test]
fn check_invariants_leaves_the_game_unchanged() {
    let g = new_game(&setup(vec![mixed(40); 2], Some(P1), GameLimits::default()));
    let h = g.state_hash();
    assert!(g.check_invariants().is_ok());
    assert_eq!(g.state_hash(), h);
}
