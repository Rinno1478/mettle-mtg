//! Known differences: places where mettle-core follows the Comprehensive Rules
//! and the old engine does not. Each one is listed with its rule; a divergence
//! that matches none of them is a bug to fix.

use crate::run::{Divergence, DivergenceKind};

/// One explained difference and how to recognise its divergence.
#[derive(Debug, Clone, Copy)]
pub struct KnownDifference {
    pub id: &'static str,
    pub cr: &'static str,
    pub summary: &'static str,
    pub matches: fn(&Divergence) -> bool,
}

/// Every explained difference.
pub const KNOWN: &[KnownDifference] = &[KD_1, KD_2];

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

/// The id of the first known difference that explains `d`.
pub fn explain(d: &Divergence) -> Option<&'static str> {
    KNOWN.iter().find(|k| (k.matches)(d)).map(|k| k.id)
}
