//! Tainted Pact (H15): the top card of its controller's library is exiled,
//! and they may put it into their hand unless an earlier card exiled this
//! way has its name; this repeats until a card is taken, a name repeats or
//! the library is empty. No random numbers (the old engine's
//! `tainted_pact_step`, `effects.rs:3147`, and its answer, `effects.rs:735`).
//!
//! Two steps (decided 4 and 8): with no `object` the step exiles, and with
//! one it only asks about that card. So asking again after a concession
//! asks about the same card and exiles nothing more. KD-4: the old engine
//! runs its one step again there, which exiles the next card (a debug build
//! of it stops at the `debug_assert` in `tainted_pact_step`).

use smallvec::SmallVec;

use super::{EscapeFrame, TAINTED_PACT};
use crate::card::effect::Dest;
use crate::cr;
use crate::decision::{DecisionKind, OptionalKind, PendingDecision};
use crate::game::Game;
use crate::procs::effect::{EffectTask, Flow, Frame};
use crate::state::{GameObject, ZoneId};

/// The first step exiles; nothing is exiled yet.
pub(super) fn start(_: &mut Game, t: &mut EffectTask) {
    t.frames.push(Frame::Escape(EscapeFrame {
        id: TAINTED_PACT,
        defs: SmallVec::new(),
        object: None,
    }));
}

/// Exiles the next card, or asks about the card just exiled.
pub(super) fn step(g: &mut Game, t: &mut EffectTask, f: EscapeFrame) -> Flow {
    match f.object {
        None => {
            exile_top(g, t, f);
            Flow::Continue
        }
        // CR 608.2d: the controller chooses whether to take the card.
        Some(card) => {
            let who = t.ctx.controller;
            let kind = DecisionKind::Optional {
                source: card,
                kind: OptionalKind::May,
            };
            g.effect_ask(t, Frame::Escape(f), who, kind, cr::RESOLUTION_CHOICE)
        }
    }
}

/// Exiles the top card of the controller's library. Unless an earlier card
/// exiled this way has its name, the next step asks about it; otherwise,
/// or with the library empty, the process ends. A pool refuses two
/// definitions with one name, so the same name is the same definition
/// (CR 201.2a).
fn exile_top(g: &mut Game, t: &mut EffectTask, mut f: EscapeFrame) {
    let who = t.ctx.controller;
    let Some(&top) = g.state().zone(ZoneId::Library(who)).last() else {
        return;
    };
    let Some(card) = g.state().object(top).map(GameObject::card) else {
        return;
    };
    let Some(exiled) = g.place(&mut t.ctx, top, Dest::Exile, who) else {
        return;
    };
    if f.defs.contains(&card) {
        return;
    }
    f.defs.push(card);
    f.object = Some(exiled);
    t.frames.push(Frame::Escape(f));
}

