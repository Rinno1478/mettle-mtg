//! Known differences: places where mettle-core follows the Comprehensive Rules
//! and the old engine does not. Each one is listed with its rule; a
//! divergence that matches none of them is a bug to fix. KD-8, a temporary
//! gap (loop shortcuts), was deleted when plan E4b brought CR 732 to
//! mettle-core; its number is not used again.

use mettle_types::PlayerId;
use serde_json::Value;

use crate::run::{Divergence, DivergenceKind, Input, Owner, TriggerCause};
use crate::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, ObjRef, PermanentSummary, PlanSnapshot,
    PublicSummary, StackSummary, StepSnapshot, TargetRef,
};

/// One explained difference and how to recognise its divergence.
#[derive(Debug, Clone, Copy)]
pub struct KnownDifference {
    pub id: &'static str,
    pub cr: &'static str,
    pub summary: &'static str,
    pub matches: fn(&Divergence) -> bool,
}

/// Every explained difference.
pub const KNOWN: &[KnownDifference] = &[
    KD_1, KD_2, KD_3, KD_4, KD_5, KD_6, KD_7, KD_9, KD_10, KD_11, KD_12, KD_13, KD_14, KD_15,
    KD_16, KD_17, KD_18, KD_19, KD_20, KD_21, KD_22, KD_23, KD_24, KD_25, KD_26, KD_27, KD_28,
    KD_29,
];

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
/// mettle-core returns the card to the zone it was cast from (the end of its
/// owner's hand, or the end of exile). The same for
/// an activation (CR 602.2b): when its only target leaves, the old engine
/// goes on with the ability on the stack, and mettle-core rewinds it, which
/// leaves the source where it was. Recognised only as that: the item on top
/// of the old stack is not on the new stack, and removing it from the old
/// state gives the new state exactly, except that a spell's card is the last
/// card of its controller's hand, or the last card of exile when that player
/// controls a Test Overseer on the old battlefield (the pool's one permission
/// to cast from exile, CR 607.2a) and the last input is a concession. For an
/// activated ability's
/// item (named by its source's definition) more is required, since no card
/// can legitimately rewind one outside this shape: the last input is a
/// concession, given at the `ChooseTarget` of that source on the battlefield
/// (the state at `previous` shows it at that place), and the source is still
/// in the new state at that place less the conceding seat's permanents below
/// it, controlled by the item's controller. A triggered ability's item is
/// never this: a trigger is not rewound but removed (KD-10).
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

/// The permanent that lets its controller cast the cards it found from exile
/// (CR 607.2a).
const OVERSEER: &str = "Test Overseer";

fn kd_2(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    if !matches!(d.kind, DivergenceKind::Decision | DivergenceKind::Summary) {
        return false;
    }
    // Take the old top item off the stack and put the card back where it was
    // cast from: that must be the new state exactly.
    let mut rewound = old.clone();
    let Some(top) = rewound.stack.pop() else {
        return false;
    };
    match top.ability {
        // A spell is cast (CR 601.2): its card goes back to the hand, or to
        // exile if something let it be cast from there.
        None => {
            if matches!(d.last_input, Some(Input::Concede | Input::ConcedeSeat(_)))
                && old
                    .battlefield
                    .iter()
                    .any(|p| p.name == OVERSEER && p.controller == top.controller)
            {
                let mut exiled = rewound.clone();
                exiled.exile.push(top.name.clone());
                if exiled == *new {
                    return true;
                }
            }
            let Some(player) = rewound.players.get_mut(usize::from(top.controller)) else {
                return false;
            };
            player.hand.push(top.name);
        }
        // A triggered ability is not cast or activated (CR 603.3d): KD-10.
        Some(_) if top.triggered => return false,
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

/// KD-5. A combat in which creatures were declared as attackers has its
/// declare blockers step even if none of them still attacks: only a combat
/// with no creature declared as an attacker skips it (CR 508.8). The old
/// engine looks at the attackers left when the step would begin, and goes on
/// to the end of combat step when every one has left (killed or bounced in
/// the declare attackers step, or gone with a player who lost). Recognised
/// only as that: a state divergence (the decisions are the same) where the
/// old engine is in the end of combat step and mettle-core in the declare
/// blockers step, the last input answered a priority in the declare
/// attackers step, no permanent attacks in either state, mettle-core's combat
/// has had an attacker declared (`new_declared_attackers`; without that
/// CR 508.8 skips the step, so mettle-core being in it is a bug), and the
/// states are the same apart from the step.
pub const KD_5: KnownDifference = KnownDifference {
    id: "KD-5",
    cr: "508.8",
    summary: "old engine skips the declare blockers step when every attacker left before it",
    matches: kd_5,
};

fn kd_5(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(previous), Some(before)) = (
        &d.old_summary,
        &d.new_summary,
        &d.previous,
        &d.previous_summary,
    ) else {
        return false;
    };
    let attacks = |s: &PublicSummary| s.battlefield.iter().any(|p| p.attacking.is_some());
    d.kind == DivergenceKind::Summary
        && d.new_declared_attackers
        && old.step == "EndCombat"
        && new.step == "DeclareBlockers"
        && matches!(previous.detail, DecisionDetail::Priority { .. })
        && before.step == "DeclareAttackers"
        && !attacks(old)
        && !attacks(new)
        && same_but_step(old, new)
}

/// Whether `a` and `b` are the same state apart from the step.
fn same_but_step(a: &PublicSummary, b: &PublicSummary) -> bool {
    let mut a = a.clone();
    a.step.clone_from(&b.step);
    a == *b
}

/// KD-6. Each defending player declares their blocks in turn (CR 802.4), and
/// a player who leaves the game takes only their own objects with them
/// (CR 800.4a): the blocks the others chose, of creatures still there, are
/// declared (CR 509.1a). The old engine collects every defender's choices and
/// declares them all at the end, and gets two cases wrong:
/// - The defender it is asking concedes. The old engine asks that player
///   again (its decision count moves on by one), finds them gone and ends the
///   whole declaration: no defender after them is asked, and no block chosen
///   before is declared. mettle-core goes on to the next defender, or
///   declares the blocks chosen before.
/// - Another player concedes, taking an attacker a defender has already
///   chosen to block. The old engine still declares and logs that block,
///   which names an object that is gone; mettle-core does not. When the
///   defender had finished before the attacker left, both engines declare
///   and log the block, but only the old engine keeps it in its state: the
///   attacker left combat with the game (CR 506.4), so in mettle-core the
///   creature blocks nothing, though it is still a blocking creature
///   (CR 509.1g; see KD-7).
///
/// Recognised only as that, after a concession at a `DeclareBlocker`, with
/// both engines still in the declare blockers step (events compared by
/// variant, `extra_blocks`):
/// - by the player asked, a decision divergence where the old engine gives
///   priority, and either mettle-core asks another player about a block,
///   the one it named just before the concession as the next to ask after
///   the player asked (`new_next_defender`, `Game::defenders_after`), and
///   the states are the same; or mettle-core, having named nobody, gives the
///   same priority with a decision number one lower, the old engine shows no
///   block, mettle-core's state with its blocks taken away is the old
///   engine's, and its events are the old engine's with one
///   `BlockerDeclared` more for each block it shows (none when no block was
///   chosen before);
/// - by another player, a state divergence (the decisions are the same)
///   where the old engine shows blocks of objects that are gone, its state
///   with those blocks taken away is mettle-core's, and its events are
///   mettle-core's with at most one `BlockerDeclared` more for each of them
///   (none for a block declared before its attacker left). The events'
///   objects cannot be compared across the engines, so that each extra
///   event names a gone object is read from the blocks shown.
pub const KD_6: KnownDifference = KnownDifference {
    id: "KD-6",
    cr: "800.4a, 509.1a, 802.4",
    summary: "old engine ends a declaration of blockers whose defender concedes, and declares blocks of an attacker that left",
    matches: kd_6,
};

fn kd_6(d: &Divergence) -> bool {
    let (Some(input), Some(previous), Some(old), Some(new)) =
        (d.last_input, &d.previous, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    if !matches!(previous.detail, DecisionDetail::DeclareBlocker { .. })
        || old.step != "DeclareBlockers"
        || new.step != "DeclareBlockers"
    {
        return false;
    }
    match input {
        Input::Concede => declaration_ended(d, previous.player, old, new),
        Input::ConcedeSeat(seat) if seat == previous.player => {
            declaration_ended(d, previous.player, old, new)
        }
        Input::ConcedeSeat(_) => departed_blocks_declared(d, old, new),
        Input::Choose(_) => false,
    }
}

/// KD-6 when the player asked about a block concedes (see [`KD_6`]).
fn declaration_ended(d: &Divergence, asked: u8, old: &PublicSummary, new: &PublicSummary) -> bool {
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        return false;
    };
    if d.kind != DivergenceKind::Decision || !matches!(o.detail, DecisionDetail::Priority { .. }) {
        return false;
    }
    // mettle-core asks the next defender, the one it had to ask next after
    // the player asked (plan E4b, decided 20).
    if matches!(n.detail, DecisionDetail::DeclareBlocker { .. }) {
        return n.player != asked && d.new_next_defender == Some(n.player) && old == new;
    }
    // Both give the same priority, the old engine's one decision later:
    // mettle-core had nobody after the player asked to ask.
    let mut renumbered = o.clone();
    renumbered.id = n.id;
    let shown = blocks_shown(new, |_| true);
    d.new_next_defender.is_none()
        && o.id == n.id + 1
        && renumbered == *n
        && blocks_shown(old, |_| true) == 0
        && extra_blocks(&d.new_events, &d.old_events) == Some(shown)
        && without_blocks(new, |_| true) == *old
}

/// KD-6 when another player concedes (see [`KD_6`]).
fn departed_blocks_declared(d: &Divergence, old: &PublicSummary, new: &PublicSummary) -> bool {
    let gone = |a: &ObjRef| a.zone == "gone";
    let shown = blocks_shown(old, gone);
    d.kind == DivergenceKind::Summary
        && shown > 0
        && extra_blocks(&d.old_events, &d.new_events).is_some_and(|extra| extra <= shown)
        && without_blocks(old, gone) == *new
}

/// How many permanents of `s` block an attacker `which` holds for.
fn blocks_shown(s: &PublicSummary, which: impl Fn(&ObjRef) -> bool) -> usize {
    s.battlefield
        .iter()
        .filter(|p| p.blocking.as_ref().is_some_and(&which))
        .count()
}

/// `s` with the blocks of attackers `which` holds for taken away.
fn without_blocks(s: &PublicSummary, which: impl Fn(&ObjRef) -> bool) -> PublicSummary {
    let mut out = s.clone();
    for p in &mut out.battlefield {
        if p.blocking.as_ref().is_some_and(&which) {
            p.blocking = None;
        }
    }
    out
}

/// How many `BlockerDeclared` events `more` has besides `fewer`'s, if that
/// is the only difference between their kinds. Both are an engine's last
/// events, so they are matched from the end, and the older end of either
/// may be cut off.
fn extra_blocks(more: &[String], fewer: &[String]) -> Option<usize> {
    let (mut i, mut j, mut extra) = (more.len(), fewer.len(), 0);
    while i > 0 && j > 0 {
        if event_kind(&more[i - 1]) == event_kind(&fewer[j - 1]) {
            j -= 1;
        } else if event_kind(&more[i - 1]) == "BlockerDeclared" {
            extra += 1;
        } else {
            return None;
        }
        i -= 1;
    }
    Some(extra)
}

/// An event's variant name: its text up to the first space or bracket. The
/// engines' events differ in their fields and object numbers, not in their
/// variants.
fn event_kind(event: &str) -> &str {
    event.split([' ', '{', '(']).next().unwrap_or(event)
}

/// KD-7. A creature declared as a blocker stays a blocking creature for the
/// rest of combat even when the attacker it blocks leaves (CR 509.1g), so a
/// first or double strike blocker still makes the combat have a first strike
/// combat damage step (CR 510.4). The old engine drops a block when its
/// attacker leaves and goes on to the regular combat damage step.
///
/// Recognised only as that: a state divergence where the old engine is in
/// the combat damage step and mettle-core in the first strike damage step;
/// the last input answered a priority in the declare blockers step;
/// mettle-core's state is the state then, apart from the step and the mana
/// that empties as a step ends (CR 500.5); mettle-core has at least one
/// blocking creature that blocks no creature and strikes first
/// (`new_unpaired_first_strikers`); and the old engine is still in the same
/// turn, with the same active player.
///
/// Why that is enough: the states were equal at that priority, and the old
/// engine opened no first strike step, so no attacking creature and no
/// blocking creature that still blocks one has first or double strike (CR
/// 702.7b, 702.4b). A blocking creature that strikes first and blocks no
/// creature is then the only reason for mettle-core's step (CR 510.4), and
/// it deals no damage there (CR 510.1d), so nothing is dealt: mettle-core's
/// state is unchanged. The old engine's state is not checked further:
/// whatever it did in its combat damage step comes after the first
/// divergence, and the old engine changes it as it can (a blocker whose
/// attacker died blocks nothing, the permanents after a dead one move up),
/// so constraining it rejected real cases.
pub const KD_7: KnownDifference = KnownDifference {
    id: "KD-7",
    cr: "509.1g, 510.4",
    summary: "old engine skips the first strike damage step when a first strike blocker's attacker left",
    matches: kd_7,
};

fn kd_7(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(previous), Some(before)) = (
        &d.old_summary,
        &d.new_summary,
        &d.previous,
        &d.previous_summary,
    ) else {
        return false;
    };
    // Unspent mana empties as the declare blockers step ends (CR 500.5).
    let mut ended = before.clone();
    for p in &mut ended.players {
        p.mana_pool = [0; 6];
    }
    d.kind == DivergenceKind::Summary
        && old.step == "CombatDamage"
        && new.step == "FirstStrikeDamage"
        && matches!(previous.detail, DecisionDetail::Priority { .. })
        && before.step == "DeclareBlockers"
        && same_but_step(&ended, new)
        && d.new_unpaired_first_strikers >= 1
        && (old.turn, old.active) == (before.turn, before.active)
}

/// KD-9. A spell's mana value on the stack counts the value chosen for its X
/// (CR 202.3e), and an effect that reads a spell gone from the stack uses
/// its last known information, the spell as it last was on the stack
/// (CR 608.2h). Test Drain counters a spell and, at the beginning of its
/// controller's next main phase, adds {C} equal to that spell's mana value
/// (a delayed trigger, CR 603.7). The old engine reads the countered spell's
/// printed mana value, X counted as 0 (kiln `effects.rs`, `quantity`'s
/// `ManaValueOf`, from the definition);
/// mettle-core reads the mana value it had on the stack (plan E4b, decided
/// 19). The two differ when Test Drain counters a spell cast with X of 1 or
/// more (Test Fireball).
///
/// Recognised only as that: a state divergence right after an answer to a
/// priority, with Test Drain's triggered ability on top of the stack then;
/// the states differ only in the colorless mana of that ability's
/// controller, and mettle-core has more.
pub const KD_9: KnownDifference = KnownDifference {
    id: "KD-9",
    cr: "202.3e, 608.2h",
    summary: "old engine reads the X of a spell Test Drain countered as 0",
    matches: kd_9,
};

fn kd_9(d: &Divergence) -> bool {
    let (Some(Input::Choose(_)), Some(previous), Some(before), Some(old), Some(new)) = (
        d.last_input,
        &d.previous,
        &d.previous_summary,
        &d.old_summary,
        &d.new_summary,
    ) else {
        return false;
    };
    let Some(top) = before.stack.last() else {
        return false;
    };
    if d.kind != DivergenceKind::Summary
        || !matches!(previous.detail, DecisionDetail::Priority { .. })
        || !top.triggered
        || top.name != "Test Drain"
    {
        return false;
    }
    let c = usize::from(top.controller);
    let (Some(o), Some(n)) = (old.players.get(c), new.players.get(c)) else {
        return false;
    };
    // Colorless is the last of W U B R G C.
    let (o, n) = (o.mana_pool[5], n.mana_pool[5]);
    let mut fixed = old.clone();
    fixed.players[c].mana_pool[5] = n;
    n > o && fixed == *new
}

/// KD-10. A triggered ability is put on the stack the next time a player
/// would receive priority, and its targets are chosen then (CR 603.3d,
/// CR 601.2c); a player who leaves the game takes their objects with them
/// (CR 800.4a). When another player concedes while the controller chooses
/// a target, taking every candidate for it, the ability can't have its
/// target: mettle-core removes it from the stack (CR 603.3d: an ability
/// with no legal target for a required target is removed) and logs
/// `TriggerRemoved`. The old engine drops the target decision that has no
/// option left and leaves the ability on the stack with no target.
///
/// Recognised only as that: the last input is a concession by a seat other
/// than the player asked, given at a `ChooseTarget` whose every option is
/// the conceding seat's (a player, or an object it owns or controls); the
/// state then had a triggered ability of the player asked on top of the
/// stack, of the source asked about. The old engine's stack still has that
/// item on top, with no target; taking it away gives mettle-core's state
/// exactly, which shows only the conceding seat leaving the state then
/// without the item. mettle-core logged `TriggerRemoved` after the seat
/// left, and the old engine did not. Both ask the player asked for
/// priority, the old engine one decision later (it counted the target
/// decision it dropped), with the same options, except that mettle-core,
/// whose stack is empty, may offer more sorcery-speed actions, in its own
/// main phase: lands to play, spells to cast and abilities to activate
/// (CR 117.1a, 305.1, 602.5d).
pub const KD_10: KnownDifference = KnownDifference {
    id: "KD-10",
    cr: "603.3d, 800.4a",
    summary: "old engine leaves a trigger on the stack with no target when a concession takes its last candidate",
    matches: kd_10,
};

