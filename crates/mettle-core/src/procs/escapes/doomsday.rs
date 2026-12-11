//! Doomsday (H15): its controller searches their library and graveyard for
//! five cards, the rest are exiled, and the five go on top of the library in
//! the order the controller chooses. No random numbers, and neither
//! `Searched` nor `Revealed` is logged (the old engine's `doomsday`,
//! `effects.rs:3103`, and its end of the pick, `effects.rs:3749`).

use smallvec::SmallVec;

use super::DOOMSDAY;
use crate::card::effect::Dest;
use crate::decision::Purpose;
use crate::game::Game;
use crate::ids::ObjectId;
use crate::procs::effect::{AfterPick, EffectTask, Frame, Pick};
use crate::state::ZoneId;

/// The cards to search (CR 701.23a): the library from the bottom up, then
/// the graveyard from the oldest. Five are picked, one per decision, with
/// no Stop; with five or fewer, all are kept unasked (H5).
pub(super) fn start(g: &mut Game, t: &mut EffectTask) {
    let who = t.ctx.controller;
    let state = g.state();
    let candidates: SmallVec<[ObjectId; 8]> = state
        .zone(ZoneId::Library(who))
        .iter()
        .chain(state.zone(ZoneId::Graveyard(who)))
        .copied()
        .collect();
    t.frames.push(Frame::Pick(Pick::exact(
        who,
        Purpose::Search,
        candidates,
        5,
        AfterPick::Escape(DOOMSDAY),
    )));
}