/// Yes: the card goes to its owner's hand (the controller's: it came from
/// their library, CR 400.3), and the process ends. No: the next card.
pub(super) fn answer(
    g: &mut Game,
    t: &mut EffectTask,
    f: EscapeFrame,
    _: &PendingDecision,
    option: usize,
) {
    match f.object {
        Some(card) if option == 1 => {
            let who = t.ctx.controller;
            g.place(&mut t.ctx, card, Dest::Hand, who);
        }
        _ => {
            let next = EscapeFrame { object: None, ..f };
            t.frames.push(Frame::Escape(next));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{P1, answer, asked, cast_resolve, game, library_top_first, moves};
    use crate::decision::{DecisionKind, OptionalKind};
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{GameObject, ZoneId};
    use crate::testing::{BOLT, SWAMP, WALL, def, stack_library, zone_names};

    const P3: PlayerId = PlayerId(2);

    /// `players` players; P1's library is `top_first` (the first on top),
    /// and P1 casts Parity Pact; everyone passes until it resolves.
    fn pact(players: usize, top_first: &[&str]) -> Game {
        let mut g = game(players);
        stack_library(&mut g, P1, top_first);
        cast_resolve(&mut g, "Parity Pact", &[SWAMP; 2]);
        g
    }

    /// The card of the object the pending "you may" is about, which is in exile.
    fn asked_about(g: &Game) -> Option<String> {
        let Some(DecisionKind::Optional {
            source,
            kind: OptionalKind::May,
        }) = g.pending().map(|d| &d.kind)
        else {
            return None;
        };
        assert_eq!(g.state().zone_of(*source), Some(ZoneId::Exile));
        let card = g.state().object(*source).map(GameObject::card)?;
        Some(g.pool().card_name(card).to_owned())
    }

    fn priority(g: &Game) -> Option<(&'static str, PlayerId)> {
        g.pending().map(|d| (d.kind.tag(), d.player))
    }

    #[test] // H15, CR 608.2d, CR 201.2a
    fn tainted_pact_exiles_until_a_repeated_name_or_a_yes() {
        let pact_card = def("Parity Pact");
        let (library, exile) = (ZoneId::Library(P1), ZoneId::Exile);
        let top = ["Test Bolt", "Test Wall", "Test Bolt"];

        // No, no: the second Bolt shares a name, so it is exiled unasked.
        let mut g = pact(2, &top);
        assert_eq!(asked(&g), (P1, "Optional", "608.2d".to_owned(), true));
        assert_eq!(g.option_labels(), ["No", "Yes"]);
        assert_eq!(asked_about(&g).as_deref(), Some("Test Bolt"));
        assert_eq!(zone_names(&g, exile), ["Test Bolt"]);
        answer(&mut g, "No");
        assert_eq!(asked_about(&g).as_deref(), Some("Test Wall"));
        assert_eq!(zone_names(&g, exile), ["Test Bolt", "Test Wall"]);
        answer(&mut g, "No");
        assert_eq!(priority(&g), Some(("Priority", P1)));
        assert_eq!(zone_names(&g, exile), top);
        assert!(library_top_first(&g, P1).is_empty());
        assert_eq!(
            moves(&g, pact_card),
            [
                (BOLT, library, exile),
                (WALL, library, exile),
                (BOLT, library, exile),
                (pact_card, ZoneId::Stack, ZoneId::Graveyard(P1)),
            ]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

        // Yes: the card goes to the hand, and nothing more is exiled.
        let mut g = pact(2, &top);
        let hand = zone_names(&g, ZoneId::Hand(P1)).len();
        answer(&mut g, "Yes");
        assert_eq!(priority(&g), Some(("Priority", P1)));
        assert_eq!(zone_names(&g, ZoneId::Hand(P1)).len(), hand + 1);
        assert!(zone_names(&g, exile).is_empty());
        assert_eq!(library_top_first(&g, P1), ["Test Wall", "Test Bolt"]);
        assert_eq!(
            moves(&g, pact_card),
            [
                (BOLT, library, exile),
                (BOLT, exile, ZoneId::Hand(P1)),
                (pact_card, ZoneId::Stack, ZoneId::Graveyard(P1)),
            ]
        );

        // No with the library empty: the process ends (CR 609.3).
        let mut g = pact(2, &["Test Wall"]);
        answer(&mut g, "No");
        assert_eq!(priority(&g), Some(("Priority", P1)));
        assert_eq!(zone_names(&g, exile), ["Test Wall"]);
    }

    /// KD-4: the old engine runs the asking step again after a concession
    /// and exiles the next card; the step that asks only asks (decided 4, 8).
    #[test] // KD-4, Q55, CR 800.4a
    fn tainted_pact_asked_again_after_a_concession_exiles_nothing_more() {
        let mut g = pact(3, &["Test Bolt", "Test Wall", "Test Bolt"]);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let first = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(asked_about(&g).as_deref(), Some("Test Bolt"));
        let library = library_top_first(&g, P1);
        assert!(g.concede(P3));
        let again = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (again.player, &again.kind, again.cr),
            (first.player, &first.kind, first.cr)
        );
        assert!(again.id.0 > first.id.0);
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Bolt"]);
        assert_eq!(library_top_first(&g, P1), library);
        answer(&mut g, "No");
        assert_eq!(asked_about(&g).as_deref(), Some("Test Wall"));
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Bolt", "Test Wall"]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
