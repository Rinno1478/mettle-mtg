//! KD-30 and KD-31, the known differences plan E4h found
//! ([`super::KNOWN`] lists them with the others).

use super::e4g::labelled;
use super::{KnownDifference, extras};
use crate::run::{Divergence, DivergenceKind, Input};
use crate::snapshot::{
    ActionSnapshot, DecisionDetail, PermanentSummary, PublicSummary, StackSummary,
};

/// KD-30. A permanent that an effect puts onto the battlefield tapped enters
/// tapped (CR 110.5b), and a shockland's own "As this enters, you may pay 2
/// life. If you don't, it enters tapped" is a replacement effect that
/// modifies how it enters (CR 614.1c): paid, it changes nothing, and once it
/// has been applied the event is checked again only for effects that would
/// now apply (CR 616.1f); the effect's instruction to put the land onto the
/// battlefield tapped is part of the event, not a replacement. So a Test
/// Shock Grave that Test Triton (or a real shockland that Thrasios, Farseek
/// and the like) puts onto the battlefield tapped stays tapped in
/// mettle-core. The old engine replaces the whole move with the land's
/// "instead" (`Replaced`), whose paid branch puts it onto the battlefield
/// untapped, and drops the move's "tapped" (plan E4h, decided 8).
///
/// Recognised only as that, at the decision after the land's "if you do"
/// (CR 608.2d) was answered "Yes" by the player who controls the land now:
/// - the old engine's log since the decision before shows exactly one such
///   entry ([`Divergence::old_paid_entries`]): the land's own `Replaced`,
///   then 2 life lost by its controller, then its move to the battlefield,
///   while the item on top of the stack then, the one resolving, puts a card
///   onto the battlefield tapped by its card IR;
/// - that question was about a land of that name, and the states are the
///   same but that land, untapped in the old engine and tapped in
///   mettle-core.
///
/// In a state divergence (reproduced on made-up cards in an opponent's
/// turn, whose next decision does not change) that is all. In a decision
/// divergence (seen in the real-card smokes) both decisions are priority
/// with the same id, asker and rule, for the land's controller, and the old
/// engine's options are mettle-core's with extras, in order, each a mana
/// ability of that land (the untapped land's, labelled `Tap <land> for
/// ...`).
pub const KD_30: KnownDifference = KnownDifference {
    id: "KD-30",
    cr: "614.1c, 616.1f",
    summary: "old engine puts a shockland that an effect puts onto the battlefield tapped there untapped once its 2 life is paid",
    matches: kd_30,
};

fn kd_30(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(previous), Some(Input::Choose(i))) =
        (&d.old_summary, &d.new_summary, &d.previous, d.last_input)
    else {
        return false;
    };
    let [(at, true)] = d.old_paid_entries[..] else {
        return false;
    };
    let Some(land) = old.battlefield.get(at) else {
        return false;
    };
    let asked = matches!(&previous.detail, DecisionDetail::Optional { source, kind }
            if kind == "IfDoes" && source.name == land.name)
        && previous.player == land.controller
        && usize::try_from(i)
            .ok()
            .and_then(|i| previous.labels.get(i))
            .is_some_and(|l| l == "Yes");
    // Only that land differs, and only in being tapped.
    let mut tapped = old.clone();
    if let Some(p) = tapped.battlefield.get_mut(at) {
        p.tapped = true;
    }
    if !asked || land.tapped || tapped != *new {
        return false;
    }
    match d.kind {
        DivergenceKind::Summary => true,
        DivergenceKind::Decision => its_mana_abilities(d, at, land),
        _ => false,
    }
}

/// Whether both engines ask the controller of `land` (at `at` in the
/// battlefield) for priority, with the same id, asker and rule, and the old
/// engine's options are mettle-core's with extras, in order, each a mana
/// ability of that land (KD-30).
fn its_mana_abilities(d: &Divergence, at: usize, land: &PermanentSummary) -> bool {
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        return false;
    };
    let (DecisionDetail::Priority { actions: more }, DecisionDetail::Priority { actions: fewer }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    let label = format!("Tap {} for ", land.name);
    let of_land = |(l, a): &&(&String, &ActionSnapshot)| {
        l.starts_with(&label)
            && matches!(a, ActionSnapshot::ActivateMana { source, .. }
                if source.zone == "Battlefield" && source.index == at && source.name == land.name)
    };
    (o.id, o.player, o.decider, &o.tag, &o.cr) == (n.id, n.player, n.decider, &n.tag, &n.cr)
        && o.tag == "Priority"
        && o.player == land.controller
        && labelled(&o.labels, more)
            .zip(labelled(&n.labels, fewer))
            .is_some_and(|(more, fewer)| {
                extras(&more, &fewer).is_some_and(|x| x.iter().all(of_land))
            })
}

/// The cards with a triggered ability on a Warrior's attack that may make a
/// 1/1 Warrior token tapped and attacking (CR 508.4) under the triggering
/// creature's controller, with that ability's place among the card's
/// abilities: the E4h pool's and the real one; a test checks the list
/// against that pool and `cards/defs`.
pub const BLOSSOMS: &[(&str, u8)] = &[("Test Blossom", 0), ("Najeela, the Blade-Blossom", 0)];

/// The name of the token a [`BLOSSOMS`] ability makes, in the E4h pool and
/// the real one.
pub const BLOSSOM_TOKEN: &str = "Warrior Token";