fn kd_10(d: &Divergence) -> bool {
    let (Some(Input::ConcedeSeat(seat)), Some(previous), Some(before), Some(old), Some(new)) = (
        d.last_input,
        &d.previous,
        &d.previous_summary,
        &d.old_summary,
        &d.new_summary,
    ) else {
        return false;
    };
    let DecisionDetail::ChooseTarget { spell, targets, .. } = &previous.detail else {
        return false;
    };
    let asker = previous.player;
    let (Some(top), Some(old_top)) = (before.stack.last(), old.stack.last()) else {
        return false;
    };
    let theirs = |t: &Option<TargetRef>| match t {
        Some(TargetRef::Player(p)) => *p == seat,
        Some(TargetRef::Object(o)) => object_of(before, o, seat),
        None => false,
    };
    let trigger = |i: &StackSummary| {
        i.triggered && i.name == spell.name && i.controller == asker && i.targets.is_empty()
    };
    // The decision numbers differ, so it is a decision divergence.
    if d.kind != DivergenceKind::Decision
        || seat == asker
        || targets.is_empty()
        || !targets.iter().all(theirs)
        || !trigger(top)
        || !trigger(old_top)
    {
        return false;
    }
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        return false;
    };
    let mut removed = old.clone();
    removed.stack.pop();
    let mut gone = before.clone();
    gone.stack.pop();
    n.player == asker
        && o.id == n.id + 1
        && priority_with_more_sorcery_actions(o, n)
        && same_but_sorcery_timing(o, n, old, new, true)
        && removed == *new
        && only_seat_left(&gone, new, seat)
        && removed_after_leaving(&d.new_events)
        && !removed_after_leaving(&d.old_events)
}

/// Whether `o` and `n` are the same priority decision apart from the
/// decision number, except that `n` may offer more sorcery-speed actions,
/// which only an empty stack allows, between `o`'s: lands to play (CR
/// 305.1), casts of [`SORCERY_SPEED_SPELLS`] (CR 117.1a, and 307.1 for
/// sorceries) and activations of [`SORCERY_ABILITIES`] (CR 602.5d, 702.6a).
fn priority_with_more_sorcery_actions(o: &DecisionSnapshot, n: &DecisionSnapshot) -> bool {
    let (DecisionDetail::Priority { actions: oa }, DecisionDetail::Priority { actions: na }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    if (&o.tag, o.player, o.decider, &o.cr) != (&n.tag, n.player, n.decider, &n.cr)
        || oa.len() != o.labels.len()
        || na.len() != n.labels.len()
    {
        return false;
    }
    // Walk `n`'s actions: each is `o`'s next one, with the same label, or a
    // sorcery-speed action `o` lacks.
    let mut next = 0;
    for (action, label) in na.iter().zip(&n.labels) {
        if oa.get(next) == Some(action) && o.labels.get(next) == Some(label) {
            next += 1;
        } else if !sorcery_speed(action) {
            return false;
        }
    }
    next == oa.len()
}

/// Whether only an empty stack allows `action` (see
/// [`priority_with_more_sorcery_actions`]).
fn sorcery_speed(action: &ActionSnapshot) -> bool {
    match action {
        ActionSnapshot::PlayLand(_) => true,
        ActionSnapshot::Cast(card) => SORCERY_SPEED_SPELLS.contains(&card.name.as_str()),
        ActionSnapshot::Activate { source, ability } => SORCERY_ABILITIES
            .iter()
            .any(|a| a.0 == source.name && a.1 == *ability),
        ActionSnapshot::Pass | ActionSnapshot::ActivateMana { .. } => false,
    }
}

/// Whether the priority decisions `o` and `n` offer the same options, or
/// the side with fewer of the extra triggers (mettle-core's when `old_has`,
/// the old engine has them; its state `old` or `new`) is its active player's
/// priority in a main phase with an empty stack, and offers the other's and
/// more sorcery-speed actions (CR 307.1).
fn same_but_sorcery_timing(
    o: &DecisionSnapshot,
    n: &DecisionSnapshot,
    old: &PublicSummary,
    new: &PublicSummary,
    old_has: bool,
) -> bool {
    if o.labels == n.labels {
        return true;
    }
    let (fewer_options, more_options, state) = if old_has { (o, n, new) } else { (n, o, old) };
    (more_options.player, more_options.decider) == (state.active, state.active)
        && state.step.ends_with("Main")
        && state.stack.is_empty()
        && priority_with_more_sorcery_actions(fewer_options, more_options)
}

/// Whether `o`, at its place in `s`, is `seat`'s: a permanent it owns or
/// controls, a spell on the stack it controls, or a card in one of its
/// zones.
fn object_of(s: &PublicSummary, o: &ObjRef, seat: u8) -> bool {
    match o.zone.as_str() {
        "Battlefield" => s
            .battlefield
            .get(o.index)
            .is_some_and(|p| p.name == o.name && (p.owner == seat || p.controller == seat)),
        "Stack" => s
            .stack
            .get(o.index)
            .is_some_and(|i| i.name == o.name && i.controller == seat),
        zone => zone.ends_with(&format!("({})", mettle_types::PlayerId(seat))),
    }
}

/// Whether a `TriggerRemoved` event follows the last `PlayerLeft` in an
/// engine's last events.
fn removed_after_leaving(events: &[String]) -> bool {
    let left = events.iter().rposition(|e| event_kind(e) == "PlayerLeft");
    left.is_some_and(|at| {
        events[at..]
            .iter()
            .any(|e| event_kind(e) == "TriggerRemoved")
    })
}

/// KD-11. A token is created on the battlefield (CR 111.2), so it enters it,
/// and a replacement effect that modifies how a permanent enters applies to
/// it (CR 614.1d). Test Frost Orb makes the creatures of its controller's
/// opponents enter tapped, tokens included (plan E4c, decided 16). The old
/// engine creates every token untapped and applies no replacement effect to
/// it (kiln `create_tokens`, M6), so a creature token of an opponent of a
/// Frost Orb's controller enters untapped there and tapped in mettle-core.
/// Test Beast Gift (its target's controller creates a Beast) and Test
/// Muster's amass (a Zombie Army, CR 701.47a) make such tokens, and so does a
/// Test Reflection: a token copy of a creature (CR 707.2) is a creature token
/// (plan E4d, decided 15). Whether a token is a creature is read from the
/// summaries, which show mettle-core's power and toughness after the layers
/// (a token copy shows those of its copiable definition).
///
/// Recognised only as that: a state divergence where the states differ only
/// in the tapped state of permanents, and each permanent that differs is a
/// creature token (it has power and toughness), tapped in mettle-core and
/// untapped in the old engine, that entered after the state at the last
/// input ([`entered_since`]), and whose controller is an opponent of
/// the controller of a Test Frost Orb on the battlefield: any other player
/// (CR 102.2 with two players; CR 806.1, players compete as individuals,
/// with more). It recognises the summary form, and the decision form where
/// the next decision's options read the tapped token (a token copy of a
/// creature with a tap ability, E4d: a Priority decision, or another of
/// [`READS_TAPPED`]), the same in tag, asker and rule on both sides, the
/// states differing only as above, and the old engine's options mettle-core's
/// with extras (the token can't be tapped for mana there): the same labels in
/// the same order apart from the extras.
pub const KD_11: KnownDifference = KnownDifference {
    id: "KD-11",
    cr: "111.2, 614.1d",
    summary: "old engine creates a creature token untapped under an opponent's enters-tapped effect",
    matches: kd_11,
};

fn kd_11(d: &Divergence) -> bool {
    let (Some(before), Some(old), Some(new)) =
        (&d.previous_summary, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    if !summary_or_tapped_decision(d, false) || old.battlefield.len() != new.battlefield.len() {
        return false;
    }
    // Only the tapped states differ.
    let mut untapped = new.clone();
    for (n, o) in untapped.battlefield.iter_mut().zip(&old.battlefield) {
        n.tapped = o.tapped;
    }
    if untapped != *old {
        return false;
    }
    let orbs: Vec<u8> = new
        .battlefield
        .iter()
        .filter(|p| p.name == "Test Frost Orb")
        .map(|p| p.controller)
        .collect();
    let entered = entered_since(d, before, old);
    let mut differing = new
        .battlefield
        .iter()
        .zip(&old.battlefield)
        .enumerate()
        .filter(|(_, (n, o))| n.tapped != o.tapped)
        .peekable();
    differing.peek().is_some()
        && differing.all(|(i, (n, _))| {
            n.tapped
                && n.token
                && n.power.is_some()
                && entered(i)
                && orbs.iter().any(|c| *c != n.controller)
        })
}

/// The index in `now`'s battlefield from which every permanent surely
/// entered after the state `before`. Both engines put a permanent that
/// enters at the end of the battlefield's order and keep the others' order,
/// so the permanents of `now` that were there before are a subsequence of
/// `before`'s battlefield, and every one that entered comes after them. The
/// longest prefix of `now` that is such a subsequence, matched by name,
/// owner and token-ness (which do not change on the battlefield), is taken
/// as theirs: a permanent at or after the index this returns cannot be one
/// of them.
///
/// Both engines also put a permanent that phases in at the end, though it
/// did not enter (CR 702.26d): the callers leave out those of
/// [`Divergence::new_phased_in`].
fn first_entered_since(before: &PublicSummary, now: &PublicSummary) -> usize {
    let mut earlier = before.battlefield.iter();
    now.battlefield
        .iter()
        .position(|p| {
            !earlier
                .by_ref()
                .any(|q| q.name == p.name && q.owner == p.owner && q.token == p.token)
        })
        .unwrap_or(now.battlefield.len())
}

/// Whether the permanent at a place of `now`'s battlefield surely entered
/// after the state `before`: at or after [`first_entered_since`] and not
/// one that phased in (CR 702.26d).
fn entered_since<'a>(
    d: &'a Divergence,
    before: &PublicSummary,
    now: &PublicSummary,
) -> impl Fn(usize) -> bool + 'a {
    let from = first_entered_since(before, now);
    move |i| i >= from && !d.new_phased_in.contains(&i)
}

/// KD-12. A copy of a spell has every choice made for the original,
/// including whether the kicker was paid (CR 707.2, CR 707.10, CR 702.33d).
/// Test Echo Mage copies an instant or sorcery spell; a copy of a kicked
/// Test Kicker Bolt deals 4 damage, not 2. The old engine's copy keeps the
/// kicked mark with the object, not the stack item (kiln `effects.rs`,
/// `copy_spell`), so it is not kicked (plan E4d, N15). Recognised only as
/// that: a state divergence right after a kicked copy resolved in
/// mettle-core ([`Divergence::new_kicked_copies_resolved`], read from its log
/// and its stack), whose only differences are damage: a player has less
/// life in mettle-core, a permanent has more damage marked, or a creature
/// that damage destroyed is in its graveyard and no longer on its
/// battlefield, its owner's graveyard having it last. The damage that
/// differs is pinned to the kicker: at most [`KICKER_DAMAGE`] for each kicked
/// copy that resolved in the span ([`Divergence::new_kicked_copies_resolved`]),
/// life lost and damage marked counted as they are and each creature that
/// died as that much.
pub const KD_12: KnownDifference = KnownDifference {
    id: "KD-12",
    cr: "707.2, 707.10, 702.33d",
    summary: "old engine copies a spell without the kicker paid",
    matches: kd_12,
};

fn kd_12(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    if d.kind != DivergenceKind::Summary
        || d.new_kicked_copies_resolved == 0
        || (old.turn, old.active, &old.step, &old.stack, &old.exile)
            != (new.turn, new.active, &new.step, &new.stack, &new.exile)
        || old.players.len() != new.players.len()
    {
        return false;
    }
    let mut differs = false;
    // The damage that differs, in all: the life lost, the damage marked, and
    // 2 for each creature that died of it (what it took is not shown).
    let mut extra: u64 = 0;
    // Only the life of the players differs, and mettle-core's is the lower.
    for (o, n) in old.players.iter().zip(&new.players) {
        let mut same = n.clone();
        same.life = o.life;
        same.graveyard.truncate(o.graveyard.len());
        if same != *o
            || n.life > o.life
            || n.graveyard.get(..o.graveyard.len()) != Some(&o.graveyard)
        {
            return false;
        }
        differs |= n.life != o.life;
        extra += u64::try_from(o.life - n.life).unwrap_or(0);
    }
    // Each permanent is the same with more damage marked, or a creature that
    // is not in mettle-core's battlefield (it died of the damage).
    let mut dead: Vec<&PermanentSummary> = Vec::new();
    let mut now = new.battlefield.iter().peekable();
    for o in &old.battlefield {
        match now.peek() {
            Some(n) if with_more_damage(o, n) => {
                differs |= n.damage != o.damage;
                extra += u64::from(n.damage.saturating_sub(o.damage));
                now.next();
            }
            _ if o.power.is_some() && o.toughness.is_some() => dead.push(o),
            _ => return false,
        }
    }
    if now.next().is_some() {
        return false;
    }
    differs |= !dead.is_empty();
    extra += KICKER_DAMAGE * dead.len() as u64;
    // The creatures that died are last in their owners' graveyards, by name
    // (a token leaves none).
    for (p, (o, n)) in old.players.iter().zip(&new.players).enumerate() {
        let mut gone: Vec<&str> = dead
            .iter()
            .filter(|c| usize::from(c.owner) == p && !c.token)
            .map(|c| c.name.as_str())
            .collect();
        let mut added: Vec<&str> = n.graveyard[o.graveyard.len()..]
            .iter()
            .map(String::as_str)
            .collect();
        gone.sort_unstable();
        added.sort_unstable();
        if gone != added {
            return false;
        }
    }
    // The kicker adds KICKER_DAMAGE to each copy that resolved, and no more.
    differs && extra <= KICKER_DAMAGE * u64::from(d.new_kicked_copies_resolved)
}

/// The damage a kicked Test Kicker Bolt deals beyond an unkicked one's
/// (4 and 2 in `synthetic-ir-cards.yaml`), the difference per kicked copy
/// that resolved in mettle-core and not in the old engine.
pub const KICKER_DAMAGE: u64 = 2;

/// Whether `n` is `o` with at least as much damage marked.
fn with_more_damage(o: &PermanentSummary, n: &PermanentSummary) -> bool {
    let mut same = n.clone();
    same.damage = o.damage;
    same == *o && n.damage >= o.damage
}

/// The creature cards of the E4d pool that are red, and so a token copy of
/// one is (CR 707.2) though the Copy token, which the old engine's
/// protection check reads, is colorless; a test checks the list against the
/// pool.
pub const RED_CREATURES: &[&str] = &[
    "Test Ogre",
    "Test Duelist",
    "Test Raider",
    "Test Pinger",
    "Test Echo Mage",
    "Test Usurper",
];

/// The cards with protection from red: Test Paladin's only.
pub const PROTECTED_FROM_RED: &[&str] = &["Test Paladin"];

/// KD-13. A creature with protection from a color can't be blocked by
/// creatures of that color, and damage that a source of that color would
/// deal to it is prevented (CR 702.16e, CR 702.16f). A token copy has the
/// copiable values of what it copies, its color too (CR 707.2). The old
/// engine judges a blocker's and a damage source's color by the object's own
/// definition (kiln `combat.rs` and `engine.rs`, N7), which for a token copy
/// is the Copy token, colorless: a red creature's token copy can block a
/// Test Paladin there and damages it there. Recognised only as that, in
/// one of two shapes, with the token copy a red creature's ([`RED_CREATURES`])
/// and the protected one a [`PROTECTED_FROM_RED`] card:
///
/// - a `DeclareBlocker` of the old engine for that token copy, whose
///   attackers (the ones that mettle-core offers, in order, and more) are
///   protected from red beyond those, in a state both engines show alike:
///   mettle-core asks the token copy nothing if no attacker is left to
///   offer, and asks the same decision with fewer attackers otherwise;
/// - a state divergence whose only differences are the damage marked on
///   protected creatures that were in combat, more in the old engine, right
///   after a red token copy was in combat (the state at the last input shows
///   them attacking or blocking).
pub const KD_13: KnownDifference = KnownDifference {
    id: "KD-13",
    cr: "702.16e, 702.16f, 707.2",
    summary: "old engine judges a token copy's color by the colorless Copy token",
    matches: kd_13,
};

fn kd_13(d: &Divergence) -> bool {
    match d.kind {
        DivergenceKind::Decision => kd_13_block(d),
        DivergenceKind::Summary => kd_13_damage(d),
        _ => false,
    }
}

/// Whether `p` is a red creature's token copy.
fn red_token_copy(p: &PermanentSummary) -> bool {
    p.token && RED_CREATURES.contains(&p.name.as_str())
}

fn kd_13_block(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        return false;
    };
    let DecisionDetail::DeclareBlocker {
        creature,
        attackers: oa,
    } = &o.detail
    else {
        return false;
    };
    if old != new
        || creature.zone != "Battlefield"
        || !new
            .battlefield
            .get(creature.index)
            .is_some_and(red_token_copy)
    {
        return false;
    }
    // What mettle-core offers the token copy: the same decision, or nothing
    // (it asks the next decision instead, of another creature or a priority).
    let (kept, asked): (&[Option<ObjRef>], bool) = match &n.detail {
        DecisionDetail::DeclareBlocker {
            creature: c,
            attackers,
        } if c == creature => {
            if (&o.tag, o.player, o.decider, &o.cr) != (&n.tag, n.player, n.decider, &n.cr) {
                return false;
            }
            (attackers, true)
        }
        DecisionDetail::DeclareBlocker { .. } | DecisionDetail::Priority { .. } => (&[], false),
        _ => return false,
    };
    // `kept` is `oa` less attackers that are all protected from red.
    let protected = |a: &ObjRef| {
        a.zone == "Battlefield"
            && new
                .battlefield
                .get(a.index)
                .is_some_and(|p| PROTECTED_FROM_RED.contains(&p.name.as_str()))
    };
    let mut kept = kept.iter().peekable();
    let mut extra = 0;
    for a in oa {
        if kept.peek() == Some(&a) {
            kept.next();
        } else if a.is_none() && !asked {
            // No decision, so no "doesn't block" option either.
        } else if a.as_ref().is_some_and(protected) {
            extra += 1;
        } else {
            return false;
        }
    }
    extra >= 1 && kept.next().is_none()
}

