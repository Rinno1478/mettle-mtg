//! KD-30 to KD-32, the known differences plan E4h found
//! ([`super::KNOWN`] lists them with the others).

use super::e4g::{CREATURE_COUNT_LANDS, labelled};
use super::{KnownDifference, extra_places};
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
/// engine's options are mettle-core's with extras, in order: at least one a
/// mana ability of that land (the untapped land's, labelled `Tap <land> for
/// ...`), and each either that or (seen in the E4h gates, Task 9) a spell
/// or ability whose mana cost the player can pay only with that land
/// ([`Divergence::old_land_bound`]: every way the old engine offers to pay
/// it taps the land), which mettle-core, the land tapped, does not offer
/// (CR 601.2h, 602.2b).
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
/// engine's options are mettle-core's with extras, in order, at least one a
/// mana ability of that land and each either that or an option whose mana
/// only that land can pay ([`Divergence::old_land_bound`]) (KD-30).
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
    let of_land = |(l, a): &(&String, &ActionSnapshot)| {
        l.starts_with(&label)
            && matches!(a, ActionSnapshot::ActivateMana { source, .. }
                if source.zone == "Battlefield" && source.index == at && source.name == land.name)
    };
    let bound = |i: usize| d.old_land_bound.get(i) == Some(&true);
    let Some((more, fewer)) = labelled(&o.labels, more).zip(labelled(&n.labels, fewer)) else {
        return false;
    };
    let Some(places) = extra_places(&more, &fewer) else {
        return false;
    };
    let lands = places
        .iter()
        .filter(|i| more.get(**i).is_some_and(of_land))
        .count();
    (o.id, o.player, o.decider, &o.tag, &o.cr) == (n.id, n.player, n.decider, &n.tag, &n.cr)
        && o.tag == "Priority"
        && o.player == land.controller
        && lands > 0
        && places
            .iter()
            .all(|i| more.get(*i).is_some_and(of_land) || bound(*i))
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
///   one more item there; the player is the active one, and the options are
///   its opponents still in the game, at least two, in turn order from it
///   (seen with Najeela in seat 2 and 3 of the E4g real-card gate, Task 9),
///   each labelled `<token> attacks P<n>`. The old engine, with no token,
///   asks what comes next.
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
    // The opponents of the player still in the game, in turn order from it
    // (CR 103.1; the token attacks only for the active player, CR 506.3b).
    let seats = old.players.len();
    let opponents: Vec<u8> = (1..seats)
        .map(|k| (usize::from(player) + k) % seats)
        .filter(|p| old.players[*p].in_game)
        .filter_map(|p| u8::try_from(p).ok())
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
                && old.active == player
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

/// KD-32. A phased-out permanent is treated as though it does not exist (CR
/// 702.26b), so it can't be sacrificed (CR 701.21a), and a token that is
/// phased out continues to exist and phases in with its controller's
/// permanents in that player's untap step (CR 702.26d, 502.1). So the token
/// a Test Mirror Breaker (or Kiki-Jiki, Mirror Breaker) makes, phased out
/// by a Test Shelter (or Teferi's Protection) when the delayed trigger that
/// sacrifices it resolves (CR 603.7b), stays in mettle-core and phases in
/// later. The old engine sacrifices it: it finds the phased-out permanent
/// still in the battlefield zone (plan E4h, Task 9a: the e4h gate,
/// `p5-x100-land400-concede0-greedy` game 49).
///
/// Recognised only as that, when the states are the same but for tokens in
/// mettle-core's battlefield that the old engine's has not, at least one:
/// each phased in since the last decision both engines agreed on
/// ([`Divergence::new_phased_in`]), and the old engine's log shows them, by
/// name and owner, sacrificed once more each than mettle-core's does, and
/// nothing else ([`Divergence::old_only_sacrificed`]). In a state divergence
/// that is all. In a decision divergence (that game) both engines ask
/// the same player for priority with the same id, asker, rule and options,
/// and only the labels of the first mana ability of that player's
/// [`CREATURE_COUNT_LANDS`] lands differ: mettle-core's adds `k` {G} more,
/// `k` the tokens that are creatures the player controls.
pub const KD_32: KnownDifference = KnownDifference {
    id: "KD-32",
    cr: "702.26b, 701.21a",
    summary: "old engine sacrifices a phased-out token, which phases in later in mettle-core",
    matches: kd_32,
};

fn kd_32(d: &Divergence) -> bool {
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        return false;
    };
    let Some(places) = extra_places(&new.battlefield, &old.battlefield) else {
        return false;
    };
    let tokens: Vec<&PermanentSummary> = places
        .iter()
        .filter_map(|i| new.battlefield.get(*i))
        .collect();
    let mut named: Vec<(String, u8)> = tokens.iter().map(|t| (t.name.clone(), t.owner)).collect();
    named.sort();
    let mut rest = new.clone();
    for i in places.iter().rev() {
        rest.battlefield.remove(*i);
    }
    let phased_in = places.iter().all(|i| d.new_phased_in.contains(i));
    if !phased_in || !tokens.iter().all(|t| t.token) || named != d.old_only_sacrificed {
        return false;
    }
    if rest != *old {
        return false;
    }
    match d.kind {
        DivergenceKind::Summary => true,
        DivergenceKind::Decision => counts_them(d, old, &tokens),
        _ => false,
    }
}

/// Whether both engines ask the same player for priority with the same id,
/// asker, rule and options, and only the labels of the first mana ability of
/// that player's [`CREATURE_COUNT_LANDS`] lands differ, each adding as many
/// {G} more for mettle-core as `tokens` has creatures the player controls,
/// at least one (KD-32).
fn counts_them(d: &Divergence, old: &PublicSummary, tokens: &[&PermanentSummary]) -> bool {
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        return false;
    };
    let DecisionDetail::Priority { actions } = &o.detail else {
        return false;
    };
    let same = (o.id, o.player, o.decider, &o.tag, &o.cr, &o.detail)
        == (n.id, n.player, n.decider, &n.tag, &n.cr, &n.detail);
    let k = tokens
        .iter()
        .filter(|t| t.controller == o.player && t.power.is_some())
        .count();
    if !same || k == 0 || o.labels.len() != n.labels.len() || o.labels.len() != actions.len() {
        return false;
    }
    // The number of {G} a label `for {G}{G}…` names, 0 for `for mana`.
    let greens = |text: &str| -> Option<usize> {
        if text == "mana" {
            return Some(0);
        }
        let m = text.len() / 3;
        (m > 0 && text == "{G}".repeat(m)).then_some(m)
    };
    let mut counted = false;
    for ((a, ol), nl) in actions.iter().zip(&o.labels).zip(&n.labels) {
        if ol == nl {
            continue;
        }
        let ActionSnapshot::ActivateMana { source, ability: 0 } = a else {
            return false;
        };
        let cradle = source.zone == "Battlefield"
            && CREATURE_COUNT_LANDS.contains(&source.name.as_str())
            && old
                .battlefield
                .get(source.index)
                .is_some_and(|p| p.name == source.name && p.controller == o.player);
        let tap = format!("Tap {} for ", source.name);
        let counts = ol
            .strip_prefix(&tap)
            .and_then(greens)
            .zip(nl.strip_prefix(&tap).and_then(greens));
        if !cradle || counts.is_none_or(|(m, more)| more != m + k) {
            return false;
        }
        counted = true;
    }
    counted
}