/// KD-31. An effect that needs information from a specific object, the
/// source of the ability itself included, uses its last known information
/// once it has left the zone it was expected in (CR 608.2h), and an ability
/// on the stack does not depend on its source (CR 113.7a). So when a Test
/// Blossom or Najeela attacks, its own attack trigger goes on the stack, and
/// it leaves before the trigger resolves, mettle-core still makes the token
/// under the controller it last had, attacking (decided 4 of plan E4h names
/// no controller only for a triggering Warrior that is not the source). The
/// old engine reads no source's last known information and makes none
/// (ruling R-3a).
///
/// Recognised only as that, after the trigger's "you may" (CR 608.2d) was
/// answered "Yes": the question's source is gone from the old engine (it
/// left its zone, CR 400.7), the item on top of the stack then was a
/// [`BLOSSOMS`] triggered ability of its place, controlled by the player
/// asked, and the states are the same but one more permanent in
/// mettle-core's battlefield: a 1/1 [`BLOSSOM_TOKEN`] that the player owns
/// and controls, tapped, with no damage, counters or block. In two forms:
/// - a state divergence, the token attacking the player's only opponent
///   still in the game (as in a 2-player game; with two or more,
///   mettle-core asks which one it attacks, CR 508.4);
/// - a decision divergence with the same id (seen in a 4-player E4h game,
///   seed 318): mettle-core asks the player which defending player the
///   token attacks as it enters (CR 508.4), the token attacking none yet
///   and the trigger, still resolving, on top of its stack (CR 608.2), the
///   one more item there; the options are the player's opponents still in
///   the game, at least two, in seat order, each labelled `<token> attacks
///   P<n>`. The old engine, with no token, asks what comes next.
pub const KD_31: KnownDifference = KnownDifference {
    id: "KD-31",
    cr: "608.2h, 113.7a",
    summary: "old engine makes no token for an attacking Test Blossom or Najeela that left before its own attack trigger resolved",
    matches: kd_31,
};

fn kd_31(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(previous), Some(before), Some(Input::Choose(i))) = (
        &d.old_summary,
        &d.new_summary,
        &d.previous,
        &d.previous_summary,
        d.last_input,
    ) else {
        return false;
    };
    let Some(top) = before.stack.last() else {
        return false;
    };
    let asked = matches!(&previous.detail, DecisionDetail::Optional { source, kind }
            if kind == "May" && source.zone == "gone")
        && previous.player == top.controller
        && usize::try_from(i)
            .ok()
            .and_then(|i| previous.labels.get(i))
            .is_some_and(|l| l == "Yes");
    let blossom = top.triggered
        && BLOSSOMS
            .iter()
            .any(|(name, at)| top.name == *name && top.ability == Some(*at));
    if !asked || !blossom {
        return false;
    }
    let player = top.controller;
    let resolving = (d.kind == DivergenceKind::Decision).then_some(top);
    let Some((at, attacking)) = one_token(old, new, player, resolving) else {
        return false;
    };
    // The opponents of the player still in the game, in seat order.
    let opponents: Vec<u8> = (0..old.players.len())
        .filter_map(|p| u8::try_from(p).ok())
        .filter(|p| *p != player && old.players[usize::from(*p)].in_game)
        .collect();
    match (d.kind, attacking) {
        // With two opponents or more, mettle-core asks (CR 508.4).
        (DivergenceKind::Summary, Some(p)) => opponents == [p],
        (DivergenceKind::Decision, None) => {
            let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
                return false;
            };
            let labels: Vec<String> = opponents
                .iter()
                .map(|p| format!("{BLOSSOM_TOKEN} attacks P{}", p + 1))
                .collect();
            o.id == n.id
                && (n.tag.as_str(), n.cr.as_str(), n.player, n.decider)
                    == ("ChooseAttacked", "508.4", player, player)
                && opponents.len() >= 2
                && n.labels == labels
                && matches!(&n.detail, DecisionDetail::ChooseAttacked { creature, players }
                    if creature.zone == "Battlefield"
                        && creature.index == at
                        && creature.name == BLOSSOM_TOKEN
                        && *players == opponents)
        }
        _ => false,
    }
}

/// When `new` is `old` with one more permanent, a 1/1 [`BLOSSOM_TOKEN`]
/// that `player` owns and controls, tapped, with no damage, counters or
/// block, and with `resolving` on top of its stack if it is some (KD-31):
/// the token's place in `new`'s battlefield and the player it attacks.
fn one_token(
    old: &PublicSummary,
    new: &PublicSummary,
    player: u8,
    resolving: Option<&StackSummary>,
) -> Option<(usize, Option<u8>)> {
    if new.battlefield.len() != old.battlefield.len() + 1 {
        return None;
    }
    let at = (0..old.battlefield.len())
        .find(|i| old.battlefield[*i] != new.battlefield[*i])
        .unwrap_or(old.battlefield.len());
    let mut rest = new.clone();
    let token = rest.battlefield.remove(at);
    if let Some(item) = resolving
        && rest.stack.pop().as_ref() != Some(item)
    {
        return None;
    }
    (rest == *old
        && token.name == BLOSSOM_TOKEN
        && token.token
        && token.tapped
        && (token.owner, token.controller) == (player, player)
        && (token.power, token.toughness) == (Some(1), Some(1))
        && token.damage == 0
        && token.counters.is_empty()
        && token.blocking.is_none())
    .then_some((at, token.attacking))
}
