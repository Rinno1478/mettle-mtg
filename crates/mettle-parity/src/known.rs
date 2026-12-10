//! Known differences: places where mettle-core follows the Comprehensive Rules
//! and the old engine does not. Each one is listed with its rule; a divergence
//! that matches none of them is a bug to fix.

use crate::run::{Divergence, DivergenceKind, Input, Owner};
use crate::snapshot::{DecisionDetail, DecisionSnapshot, PublicSummary};

/// One explained difference and how to recognise its divergence.
#[derive(Debug, Clone, Copy)]
pub struct KnownDifference {
    pub id: &'static str,
    pub cr: &'static str,
    pub summary: &'static str,
    pub matches: fn(&Divergence) -> bool,
}

/// Every explained difference.
pub const KNOWN: &[KnownDifference] = &[KD_1, KD_2, KD_3, KD_4];

/// KD-1. The old engine begins turn 1 with the starting player even if they
/// conceded before it, so nobody really takes that turn and every later turn
/// number is one too high. mettle-core begins it with the next player still in
/// the game (CR 800.4k). Recognised only as that: a state difference on turn 1 in
/// which the old active player has left, the new one is the next player in
/// the game after them, and nothing else differs.
const KD_1: KnownDifference = KnownDifference {
    id: "KD-1",
    cr: "800.4k",
    summary: "old engine begins turn 1 for a starting player who left before it",
    matches: kd_1,
};

fn kd_1(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    if d.kind != DivergenceKind::Summary || old.turn != 1 || new.turn != 1 {
        return false;
    }
    let in_game =
        |s: &crate::snapshot::PublicSummary, p: usize| s.players.get(p).is_some_and(|x| x.in_game);
    let (a, n) = (usize::from(old.active), usize::from(new.active));
    let seats = old.players.len();
    let next = (1..=seats)
        .map(|i| (a + i) % seats)
        .find(|p| in_game(old, *p));
    if in_game(old, a) || next != Some(n) || !in_game(new, n) {
        return false;
    }
    // Nothing but the active player differs.
    let mut same = new.clone();
    same.active = old.active;
    same == *old
}

/// KD-2. A cast that becomes illegal while it is being made must be rewound
/// (CR 733.1), for example when the only target's player concedes after the
/// spell was put on the stack. The old engine leaves the spell on the stack;
/// mettle-core returns the card to the end of its owner's hand. Recognised
/// only as that: the spell on top of the old stack is not on the new stack,
/// it is the last card of its controller's hand there, it is a spell (not an
/// ability), and nothing else
/// differs.
const KD_2: KnownDifference = KnownDifference {
    id: "KD-2",
    cr: "733.1",
    summary: "old engine leaves a cast that became illegal on the stack",
    matches: kd_2,
};

fn kd_2(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    if !matches!(d.kind, DivergenceKind::Decision | DivergenceKind::Summary) {
        return false;
    }
    // Take the old top item off the stack and put the card last in its
    // controller's hand: that must be the new state exactly.
    let mut rewound = old.clone();
    // Only a spell is cast (CR 601.2); an ability is not rewound by 733.1.
    let Some(top) = rewound.stack.pop().filter(|t| t.ability.is_none()) else {
        return false;
    };
    let Some(player) = rewound.players.get_mut(usize::from(top.controller)) else {
        return false;
    };
    player.hand.push(top.name);
    rewound == *new
}

/// KD-3. When another player concedes while an effect asks a player how to
/// pay a mana cost ("unless" that player pays, CR 118.12a), mettle-core asks
/// the same payment again: the payer is still in the game and has paid
/// nothing (CR 601.2h). The old engine pushes the payment's next part before
/// asking, so the concession runs that part and the effect goes on as if the
/// cost were paid (plan E3a, decided 7). Recognised by context only: the last
/// input is a concession by a seat other than the payer, given at a `PayMana`
/// for a spell on the stack; mettle-core asks the payer that payment again
/// and the old engine asks something else. A cast's payment is asked again
/// by both engines, so it never matches. "That payment" is either:
/// - a `PayMana` for the same spell, by name and zone: its index moves when
///   the conceding player's spells below it leave the stack (CR 800.4a);
/// - or, when the conceding seat controlled the spell (the state at
///   `previous` shows it there), a `PayMana` with the same options for a
///   spell that is gone. The card left the game with its owner (CR 800.4a),
///   but nothing ends the resolution: its instructions are still followed
///   (CR 608.2c), as CR 800.4f and 800.4i expect of effects whose players
///   left (ruling R23).
const KD_3: KnownDifference = KnownDifference {
    id: "KD-3",
    cr: "601.2h, 118.12a",
    summary: "old engine skips an effect's payment when another player concedes while it is asked",
    matches: kd_3,
};