/// The pick is done: the cards not picked are exiled now, in the
/// candidates' order; then the picked ones go on top of the library in the
/// order the controller chooses (CR 608.2d), the last one placed on top. A
/// card from the graveyard changes zones; one in the library only takes
/// its new place (H9).
pub(super) fn after_pick(g: &mut Game, t: &mut EffectTask, p: Pick) {
    let n = u32::try_from(p.picked.len()).unwrap_or(u32::MAX);
    let kept = p.picked.into_iter().collect();
    t.frames.push(Frame::Pick(Pick::exact(
        p.who,
        Purpose::PutOnTop,
        kept,
        n,
        AfterPick::Place(Dest::LibraryTop),
    )));
    for id in p.candidates {
        g.place(&mut t.ctx, id, Dest::Exile, p.who);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        P1, after_resolved, answer, asked, cast_resolve, game, library_top_first, moves,
    };
    use crate::decision::{DecisionKind, Purpose};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::DefId;
    use crate::state::{PlayerState, ZoneId};
    use crate::testing::{
        BOLT, FOREST, INSIGHT, ISLAND, MOUNTAIN, PLAINS, STUDY, SWAMP, WASTES, def, put, zone_names,
    };

    fn purpose(g: &Game) -> Option<Purpose> {
        match g.pending().map(|d| &d.kind) {
            Some(DecisionKind::ChooseCard { purpose, .. }) => Some(*purpose),
            _ => None,
        }
    }

    fn life(g: &Game) -> i64 {
        g.state().player(P1).map_or(0, PlayerState::life)
    }

    /// P1's library is `library` (the first card at the bottom) and their
    /// graveyard `graveyard` (the first card the oldest); P1 casts Parity
    /// Doomsday and everyone passes until it resolves.
    fn doomsday(library: &[DefId], graveyard: &[DefId]) -> Game {
        let mut g = game(2);
        for &card in library {
            put(&mut g, card, P1, ZoneId::Library(P1));
        }
        for &card in graveyard {
            put(&mut g, card, P1, ZoneId::Graveyard(P1));
        }
        cast_resolve(&mut g, "Parity Doomsday", &[SWAMP; 3]);
        g
    }

    /// Answers `Put on top {name}` for each name, checking that each
    /// question offers one card fewer than the last, from `first`.
    fn put_on_top(g: &mut Game, names: &[&str], first: usize) {
        for (i, name) in names.iter().enumerate() {
            assert_eq!(asked(g), (P1, "ChooseCard", "608.2d".to_owned(), false));
            assert_eq!(purpose(g), Some(Purpose::PutOnTop));
            assert_eq!(g.option_labels().len(), first - i, "{name}");
            answer(g, &format!("Put on top {name}"));
        }
    }

    #[test] // H15, CR 701.23a, CR 608.2d, CR 119.3
    fn doomsday_keeps_five_from_library_and_graveyard_on_top_and_exiles_the_rest() {
        let library = [PLAINS, ISLAND, MOUNTAIN, FOREST, WASTES, BOLT];
        let mut g = doomsday(&library, &[INSIGHT, STUDY]);
        // Library from the bottom up, then the graveyard from the oldest; no Stop.
        assert_eq!(asked(&g), (P1, "ChooseCard", "701.23a".to_owned(), false));
        assert_eq!(purpose(&g), Some(Purpose::Search));
        assert_eq!(
            g.option_labels(),
            [
                "Find Test Plains",
                "Find Test Island",
                "Find Test Mountain",
                "Find Test Forest",
                "Find Test Wastes",
                "Find Test Bolt",
                "Find Test Insight",
                "Find Test Study",
            ]
        );
        let found = [
            "Test Study",
            "Test Plains",
            "Test Bolt",
            "Test Insight",
            "Test Forest",
        ];
        for (i, name) in found.iter().enumerate() {
            assert_eq!(asked(&g), (P1, "ChooseCard", "701.23a".to_owned(), false));
            assert_eq!(g.option_labels().len(), 8 - i, "{name}");
            answer(&mut g, &format!("Find {name}"));
        }
        // The rest are exiled before the order is asked, in the candidates' order.
        assert_eq!(
            zone_names(&g, ZoneId::Exile),
            ["Test Island", "Test Mountain", "Test Wastes"]
        );
        // The five in the order found; the last one placed is on top.
        assert_eq!(
            g.option_labels(),
            found.map(|name| format!("Put on top {name}"))
        );
        put_on_top(
            &mut g,
            &["Test Plains", "Test Insight", "Test Study", "Test Forest"],
            5,
        );
        assert_eq!(
            library_top_first(&g, P1),
            [
                "Test Bolt",
                "Test Forest",
                "Test Study",
                "Test Insight",
                "Test Plains"
            ]
        );
        // CR 119.3: then half the life, rounded up.
        assert_eq!(life(&g), 10);
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
        // Only the graveyard cards change zones to go on top; cards already
        // in the library only take their new place (H9).
        let doomsday = def("Parity Doomsday");
        let (library, graveyard) = (ZoneId::Library(P1), ZoneId::Graveyard(P1));
        assert_eq!(
            moves(&g, doomsday),
            [
                (ISLAND, library, ZoneId::Exile),
                (MOUNTAIN, library, ZoneId::Exile),
                (WASTES, library, ZoneId::Exile),
                (INSIGHT, graveyard, library),
                (STUDY, graveyard, library),
                (doomsday, ZoneId::Stack, graveyard),
            ]
        );
        let events = after_resolved(&g, doomsday);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::Searched { .. } | Event::Revealed { .. })),
            "{events:?}"
        );
        assert!(
            matches!(
                events,
                [
                    ..,
                    Event::LifeLost {
                        player: P1,
                        amount: 10
                    },
                    Event::ZoneChange { .. }
                ]
            ),
            "{events:?}"
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // H15, H5
    fn doomsday_with_five_or_fewer_cards_asks_only_the_order() {
        let mut g = doomsday(&[PLAINS, ISLAND, BOLT], &[INSIGHT]);
        // All four are kept unasked; the order is asked three times.
        assert_eq!(
            g.option_labels(),
            [
                "Put on top Test Plains",
                "Put on top Test Island",
                "Put on top Test Bolt",
                "Put on top Test Insight",
            ]
        );
        put_on_top(&mut g, &["Test Bolt", "Test Plains", "Test Insight"], 4);
        assert_eq!(
            library_top_first(&g, P1),
            ["Test Island", "Test Insight", "Test Plains", "Test Bolt"]
        );
        assert!(zone_names(&g, ZoneId::Exile).is_empty());
        assert_eq!(life(&g), 10);
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
    }
}