fn kd_13_damage(d: &Divergence) -> bool {
    let (Some(before), Some(old), Some(new)) =
        (&d.previous_summary, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    if old.battlefield.len() != new.battlefield.len()
        || !before
            .battlefield
            .iter()
            .any(|p| red_token_copy(p) && (p.attacking.is_some() || p.blocking.is_some()))
    {
        return false;
    }
    // Only the damage on protected creatures in combat differs, more in the
    // old engine.
    let mut same = new.clone();
    let mut differs = false;
    for (s, o) in same.battlefield.iter_mut().zip(&old.battlefield) {
        if s.damage != o.damage {
            let in_combat = before
                .battlefield
                .iter()
                .any(|p| p.name == o.name && (p.attacking.is_some() || p.blocking.is_some()));
            if !(PROTECTED_FROM_RED.contains(&o.name.as_str()) && in_combat && o.damage > s.damage)
            {
                return false;
            }
            s.damage = o.damage;
            differs = true;
        }
    }
    differs && same == *old
}

/// KD-14. A leaves-the-battlefield ability looks back in time: it triggers
/// on what the object was just before, with the characteristics and
/// abilities it had then (CR 603.10a). Test Humbler makes creatures lose
/// their abilities, so a Test Martyr that dies under it has no dies trigger;
/// Test Opal makes an enchantment a creature, so a Test Mourner triggers on
/// its death. The old engine looks back at the object's printed abilities
/// and printed type line (N7): its Martyr triggers, and its Mourner does
/// not. Recognised only as that: the difference is one triggered ability on
/// one engine's stack ([`stack_extras`]) or one more option in an
/// `OrderTriggers`, with nothing else different (mettle-core can have one
/// for each Mourner and each animated permanent that left); and the state at the last
/// input shows what made it:
///
/// - the old engine has the trigger, a Test Humbler was on the battlefield
///   and the trigger's source, a creature of that name, is gone: a Martyr's
///   own dies trigger (one), or a Mourner's trigger for each creature that
///   left with it or after it (the Mourner itself had none under the
///   Humbler); the source may have left earlier in the resolution of the
///   spell that is on the stack before (the old engine's events show a
///   trigger of that name whose source left the battlefield,
///   [`Divergence::old_trigger_leavers`]);
/// - mettle-core has the trigger, a Test Opal was on the battlefield and a
///   permanent that prints no power is gone (it died a creature).
///
/// The triggers show in the stack of a state divergence, or of a decision
/// one between two Priority decisions (the old and the new have different
/// options with a nonempty stack), or in the order to choose, one engine
/// asking it and the other, with nothing to order, asking the active
/// player's priority (the triggers' controller, who orders them, need not be
/// the active player).
///
/// This reads the cards on the battlefield, not what mettle-core last knew
/// of the dead object (its `Known`), which is not kept once nothing
/// triggered on it.
///
/// Where the states no longer show what left (it left at an earlier decision,
/// or several of these differences meet), it is recognised from the engines'
/// logs instead: every dies trigger that only one of them logged
/// ([`Divergence::trigger_extras`]) is mettle-core's for an animated
/// enchantment card, with a Test Opal on the battlefield, or the old engine's
/// for a creature, with a Test Humbler there, and the divergence shows
/// exactly those triggers ([`shows_only_triggers`]). That includes an order
/// of triggers that only the extra ones make: the other engine put the same
/// controller's other triggers on its stack (plan E4g, Task 8a).
pub const KD_14: KnownDifference = KnownDifference {
    id: "KD-14",
    cr: "603.10a",
    summary: "old engine looks back at the printed abilities and types of a permanent that left",
    matches: kd_14,
};

/// Test Humbler and Test Opal, the cards KD-14 is about.
pub const HUMBLER: &str = "Test Humbler";
pub const OPAL: &str = "Test Opal";

/// The creature cards of the E4g pool with a "dies: this" trigger (a test
/// checks the list against the pool).
pub const DIES_THIS: &[&str] = &["Test Martyr"];

/// The cards of the E4g pool with a trigger on another creature dying (a
/// test checks the list against the pool).
pub const DIES_OTHER_CREATURE: &[&str] = &["Test Mourner"];

/// The non-Aura enchantments of the E4g pool other than Test Opal: what an
/// Opal makes a creature (a test checks the list against the pool). An
/// Opal is one too while another Opal is on the battlefield.
pub const OPAL_ANIMATES: &[&str] = &[
    "Test Enchantment",
    "Test Watcher",
    "Test Leech",
    "Test Tactician",
    "Test Hoarder",
    "Test Mirror",
    "Test Bond",
    "Test Blood",
    "Parity Bloom",
    "Test Abstainer",
    "Test Moon",
    "Test Humbler",
    "Test Anthem",
    "Test Carpet",
];

/// The items of `more` that are not in `fewer`, when `fewer` is `more` with
/// some items taken out, in order; `None` if it is not.
fn extras<'a, T: PartialEq>(more: &'a [T], fewer: &[T]) -> Option<Vec<&'a T>> {
    let mut kept = fewer.iter().peekable();
    let mut out = Vec::new();
    for m in more {
        if kept.peek() == Some(&m) {
            kept.next();
        } else {
            out.push(m);
        }
    }
    (kept.next().is_none() && !out.is_empty()).then_some(out)
}

/// The triggered items `more` has beyond `fewer`, all of one name, as that
/// name and their number (see [`extras`]).
fn stack_extras(more: &[StackSummary], fewer: &[StackSummary]) -> Option<(String, usize)> {
    let out = extras(more, fewer)?;
    let first = out.first()?;
    out.iter()
        .all(|s| s.triggered && s.name == first.name)
        .then(|| (first.name.clone(), out.len()))
}

/// The permanents of `before` not in `now`, by name, owner and token-ness,
/// without those of `phased_out` (as (name, owner, controller)): a permanent
/// that phased out has not left the battlefield (CR 702.26b, 702.26d).
fn left_since<'a>(
    before: &'a PublicSummary,
    now: &PublicSummary,
    phased_out: &[(String, u8, u8)],
) -> Vec<&'a PermanentSummary> {
    let mut remaining: Vec<&PermanentSummary> = now.battlefield.iter().collect();
    let mut phased: Vec<&(String, u8, u8)> = phased_out.iter().collect();
    let mut gone: Vec<&PermanentSummary> = before
        .battlefield
        .iter()
        .filter(|p| {
            match remaining
                .iter()
                .position(|q| (&q.name, q.owner, q.token) == (&p.name, p.owner, p.token))
            {
                Some(i) => {
                    remaining.remove(i);
                    false
                }
                None => true,
            }
        })
        .collect();
    gone.retain(|p| {
        match phased
            .iter()
            .position(|q| (&q.0, q.1, q.2) == (&p.name, p.owner, p.controller))
        {
            Some(i) => {
                phased.remove(i);
                false
            }
            None => true,
        }
    });
    gone
}

fn kd_14(d: &Divergence) -> bool {
    kd_14_in_the_states(d) || kd_14_in_the_logs(d)
}

fn kd_14_in_the_logs(d: &Divergence) -> bool {
    d.trigger_extras
        .iter()
        .all(|x| x.cause != Some(TriggerCause::Copy))
        && causes_hold(d)
        && shows_only_triggers(d, true)
}

/// Whether every dies trigger only one engine logged has a cause, on the
/// right side, with the card that makes it on a battlefield: Test Opal for an
/// animated enchantment, Test Humbler for the old engine's printed trigger.
fn causes_hold(d: &Divergence) -> bool {
    let out = |name: &str| {
        [&d.previous_summary, &d.new_summary]
            .into_iter()
            .flatten()
            .any(|s| s.battlefield.iter().any(|p| p.name == name))
    };
    d.trigger_extras.iter().all(|x| match x.cause {
        Some(TriggerCause::Animated) => !x.old_only && out(OPAL),
        Some(TriggerCause::Copy) => !x.old_only,
        Some(TriggerCause::Printed) => x.old_only && out(HUMBLER),
        None => false,
    })
}

/// Whether the divergence is exactly the triggers of
/// [`Divergence::trigger_extras`]: the states differ only in triggered items
/// of those names on the stack; a decision one is between priorities and
/// orders of triggers; only one engine logged any; and the triggers it shows
/// (on its stack or to be ordered), by name and controller, are the other
/// engine's and exactly the logged ones more. With `put_on_stack` (KD-14's,
/// the shape the gate showed for it), when the engine with them asks their
/// controller to order them and the other is at priority, the other engine's
/// own triggers of that controller in the order may be on top of its stack
/// instead, as it had nothing to order (CR 603.3b).
fn shows_only_triggers(d: &Divergence, put_on_stack: bool) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    if d.trigger_extras.is_empty() {
        return false;
    }
    let theirs = |name: &str| d.trigger_extras.iter().any(|x| x.watcher == name);
    // Which engine has the extra triggers: one of them, for all of them.
    let old_has = d.trigger_extras.iter().all(|x| x.old_only);
    if !old_has && d.trigger_extras.iter().any(|x| x.old_only) {
        return false;
    }
    let listed = |x: &Option<DecisionSnapshot>| match x.as_ref().map(|x| &x.detail) {
        Some(DecisionDetail::OrderTriggers { triggers }) => triggers.clone(),
        _ => Vec::new(),
    };
    // When the engine with the extra triggers asks their controller to order
    // them and the other asks something else, the other's triggers of that
    // controller that are no watcher's were put on its stack with nothing to
    // order (CR 603.3b): they top its stack, one for each of them in the
    // order, by name, ability and controller (the order numbers abilities
    // from 1). They are left out of both (plan E4g, Task 8a).
    let (mut put_old, mut put_new) = (Vec::new(), Vec::new());
    if let (true, DivergenceKind::Decision, Some(o), Some(n)) =
        (put_on_stack, d.kind, &d.old_decision, &d.new_decision)
        && o.tag != n.tag
    {
        let (order, list, put) = if old_has {
            (o, listed(&d.old_decision), &mut put_new)
        } else {
            (n, listed(&d.new_decision), &mut put_old)
        };
        *put = list
            .into_iter()
            .filter(|t| order.tag == "OrderTriggers" && !theirs(&t.0))
            .map(|(name, ability)| StackSummary {
                name,
                controller: order.player,
                targets: Vec::new(),
                ability: ability.checked_sub(1).and_then(|a| u8::try_from(a).ok()),
                triggered: true,
                modes: Vec::new(),
            })
            .collect();
    }
    // A state without the watchers' triggers, and without `put` on top.
    let without = |s: &PublicSummary, put: &[StackSummary]| {
        let mut s = s.clone();
        let top = s.stack.len().checked_sub(put.len())?;
        let mut on_top = s.stack.split_off(top);
        let mut put = put.to_vec();
        on_top.sort_by(|a, b| (&a.name, a.ability).cmp(&(&b.name, b.ability)));
        put.sort_by(|a, b| (&a.name, a.ability).cmp(&(&b.name, b.ability)));
        if on_top != put {
            return None;
        }
        s.stack.retain(|i| !(i.triggered && theirs(&i.name)));
        Some(s)
    };
    match (without(old, &put_old), without(new, &put_new)) {
        (Some(a), Some(b)) if a == b => {}
        _ => return false,
    }
    let (mut old_list, mut new_list) = (Vec::new(), Vec::new());
    match d.kind {
        DivergenceKind::Summary => {}
        DivergenceKind::Decision => {
            let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
                return false;
            };
            let asks = |x: &DecisionSnapshot| matches!(&*x.tag, "Priority" | "OrderTriggers");
            if !asks(o) || !asks(n) {
                return false;
            }
            if o.tag == n.tag {
                if (o.player, o.decider, &o.cr) != (n.player, n.decider, &n.cr) {
                    return false;
                }
                // Two priorities differ only by what sorcery timing adds.
                if o.tag == "Priority" && !same_but_sorcery_timing(o, n, old, new, old_has) {
                    return false;
                }
            } else {
                // The one with nothing to order is at the active player's
                // priority.
                let (priority, state) = if o.tag == "Priority" {
                    (o, old)
                } else {
                    (n, new)
                };
                if (priority.player, priority.decider) != (state.active, state.active) {
                    return false;
                }
            }
            old_list = listed(&d.old_decision);
            new_list = listed(&d.new_decision);
        }
        _ => return false,
    }
    // The triggers no watcher's that each engine shows to be ordered, and
    // those `put` on top of the other's stack.
    let others = |l: &[(String, u16)], put: &[StackSummary]| -> Vec<(String, u16)> {
        let mut out: Vec<(String, u16)> = l.iter().filter(|t| !theirs(&t.0)).cloned().collect();
        out.extend(
            put.iter()
                .map(|i| (i.name.clone(), i.ability.map_or(0, |a| u16::from(a) + 1))),
        );
        out
    };
    if others(&old_list, &put_old) != others(&new_list, &put_new) {
        return false;
    }
    // The watchers' triggers an engine shows, as sorted (name, controller):
    // those on its stack, and those its decision's player is to order (CR
    // 603.3b).
    let shown = |s: &PublicSummary, x: &Option<DecisionSnapshot>, list: &[(String, u16)]| {
        let mut out: Vec<(String, u8)> = s
            .stack
            .iter()
            .filter(|i| i.triggered && theirs(&i.name))
            .map(|i| (i.name.clone(), i.controller))
            .collect();
        if let Some(x) = x {
            out.extend(
                list.iter()
                    .filter(|t| theirs(&t.0))
                    .map(|t| (t.0.clone(), x.player)),
            );
        }
        out.sort_unstable();
        out
    };
    let old_shown = shown(old, &d.old_decision, &old_list);
    let new_shown = shown(new, &d.new_decision, &new_list);
    let (more, mut fewer) = if old_has {
        (old_shown, new_shown)
    } else {
        (new_shown, old_shown)
    };
    fewer.extend(
        d.trigger_extras
            .iter()
            .map(|x| (x.watcher.clone(), x.controller)),
    );
    fewer.sort_unstable();
    more == fewer
}

fn kd_14_in_the_states(d: &Divergence) -> bool {
    let (Some(before), Some(old), Some(new)) =
        (&d.previous_summary, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    // Who has the extra triggers, their name and how many.
    let (old_has, name, count) = if old != new {
        // The triggers are on a stack. A decision divergence with different
        // stacks is one of the same kind of decision (Priority, with other
        // options for sorcery-speed actions), shown before the states.
        match d.kind {
            DivergenceKind::Summary => {}
            DivergenceKind::Decision => {
                let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
                    return false;
                };
                if (&o.tag, o.player, o.decider, &o.cr) != (&n.tag, n.player, n.decider, &n.cr)
                    || o.tag != "Priority"
                {
                    return false;
                }
            }
            _ => return false,
        }
        let extra = |more: &PublicSummary, fewer: &PublicSummary| {
            let (name, count) = stack_extras(&more.stack, &fewer.stack)?;
            let mut same = more.clone();
            same.stack = fewer.stack.clone();
            (same == *fewer).then_some((name, count))
        };
        let found = match (extra(old, new), extra(new, old)) {
            (Some((n, c)), None) => (true, n, c),
            (None, Some((n, c))) => (false, n, c),
            _ => return false,
        };
        if let (DivergenceKind::Decision, Some(o), Some(n)) =
            (d.kind, &d.old_decision, &d.new_decision)
            && !same_but_sorcery_timing(o, n, old, new, found.0)
        {
            return false;
        }
        found
    } else {
        // The states are alike: the triggers are in an order to choose, in
        // one engine's decision (or both's, one with more), the other
        // engine asking something else, having none to order.
        if d.kind != DivergenceKind::Decision {
            return false;
        }
        let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
            return false;
        };
        let list = |x: &DecisionSnapshot| match &x.detail {
            DecisionDetail::OrderTriggers { triggers } => Some(triggers.clone()),
            _ => None,
        };
        let (ot, nt) = match (list(o), list(n)) {
            (Some(ot), Some(nt)) => {
                if (&o.tag, o.player, o.decider, &o.cr) != (&n.tag, n.player, n.decider, &n.cr) {
                    return false;
                }
                (ot, nt)
            }
            // One engine orders (the triggers' controller, who need not be
            // the active player); the other has nothing to order and goes on
            // to the active player's priority.
            (Some(ot), None) => {
                if n.tag != "Priority" || (n.player, n.decider) != (old.active, old.active) {
                    return false;
                }
                (ot, Vec::new())
            }
            (None, Some(nt)) => {
                if o.tag != "Priority" || (o.player, o.decider) != (old.active, old.active) {
                    return false;
                }
                (Vec::new(), nt)
            }
            (None, None) => return false,
        };
        let more_of = |more: &[(String, u16)], fewer: &[(String, u16)]| {
            let out = extras(more, fewer)?;
            let first = out.first()?;
            out.iter()
                .all(|t| t.0 == first.0)
                .then(|| (first.0.clone(), out.len()))
        };
        match (more_of(&ot, &nt), more_of(&nt, &ot)) {
            (Some((n, c)), None) => (true, n, c),
            (None, Some((n, c))) => (false, n, c),
            _ => return false,
        }
    };
    let gone = left_since(before, new, &d.new_phased_out);
    // How many permanents named `name` watched since then: those of `before`
    // but the ones that phased out (CR 702.26b). One that phased in since is
    // not in `before`.
    let watching = |name: &str| {
        let were = before.battlefield.iter().filter(|p| p.name == name).count();
        let out = d.new_phased_out.iter().filter(|p| p.0 == name).count();
        were.saturating_sub(out)
    };
    if old_has {
        // The old engine's triggers are printed ones of creatures that left,
        // under a Humbler (which affects every creature): a Martyr's own dies
        // trigger, or a Mourner's trigger for each creature that left
        // with it or after it.
        if watching(HUMBLER) == 0 {
            return false;
        }
        let creatures = gone.iter().filter(|p| p.power.is_some()).count();
        let own = gone
            .iter()
            .filter(|p| p.name == name && p.power.is_some())
            .count();
        (count == 1
            && DIES_THIS.contains(&name.as_str())
            // The Martyr's trigger is tied to the Martyr: it left with its
            // trigger in the old engine's events, or earlier in the
            // resolution of the spell before ([`Divergence::old_trigger_leavers`]).
            && (own > 0
                || d.last_input.is_some() && d.old_trigger_leavers.contains(&name)))
            || (DIES_OTHER_CREATURE.contains(&name.as_str()) && own > 0 && count <= own * creatures)
    } else {
        // mettle-core's trigger is a dies trigger on other creatures, and
        // what left is an enchantment an Opal makes a creature.
        // Each Mourner triggers once for each such permanent that left.
        let animated = gone
            .iter()
            .filter(|p| p.power.is_none() && OPAL_ANIMATES.contains(&p.name.as_str()))
            .count();
        let mourners = watching(&name);
        DIES_OTHER_CREATURE.contains(&name.as_str())
            && watching(OPAL) > 0
            && animated > 0
            && count <= animated * mourners
    }
}

