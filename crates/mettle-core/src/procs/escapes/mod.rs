//! Card-specific procedures, looked up by name (decided 13, design §5.3), so
//! no card name enters the core's enums. A card's IR names one with
//! `escape: {function: ..}`; `lower` turns the name into an [`EscapeId`],
//! and the effect runs the procedure's functions through [`ESCAPES`]. Each
//! procedure keeps the frames it pushes in the one shape [`EscapeFrame`],
//! and follows the effect task's promises (decided 4): a step that changes
//! the game pushes what comes next, and a step that asks only asks.

mod doomsday;
mod tainted_pact;

use smallvec::SmallVec;

use crate::decision::PendingDecision;
use crate::game::Game;
use crate::ids::{DefId, ObjectId};
use crate::procs::effect::{EffectTask, Flow, Pick};

/// A registered card-specific procedure: an index into [`ESCAPES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct EscapeId(pub(crate) u8);

/// Doomsday's place in [`ESCAPES`].
pub(crate) const DOOMSDAY: EscapeId = EscapeId(0);
/// Tainted Pact's place in [`ESCAPES`].
pub(crate) const TAINTED_PACT: EscapeId = EscapeId(1);

/// One card-specific procedure (design 5.3). The table is sorted by name.
#[derive(Debug)]
pub(crate) struct Escape {
    pub(crate) name: &'static str,
    /// Runs as the effect reaches the procedure: pushes its first frame.
    pub(crate) start: fn(&mut Game, &mut EffectTask),
    /// Runs one of its frames.
    pub(crate) step: fn(&mut Game, &mut EffectTask, EscapeFrame) -> Flow,
    /// The answer to the question one of its frames asked.
    pub(crate) answer: fn(&mut Game, &mut EffectTask, EscapeFrame, &PendingDecision, usize),
    /// The end of a pick it started with `AfterPick::Escape`.
    pub(crate) after_pick: fn(&mut Game, &mut EffectTask, Pick),
}

/// The registered procedures, sorted by name.
pub(crate) static ESCAPES: [Escape; 2] = [
    Escape {
        name: "doomsday",
        start: doomsday::start,
        step: no_step,
        answer: no_answer,
        after_pick: doomsday::after_pick,
    },
    Escape {
        name: "tainted_pact",
        start: tainted_pact::start,
        step: tainted_pact::step,
        answer: tainted_pact::answer,
        after_pick: no_pick,
    },
];

/// The old engine's other escapes. They need triggers, so plan E4 brings
/// them; `lower` refuses them with that plan (decided 13).
pub(crate) const PLAN_E4: [&str; 3] = ["suspend_haste", "suspend_upkeep", "sylvan_library"];

/// A step of a card-specific procedure (decided 13): which one, and what it
/// keeps between steps. Tainted Pact keeps the cards exiled so far in
/// `defs` and the card it asks about in `object`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct EscapeFrame {
    pub(crate) id: EscapeId,
    pub(crate) defs: SmallVec<[DefId; 4]>,
    pub(crate) object: Option<ObjectId>,
}

/// The procedure registered under `name`, if any: a binary search of the
/// table, done once as a card lowers.
pub(crate) fn lookup(name: &str) -> Option<EscapeId> {
    let i = ESCAPES.binary_search_by(|e| e.name.cmp(name)).ok()?;
    u8::try_from(i).ok().map(EscapeId)
}

/// The procedure `id` names.
pub(crate) fn procedure(id: EscapeId) -> &'static Escape {
    &ESCAPES[usize::from(id.0)]
}

/// For a procedure that pushes no frame of its own.
fn no_step(_: &mut Game, _: &mut EffectTask, _frame: EscapeFrame) -> Flow {
    unreachable!("an escape frame of a procedure that pushes none")
}

/// For a procedure that pushes no frame of its own, so asks nothing itself.
fn no_answer(_: &mut Game, _: &mut EffectTask, _frame: EscapeFrame, _: &PendingDecision, _: usize) {
    unreachable!("an answer to a procedure that asks nothing itself")
}

