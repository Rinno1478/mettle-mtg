//! Comprehensive Rules references used by the core.

use mettle_types::cr::CrRef;

/// CR 103.5: mulligans.
pub(crate) const MULLIGAN: CrRef = CrRef::from_parts(103, Some(5), None);
/// CR 103.6: actions from an opening hand, once the mulligans are done.
pub(crate) const OPENING_HAND: CrRef = CrRef::from_parts(103, Some(6), None);
/// CR 106.4: an effect instructs a player to add mana.
pub(crate) const ADD_MANA: CrRef = CrRef::from_parts(106, Some(4), None);
/// CR 117.1: priority.
pub(crate) const PRIORITY: CrRef = CrRef::from_parts(117, Some(1), None);
/// CR 514.1: cleanup-step discard to maximum hand size.
pub(crate) const CLEANUP_DISCARD: CrRef = CrRef::from_parts(514, Some(1), None);
/// CR 601.2b: announcing which cost a spell is cast for (alternative costs).
pub(crate) const COST: CrRef = CrRef::from_parts(601, Some(2), Some('b'));
/// CR 702.33a: paying a spell's kicker cost as it is cast.
pub(crate) const KICKER: CrRef = CrRef::from_parts(702, Some(33), Some('a'));
/// CR 107.3a: announcing the value of X as a spell is cast.
pub(crate) const X_VALUE: CrRef = CrRef::from_parts(107, Some(3), Some('a'));
/// CR 601.2c: choosing a spell's targets.
pub(crate) const TARGETS: CrRef = CrRef::from_parts(601, Some(2), Some('c'));
/// CR 601.2h: paying a spell's total cost.
pub(crate) const PAY_MANA: CrRef = CrRef::from_parts(601, Some(2), Some('h'));
/// CR 601.2g: activating mana abilities while paying by hand.
pub(crate) const MANA_STEP: CrRef = CrRef::from_parts(601, Some(2), Some('g'));
/// CR 608.2d: a choice an effect offers while it resolves.
pub(crate) const RESOLUTION_CHOICE: CrRef = CrRef::from_parts(608, Some(2), Some('d'));
/// CR 700.2a: choosing the modes of a modal spell as it is cast.
pub(crate) const MODES: CrRef = CrRef::from_parts(700, Some(2), Some('a'));
/// CR 700.2b: choosing the modes of a modal triggered ability as it is put
/// on the stack.
pub(crate) const TRIGGER_MODES: CrRef = CrRef::from_parts(700, Some(2), Some('b'));
/// CR 303.4f: choosing what an Aura put onto the battlefield other than by
/// resolving enchants.
pub(crate) const AURA_HOST: CrRef = CrRef::from_parts(303, Some(4), Some('f'));
/// CR 701.23a: finding a card while searching.
pub(crate) const SEARCH: CrRef = CrRef::from_parts(701, Some(23), Some('a'));
/// CR 701.9a: choosing a card to discard.
pub(crate) const DISCARD: CrRef = CrRef::from_parts(701, Some(9), Some('a'));
/// CR 701.21a: choosing a permanent to sacrifice.
pub(crate) const SACRIFICE: CrRef = CrRef::from_parts(701, Some(21), Some('a'));
/// CR 701.26a: choosing a permanent to tap for a cost.
pub(crate) const TAP: CrRef = CrRef::from_parts(701, Some(26), Some('a'));
/// CR 903.9a: a commander in a graveyard or exile may go to the command zone.
pub(crate) const COMMANDER_FROM_PUBLIC: CrRef = CrRef::from_parts(903, Some(9), Some('a'));
/// CR 903.9b: a commander may go to the command zone instead of a hand or library.
pub(crate) const COMMANDER_INSTEAD: CrRef = CrRef::from_parts(903, Some(9), Some('b'));
/// CR 704.5j: the legend rule.
pub(crate) const LEGEND_RULE: CrRef = CrRef::from_parts(704, Some(5), Some('j'));
/// CR 508.1a: declaring one attacker.
pub(crate) const DECLARE_ATTACKER: CrRef = CrRef::from_parts(508, Some(1), Some('a'));
/// CR 508.4: the player a creature put onto the battlefield attacking attacks.
pub(crate) const ENTER_ATTACKING: CrRef = CrRef::from_parts(508, Some(4), None);
/// CR 509.1a: declaring one blocker.
pub(crate) const DECLARE_BLOCKER: CrRef = CrRef::from_parts(509, Some(1), Some('a'));
/// CR 510.1c: assigning one point of a blocked creature's combat damage.
pub(crate) const ASSIGN_DAMAGE: CrRef = CrRef::from_parts(510, Some(1), Some('c'));
/// CR 701.22a: choosing a card to put on the bottom while scrying.
pub(crate) const SCRY_BOTTOM: CrRef = CrRef::from_parts(701, Some(22), Some('a'));
/// CR 603.3b: choosing which of one's pending triggered abilities goes on
/// the stack next.
pub(crate) const ORDER_TRIGGERS: CrRef = CrRef::from_parts(603, Some(3), Some('b'));
/// CR 732.2a: the player with priority proposes a shortcut.
pub(crate) const PROPOSE_SHORTCUT: CrRef = CrRef::from_parts(732, Some(2), Some('a'));
/// CR 732.2b: each other player accepts or shortens a shortcut.
pub(crate) const RESPOND_SHORTCUT: CrRef = CrRef::from_parts(732, Some(2), Some('b'));
/// CR 616.1: the affected player chooses which replacement effect applies.
pub(crate) const CHOOSE_REPLACEMENT: CrRef = CrRef::from_parts(616, Some(1), None);

/// CR 115.7d: choosing new targets for a copy of a spell.
pub(crate) const CHANGE_TARGET: CrRef = CrRef::from_parts(115, Some(7), Some('d'));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cr_constants_are_real_references() {
        for (c, text) in [
            (MULLIGAN, "103.5"),
            (OPENING_HAND, "103.6"),
            (ADD_MANA, "106.4"),
            (PRIORITY, "117.1"),
            (CLEANUP_DISCARD, "514.1"),
            (COST, "601.2b"),
            (KICKER, "702.33a"),
            (X_VALUE, "107.3a"),
            (TARGETS, "601.2c"),
            (PAY_MANA, "601.2h"),
            (MANA_STEP, "601.2g"),
            (RESOLUTION_CHOICE, "608.2d"),
            (MODES, "700.2a"),
            (TRIGGER_MODES, "700.2b"),
            (AURA_HOST, "303.4f"),
            (SEARCH, "701.23a"),
            (DISCARD, "701.9a"),
            (SACRIFICE, "701.21a"),
            (SCRY_BOTTOM, "701.22a"),
            (TAP, "701.26a"),
            (COMMANDER_FROM_PUBLIC, "903.9a"),
            (COMMANDER_INSTEAD, "903.9b"),
            (LEGEND_RULE, "704.5j"),
            (DECLARE_ATTACKER, "508.1a"),
            (ENTER_ATTACKING, "508.4"),
            (DECLARE_BLOCKER, "509.1a"),
            (ASSIGN_DAMAGE, "510.1c"),
            (ORDER_TRIGGERS, "603.3b"),
            (PROPOSE_SHORTCUT, "732.2a"),
            (RESPOND_SHORTCUT, "732.2b"),
            (CHOOSE_REPLACEMENT, "616.1"),
            (CHANGE_TARGET, "115.7d"),
        ] {
            assert_eq!(text.parse::<CrRef>().ok(), Some(c));
            assert_eq!(c.to_string(), text);
        }
    }
}