/// KD-15. A land that enters the battlefield under Test Moon has the
/// characteristics Moon gives it as it enters, so it has none of its
/// printed abilities and a replacement effect of those does not apply to it
/// (CR 614.12, CR 305.7, CR 613.1d). A Test Tapland played under a Moon
/// is an untapped Mountain in mettle-core. The old engine applies a land's
/// printed "enters tapped" (kiln `replacement`, N7), so its Tapland enters
/// tapped. Recognised only as that: a state divergence, or a decision one of
/// a kind that reads whether lands are tapped, where the two states differ
/// only in the tapped state of Test Taplands, each tapped in the old engine
/// and untapped in mettle-core, that entered since the state at the last
/// input ([`entered_since`]), with a Test Moon on mettle-core's
/// battlefield. The decision's tag, player, decider and rule are the same,
/// and mettle-core's options are the old engine's with extras (the Tapland
/// can be tapped for mana there): the same labels in the same order apart
/// from the extras.
pub const KD_15: KnownDifference = KnownDifference {
    id: "KD-15",
    cr: "614.12, 305.7",
    summary: "old engine applies the printed enters-tapped of a land that entered under Test Moon",
    matches: kd_15,
};

/// The decisions whose options depend on whether a permanent is tapped: what
/// can be cast or activated, and how mana is paid.
const READS_TAPPED: &[&str] = &["Priority", "PayMana", "ChooseSymbolPay", "ChooseCost"];

/// Whether `d` is a state divergence, or a decision one of a kind that reads
/// whether permanents are tapped ([`READS_TAPPED`]) and the same in tag, asker
/// and rule on both sides: the decision shows first when the next decision's
/// options depend on a tapped state. The options differ only in the direction
/// the tapped state explains: the engine where the permanent is untapped
/// (`core_untapped`: mettle-core, or else the old engine) offers the other's
/// labels, in the same order, and extras ([`extends`]).
fn summary_or_tapped_decision(d: &Divergence, core_untapped: bool) -> bool {
    match d.kind {
        DivergenceKind::Summary => true,
        DivergenceKind::Decision => {
            let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
                return false;
            };
            (&o.tag, o.player, o.decider, &o.cr) == (&n.tag, n.player, n.decider, &n.cr)
                && READS_TAPPED.contains(&o.tag.as_str())
                && if core_untapped {
                    extends(&o.labels, &n.labels)
                } else {
                    extends(&n.labels, &o.labels)
                }
        }
        _ => false,
    }
}

/// Whether `more` is `base` with extra labels: `base` is a subsequence of
/// `more`, so the same options come in the same order.
fn extends(base: &[String], more: &[String]) -> bool {
    let mut rest = more.iter();
    base.iter().all(|b| rest.any(|m| m == b))
}

