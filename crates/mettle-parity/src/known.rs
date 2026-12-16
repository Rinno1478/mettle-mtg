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
/// mettle-core returns the card to the end of its owner's hand. The same for
/// an activation (CR 602.2b): when its only target leaves, the old engine
/// goes on with the ability on the stack, and mettle-core rewinds it, which
/// leaves the source where it was. Recognised only as that: the item on top
/// of the old stack is not on the new stack, and removing it from the old
/// state gives the new state exactly, except that a spell's card is the last
/// card of its controller's hand. For an ability's item (named by its
/// source's definition) more is required, since no E3b card can legitimately
/// rewind one outside this shape: the last input is a concession, given at the
/// `ChooseTarget` of that source on the battlefield (the state at `previous`
/// shows it at that place), and the source is still in the new state at that
/// place less the conceding seat's permanents below it, controlled by the
/// item's controller.
///
/// A spell whose choice of cost has no option left after a concession (a Test
/// Will whose only target spell left) is not recognised: mettle-core rewinds
/// it (CR 601.2b, 733.1), but the old engine's debug assertion that a cost
/// is castable panics there, and no game reproduces it yet. It is left to
/// the gate's procedure (plan E3b, task 10).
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
    let Some(top) = rewound.stack.pop() else {
        return false;
    };
    match top.ability {
        // A spell is cast (CR 601.2): its card goes back to the hand.
        None => {
            let Some(player) = rewound.players.get_mut(usize::from(top.controller)) else {
                return false;
            };
            player.hand.push(top.name);
        }
        // An ability is activated through the same procedure (CR 602.2b):
        // no card goes anywhere, and the source stays where it was (the
        // stages before the cost is paid take nothing from it).
        Some(_) => {
            if !activation_rewound(d, &top.name, top.controller, new) {
                return false;
            }
        }
    }
    rewound == *new
}

/// Whether the last input was a concession at the target choice of the
/// ability's source, which is still in `new` (see KD-2).
fn activation_rewound(d: &Divergence, name: &str, controller: u8, new: &PublicSummary) -> bool {
    let (Some(input), Some(previous), Some(before)) =
        (d.last_input, &d.previous, &d.previous_summary)
    else {
        return false;
    };
    let seat = match input {
        Input::ConcedeSeat(seat) => seat,
        Input::Concede => previous.player,
        Input::Choose(_) => return false,
    };
    let DecisionDetail::ChooseTarget { spell, .. } = &previous.detail else {
        return false;
    };
    if spell.name != name || spell.zone != "Battlefield" {
        return false;
    }
    let Some(source) = before
        .battlefield
        .get(spell.index)
        .filter(|p| p.name == name)
    else {
        return false;
    };
    let below = before.battlefield[..spell.index]
        .iter()
        .filter(|p| p.owner == seat)
        .count();
    source.controller == controller
        && source.owner != seat
        && new
            .battlefield
            .get(spell.index - below)
            .is_some_and(|p| p.name == name && p.controller == controller)
}