/// For a procedure that starts no pick.
fn no_pick(_: &mut Game, _: &mut EffectTask, _pick: Pick) {
    unreachable!("the end of a pick from a procedure that starts none")
}

#[cfg(test)]
mod tests {
    use super::{DOOMSDAY, ESCAPES, EscapeId, PLAN_E4, TAINTED_PACT, lookup, procedure};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, PlayerId};
    use crate::state::ZoneId;
    use crate::testing::{
        MURDER, cast, choose, def, e3, main_phase_in, pass_until_resolved, put, zone_names,
    };

    pub(super) const P1: PlayerId = PlayerId(0);

    #[test] // decided 13: sorted by name, an id is the place in the table
    fn the_registry_finds_each_procedure_by_name() {
        assert!(ESCAPES.windows(2).all(|w| w[0].name < w[1].name));
        assert_eq!(lookup("doomsday"), Some(EscapeId(0)));
        assert_eq!(lookup("tainted_pact"), Some(EscapeId(1)));
        assert_eq!(procedure(DOOMSDAY).name, "doomsday");
        assert_eq!(procedure(TAINTED_PACT).name, "tainted_pact");
        // The old engine's other three wait for plan E4's triggers.
        for name in PLAN_E4.into_iter().chain(["nope", ""]) {
            assert_eq!(lookup(name), None, "{name}");
        }
    }

    /// `players` players with decks just big enough that P1's library is
    /// empty in turn 1's main phase: seven cards with two players (P1 skips
    /// the draw, CR 103.8a), eight with more (CR 103.8c).
    pub(super) fn game(players: usize) -> Game {
        let deck = if players == 2 { 7 } else { 8 };
        let g = main_phase_in(e3(), players, vec![MURDER; deck]);
        assert!(g.state().zone(ZoneId::Library(P1)).is_empty());
        g
    }

    /// P1 casts `card` (put into their hand) with `lands` in play, and
    /// everyone passes until it resolves.
    pub(super) fn cast_resolve(g: &mut Game, card: &str, lands: &[DefId]) {
        put(g, def(card), P1, ZoneId::Hand(P1));
        for land in lands {
            put(g, *land, P1, ZoneId::Battlefield);
        }
        cast(g, card, &[]);
        pass_until_resolved(g);
    }

    /// Checks that the pending decision asks the same when asked again
    /// (Q55), then applies the option with this label.
    pub(super) fn answer(g: &mut Game, label: &str) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(g, label);
    }

    /// The pending decision's player, tag, rule and whether option 0 declines.
    pub(super) fn asked(g: &Game) -> (PlayerId, &'static str, String, bool) {
        let d = g.pending().unwrap_or_else(|| panic!("the game is over"));
        (d.player, d.kind.tag(), d.cr.to_string(), d.has_decline())
    }

    /// The events after the `Resolved` of `card`.
    pub(super) fn after_resolved(g: &Game, card: DefId) -> &[Event] {
        let at = g
            .events()
            .iter()
            .position(|e| matches!(e, Event::Resolved { card: c, .. } if *c == card))
            .unwrap_or_else(|| panic!("{card:?} did not resolve: {:?}", g.events()));
        &g.events()[at + 1..]
    }

    /// Each zone change after `card` resolved: the card, from, to.
    pub(super) fn moves(g: &Game, card: DefId) -> Vec<(DefId, ZoneId, ZoneId)> {
        after_resolved(g, card)
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange { card, from, to, .. } => Some((*card, *from, *to)),
                _ => None,
            })
            .collect()
    }

    /// The names of `p`'s library, top first.
    pub(super) fn library_top_first(g: &Game, p: PlayerId) -> Vec<String> {
        let mut v = zone_names(g, ZoneId::Library(p));
        v.reverse();
        v
    }
}