fn kd_15(d: &Divergence) -> bool {
    let (Some(before), Some(old), Some(new)) =
        (&d.previous_summary, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    if !summary_or_tapped_decision(d, true) {
        return false;
    }
    if old.battlefield.len() != new.battlefield.len()
        || !new.battlefield.iter().any(|p| p.name == MOON)
    {
        return false;
    }
    // Only the tapped states differ.
    let mut same = new.clone();
    for (n, o) in same.battlefield.iter_mut().zip(&old.battlefield) {
        n.tapped = o.tapped;
    }
    if same != *old {
        return false;
    }
    let entered = entered_since(d, before, old);
    let mut differing = new
        .battlefield
        .iter()
        .zip(&old.battlefield)
        .enumerate()
        .filter(|(_, (n, o))| n.tapped != o.tapped)
        .peekable();
    differing.peek().is_some()
        && differing.all(|(i, (n, o))| n.name == TAPLAND && o.tapped && !n.tapped && entered(i))
}

/// Test Moon and Test Tapland, the cards KD-15 is about.
pub const MOON: &str = "Test Moon";
pub const TAPLAND: &str = "Test Tapland";

/// KD-16. A permanent enters the battlefield with the types it would have
/// there, so an enchantment that enters under a Test Opal is a creature as
/// it enters, and a replacement effect for creatures entering applies to it
/// (CR 614.12, CR 613.1d). Test Frost Orb makes the creatures of its
/// controller's opponents enter tapped (CR 614.1d); an opponent's non-Aura
/// enchantment ([`OPAL_ANIMATES`]) that enters under an Opal enters tapped
/// in mettle-core. The old engine reads a permanent's printed type line
/// there (N7), so it enters untapped. Recognised only as that: a state
/// divergence where the states differ only in the tapped state of permanents,
/// each a card of [`OPAL_ANIMATES`] (no token), tapped in mettle-core and
/// untapped in the old engine, that entered since the state at the last
/// input ([`entered_since`]), with a Test Opal on the battlefield and
/// a Test Frost Orb there whose controller is not the permanent's. A Test
/// Opal is such a card when another Opal is on the battlefield.
pub const KD_16: KnownDifference = KnownDifference {
    id: "KD-16",
    cr: "614.12, 613.1d, 614.1d",
    summary: "old engine enters an enchantment untapped that a Test Opal makes a creature under a Test Frost Orb",
    matches: kd_16,
};

/// Test Frost Orb, the card KD-11 and KD-16 are about.
pub const FROST_ORB: &str = "Test Frost Orb";

fn kd_16(d: &Divergence) -> bool {
    let (Some(before), Some(old), Some(new)) =
        (&d.previous_summary, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    if d.kind != DivergenceKind::Summary
        || old.battlefield.len() != new.battlefield.len()
        || !new.battlefield.iter().any(|p| p.name == OPAL)
    {
        return false;
    }
    let mut same = new.clone();
    for (n, o) in same.battlefield.iter_mut().zip(&old.battlefield) {
        n.tapped = o.tapped;
    }
    if same != *old {
        return false;
    }
    let entered = entered_since(d, before, old);
    let mut differing = new
        .battlefield
        .iter()
        .zip(&old.battlefield)
        .enumerate()
        .filter(|(_, (n, o))| n.tapped != o.tapped)
        .peekable();
    differing.peek().is_some()
        && differing.all(|(i, (n, o))| {
            n.tapped
                && !o.tapped
                && !n.token
                && entered(i)
                && (OPAL_ANIMATES.contains(&n.name.as_str())
                    // An Opal is an enchantment another Opal animates.
                    || n.name == OPAL && new.battlefield.iter().filter(|p| p.name == OPAL).count() > 1)
                && new
                    .battlefield
                    .iter()
                    .any(|p| p.name == FROST_ORB && p.controller != n.controller)
        })
}

/// KD-17. A permanent enters with the abilities it would have there, so a
/// creature that enters under a Test Humbler has none, and its "enters with
/// counters" does not apply (CR 614.12, CR 613.1f). Test Ballista cast for X
/// enters with X +1/+1 counters; under a Humbler it enters as a 1/1 with
/// none in mettle-core. The old engine applies the printed replacement
/// effect (N7), so its Ballista has the counters. Recognised only as that:
/// a state divergence where the states differ only in one Test Ballista,
/// which has `n` +1/+1 counters and `n` more power and toughness in the old
/// engine and no counters in mettle-core, that entered since the state at the
/// last input ([`entered_since`]), with a Test Humbler on the
/// battlefield.
pub const KD_17: KnownDifference = KnownDifference {
    id: "KD-17",
    cr: "614.12, 613.1f",
    summary: "old engine enters a creature with its printed counters under a Test Humbler",
    matches: kd_17,
};

/// Test Ballista, the card KD-17 is about.
pub const BALLISTA: &str = "Test Ballista";

fn kd_17(d: &Divergence) -> bool {
    let (Some(before), Some(old), Some(new)) =
        (&d.previous_summary, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    if d.kind != DivergenceKind::Summary
        || old.battlefield.len() != new.battlefield.len()
        || !new.battlefield.iter().any(|p| p.name == HUMBLER)
    {
        return false;
    }
    let entered = entered_since(d, before, old);
    let mut same = new.clone();
    let mut differing = 0;
    for (i, (n, o)) in same
        .battlefield
        .iter_mut()
        .zip(&old.battlefield)
        .enumerate()
    {
        if n.counters == o.counters && n.power == o.power && n.toughness == o.toughness {
            continue;
        }
        let [(kind, count)] = o.counters.as_slice() else {
            return false;
        };
        let more = i32::try_from(*count).unwrap_or(i32::MAX);
        if !entered(i)
            || n.name != BALLISTA
            || kind != "+1/+1"
            || !n.counters.is_empty()
            || o.power != n.power.map(|p| p.saturating_add(more))
            || o.toughness != n.toughness.map(|t| t.saturating_add(more))
        {
            return false;
        }
        n.counters.clone_from(&o.counters);
        n.power = o.power;
        n.toughness = o.toughness;
        differing += 1;
    }
    differing == 1 && same == *old
}

/// The cards with cumulative upkeep (CR 702.24a) of the synthetic pools and
/// of the real ones (a test checks the list against both).
pub const CUMULATIVE_UPKEEP: &[&str] = &["Test Hoarder", "Mystic Remora"];

/// The cards of the synthetic and real pools with a cost that needs "you
/// control a commander" (CR 903.3d; a test checks the list against both).
pub const CONTROL_COMMANDER: &[&str] = &[
    "Test Guardianship",
    "Deadly Rollick",
    "Deflecting Swat",
    "Fierce Guardianship",
];

/// Test Sentinel and Test Shelter, the cards KD-18 and KD-21 are about.
pub const SENTINEL: &str = "Test Sentinel";
pub const SHELTER: &str = "Test Shelter";

/// KD-18. An effect that needs information about its source, which is no
/// longer where it was, uses the source's last known information (CR 608.2h,
/// CR 113.7a). Test Sentinel's trigger asks the caster to pay {1} for each
/// point of its power. The old engine keeps no last known information for
/// it and reads 0 once the Sentinel has left: it asks "Don't pay / Pay" of a
/// player who can always pay nothing, and "Pay" draws nothing. mettle-core
/// charges the power the Sentinel last had (plan E4e, decided 12).
///
/// Both engines' snapshots show the departed source of the `PayUnless` and
/// of its `PayMana` as gone, without its name. That the trigger is a Test
/// Sentinel's comes from [`Divergence::new_departed_sentinel`], which reads
/// the ability's card.
///
/// Recognised only as that: at the last decision both engines agreed on, a
/// Test Sentinel's trigger whose source is gone was on top of mettle-core's
/// stack ([`Divergence::new_departed_sentinel`]), and either
/// - the old engine asks a `PayUnless` of the trigger that mettle-core,
///   finding the player unable to pay, does not: it asks a priority, the
///   Sentinel's controller having drawn and the ability gone from its stack.
///   The player has less mana to hand ([`mana_to_hand`]) than the
///   Sentinel's last known power;
/// - or, after "Pay" to that `PayUnless`, mettle-core asks its `PayMana`, or
///   has paid it without asking, where the old engine has paid nothing.
///
/// The states differ only as that shape says:
/// - not asked: the Sentinel's controller has drawn a card in mettle-core
///   (unless that library is empty), and the trigger has left its stack and
///   is still on the old one; nothing is tapped or spent;
/// - `PayMana` asked: the trigger is still on mettle-core's stack and has
///   left the old one; nothing is paid yet;
/// - paid without asking: the payer has more permanents tapped or another
///   mana pool in mettle-core.
pub const KD_18: KnownDifference = KnownDifference {
    id: "KD-18",
    cr: "608.2h, 113.7a",
    summary: "old engine reads the power of a Test Sentinel that left as 0",
    matches: kd_18,
};

fn kd_18(d: &Divergence) -> bool {
    let (Some((controller, power)), Some(previous), Some(o), Some(n), Some(old), Some(new)) = (
        d.new_departed_sentinel,
        &d.previous,
        &d.old_decision,
        &d.new_decision,
        &d.old_summary,
        &d.new_summary,
    ) else {
        return false;
    };
    let asks_to_pay = |x: &DecisionSnapshot| {
        matches!(&x.detail, DecisionDetail::Optional { source, kind }
            if kind == "PayUnless" && source.zone == "gone")
            && x.player != controller
    };
    let chose_pay = asks_to_pay(previous)
        && matches!(d.last_input, Some(Input::Choose(i))
            if previous.labels.get(i as usize).is_some_and(|l| l == "Pay"));
    // Who pays, and what mettle-core did instead.
    let (payer, did) =
        if asks_to_pay(o) && n.tag == "Priority" && mana_to_hand(old, o.player, &[]) < power {
            (o.player, Resolution::Drew)
        } else if chose_pay {
            let paying = matches!(&n.detail, DecisionDetail::PayMana { spell, .. }
            if spell.zone == "gone" && n.player == previous.player);
            let went_on = o.tag == "Priority" && (paying || n.tag == "Priority")
                || d.kind == DivergenceKind::Summary && o == n;
            if !went_on {
                return false;
            }
            let did = if paying {
                Resolution::Asks
            } else {
                Resolution::Paid
            };
            (previous.player, did)
        } else {
            return false;
        };
    matches!(d.kind, DivergenceKind::Decision | DivergenceKind::Summary)
        && sentinel_resolution_differs(old, new, controller, payer, did)
}

/// What mettle-core did with a departed Sentinel's trigger where the old
/// engine did otherwise (KD-18).
#[derive(Clone, Copy, PartialEq)]
enum Resolution {
    /// The payer couldn't pay: its controller drew.
    Drew,
    /// After "Pay", it asks the `PayMana`.
    Asks,
    /// After "Pay", it has paid without asking.
    Paid,
}

/// Whether `new` is `old` apart from what KD-18 allows for `did`.
fn sentinel_resolution_differs(
    old: &PublicSummary,
    new: &PublicSummary,
    controller: u8,
    payer: u8,
    did: Resolution,
) -> bool {
    let mut same = new.clone();
    // Whether `more` is `less` with the Sentinel's trigger on top.
    let on_top = |more: &[StackSummary], less: &[StackSummary]| {
        more.split_last()
            .is_some_and(|(t, rest)| t.triggered && t.name == SENTINEL && rest == less)
    };
    // The ability is finished in one engine and not yet in the other.
    let stacks = match did {
        Resolution::Drew => on_top(&old.stack, &new.stack),
        Resolution::Asks => on_top(&new.stack, &old.stack),
        Resolution::Paid => new.stack == old.stack,
    };
    if !stacks || same.battlefield.len() != old.battlefield.len() {
        return false;
    }
    same.stack.clone_from(&old.stack);
    let mut paid = false;
    if did == Resolution::Paid {
        for (n, o) in same.battlefield.iter_mut().zip(&old.battlefield) {
            if n.controller == payer && n.tapped && !o.tapped {
                n.tapped = false;
                paid = true;
            }
        }
        if let (Some(n), Some(o)) = (
            same.players.get_mut(usize::from(payer)),
            old.players.get(usize::from(payer)),
        ) {
            paid |= n.mana_pool != o.mana_pool;
            n.mana_pool = o.mana_pool;
        }
        if !paid {
            return false;
        }
    }
    if did == Resolution::Drew {
        let c = usize::from(controller);
        let (Some(n), Some(o)) = (same.players.get_mut(c), old.players.get(c)) else {
            return false;
        };
        // The top card of the library (its last) is now in the hand; an
        // empty library gives none (CR 121.4).
        let mut drawn = o.clone();
        if let Some(card) = drawn.library.pop() {
            drawn.hand.push(card);
        }
        if (&n.hand, &n.library) != (&drawn.hand, &drawn.library) {
            return false;
        }
        n.hand.clone_from(&o.hand);
        n.library.clone_from(&o.library);
    }
    same == *old
}

/// KD-19. The cleanup step removes all damage marked on permanents,
/// phased-out ones included (CR 514.2). The old engine removes it only from
/// the permanents then on its battlefield, so a permanent that was phased
/// out at cleanup phases in with its damage (plan E4e, decided 12).
///
/// Recognised only as that: a state divergence whose only differences are
/// permanents that were damaged, phased out at a cleanup step and have phased
/// in since the last agreed decision ([`Divergence::new_cleanup_phased`]), each
/// with no damage in mettle-core and either more in the old engine or gone
/// from its battlefield, the damage having destroyed it (in its owner's
/// graveyard there, a token in none).
pub const KD_19: KnownDifference = KnownDifference {
    id: "KD-19",
    cr: "514.2",
    summary: "old engine keeps the damage on a permanent that was phased out at cleanup",
    matches: kd_19,
};

fn kd_19(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    if d.kind != DivergenceKind::Summary || d.new_cleanup_phased.is_empty() {
        return false;
    }
    let mut same = old.clone();
    let mut now = old.battlefield.iter().peekable();
    let mut dead = Vec::new();
    let mut differs = false;
    for (i, n) in new.battlefield.iter().enumerate() {
        let phased = d.new_cleanup_phased.contains(&i) && n.damage == 0;
        match now.peek() {
            Some(o) if *o == n => {
                now.next();
            }
            Some(o) if phased && with_more_damage(n, o) => {
                differs = true;
                now.next();
            }
            _ if phased && n.toughness.is_some() => dead.push(n),
            _ => return false,
        }
    }
    if now.next().is_some() {
        return false;
    }
    // The ones that died are in their owners' graveyards in the old engine.
    for p in &dead {
        differs = true;
        if p.token {
            continue;
        }
        let Some(player) = same.players.get_mut(usize::from(p.owner)) else {
            return false;
        };
        let Some(at) = player.graveyard.iter().rposition(|c| *c == p.name) else {
            return false;
        };
        player.graveyard.remove(at);
    }
    same.battlefield.clone_from(&new.battlefield);
    differs && same == *new
}

/// KD-20. An Aura or Equipment that phased out indirectly, with what it is
/// attached to, phases in only with it (CR 702.26g). The old engine records
/// it under its own controller and phases it in at that player's untap step,
/// without its host when another player controls that (plan E4e, decided
/// 12).
///
/// Recognised only as that: the old engine's battlefield is mettle-core's
/// with extra permanents, each an attachment mettle-core still holds phased
/// out with a host of another controller
/// ([`Divergence::new_held_attachments`], by name, owner and controller),
/// and nothing else differs in the states. It shows as a state divergence,
/// or as a decision one of the same kind, asker and rule whose old options
/// are mettle-core's with extras, each naming such an attachment, the rest of
/// the decision the same ([`same_but_options`]), or are the
/// same, the decisions differing only in the places the extra permanents
/// shift ([`same_but_places`]).
pub const KD_20: KnownDifference = KnownDifference {
    id: "KD-20",
    cr: "702.26g",
    summary: "old engine phases an indirectly phased-out attachment in without its host",
    matches: kd_20,
};

fn kd_20(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    let mut held = d.new_held_attachments.clone();
    let mut now = new.battlefield.iter().peekable();
    let mut extra = Vec::new();
    let mut places = Vec::new();
    for (place, o) in old.battlefield.iter().enumerate() {
        if now.peek() == Some(&o) {
            now.next();
            continue;
        }
        let Some(at) = held.iter().position(|(name, owner, controller)| {
            (name, *owner, *controller) == (&o.name, o.owner, o.controller)
        }) else {
            return false;
        };
        held.remove(at);
        extra.push(o.name.as_str());
        places.push(place);
    }
    let mut same = old.clone();
    same.battlefield.clone_from(&new.battlefield);
    if extra.is_empty() || now.next().is_some() || same != *new {
        return false;
    }
    match d.kind {
        DivergenceKind::Summary => true,
        DivergenceKind::Decision => {
            let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
                return false;
            };
            (o.id, &o.tag, o.player, o.decider, &o.cr) == (n.id, &n.tag, n.player, n.decider, &n.cr)
                && (o.labels == n.labels && same_but_places(o, &places, n)
                    || extras(&o.labels, &n.labels).is_some_and(|more| {
                        more.iter()
                            .all(|l| extra.iter().any(|name| l.contains(name)))
                    }) && same_but_options(o, &places, n))
        }
        _ => false,
    }
}

/// Whether the detail of `more` is that of `fewer` once the battlefield has
/// lost the permanents at `places` of `more`'s: each place after one moves
/// down, and `more`'s refers to none of them.
fn same_but_places(more: &DecisionSnapshot, places: &[usize], fewer: &DecisionSnapshot) -> bool {
    same_without(more, places, fewer, false)
}

/// [`same_but_places`], but `more` may also have options that refer to the
/// permanents at `places`: the elements of its detail's lists that do so are
/// dropped first.
fn same_but_options(more: &DecisionSnapshot, places: &[usize], fewer: &DecisionSnapshot) -> bool {
    same_without(more, places, fewer, true)
}

fn same_without(
    more: &DecisionSnapshot,
    places: &[usize],
    fewer: &DecisionSnapshot,
    drop_options: bool,
) -> bool {
    // Every reference to an object is read from the serialised form, so that
    // no kind of decision is left out. A list is one of options until an
    // outer one has been (`options`).
    fn moved(v: &mut Value, places: &[usize], options: bool) -> Option<()> {
        match v {
            Value::Object(map) => {
                if map.get("zone").and_then(Value::as_str) == Some("Battlefield") {
                    let at = usize::try_from(map.get("index")?.as_u64()?).ok()?;
                    if places.contains(&at) {
                        return None;
                    }
                    let below = places.iter().filter(|p| **p < at).count();
                    map.insert("index".to_owned(), Value::from(at - below));
                }
                map.values_mut().try_for_each(|x| moved(x, places, options))
            }
            Value::Array(all) if options => {
                all.retain_mut(|x| moved(x, places, false).is_some());
                Some(())
            }
            Value::Array(all) => all.iter_mut().try_for_each(|x| moved(x, places, false)),
            _ => Some(()),
        }
    }
    let (Ok(mut a), Ok(b)) = (
        serde_json::to_value(&more.detail),
        serde_json::to_value(&fewer.detail),
    ) else {
        return false;
    };
    moved(&mut a, places, drop_options).is_some() && a == b
}

/// The E4g pool's spells with a Phyrexian mana symbol (CR 107.4f); a test
/// checks the list against the pool.
///
/// The pool of real cards (`e4f-real`) needs no entry in this list or in the
/// mana lists below: KD-18 is gated by name on Test Sentinel, and KD-21 on
/// this list (Test Probe alone) together with a life total that can't
/// change, which no accepted real card makes. KD-10 and KD-14 read lists
/// that fail closed: a card not listed leaves a divergence unexplained.
pub const PHYREXIAN_SPELLS: &[&str] = &["Test Probe"];

/// The E4g pool's permanents, tokens included, with a mana ability that can
/// make blue (CR 605.1a), each of which taps its source (CR 107.5); a test
/// checks the list against the pool. Only the abilities [`MANA_SOURCES`]
/// counts are read. A source is listed even when a condition or the game's
/// state keeps it from making blue at times (Test Metal Mox, Test Caverns,
/// Test Orchard, Test Chrome, Test Amber; CR 106.7): a longer list only
/// makes KD-21 apply less, so it fails closed.
pub const BLUE_SOURCES: &[&str] = &[
    "Test Island",
    "Test Petal",
    "Test Confluence",
    "Test Signet",
    "Test Prism Bird",
    "Treasure",
    "Test Tapland",
    "Test Tower",
    "Test Orchard",
    "Test Chrome",
    "Test Amber",
    "Test Channel Shoal",
    "Test Metal Mox",
    "Test Caverns",
    "Test Brass",
];

/// The E4g pool's permanents, tokens included, with a mana ability (CR
/// 605.1a), each with the most mana one activation adds; each of those
/// abilities taps its source (CR 107.5). A test checks the list against the
/// pool. Only the `{T}` abilities that pay for costs are counted: an
/// ability that works from a hand (CR 113.6m), one whose cost sacrifices
/// its source without tapping it, and one whose mana can be spent only on
/// some spells (CR 106.6) are left out, as neither engine counts them when
/// it judges what a player can pay. A dynamic ability counts as 1, but one
/// that adds a mana for each creature is in [`CREATURE_MANA_SOURCES`].
pub const MANA_SOURCES: &[(&str, u32)] = &[
    ("Test Plains", 1),
    ("Test Island", 1),
    ("Test Swamp", 1),
    ("Test Mountain", 1),
    ("Test Forest", 1),
    ("Test Wastes", 1),
    ("Test Rock", 2),
    ("Test Petal", 1),
    ("Test Tomb", 2),
    ("Test Confluence", 1),
    ("Test Signet", 2),
    ("Test Elf", 1),
    ("Test Prism Bird", 1),
    ("Treasure", 1),
    ("Test Tapland", 1),
    ("Test Vault", 3),
    ("Test Tower", 1),
    ("Test Orchard", 1),
    ("Test Chrome", 1),
    ("Test Amber", 1),
    ("Test Channel Grove", 1),
    ("Test Channel Shoal", 1),
    ("Test Metal Mox", 1),
    ("Test Burrower", 1),
    ("Test Caverns", 1),
    ("Test Brass", 1),
    ("Test Strongbox", 3),
];

/// The E4g pool's permanents whose mana ability adds one mana for each
/// creature its controller controls, counted as [`MANA_SOURCES`]' are; a
/// test checks the list against the pool.
pub const CREATURE_MANA_SOURCES: &[&str] = &["Test Cradle"];

/// The E4g pool's lands without a mana ability of their own, which have one
/// once a land type effect of [`LAND_TYPE_EFFECTS`] gives them a type (CR
/// 305.6); a test checks the list against the pool.
pub const TYPELESS_LANDS: &[&str] = &["Test Fetch", "Test Crypt"];

/// The E4g pool's cards that give lands a basic land type (CR 305.7).
pub const LAND_TYPE_EFFECTS: &[&str] = &["Test Moon", "Test Crypt"];

/// The E4g pool's permanent that adds one more mana when its controller taps
/// a nonland for mana (CR 605.1b).
pub const BONDER: &str = "Test Bonder";

/// The [`MANA_SOURCES`] whose mana abilities also cost life, which a player
/// whose life can't change can't pay (CR 119.8); a test checks the list
/// against the pool.
pub const LIFE_COST_SOURCES: &[&str] = &["Test Confluence"];

/// The E4g pool's cards with an ability that may be activated only as a
/// sorcery, by name and ability index (CR 602.5d, 702.6a); a test checks the
/// list against the pool.
pub const SORCERY_ABILITIES: &[(&str, u8)] = &[("Test Totem", 0), ("Test Sword", 2)];

/// The E4g pool's cards whose casting is sorcery-speed: the cards, lands
/// aside, that are no instants and have no flash (CR 117.1a, 307.1, 702.8a);
/// a test checks the list against the pool. A card not listed is not taken
/// for one.
pub const SORCERY_SPEED_SPELLS: &[&str] = &[
    "Test Wall",
    "Test Blast",
    "Test Study",
    "Test Tutor",
    "Test Land Seeker",
    "Test Seal",
    "Test Ponder",
    "Test Windfall",
    "Test Gamble",
    "Test Purge",
    "Test Mind Rot",
    "Test Ascension",
    "Test Reckoning",
    "Test Bargain",
    "Test Seer",
    "Test Sign",
    "Test Enchantment",
    "Test Blade",
    "Test Probe",
    "Test Fireball",
    "Test Offering",
    "Test Rock",
    "Test Petal",
    "Test Signet",
    "Test Totem",
    "Test Bear",
    "Test Ogre",
    "Test Bird",
    "Test Archer",
    "Test Knight",
    "Test Duelist",
    "Test Assassin",
    "Test Vampire",
    "Test Rhino",
    "Test Sentry",
    "Test Raider",
    "Test Brute",
    "Test Wurm",
    "Test Drake",
    "Test Golem",
    "Test Elf",
    "Test Champion",
    "Test Hexproof Bear",
    "Test Shroud Bear",
    "Test Guardian",
    "Test Prism Bird",
    "Test Pinger",
    "Test Treasure Maker",
    "Test Growth Counter",
    "Test Battery",
    "Test Paladin",
    "Test Watcher",
    "Test Leech",
    "Test Herald",
    "Test Breaker",
    "Test Martyr",
    "Test Mourner",
    "Test Tactician",
    "Test Archer Lord",
    "Test Bonder",
    "Test Hoarder",
    "Test Muster",
    "Test Warden",
    "Test Mirror",
    "Test Bond",
    "Test Blood",
    "Parity Bloom",
    "Test Frost Orb",
    "Test Thief",
    "Test Maniac",
    "Test Abstainer",
    "Test Vault",
    "Test Diamond",
    "Test Hoard Seer",
    "Test Orb",
    "Test Abolisher",
    "Test Ballista",
    "Test Moon",
    "Test Humbler",
    "Test Opal",
    "Test Anthem",
    "Test Reflection",
    "Test Usurper",
    "Test Blessing",
    "Test Sword",
    "Test Rally",
    "Test Sentinel",
    "Test Scepter",
    "Test Mimic",
    "Test Commander",
    "Test Titan",
    "Test Partner Red",
    "Test Partner Blue",
    "Test Chrome",
    "Test Amber",
    "Test Carpet",
    "Test Spirit Guide",
    "Test Metal Mox",
    "Test Lens",
    "Test Burrower",
    "Test Strongbox",
];

/// The names of `player`'s untapped permanents in `s`.
fn untapped_of(s: &PublicSummary, player: u8) -> impl Iterator<Item = &str> {
    s.battlefield
        .iter()
        .filter(move |x| x.controller == player && !x.tapped)
        .map(|x| x.name.as_str())
}

/// The most mana `player` has to hand in `s`: the pool, and what each of its
/// untapped [`MANA_SOURCES`] and, under a [`LAND_TYPE_EFFECTS`] card,
/// [`TYPELESS_LANDS`] can add, each of its untapped
/// [`CREATURE_MANA_SOURCES`] one for each creature it controls, one more
/// for each [`BONDER`] it controls. The sources in `not` are left out. A
/// player `s` does not have counts as having any amount.
///
/// It must not be less than what mettle-core could pay with, as KD-18 and
/// KD-21 explain a divergence only when it is small enough; each term errs
/// on the high side:
/// - Summoning sickness, costs and lands are not told apart, and a source
///   counts the most one activation of any of its abilities adds.
/// - Under a land type effect, any land may have a basic land type's
///   ability, which adds one (CR 305.6, 305.7): a typeless land counts 1,
///   and a creature mana source at least 1.
/// - A creature mana source counts every permanent of its controller that
///   may be a creature: one whose power the summary shows (it shows one for
///   every creature whose card prints one), and, as the summary shows none
///   for an enchantment an effect makes a creature (CR 613.1d), under a
///   Test Opal every [`OPAL_ANIMATES`] card, and every Opal while there is
///   more than one. Nothing else in the pool makes a permanent a creature
///   (a test checks [`OPAL_ANIMATES`] against the pool).
fn mana_to_hand(s: &PublicSummary, player: u8, not: &[&str]) -> u32 {
    let Some(p) = s.players.get(usize::from(player)) else {
        return u32::MAX;
    };
    let typed = s
        .battlefield
        .iter()
        .any(|x| LAND_TYPE_EFFECTS.contains(&x.name.as_str()));
    let bonders = s
        .battlefield
        .iter()
        .filter(|x| x.controller == player && x.name == BONDER)
        .map(|_| 1)
        .sum::<u32>();
    let opals = s.battlefield.iter().filter(|x| x.name == OPAL).count();
    let animated =
        |name: &str| opals > 0 && OPAL_ANIMATES.contains(&name) || opals > 1 && name == OPAL;
    let creatures = s
        .battlefield
        .iter()
        .filter(|x| x.controller == player && (x.power.is_some() || animated(&x.name)))
        .map(|_| 1)
        .sum::<u32>();
    untapped_of(s, player)
        .filter(|name| !not.contains(name))
        .filter_map(|name| {
            MANA_SOURCES
                .iter()
                .find(|m| m.0 == name)
                .map(|m| m.1)
                .or_else(|| (typed && TYPELESS_LANDS.contains(&name)).then_some(1))
                .or_else(|| {
                    CREATURE_MANA_SOURCES
                        .contains(&name)
                        .then_some(creatures.max(u32::from(typed)))
                })
        })
        .map(|most| most + bonders)
        .chain(p.mana_pool)
        .sum()
}

/// KD-21. A player whose life total can't change can't pay life (CR 119.8),
/// so a Phyrexian mana symbol can only be paid with mana (CR 107.4f). The
/// old engine checks that rule for life costs but not for Phyrexian symbols
/// (plan E4e, decided 12): under its own Test Shelter a player is offered
/// Test Probe with no blue mana to pay for it.
///
/// Recognised only as that, for a player whose life can't change
/// ([`Divergence::new_life_locked`]), in a decision divergence between
/// states that are the same:
/// - both engines give that player the same priority, the old engine with
///   extra options that each cast a [`PHYREXIAN_SPELLS`] card, the player
///   having no blue mana in the pool and no untapped [`BLUE_SOURCES`]
///   permanent to make any; under a Test Overseer of theirs, which lets any
///   mana pay for a card it exiled (CR 609.4b), no mana to hand at all
///   ([`mana_to_hand`]). [`LIFE_COST_SOURCES`] don't count;
/// - or the old engine asks that player how to pay a Phyrexian symbol of
///   such a spell, `TwoLife` among the options, and mettle-core, left with
///   mana only, asks nothing of the kind but that spell's `PayMana`.
///
/// KD-25 can apply at the same priority (Test Shelter locks the life total
/// and phases out the commander together). A player who then holds both a
/// Probe and a Test Guardianship is offered extras of both kinds, which
/// neither recogniser accepts, so the divergence stays unexplained (it fails
/// closed).
pub const KD_21: KnownDifference = KnownDifference {
    id: "KD-21",
    cr: "119.8, 107.4f",
    summary: "old engine pays a Phyrexian symbol with life while life can't change",
    matches: kd_21,
};

fn kd_21(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        return false;
    };
    if d.kind != DivergenceKind::Decision
        || old != new
        || !d.new_life_locked.contains(&o.player)
        || (o.id, o.player, o.decider) != (n.id, n.player, n.decider)
    {
        return false;
    }
    match &o.detail {
        DecisionDetail::Priority { .. } => {
            // With mana for it, both engines should offer the cast: blue
            // mana, or any under a Test Overseer.
            let any_color = old
                .battlefield
                .iter()
                .any(|p| p.controller == o.player && p.name == OVERSEER);
            // The player can't pay the life a source may also cost.
            let payable = if any_color {
                mana_to_hand(old, o.player, LIFE_COST_SOURCES) > 0
            } else {
                old.players
                    .get(usize::from(o.player))
                    .is_none_or(|p| p.mana_pool[1] > 0)
                    || untapped_of(old, o.player).any(|name| {
                        BLUE_SOURCES.contains(&name) && !LIFE_COST_SOURCES.contains(&name)
                    })
            };
            !payable
                && (&o.tag, &o.cr) == (&n.tag, &n.cr)
                && extras(&o.labels, &n.labels).is_some_and(|more| {
                    more.iter().all(|l| {
                        l.strip_prefix("Cast ")
                            .is_some_and(|c| PHYREXIAN_SPELLS.contains(&c))
                    })
                })
        }
        DecisionDetail::ChooseSymbolPay {
            spell,
            symbol,
            options,
        } => {
            PHYREXIAN_SPELLS.contains(&spell.name.as_str())
                && symbol.contains("/P")
                && options.iter().any(|x| x == "TwoLife")
                && matches!(&n.detail, DecisionDetail::PayMana { spell: s, .. } if s == spell)
        }
        _ => false,
    }
}

/// The E4e pool's attachments that change their host's power or toughness,
/// with by how much.
pub const PUMPS: &[(&str, i32, i32)] = &[("Test Blessing", 1, 1), ("Test Sword", 2, 0)];

/// KD-22. The other side of KD-20: an Aura or Equipment that phased out
/// indirectly phases in with what it is attached to (CR 702.26g), at that
/// permanent's controller's untap step. The old engine waits for the
/// attachment's controller's, so for a while only mettle-core has it, and its
/// host has its power and toughness (plan E4e, task 10).
///
/// Recognised only as that: mettle-core's state without the attachments of
/// another controller that phased in with their host since the last agreed
/// decision ([`Divergence::new_rejoined`], each a [`PUMPS`] card) and without
/// what they give their host is the old engine's state exactly. It shows as a
/// state divergence, or as a decision one of the same kind, asker and rule
/// whose options are the old engine's, with extras that each name such an
/// attachment, the rest of the decision the same ([`same_but_options`]), or
/// are the same, the decisions differing only in the places
/// the attachments shift ([`same_but_places`]).
pub const KD_22: KnownDifference = KnownDifference {
    id: "KD-22",
    cr: "702.26g",
    summary: "old engine leaves an indirectly phased-out attachment out when its host phases in",
    matches: kd_22,
};

fn kd_22(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    let mut same = new.clone();
    let mut names = Vec::new();
    for &(place, host) in &d.new_rejoined {
        let Some(name) = new.battlefield.get(place).map(|p| p.name.as_str()) else {
            return false;
        };
        let (Some(&(_, power, toughness)), Some(host)) = (
            PUMPS.iter().find(|p| p.0 == name),
            same.battlefield.get_mut(host),
        ) else {
            return false;
        };
        host.power = host.power.map(|p| p - power);
        host.toughness = host.toughness.map(|t| t - toughness);
        names.push(name);
    }
    for &(place, _) in d.new_rejoined.iter().rev() {
        if place >= same.battlefield.len() {
            return false;
        }
        same.battlefield.remove(place);
    }
    if names.is_empty() || same != *old {
        return false;
    }
    let rejoined: Vec<usize> = d.new_rejoined.iter().map(|r| r.0).collect();
    match d.kind {
        DivergenceKind::Summary => true,
        DivergenceKind::Decision => {
            let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
                return false;
            };
            (o.id, &o.tag, o.player, o.decider, &o.cr) == (n.id, &n.tag, n.player, n.decider, &n.cr)
                && (o.labels == n.labels && same_but_places(n, &rejoined, o)
                    || extras(&n.labels, &o.labels).is_some_and(|more| {
                        more.iter()
                            .all(|l| names.iter().any(|name| l.contains(name)))
                    }) && same_but_options(n, &rejoined, o))
        }
        _ => false,
    }
}