fn kd_3(d: &Divergence) -> bool {
    let (Some(Input::ConcedeSeat(seat)), Some(previous)) = (d.last_input, &d.previous) else {
        return false;
    };
    let DecisionDetail::PayMana { spell, .. } = &previous.detail else {
        return false;
    };
    if d.kind != DivergenceKind::Decision || seat == previous.player || spell.zone != "Stack" {
        return false;
    }
    // The conceding seat controlled the spell, as the stack showed then
    // (both are bottom first).
    let seats_spell = d
        .previous_summary
        .as_ref()
        .and_then(|s| s.stack.get(spell.index))
        .is_some_and(|item| item.name == spell.name && item.controller == seat);
    // The same payment asked of the same player.
    let asked_again = |x: &DecisionSnapshot| {
        let DecisionDetail::PayMana { spell: s, .. } = &x.detail else {
            return false;
        };
        let same_spell = s.name == spell.name && s.zone == spell.zone;
        let gone = s.zone == "gone" && seats_spell && x.labels == previous.labels;
        x.player == previous.player && (same_spell || gone)
    };
    d.new_decision.as_ref().is_some_and(asked_again)
        && !d.old_decision.as_ref().is_some_and(asked_again)
}

/// The message of the old engine's assertion that Tainted Pact's asked step
/// is answered, never run again (kiln-engine `effects.rs`, debug builds).
const PACT_ASSERTION: &str = "an asked Tainted Pact frame is answered, not run";

/// KD-4. When another player concedes while Tainted Pact asks whether to put
/// the card it exiled into its controller's hand, mettle-core asks the same
/// question again: the instructions go on in order (CR 608.2c), and a player
/// leaving takes only their own objects (CR 800.4a). The old engine runs the
/// asked step again (plan E3a, decided 8). In a release build it exiles the
/// next card of the library and asks about that one, or, when that card's
/// name repeats one exiled before or the library is empty, ends the Pact,
/// which goes to its owner's graveyard. In a debug build its assertion
/// panics. Only Tainted Pact asks a "may" about a card in exile. Recognised
/// only as that, after a concession given at an `Optional{May}` about a card
/// in exile:
/// - by a seat other than the asker, a decision divergence where mettle-core
///   asks the same question again (same player, kind and card; the card's
///   index moves when the conceding player's exiled cards leave) and undoing
///   the old engine's step gives the new state exactly: the old exile's extra
///   last card back on top of the asker's library, and, if the old engine
///   ended the Pact, the Pact back from its owner's graveyard to the top of
///   the stack (rulings R19, R22);
/// - by anyone, the asker too, the old engine's panic with that assertion's
///   message: the old step runs again whoever concedes. In release the
///   asker's own concession shows nothing: their library left with them, so
///   the old step ends without asking, and so does mettle-core's (R24).
const KD_4: KnownDifference = KnownDifference {
    id: "KD-4",
    cr: "608.2c",
    summary: "old engine exiles another card for Tainted Pact when another player concedes while it asks",
    matches: kd_4,
};

fn kd_4(d: &Divergence) -> bool {
    let Some(previous) = &d.previous else {
        return false;
    };
    let DecisionDetail::Optional { source, kind } = &previous.detail else {
        return false;
    };
    if kind != "May" || source.zone != "Exile" {
        return false;
    }
    match (d.kind, d.last_input) {
        (DivergenceKind::Panic, Some(Input::Concede | Input::ConcedeSeat(_))) => d
            .old
            .strip_prefix(&format!("panic in {}: ", Owner::KilnEngine.name()))
            .is_some_and(|message| message.contains(PACT_ASSERTION)),
        (DivergenceKind::Decision, Some(Input::ConcedeSeat(seat))) if seat != previous.player => {
            let asked_again = d.new_decision.as_ref().is_some_and(|x| {
                x.player == previous.player
                    && matches!(&x.detail, DecisionDetail::Optional { source: s, kind: k }
                        if k == kind && s.name == source.name && s.zone == source.zone)
            });
            let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
                return false;
            };
            asked_again && pact_undone(old, new, previous.player).as_ref() == Some(new)
        }
        _ => false,
    }
}

/// The old state with the old engine's re-run Tainted Pact step undone, if
/// it did anything: the card it exiled (the old exile's one extra last card)
/// back on top of the asker's library, and an ended Pact (the new stack's top,
/// the asker's, missing from the old stack) back from the last card of the
/// asker's graveyard to the top of the stack.
fn pact_undone(old: &PublicSummary, new: &PublicSummary, asker: u8) -> Option<PublicSummary> {
    let mut undone = old.clone();
    let player = usize::from(asker);
    let exiled = undone.exile.len() == new.exile.len() + 1;
    if exiled {
        let card = undone.exile.pop()?;
        // A library is bottom first: the top is last.
        undone.players.get_mut(player)?.library.push(card);
    }
    let ended = new.stack.len() == undone.stack.len() + 1;
    if ended {
        let pact = new.stack.last().filter(|p| p.controller == asker)?;
        let graveyard = &mut undone.players.get_mut(player)?.graveyard;
        if graveyard.pop().as_ref() != Some(&pact.name) {
            return None;
        }
        undone.stack.push(pact.clone());
    }
    (exiled || ended).then_some(undone)
}

/// The id of the first known difference that explains `d`.
pub fn explain(d: &Divergence) -> Option<&'static str> {
    KNOWN.iter().find(|k| (k.matches)(d)).map(|k| k.id)
}