/// KD-3. When another player concedes while an effect asks a player how to
/// pay a mana cost ("unless" that player pays, CR 118.12a), mettle-core asks
/// the same payment again: the payer is still in the game and has paid
/// nothing (CR 601.2h). The old engine pushes the payment's next part before
/// asking, so the concession runs that part and the effect goes on as if the
/// cost were paid (plan E3a, decided 7). The same holds for the general costs
/// in effects ("pay or else", CR 118.12a, "if you do", CR 608.2d) and for the
/// cost of a mana ability, whose payment is nested in its activation
/// (CR 605.3b, CR 601.2h; plan E3b, decided 13): the old engine skips it, and
/// goes on to add the mana. Recognised only as that: the last input is a
/// concession by a seat other than the payer, given at a `PayMana` for a
/// spell on the stack or for a permanent on the battlefield, a mana
/// ability's source (the state at `previous` shows it at that place);
/// mettle-core asks the payer that payment again, with the same options
/// (labels), and the old engine asks the payer no payment. A cast's payment
/// is asked again by both engines, so it never matches. "That payment" is
/// for:
/// - the same spell or permanent, by name and zone, when the conceding seat
///   did not control it: one place lower for each of that seat's items below
///   it (its permanents, for a permanent), which leave (CR 800.4a);
/// - a spell or permanent that is gone, when the conceding seat controlled it
///   (and only then: it must have left). The card left the game with its
///   owner (CR 800.4a), but nothing ends the resolution: its instructions
///   are still followed (CR 608.2c), as CR 800.4f and 800.4i expect of
///   effects whose players left (ruling R23).
///
/// Then the state (ruling R25): compared with the state at `previous`,
/// mettle-core's shows only the conceding seat leaving. Every other seat has
/// the same life, hand, library and graveyard, and the stack is the one
/// before without the conceding seat's items (CR 800.4a; by controller, as
/// the summary shows no owner). Exile is not compared: its cards show no
/// owner, so the conceding seat's cards leaving it cannot be told from
/// another change. The battlefield, mana pools and lands played are not
/// compared either. The old engine's state is not read: it has run the
/// payment's next part.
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
    let (Some(before), Some(new)) = (&d.previous_summary, &d.new_summary) else {
        return false;
    };
    if d.kind != DivergenceKind::Decision || seat == previous.player {
        return false;
    }
    // The spell or permanent as the zone showed it then (both are bottom
    // first), whether the conceding seat controlled it, and how many of its
    // seat's items below it left with them.
    let (seats_spell, below) = match spell.zone.as_str() {
        "Stack" => {
            let Some(item) = before
                .stack
                .get(spell.index)
                .filter(|item| item.name == spell.name)
            else {
                return false;
            };
            let below = before.stack[..spell.index]
                .iter()
                .filter(|item| item.controller == seat)
                .count();
            (item.controller == seat, below)
        }
        "Battlefield" => {
            let Some(permanent) = before
                .battlefield
                .get(spell.index)
                .filter(|p| p.name == spell.name)
            else {
                return false;
            };
            let below = before.battlefield[..spell.index]
                .iter()
                .filter(|p| p.owner == seat)
                .count();
            (
                permanent.controller == seat || permanent.owner == seat,
                below,
            )
        }
        _ => return false,
    };
    // The same payment asked of the same player.
    let asked_again = |x: &DecisionSnapshot| {
        let DecisionDetail::PayMana { spell: s, .. } = &x.detail else {
            return false;
        };
        let same_spell = !seats_spell
            && s.name == spell.name
            && s.zone == spell.zone
            && s.index == spell.index - below;
        let gone = seats_spell && s.zone == "gone";
        x.player == previous.player && x.labels == previous.labels && (same_spell || gone)
    };
    // The old engine asks the payer no payment at all.
    let old_asks_payer = d.old_decision.as_ref().is_some_and(|x| {
        x.player == previous.player && matches!(x.detail, DecisionDetail::PayMana { .. })
    });
    d.new_decision.as_ref().is_some_and(asked_again)
        && !old_asks_payer
        && only_seat_left(before, new, seat)
}

/// Whether `after` shows only `seat` leaving `before` (CR 800.4a), as far as
/// the summary can tell: every other seat's life, hand, library and
/// graveyard are as they were, and the stack is the one before without
/// `seat`'s items. Exile, the battlefield and mana are not compared.
fn only_seat_left(before: &PublicSummary, after: &PublicSummary, seat: u8) -> bool {
    let others_same = before.players.len() == after.players.len()
        && before
            .players
            .iter()
            .zip(&after.players)
            .enumerate()
            .filter(|(p, _)| *p != usize::from(seat))
            .all(|(_, (b, a))| {
                b.life == a.life
                    && b.hand == a.hand
                    && b.library == a.library
                    && b.graveyard == a.graveyard
            });
    let stack = before.stack.iter().filter(|item| item.controller != seat);
    others_same && stack.eq(after.stack.iter())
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