/// KD-23. Cumulative upkeep acts only on a permanent on the battlefield (CR
/// 702.24a, 603.4), and a phased-out one is treated as though it does not
/// exist (CR 702.26b): when its trigger resolves with the permanent phased
/// out or gone, nothing is paid or sacrificed. The old engine leaves that
/// condition out, asks to pay for the permanent and, if it phased out,
/// sacrifices it (plan E4e, task 10; gone: plan E4f, task 10).
///
/// Recognised only as that: at the last decision both engines agreed on, a
/// [`CUMULATIVE_UPKEEP`] card's cumulative upkeep trigger was on top of the
/// stack, its permanent phased out ([`Divergence::new_phased_upkeep`]) or no
/// longer on the battlefield ([`Divergence::new_departed_upkeep`]), and
/// either
/// - the old engine asks the controller a `PayUnless` of it, the trigger
///   still on its stack, where mettle-core is at a priority with the trigger
///   gone and everything else the same: the active player's, as after a
///   resolution (CR 117.3b). A permanent that left is shown as gone without
///   its name, as one that died is (see `old_source` in the snapshots);
/// - or, for a phased-out permanent, the states differ only in its card, in
///   its owner's graveyard in the old engine alone, the trigger gone from
///   both stacks.
pub const KD_23: KnownDifference = KnownDifference {
    id: "KD-23",
    cr: "702.24a, 603.4, 702.26b",
    summary: "old engine asks for or sacrifices for the cumulative upkeep of a permanent that is phased out or gone",
    matches: kd_23,
};

fn kd_23(d: &Divergence) -> bool {
    // The trigger's permanent, with its owner if it phased out; one that left
    // the battlefield is not there for the old engine to sacrifice.
    let (name, controller, phased_owner) = match (&d.new_phased_upkeep, &d.new_departed_upkeep) {
        (Some((name, owner, controller)), _) => (name, controller, Some(*owner)),
        (None, Some((name, controller))) => (name, controller, None),
        (None, None) => return false,
    };
    let (Some(before), Some(old), Some(new)) =
        (&d.previous_summary, &d.old_summary, &d.new_summary)
    else {
        return false;
    };
    let its_trigger =
        |i: &StackSummary| i.triggered && i.name == *name && i.controller == *controller;
    if !before.stack.last().is_some_and(its_trigger) {
        return false;
    }
    let mut same = old.clone();
    match d.kind {
        DivergenceKind::Decision => {
            let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
                return false;
            };
            let shown = if phased_owner.is_some() {
                name.as_str()
            } else {
                "?"
            };
            let asked = matches!(&o.detail, DecisionDetail::Optional { source, kind }
                if kind == "PayUnless" && source.zone == "gone" && source.name == shown);
            if !asked || o.player != *controller || n.tag != "Priority" {
                return false;
            }
            (n.player, n.decider) == (new.active, new.active)
                && same.stack.pop().is_some_and(|i| its_trigger(&i))
                && same == *new
        }
        DivergenceKind::Summary => {
            let below = &before.stack[..before.stack.len() - 1];
            let Some(player) = phased_owner.and_then(|o| same.players.get_mut(usize::from(o)))
            else {
                return false;
            };
            new.stack == below && player.graveyard.pop().as_ref() == Some(name) && same == *new
        }
        _ => false,
    }
}

/// KD-24. A leaves-the-battlefield ability looks back at what its source was
/// just before (CR 603.10a), and a copy had the abilities it copied (CR
/// 707.2). For a source that left in the same simultaneous batch, before
/// what died, the old engine reads the source's own card instead: a token
/// copy or a Test Mimic that copied a Test Mourner does not see the others
/// die (plan E4e, task 10).
///
/// Recognised only as that, from the engines' logs: every dies trigger only
/// one of them logged ([`Divergence::trigger_extras`]) has a cause as for
/// KD-14, at least one of them a copy that had left first, and the
/// divergence shows exactly those triggers ([`shows_only_triggers`]; not
/// KD-14's order against triggers put on a stack, which no gate showed for
/// it).
pub const KD_24: KnownDifference = KnownDifference {
    id: "KD-24",
    cr: "603.10a, 707.2",
    summary: "old engine looks back at a copy's own card for a trigger of one that left first",
    matches: kd_24,
};

fn kd_24(d: &Divergence) -> bool {
    d.trigger_extras
        .iter()
        .any(|x| x.cause == Some(TriggerCause::Copy))
        && causes_hold(d)
        && shows_only_triggers(d, false)
}

/// KD-25. A phased-out permanent is treated as though it does not exist (CR
/// 702.26b), so a player whose commander is phased out does not control a
/// commander (CR 903.3d). The old engine counts it and offers the
/// alternative cost that needs one (plan E4f, task 10).
///
/// Recognised only as that: the same priority in the same states, asked of a
/// player who controls a phased-out commander and no other
/// ([`Divergence::new_phased_commander`]), where the old engine's options
/// are mettle-core's and casts of [`CONTROL_COMMANDER`] cards from that
/// player's hand.
///
/// Together with KD-21 (Test Shelter locks the life total and phases out the
/// commander) the old engine's extras can be of both kinds, which neither
/// recogniser accepts: the divergence stays unexplained (it fails closed).
pub const KD_25: KnownDifference = KnownDifference {
    id: "KD-25",
    cr: "702.26b, 903.3d",
    summary: "old engine counts a phased-out commander as controlled",
    matches: kd_25,
};

fn kd_25(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        return false;
    };
    if d.kind != DivergenceKind::Decision
        || old != new
        || !d.new_phased_commander.contains(&o.player)
        || (o.id, o.player, o.decider, &o.tag, &o.cr) != (n.id, n.player, n.decider, &n.tag, &n.cr)
    {
        return false;
    }
    let (DecisionDetail::Priority { actions: more }, DecisionDetail::Priority { actions: fewer }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    let hand = format!("Hand({})", PlayerId(o.player));
    let needs_commander = |a: &&ActionSnapshot| {
        matches!(a, ActionSnapshot::Cast(c)
            if c.zone == hand && CONTROL_COMMANDER.contains(&c.name.as_str()))
    };
    extras(more, fewer).is_some_and(|x| x.iter().all(needs_commander))
        && extras(&o.labels, &n.labels).is_some_and(|x| {
            x.iter().all(|l| {
                l.strip_prefix("Cast ")
                    .is_some_and(|c| CONTROL_COMMANDER.contains(&c))
            })
        })
}

/// The E4g pool's and the real cards' permanents with a mana ability that
/// adds one mana of any color a land an opponent controls could produce (CR
/// 106.7), the only mana ability each prints, so the first of a permanent's
/// mana abilities (a land type can add another after it, CR 305.6); a test
/// checks the list against the pools and `cards/defs`.
pub const OPPONENT_LAND_COLOR_SOURCES: &[&str] =
    &["Test Orchard", "Exotic Orchard", "Fellwar Stone"];

/// The E4g pool's and the real cards' lands whose mana ability picks the
/// mana it adds by a condition (plan E4g, decided 6): {C}, or one mana of any
/// color while the land has a luck counter (CR 122.1); a test checks the
/// list against the pools and `cards/defs`.
pub const CONDITIONAL_MANA_LANDS: &[&str] = &["Test Caverns", "Gemstone Caverns"];

/// The name of the counter that makes a [`CONDITIONAL_MANA_LANDS`] land add
/// a color.
const LUCK: &str = "luck";

/// The one-mana bags of each color, W U B R G (CR 105.1), in the order both
/// engines offer them.
const ONE_OF_EACH_COLOR: [[u8; 6]; 5] = [
    [1, 0, 0, 0, 0, 0],
    [0, 1, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 0],
    [0, 0, 0, 1, 0, 0],
    [0, 0, 0, 0, 1, 0],
];

/// The colors' symbols, W U B R G (CR 105.1), in the order of
/// [`ONE_OF_EACH_COLOR`].
const COLOR_SYMBOLS: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

/// KD-26. The mana a land could produce is what its abilities would produce
/// if they resolved now (CR 106.7), so a Test Caverns or Gemstone Caverns
/// with no luck counter could produce only {C}, and gives no color to a Test
/// Orchard, Exotic Orchard or Fellwar Stone of an opponent's. The old engine
/// counts every mana a conditional mana ability could add, both of its
/// branches: for it such a land gives all five colors (plan E4g, decided 6
/// and 13; S6).
///
/// Recognised only as that, in a decision divergence between states that
/// are the same: the decisions have the same id and asker; the player asked
/// controls a permanent of [`OPPONENT_LAND_COLOR_SOURCES`]; an opponent of
/// theirs still in the game controls a [`CONDITIONAL_MANA_LANDS`] land with
/// no luck counter, and none controls one with a luck counter (mettle-core
/// would count every color too); no Test Moon makes those lands Mountains
/// without their own abilities (CR 305.7). In the first three forms the
/// decisions have the same kind and rule, and the old engine's options are
/// mettle-core's, in order, with extras the colors could explain:
/// - `ChooseMana` for such a permanent of the player's: the old engine
///   offers the five colors, mettle-core two or more of them (it adds a
///   single outcome without asking, so one would be its own error);
/// - priority: an extra option casts a card the player holds or activates
///   an ability of one (CR 601.2h): a card in their hand, or a commander of
///   theirs in the command zone (CR 903.8; ruling R-6b-1); whose mana cost
///   has a colored mana symbol (CR 202.2, [`Divergence::old_colored_costs`]),
///   or any mana cost when such a permanent of the player's that the player
///   can tap `for mana` in both engines adds no mana in mettle-core
///   ([`Divergence::new_dry_readers`]; plan E4g, Task 8a), as the old engine
///   has it add one mana more; and which is no [`CONTROL_COMMANDER`] card
///   (ruling R-6b-3); or the option that taps such a permanent of the
///   player's for its first mana ability is labelled `for mana` by the old
///   engine and `for` one color by mettle-core; and the player can tap such
///   a permanent so in both engines (the old label `for mana`);
/// - `PayMana`: an extra plan activates the first mana ability of such a
///   permanent of the player's for one mana of a color, and spends that mana
///   alone.
///
/// The fourth form (ruling R-6b-1): the player tapped such a permanent of
/// theirs for its first mana ability at priority (the option labelled `for
/// mana` in both engines). The old engine asks which of the five colors to
/// add (CR 106.4); for mettle-core no opponent's land could produce a color,
/// so the ability added no mana (CR 106.7) and the player has priority again
/// (CR 117.3c). Checked: the state then and now differ only in that
/// permanent being tapped, both engines' states now are the same (no mana
/// was added), and mettle-core's options are the ones before but that
/// permanent's mana abilities. Had mettle-core been able to add one color, it
/// would have labelled the option `for` that color, and the engines would
/// have parted one decision earlier (the priority form), so that case cannot
/// come here.
///
/// The fifth form (ruling R-7a): a `PayMana` of the same kind, rule, spell
/// and last option ("Pay manually") in which both engines list the most
/// plans they offer (the old engine's `MAX_PLANS`, 32, which mettle-core's
/// equals; CR 601.2h). Both stop their search at that cap and then sort what
/// they found, so a color only the old engine's reader adds changes which
/// plans make the list, not its length ([`capped_with_fewer_colors`]). Each
/// plan only the old engine lists activates the first mana ability of such a
/// permanent of the player's for one mana of a color that no plan of
/// mettle-core's gets from that ability, and may also tap other sources or
/// take mana from the pool. Each plan only mettle-core lists is made of
/// activations the old engine's plans make too, each of another permanent
/// (CR 107.5), and pays the cost: as much mana in all as every old plan, and
/// of each type no more than the player's pool and its activations give (CR
/// 601.2h, 118.3). The cost's colored symbols are not matched against it, as
/// the summaries do not show the cost. The plans both list come in the same
/// order, and each label is its plan's.
///
/// This form and the sixth must take plans only mettle-core lists that spend
/// less of a type than every old plan does. A floor of each type (no less
/// than every old plan spends of it, standing for the cost's colored symbols
/// as the cost is locked in before it is paid, CR 601.2f; M7b-3) was tried
/// in plan E4g's final fix wave, in both, and dropped: it refused 7
/// divergences of real cards that they explain, 1 in the e4g-real gate and 6
/// in e4f-real, all payments in which the old plans spend more of some type
/// than a plan only mettle-core lists. In e4g-real's `p4-real-greedy` game
/// 32, a {4} payment for Grim Monolith's ability, each old plan taps a Mana
/// Vault or a Grim Monolith and spends {C}, which the generic cost does not
/// need, while plans only mettle-core lists tap Mountains and an Exotic
/// Orchard.
///
/// The sixth form (plan E4g, Task 8a) is a `PayMana` of the same kind, rule,
/// spell and last option that the steps of paying by hand tell apart
/// ([`Divergence::old_manual_steps`], [`Divergence::new_manual_steps`]): the
/// old engine's are mettle-core's with extras, in order. Each extra taps such
/// a permanent of the player's for its first mana ability for one mana of a
/// color, or, with the old engine's list below the cap (so it lists every
/// plan), taps another source in a way that only those colors complete: some
/// old plan makes it, and every old plan that does also makes one of those
/// activations. Each plan only the old engine lists makes one of those
/// activations; plans only mettle-core lists come only with the old list at
/// the cap ([`paid_with_more_colors`]). Every such plan pays the cost from its
/// engine's steps as in the fifth form, the plans both list come in the same
/// order, and each label is its plan's.
///
/// The seventh form (plan E4g, Task 8a): a `ManaStep` of the same kind, rule
/// and spell. Paying by hand, a player may take any step that leaves the cost
/// payable (CR 601.2g, 601.2h), so the old engine offers to tap such a
/// permanent of the player's for colors that mettle-core's does not add even
/// when every plan agrees. The old engine's steps are mettle-core's with
/// extras, in order, each of which taps such a permanent for its first mana
/// ability for one mana of a color, labelled as that step.
///
/// The other shapes the same cause could give were not seen and stay
/// unexplained (it fails closed): a step by hand that only the reader's colors
/// make payable at a later step or with a list at the cap, a spend from the
/// pool among the extra steps, and the fourth form after an activation during
/// a payment, or with mettle-core adding mana or asking anything but priority.
/// A KD-25 extra (a [`CONTROL_COMMANDER`] card) together with a KD-26 one
/// stays unexplained too, as do extras whose mana cost needs no color while
/// the player's reader adds mana in mettle-core.
///
/// Two limits are known (ruling R-6b-3). The colors an extra's cost needs
/// are not matched against the colors the old engine adds: the summaries do
/// not show which colors the opponents' other lands could produce, so any
/// colored cost is taken, and another old-engine difference that adds such
/// an option in exactly this state would be taken for KD-26. For the same
/// reason the fifth form does not check that the colors only the old
/// engine's plans get from the reader are ones only a conditional land's
/// other branch gives (ruling R-7a). And two commanders of one name in the
/// command zone are told apart only by place and ownership: the place must
/// hold that name and the player must own a commander of that name, not
/// necessarily the card at that place.
///
/// Two more were left open by the final review of plan E4g (M8a-1, M8a-2).
/// An extra whose mana cost needs no color (M6b-7) is not checked to be
/// payable only with the one mana the dry reader adds in the old engine. And
/// the sixth and seventh forms do not check that the reader's extra colors
/// are ones mettle-core's reader cannot add: the summaries do not show its
/// colors, so a step mettle-core left out for a color its reader does add
/// would be taken for KD-26.
pub const KD_26: KnownDifference = KnownDifference {
    id: "KD-26",
    cr: "106.7",
    summary: "old engine counts both branches of an opponent's conditional mana land as colors it could produce",
    matches: kd_26,
};

fn kd_26(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        return false;
    };
    if d.kind != DivergenceKind::Decision
        || old != new
        || (o.id, o.player, o.decider) != (n.id, n.player, n.decider)
        || !opponent_counts_both_branches(old, o.player)
    {
        return false;
    }
    let same_ask = (&o.tag, &o.cr) == (&n.tag, &n.cr);
    // A permanent of the player's that reads its opponents' lands, at `at`.
    let reader = |at: &ObjRef| {
        at.zone == "Battlefield"
            && OPPONENT_LAND_COLOR_SOURCES.contains(&at.name.as_str())
            && old
                .battlefield
                .get(at.index)
                .is_some_and(|p| p.name == at.name && p.controller == o.player)
    };
    let held = |at: &ObjRef| holds(old, o.player, at);
    match (&o.detail, &n.detail) {
        (
            DecisionDetail::ChooseMana {
                source,
                options: more,
            },
            DecisionDetail::ChooseMana {
                source: same,
                options: fewer,
            },
        ) => {
            // mettle-core asks only between two outcomes or more: one it
            // adds without asking (CR 106.4; M6b-1).
            same_ask
                && source == same
                && reader(source)
                && *more == ONE_OF_EACH_COLOR
                && fewer.len() >= 2
                && labelled(&o.labels, more)
                    .zip(labelled(&n.labels, fewer))
                    .is_some_and(|(more, fewer)| extras(&more, &fewer).is_some())
        }
        (
            DecisionDetail::Priority { actions: more },
            DecisionDetail::Priority { actions: fewer },
        ) => {
            same_ask
                && labelled(&o.labels, more)
                    .zip(labelled(&n.labels, fewer))
                    .is_some_and(|(more, fewer)| {
                        // A reader that adds no mana in mettle-core (CR
                        // 106.7) is one more mana in the old engine.
                        let dry = |at: &ObjRef| {
                            at.zone == "Battlefield" && d.new_dry_readers.contains(&at.index)
                        };
                        more_colors_at_priority(
                            &reader,
                            &held,
                            &dry,
                            &d.old_colored_costs,
                            &more,
                            &fewer,
                        )
                    })
        }
        (DecisionDetail::ChooseMana { source, options }, DecisionDetail::Priority { actions }) => {
            (o.tag.as_str(), o.cr.as_str()) == ("ChooseMana", "106.4")
                && reader(source)
                && *options == ONE_OF_EACH_COLOR
                && o.labels == COLOR_SYMBOLS.map(|c| format!("Add {{{c}}}"))
                && added_nothing(d, old, n, source, actions)
        }
        (
            DecisionDetail::PayMana { spell, plans: more },
            DecisionDetail::PayMana {
                spell: same,
                plans: fewer,
            },
        ) => {
            // Every plan has a label, then comes "Pay manually".
            let (Some((last, ours)), Some((same_last, theirs))) =
                (o.labels.split_last(), n.labels.split_last())
            else {
                return false;
            };
            let one_color = |(label, plan): &&(&String, &PlanSnapshot)| {
                let [(source, 0, bag)] = plan.activations.as_slice() else {
                    return false;
                };
                reader(source)
                    && ONE_OF_EACH_COLOR.contains(bag)
                    && plan.spend == bag.map(u32::from)
                    && **label == format!("Pay with {}", source.name)
            };
            same_ask
                && spell == same
                && last == same_last
                && labelled(ours, more)
                    .zip(labelled(theirs, fewer))
                    .is_some_and(|(more, fewer)| {
                        extras(&more, &fewer).is_some_and(|x| x.iter().all(one_color))
                            || old.players.get(usize::from(o.player)).is_some_and(|p| {
                                capped_with_fewer_colors(&reader, p.mana_pool, &more, &fewer)
                                    || paid_with_more_colors(
                                        &reader,
                                        p.mana_pool,
                                        &more,
                                        &fewer,
                                        (&d.old_manual_steps, &d.new_manual_steps),
                                    )
                            })
                    })
        }
        (
            DecisionDetail::ManaStep { spell, steps: more },
            DecisionDetail::ManaStep {
                spell: same,
                steps: fewer,
            },
        ) => {
            same_ask
                && spell == same
                && labelled(&o.labels, more)
                    .zip(labelled(&n.labels, fewer))
                    .is_some_and(|(more, fewer)| {
                        extras(&more, &fewer).is_some_and(|x| {
                            x.iter().all(|(label, step)| {
                                reader_color_step(&reader, step)
                                    && **label == step_label(step).unwrap_or_default()
                            })
                        })
                    })
        }
        _ => false,
    }
}

/// Whether `step` taps one of the player's `reader` permanents for its first
/// mana ability for one mana of a color (KD-26).
fn reader_color_step(reader: &dyn Fn(&ObjRef) -> bool, step: &StepSnapshot) -> bool {
    matches!(step, StepSnapshot::Activate { source, ability: 0, bag }
        if reader(source) && ONE_OF_EACH_COLOR.contains(bag))
}

/// The label both engines give a step of paying by hand that taps a source
/// for one mana of a color (`Tap Test Orchard for {U}`); `None` for another
/// step.
fn step_label(step: &StepSnapshot) -> Option<String> {
    let StepSnapshot::Activate { source, bag, .. } = step else {
        return None;
    };
    let at = ONE_OF_EACH_COLOR.iter().position(|b| b == bag)?;
    Some(format!("Tap {} for {{{}}}", source.name, COLOR_SYMBOLS[at]))
}

/// KD-26's sixth form, a payment the steps by hand tell apart (plan E4g, Task
/// 8a). If the player chose to pay by hand, the old engine would offer
/// mettle-core's steps (`steps.1`) and more, in order (CR 601.2g). Some of
/// those extras tap one of the player's `reader` permanents for its first
/// mana ability for one mana of a color: the activations that the colors only
/// the old engine counts give (CR 106.7). Any other extra is an activation
/// that only those colors complete: with the old list below the cap of plans
/// (`MAX_PLANS`, which mettle-core's equals) the old engine lists every plan,
/// so some old plan makes it and each old plan that does also makes one of
/// those activations. Each plan only the old engine lists (`more`) makes one
/// of them too. Each plan only mettle-core lists (`fewer`) is one the old
/// engine's search could have found but left out at the cap, so it comes
/// only with the old list at the cap, made of activations mettle-core's steps
/// offer. Every plan only one engine lists pays the cost from its engine's
/// steps: activations of distinct permanents (CR 107.5), as much mana in all
/// as every old plan, and of each type no more than the asker's `pool` (the
/// same in both engines) and its activations give (CR 601.2h, 118.3). The
/// plans both list come in the same order, and each label is its plan's.
fn paid_with_more_colors(
    reader: &dyn Fn(&ObjRef) -> bool,
    pool: [u32; 6],
    more: &[(&String, &PlanSnapshot)],
    fewer: &[(&String, &PlanSnapshot)],
    (old_steps, new_steps): (&[StepSnapshot], &[StepSnapshot]),
) -> bool {
    let Some(extra) = extras(old_steps, new_steps) else {
        return false;
    };
    let step = |a: &(ObjRef, u8, [u8; 6])| StepSnapshot::Activate {
        source: a.0.clone(),
        ability: a.1,
        bag: a.2,
    };
    type Plans<'a> = Vec<&'a (&'a String, &'a PlanSnapshot)>;
    let (old_only, old_shared): (Plans, Plans) = more.iter().partition(|x| !fewer.contains(x));
    let (new_only, new_shared): (Plans, Plans) = fewer.iter().partition(|x| !more.contains(x));
    let own_label = |(label, plan): &&(&String, &PlanSnapshot)| **label == plan_label(plan);
    let total = |p: &PlanSnapshot| p.spend.iter().sum::<u32>();
    let Some(cost) = more.first().map(|(_, p)| total(p)) else {
        return false;
    };
    // A payment of that cost from `steps`: distinct permanents, the cost's
    // amount, no type beyond the pool and the bags.
    let pays = |p: &PlanSnapshot, steps: &[StepSnapshot]| {
        let mut supply = pool;
        for a in &p.activations {
            for (s, n) in supply.iter_mut().zip(a.2) {
                *s += u32::from(n);
            }
        }
        p.activations.iter().enumerate().all(|(i, a)| {
            steps.contains(&step(a))
                && p.activations[..i]
                    .iter()
                    .all(|b| (&b.0.zone, b.0.index) != (&a.0.zone, a.0.index))
        }) && total(p) == cost
            && p.spend.iter().zip(supply).all(|(s, n)| *s <= n)
    };
    // The reader's colors, and the activations only they complete: some old
    // plan makes one, and every old plan that does makes a color too.
    let (colors, others): (Vec<&StepSnapshot>, Vec<&StepSnapshot>) = extra
        .into_iter()
        .partition(|s| reader_color_step(reader, s));
    let completed = |s: &&StepSnapshot| {
        let with = || {
            more.iter()
                .filter(move |(_, p)| p.activations.iter().any(|a| step(a) == **s))
        };
        matches!(s, StepSnapshot::Activate { .. })
            && with().next().is_some()
            && with().all(|(_, p)| p.activations.iter().any(|a| colors.contains(&&step(a))))
    };
    !colors.is_empty()
        && (others.is_empty() || more.len() < kiln_engine::mana::MAX_PLANS)
        && others.iter().all(completed)
        && more.iter().all(|(_, p)| total(p) == cost)
        && !old_only.is_empty()
        && old_only.iter().all(own_label)
        && new_only.iter().all(own_label)
        && old_only.iter().all(|(_, p)| {
            pays(p, old_steps) && p.activations.iter().any(|a| colors.contains(&&step(a)))
        })
        && (new_only.is_empty() || more.len() == kiln_engine::mana::MAX_PLANS)
        && new_only.iter().all(|(_, p)| pays(p, new_steps))
        && old_shared == new_shared
}

/// KD-26's fifth form, a capped payment (ruling R-7a): both engines list the
/// most plans they offer (the old engine's `MAX_PLANS`, which mettle-core's
/// equals), so a color only the old engine's reader adds (CR 106.7) changes
/// which plans make the list, not its length (CR 601.2h). The plans only the
/// old engine lists (`more`) each activate the first mana ability of one of
/// the player's `reader` permanents for one mana of a color that no plan of
/// mettle-core's (`fewer`) gets from that ability of that permanent. Each
/// plan only mettle-core lists is made of activations the old engine's plans
/// make too, each of another permanent (CR 107.5, 118.3). It spends in all
/// what every old plan spends, since every plan pays the one cost (CR
/// 601.2h), and of each type no more than the asker's `pool` (the same in
/// both engines) and its activations give. The cost's colored symbols are
/// not matched, as the summaries do not show the cost; no floor of each type
/// stands for them, as one refused a real form (see [`KD_26`]). The plans
/// both list come in the same order: both engines sort their plans by one
/// key, which a color neither plan uses does not change. And each label is
/// its plan's.
fn capped_with_fewer_colors(
    reader: &dyn Fn(&ObjRef) -> bool,
    pool: [u32; 6],
    more: &[(&String, &PlanSnapshot)],
    fewer: &[(&String, &PlanSnapshot)],
) -> bool {
    let ours: Vec<&(ObjRef, u8, [u8; 6])> = more.iter().flat_map(|(_, p)| &p.activations).collect();
    let theirs: Vec<&(ObjRef, u8, [u8; 6])> =
        fewer.iter().flat_map(|(_, p)| &p.activations).collect();
    // The plans only one engine lists, and those both list, in order.
    type Plans<'a> = Vec<&'a (&'a String, &'a PlanSnapshot)>;
    let (old_only, old_shared): (Plans, Plans) = more.iter().partition(|x| !fewer.contains(x));
    let (new_only, new_shared): (Plans, Plans) = fewer.iter().partition(|x| !more.contains(x));
    let own_label = |(label, plan): &&(&String, &PlanSnapshot)| **label == plan_label(plan);
    let total = |p: &PlanSnapshot| p.spend.iter().sum::<u32>();
    let Some(cost) = more.first().map(|(_, p)| total(p)) else {
        return false;
    };
    // A payment of that cost from the old engine's activations: distinct
    // permanents, the cost's amount, no type beyond the pool and the bags.
    let pays = |p: &PlanSnapshot| {
        let mut supply = pool;
        for a in &p.activations {
            for (s, n) in supply.iter_mut().zip(a.2) {
                *s += u32::from(n);
            }
        }
        p.activations.iter().enumerate().all(|(i, a)| {
            ours.contains(&a)
                && p.activations[..i]
                    .iter()
                    .all(|b| (&b.0.zone, b.0.index) != (&a.0.zone, a.0.index))
        }) && total(p) == cost
            && p.spend.iter().zip(supply).all(|(s, n)| *s <= n)
    };
    more.len() == kiln_engine::mana::MAX_PLANS
        && fewer.len() == kiln_engine::mana::MAX_PLANS
        && more.iter().all(|(_, p)| total(p) == cost)
        && !old_only.is_empty()
        && old_only.iter().all(own_label)
        && new_only.iter().all(own_label)
        // A color the reader adds in the old engine's plans only.
        && old_only.iter().all(|(_, p)| {
            p.activations.iter().any(|a| {
                reader(&a.0) && a.1 == 0 && ONE_OF_EACH_COLOR.contains(&a.2) && !theirs.contains(&a)
            })
        })
        && new_only.iter().all(|(_, p)| pays(p))
        && old_shared == new_shared
}

/// The label both engines give a payment plan: the names of the sources it
/// activates, then the mana it takes from the pool.
fn plan_label(plan: &PlanSnapshot) -> String {
    let mut parts: Vec<String> = plan.activations.iter().map(|a| a.0.name.clone()).collect();
    let produced: u32 = plan
        .activations
        .iter()
        .map(|a| a.2.iter().map(|n| u32::from(*n)).sum::<u32>())
        .sum();
    let from_pool = plan.spend.iter().sum::<u32>().saturating_sub(produced);
    if from_pool > 0 {
        parts.push(format!("{from_pool} from pool"));
    }
    format!("Pay with {}", parts.join(", "))
}

/// Each of `items` with its label, when there is one label for each.
fn labelled<'a, T>(labels: &'a [String], items: &'a [T]) -> Option<Vec<(&'a String, &'a T)>> {
    (labels.len() == items.len()).then(|| labels.iter().zip(items).collect())
}

/// Whether an opponent of `player` still in the game controls a
/// [`CONDITIONAL_MANA_LANDS`] land with no luck counter in `s`, none controls
/// one with a luck counter, and no Test Moon is on the battlefield (KD-26).
fn opponent_counts_both_branches(s: &PublicSummary, player: u8) -> bool {
    let in_game = |p: u8| s.players.get(usize::from(p)).is_some_and(|x| x.in_game);
    let lucky = |p: &PermanentSummary| p.counters.iter().any(|(k, n)| k == LUCK && *n > 0);
    let lands: Vec<&PermanentSummary> = s
        .battlefield
        .iter()
        .filter(|p| {
            p.controller != player
                && in_game(p.controller)
                && CONDITIONAL_MANA_LANDS.contains(&p.name.as_str())
        })
        .collect();
    lands.iter().any(|p| !lucky(p))
        && !lands.iter().any(|p| lucky(p))
        && !s.battlefield.iter().any(|p| p.name == MOON)
}

/// KD-26's priority shape: the old options `more` are `fewer` with extras
/// that each cast a card the player holds (`held`) or activate an ability of
/// one, with a colored mana symbol in that mana cost (`colored`, by place
/// among `more`) and no [`CONTROL_COMMANDER`] card; the label of tapping one
/// of the player's `reader` permanents for its first mana ability is `for
/// mana` in the old engine where mettle-core may name one color, every other
/// option the same; something differs, and one such permanent can be tapped
/// so in both engines. An extra whose mana cost has no colored symbol is
/// taken only when such a permanent that adds no mana in mettle-core (`dry`,
/// CR 106.7) can be tapped `for mana` in both engines: the old engine has it
/// add one mana more (plan E4g, Task 8a; M6b-7).
fn more_colors_at_priority(
    reader: &dyn Fn(&ObjRef) -> bool,
    held: &dyn Fn(&ObjRef) -> bool,
    dry: &dyn Fn(&ObjRef) -> bool,
    colored: &[bool],
    more: &[(&String, &ActionSnapshot)],
    fewer: &[(&String, &ActionSnapshot)],
) -> bool {
    let mut rest = fewer.iter().peekable();
    let (mut differs, mut tappable) = (false, false);
    // An extra whose mana cost needs no color, and a reader that adds no
    // mana in mettle-core, which the player can tap in both engines.
    let (mut generic, mut dry_tappable) = (false, false);
    for (at, (label, action)) in more.iter().enumerate() {
        match rest.peek() {
            Some((same, kept)) if kept == action => {
                if let ActionSnapshot::ActivateMana { source, ability: 0 } = action
                    && reader(source)
                {
                    let one = |c: &char| **same == format!("Tap {} for {{{c}}}", source.name);
                    if **label != format!("Tap {} for mana", source.name)
                        || label != same && !COLOR_SYMBOLS.iter().any(one)
                    {
                        return false;
                    }
                    tappable = true;
                    dry_tappable |= dry(source) && label == same;
                } else if label != same {
                    return false;
                }
                differs |= label != same;
                rest.next();
            }
            _ => {
                // Its mana cost needs a color (CR 202.2), and the card is no
                // KD-25 one: a mix of both kinds stays unexplained.
                let card = match action {
                    ActionSnapshot::Cast(c) => Some(&c.name),
                    ActionSnapshot::Activate { source, .. } => Some(&source.name),
                    _ => None,
                };
                let Some(colored) = colored.get(at) else {
                    return false;
                };
                if card.is_some_and(|c| CONTROL_COMMANDER.contains(&c.as_str())) {
                    return false;
                }
                generic |= !colored;
                let payable = match action {
                    ActionSnapshot::Cast(c) => held(c) && **label == format!("Cast {}", c.name),
                    ActionSnapshot::Activate { source, ability } => {
                        held(source)
                            && **label
                                == format!(
                                    "Activate {} ability {}",
                                    source.name,
                                    u16::from(*ability) + 1
                                )
                    }
                    _ => false,
                };
                if !payable {
                    return false;
                }
                differs = true;
            }
        }
    }
    rest.next().is_none() && differs && tappable && (!generic || dry_tappable)
}

/// KD-26's form where mettle-core adds no mana (ruling R-6b-1): the last
/// input chose, at the player's priority, the option labelled `for mana`
/// that taps `source` for its first mana ability; the state then (`d`'s
/// previous state) is the state now (`old`, the same in both engines) with
/// `source` untapped; mettle-core's decision `n` is the same kind of
/// decision for the same player under the same rule (CR 117.3c), and its
/// options `actions` are the ones offered then, in order, but those that
/// activate a mana ability of `source`.
fn added_nothing(
    d: &Divergence,
    old: &PublicSummary,
    n: &DecisionSnapshot,
    source: &ObjRef,
    actions: &[ActionSnapshot],
) -> bool {
    let (Some(Input::Choose(i)), Some(previous), Some(before)) =
        (d.last_input, &d.previous, &d.previous_summary)
    else {
        return false;
    };
    let DecisionDetail::Priority { actions: offered } = &previous.detail else {
        return false;
    };
    let i = usize::try_from(i).unwrap_or(usize::MAX);
    let picked = ActionSnapshot::ActivateMana {
        source: source.clone(),
        ability: 0,
    };
    let mut tapped = before.clone();
    let untapped_then = match tapped.battlefield.get_mut(source.index) {
        Some(p) if !p.tapped => {
            p.tapped = true;
            true
        }
        _ => false,
    };
    let of_source = |a: &ActionSnapshot| matches!(a, ActionSnapshot::ActivateMana { source: s, .. } if s == source);
    untapped_then
        && tapped == *old
        && (
            previous.player,
            previous.decider,
            &previous.tag,
            &previous.cr,
        ) == (n.player, n.decider, &n.tag, &n.cr)
        && offered.get(i) == Some(&picked)
        && previous.labels.get(i) == Some(&format!("Tap {} for mana", source.name))
        && labelled(&previous.labels, offered)
            .zip(labelled(&n.labels, actions))
            .is_some_and(|(then, now)| then.into_iter().filter(|(_, a)| !of_source(a)).eq(now))
}

/// Whether `player` holds the card at `at` in `s` where they may cast it or
/// activate its abilities: in their hand, or a commander of theirs in the
/// command zone (CR 903.8).
fn holds(s: &PublicSummary, player: u8, at: &ObjRef) -> bool {
    at.zone == format!("Hand({})", PlayerId(player))
        || at.zone == "Command"
            && s.command.get(at.index) == Some(&at.name)
            && s.commanders
                .iter()
                .any(|c| c.name == at.name && c.owner == usize::from(player))
}

/// The cards whose mana ability adds {G} for each creature its controller
/// controls: the E4g pool's and the real one; a test checks the list
/// against that pool and `cards/defs`.
pub const CREATURE_COUNT_LANDS: &[&str] = &["Test Cradle", "Gaea's Cradle"];

/// KD-27. A phased-out permanent is treated as though it does not exist (CR
/// 702.26b), so a Test Cradle or Gaea's Cradle adds {G} for each creature
/// its controller controls that is phased in. The old engine counts the
/// phased-out ones too, so its Cradle adds more mana, and the player can cast
/// more (plan E4g, Task 8a; candidate (a)).
///
/// Recognised only as that, in a priority decision divergence between states
/// that are the same, with the same id, asker, kind and rule. The player
/// controls `k` phased-out creatures in mettle-core, at least one
/// ([`Divergence::new_phased_creatures`]). The old options are mettle-core's,
/// in order, with extras that each cast a card the player holds or activate
/// an ability of one (a card in their hand, or a commander of theirs in the
/// command zone, CR 903.8), and that is no [`CONTROL_COMMANDER`] card. Each
/// option that taps a [`CREATURE_COUNT_LANDS`] land of the player's for its
/// first mana ability adds `m` {G} for the old engine and `m - k` for
/// mettle-core, which labels it `for mana` when that is none; there is at
/// least one such option, and every other label is the same. The other
/// shapes the same cause could give were not seen and stay unexplained (it
/// fails closed): a payment, a choice, a Cradle of another player's, and a
/// count that differs by another number, such as a phased-out permanent
/// that only an effect makes a creature. A limit is known (M8a-1, left open
/// by the final review of plan E4g): the extras are not checked to be
/// payable only with the `k` {G} more the old engine's Cradle adds, so
/// another old-engine difference that adds such an option in exactly this
/// state would be taken for KD-27.
pub const KD_27: KnownDifference = KnownDifference {
    id: "KD-27",
    cr: "702.26b",
    summary: "old engine counts phased-out creatures for a Cradle's mana",
    matches: kd_27,
};

fn kd_27(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        return false;
    };
    let Some(&k) = d.new_phased_creatures.get(usize::from(o.player)) else {
        return false;
    };
    let (DecisionDetail::Priority { actions: more }, DecisionDetail::Priority { actions: fewer }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    if d.kind != DivergenceKind::Decision
        || old != new
        || k == 0
        || (o.id, o.player, o.decider, &o.tag, &o.cr) != (n.id, n.player, n.decider, &n.tag, &n.cr)
    {
        return false;
    }
    let Some((more, fewer)) = labelled(&o.labels, more).zip(labelled(&n.labels, fewer)) else {
        return false;
    };
    let cradle = |at: &ObjRef| {
        at.zone == "Battlefield"
            && CREATURE_COUNT_LANDS.contains(&at.name.as_str())
            && old
                .battlefield
                .get(at.index)
                .is_some_and(|p| p.name == at.name && p.controller == o.player)
    };
    // The number of {G} a label `for {G}{G}…` names.
    let greens = |text: &str| -> Option<u32> {
        let n = u32::try_from(text.len() / 3).ok()?;
        (n > 0 && text == "{G}".repeat(text.len() / 3)).then_some(n)
    };
    let mut rest = fewer.iter().peekable();
    let mut tapped = false;
    for (label, action) in &more {
        match rest.peek() {
            Some((same, kept)) if kept == action => {
                if let ActionSnapshot::ActivateMana { source, ability: 0 } = action
                    && cradle(source)
                {
                    let tap = format!("Tap {} for ", source.name);
                    let Some(m) = label.strip_prefix(&tap).and_then(greens) else {
                        return false;
                    };
                    let fewer_label = match m.checked_sub(k) {
                        Some(0) => format!("{tap}mana"),
                        Some(left) => format!("{tap}{}", "{G}".repeat(left as usize)),
                        None => return false,
                    };
                    if **same != fewer_label {
                        return false;
                    }
                    tapped = true;
                } else if label != same {
                    return false;
                }
                rest.next();
            }
            _ => {
                let held = match action {
                    ActionSnapshot::Cast(c) => {
                        Some(c).filter(|c| **label == format!("Cast {}", c.name))
                    }
                    ActionSnapshot::Activate { source, ability } => Some(source).filter(|s| {
                        **label
                            == format!("Activate {} ability {}", s.name, u16::from(*ability) + 1)
                    }),
                    _ => None,
                };
                if !held.is_some_and(|c| {
                    holds(old, o.player, c) && !CONTROL_COMMANDER.contains(&c.name.as_str())
                }) {
                    return false;
                }
            }
        }
    }
    rest.next().is_none() && tapped
}

/// The E4g pool's and the real cards with a static ability that stops a
/// player's opponents from activating the abilities of artifacts, creatures
/// and enchantments during that player's turn (CR 109.2); a test checks the
/// list against that pool and `cards/defs`.
pub const ABOLISHERS: &[&str] = &["Test Abolisher", "Grand Abolisher"];

/// The E4g pool's and the real artifact, creature and enchantment cards with
/// an activated ability that works from a hand, as its cost exiles the card
/// from there (CR 113.6m); a test checks the list against that pool and,
/// with a card database, the verified decks'.
pub const HAND_ABILITY_CARDS: &[&str] = &[
    "Test Spirit Guide",
    "Elvish Spirit Guide",
    "Simian Spirit Guide",
];

/// KD-28. A description of an object that names a card type but no zone
/// means a permanent of that type on the battlefield (CR 109.2), so a Test
/// Abolisher or Grand Abolisher, whose controller's opponents can't activate
/// the abilities of artifacts, creatures and enchantments during that
/// player's turn, does not stop an ability that works from a hand (CR
/// 113.6m), such as a Test Spirit Guide's. The old engine judges the card in
/// the hand by its card type and stops it (plan E4g, decided 3 and Task 8a;
/// candidate (b)).
///
/// Recognised only as that, in a priority decision divergence between states
/// that are the same, with the same id, asker, kind and rule: the active
/// player controls a permanent of [`ABOLISHERS`] and is not the asker, and
/// mettle-core's options are the old engine's, in order, with extras that
/// each activate the mana ability of a [`HAND_ABILITY_CARDS`] card in the
/// asker's hand, labelled as such. The other shapes the same cause could give
/// were not seen and stay unexplained (it fails closed): such an ability
/// during a payment, an ability that is not a mana ability, another card that
/// stops abilities, and a card of another type.
pub const KD_28: KnownDifference = KnownDifference {
    id: "KD-28",
    cr: "109.2",
    summary: "old engine stops an ability that works from a hand under an Abolisher",
    matches: kd_28,
};

fn kd_28(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        return false;
    };
    let (DecisionDetail::Priority { actions: fewer }, DecisionDetail::Priority { actions: more }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    if d.kind != DivergenceKind::Decision
        || old != new
        || (o.id, o.player, o.decider, &o.tag, &o.cr) != (n.id, n.player, n.decider, &n.tag, &n.cr)
        || old.active == o.player
        || !old
            .battlefield
            .iter()
            .any(|p| ABOLISHERS.contains(&p.name.as_str()) && p.controller == old.active)
    {
        return false;
    }
    let hand = format!("Hand({})", PlayerId(o.player));
    let from_hand = |(label, action): &&(&String, &ActionSnapshot)| match action {
        ActionSnapshot::ActivateMana { source, .. } => {
            source.zone == hand
                && HAND_ABILITY_CARDS.contains(&source.name.as_str())
                && label.starts_with(&format!("Activate {} for ", source.name))
        }
        _ => false,
    };
    labelled(&n.labels, more)
        .zip(labelled(&o.labels, fewer))
        .is_some_and(|(more, fewer)| extras(&more, &fewer).is_some_and(|x| x.iter().all(from_hand)))
}

/// The E4g pool's and the real cards with a triggered ability whose
/// intervening "if" asks whether the card is tapped (CR 603.4), with that
/// ability's place among the card's abilities; a test checks the list
/// against that pool and `cards/defs`.
pub const TAPPED_TRIGGERS: &[(&str, u8)] = &[("Test Strongbox", 2), ("Mana Vault", 2)];

/// KD-29. A triggered ability with an intervening "if" checks the condition
/// again as it resolves (CR 603.4), and an effect that needs information from
/// its source once the source has left the battlefield uses the source's last
/// known information (CR 608.2h). So the draw-step trigger of a Test
/// Strongbox or Mana Vault that was tapped when it left the battlefield still
/// deals 1 damage to its controller. The old engine finds such a source
/// untapped, and the ability does nothing (plan E4g, decided 10 and Task 8a;
/// candidate (c)).
///
/// Recognised only as that, in a state divergence. The last input passed
/// priority (the option labelled `Pass`) with that trigger on top of the
/// stack: in the state then, a triggered ability of a [`TAPPED_TRIGGERS`]
/// card at its place, with no targets or modes, whose source had left the
/// battlefield in mettle-core, and was tapped when it left
/// ([`Divergence::new_departed_tapped`], by name and controller: tapped at a
/// decision both engines agreed on with that trigger on top, and not
/// untapped in mettle-core since). Both stacks now are the stack then
/// without it, and the states now are the same but for that controller's
/// life: one less in mettle-core, and in the old engine what it was then. A
/// source that was untapped when it left is not this: the CR has the ability
/// do nothing then, as the old engine does, so mettle-core's damage would be
/// its own error. The other shapes the same cause could give were not seen
/// and stay unexplained (it fails closed): a source that phased out (Q55), a
/// source never seen tapped with that trigger on top, and the trigger
/// resolving with other things happening at once.
pub const KD_29: KnownDifference = KnownDifference {
    id: "KD-29",
    cr: "603.4",
    summary: "old engine finds a Mana Vault that left the battlefield untapped for its draw-step trigger",
    matches: kd_29,
};

fn kd_29(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(then), Some(previous), Some(Input::Choose(i))) = (
        &d.old_summary,
        &d.new_summary,
        &d.previous_summary,
        &d.previous,
        d.last_input,
    ) else {
        return false;
    };
    let Some((name, controller, true)) = &d.new_departed_tapped else {
        return false;
    };
    let Some((top, rest)) = then.stack.split_last() else {
        return false;
    };
    let c = usize::from(*controller);
    // mettle-core's state with the damage undone.
    let mut undone = new.clone();
    let Some(p) = undone.players.get_mut(c) else {
        return false;
    };
    p.life += 1;
    let life = |s: &PublicSummary| s.players.get(c).map(|p| p.life);
    d.kind == DivergenceKind::Summary
        && previous.tag == "Priority"
        && usize::try_from(i)
            .ok()
            .and_then(|i| previous.labels.get(i))
            .is_some_and(|l| l == "Pass")
        && top.triggered
        && top.name == *name
        && top.controller == *controller
        && top.targets.is_empty()
        && top.modes.is_empty()
        && top
            .ability
            .is_some_and(|a| TAPPED_TRIGGERS.contains(&(name.as_str(), a)))
        && old.stack == rest
        && new.stack == rest
        && undone == *old
        && life(then) == life(old)
}

/// The id of the first known difference that explains `d`.
pub fn explain(d: &Divergence) -> Option<&'static str> {
    KNOWN.iter().find(|k| (k.matches)(d)).map(|k| k.id)
}
