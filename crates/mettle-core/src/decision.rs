//! The decision form (ADR-0004). The engine runs until a player must choose,
//! then exposes one [`PendingDecision`] whose options are the complete legal
//! set. Every decision is "pick one of N": a [`Choice`] names the decision and
//! an option index. Where a decline exists, it is option 0. Until the switch
//! from the old engine, the kinds, the order of the options and their labels
//! are the old engine's.

use mettle_types::CrRef;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use thiserror::Error;

use crate::card::{AbilityRef, ManaBag, ManaType};
use crate::cost::SymbolPay;
use crate::ids::{DecisionId, DefId, ObjectId, PlayerId};
use crate::state::{CastCost, Target, ZoneId};

/// A player's answer: an option of the named decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Choice {
    pub decision: DecisionId,
    pub option: u32,
}

/// An action available while holding priority (CR 117.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    /// CR 117.3d
    Pass,
    /// A special action (CR 116.2a, CR 305.1).
    PlayLand(ObjectId),
    /// CR 601.2: cast `card` showing face `face` (design §5.7; 0 until plan E3).
    Cast { card: ObjectId, face: u8 },
    /// Activate a mana ability (CR 605.3a) of `source`.
    ActivateMana {
        source: ObjectId,
        ability: AbilityRef,
    },
    /// Activate an ability of `source` that uses the stack (CR 602.2).
    Activate {
        source: ObjectId,
        ability: AbilityRef,
    },
}

/// One way to pay a mana cost (CR 601.2g–h): sources to activate, in order,
/// then the mana spent from the pool by ManaType index.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaymentPlan {
    pub activations: SmallVec<[(ObjectId, AbilityRef, ManaBag); 8]>,
    pub spend: [u32; 6],
}

/// One step of paying by hand (CR 601.2g).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaStep {
    /// Activate `source`'s mana ability `ability` for the outcome `bag`.
    Activate {
        source: ObjectId,
        ability: AbilityRef,
        bag: ManaBag,
    },
    /// Spend one mana of this type from the pool.
    Spend(ManaType),
}

/// What a yes/no question while an effect resolves is about (CR 608.2d).
/// Option 0 declines: "No", or "Don't pay"; to tap or untap, option 0 is
/// "Tap", which counts as the decline (as in the old engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OptionalKind {
    /// "You may …".
    May,
    /// "[Player] may [action]. If they do, …": whether to take the action.
    IfDoes,
    /// "… unless [player] pays [cost]" (CR 118.12a): whether to pay.
    PayUnless,
    /// CR 702.33a: whether to pay a spell's kicker cost; option 0 is
    /// "Don't kick", option 1 "Kick".
    Kicker,
    /// CR 701.26a: whether to tap or untap the objects an effect names
    /// (decided 9 of plan E4h); option 0 taps, option 1 untaps.
    TapOrUntap,
}

/// Why a card is chosen while an effect resolves (H6): the verb of the
/// option labels and, with the effect, the rule that asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Purpose {
    /// Find it while searching (CR 701.23a).
    Search,
    /// Discard it (CR 701.9a).
    Discard,
    /// Sacrifice it (CR 701.21a).
    Sacrifice,
    Exile,
    /// Tap it (CR 701.26a).
    Tap,
    /// Put it on top of its owner's library next: the last one placed ends
    /// up on top.
    PutOnTop,
    /// Put it on the bottom of its owner's library next.
    PutOnBottom,
    /// Take it from the cards looked at.
    Take,
    ReturnToHand,
    PutOntoBattlefield,
    PutIntoGraveyard,
    /// Put counters on it: the Army that amasses (CR 701.47a).
    PutCounters,
    /// Enter as a copy of it (CR 707.5).
    Copy,
    /// Take its action from an opening hand: begin the game with it on the
    /// battlefield (CR 103.6, CR 103.6a; decided 8 of plan E4g).
    BeginOnBattlefield,
    /// Have the Aura that is the decision's source enter attached to it:
    /// an Aura put onto the battlefield other than by resolving chooses
    /// what it enchants as it enters (CR 303.4f; ruling R-5a of plan E4h).
    Enchant,
}

/// One replacement effect that would apply to an event (CR 616.1): the
/// object whose ability it is and the ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReplacementOption {
    pub source: ObjectId,
    pub ability: AbilityRef,
}

/// What is being decided, with the legal options.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DecisionKind {
    /// CR 103.5: option 0 keeps, option 1 takes a mulligan.
    Mulligan { mulligans_taken: u32 },
    /// CR 103.5: put one card from the hand on the bottom of the library
    /// (`remaining` to go, this one included).
    BottomCard {
        remaining: u32,
        cards: Vec<ObjectId>,
    },
    /// CR 117: `actions[0]` is always [`Action::Pass`].
    Priority { actions: Vec<Action> },
    /// CR 514.1: discard one card (`remaining` to go, this one included).
    Discard {
        remaining: u32,
        cards: Vec<ObjectId>,
    },
    /// CR 700.2a, CR 601.2b: the next mode of modal `spell`; `None`
    /// (option 0, "No more modes") only once enough modes are chosen (H13).
    /// For a modal triggered ability (CR 700.2b), `spell` is its source.
    ChooseMode {
        spell: ObjectId,
        modes: Vec<Option<u8>>,
    },
    /// CR 601.2b, CR 118.9: the cost `spell` is cast for, one option per
    /// cost that can be paid (there are at least two: with one, it is not
    /// asked); no option declines.
    ChooseCost {
        spell: ObjectId,
        options: Vec<CastCost>,
    },
    /// CR 601.2c: a target for slot `slot` of `spell`; `None` (option 0) only
    /// once the slot needs no more.
    ChooseTarget {
        spell: ObjectId,
        slot: u8,
        targets: Vec<Option<Target>>,
    },
    /// CR 601.2h: one option per plan, then a last option to pay by hand.
    PayMana {
        spell: ObjectId,
        plans: Vec<PaymentPlan>,
    },
    /// CR 601.2g: one step of paying by hand.
    ManaStep {
        spell: ObjectId,
        steps: Vec<ManaStep>,
    },
    /// CR 608.2d: a yes/no choice while `source`'s effect resolves; option
    /// 0 declines, option 1 accepts.
    Optional {
        source: ObjectId,
        kind: OptionalKind,
    },
    /// The next card for `purpose` while `source`'s effect resolves (H5):
    /// one card per decision. `cards[0]` is `None` (stop) only when the
    /// pick may stop; an ordered pick chooses the next card to place. For
    /// `BeginOnBattlefield` it is the next card of the opening hand to take
    /// an action with (CR 103.6), `source` the first of them.
    ChooseCard {
        source: ObjectId,
        purpose: Purpose,
        cards: Vec<Option<ObjectId>>,
    },
    /// CR 201.4, CR 608.2d: a card name while `source`'s effect resolves.
    /// Every definition of the pool in DefId order, then `None`, a card that
    /// is not in this game (decided 11).
    ChooseName {
        source: ObjectId,
        names: Vec<Option<DefId>>,
    },
    /// CR 106.4: the mana `source`'s effect adds, one outcome per option
    /// (H12): every outcome in descending [W, U, B, R, G, C] order, so one
    /// mana of any color comes out W, U, B, R, G.
    ChooseMana {
        source: ObjectId,
        options: Vec<ManaBag>,
    },
    /// CR 107.3a: the value of X `source` is cast for: option i is
    /// `min + i`, up to `max` (always asked, even with only X = 0).
    ChooseNumber {
        source: ObjectId,
        min: u32,
        max: u32,
    },
    /// CR 601.2b: how one hybrid or Phyrexian `symbol` of `spell`'s cost is
    /// paid (CR 107.4e, CR 107.4f); there are at least two options (with
    /// one, it is not asked).
    ChooseSymbolPay {
        spell: ObjectId,
        symbol: mettle_types::ManaSymbol,
        options: Vec<SymbolPay>,
    },
    /// CR 704.5j: the legendary permanent to keep among `candidates`, the
    /// ones with one name a player controls, in battlefield order; the rest
    /// go to their owners' graveyards.
    LegendRule { candidates: Vec<ObjectId> },
    /// CR 903.9a, CR 903.9b: whether the owner of `commander` puts it into
    /// the command zone instead. Option 0 leaves it where it is (903.9a) or
    /// lets it go to `to` (903.9b); option 1 takes the command zone.
    CommanderZone { commander: ObjectId, to: ZoneId },
    /// CR 508.1a: whether `creature` attacks, and whom. Option 0 is `None`
    /// (it doesn't attack); the others are the players still in the game
    /// other than the active player, in turn order from them (CR 802.3,
    /// CR 903.2). No planeswalker is offered: `lower` still refuses
    /// planeswalker cards (Q55); the old engine lists theirs after the
    /// players (CR 508.1b).
    DeclareAttacker {
        creature: ObjectId,
        targets: Vec<Option<PlayerId>>,
    },
    /// CR 509.1a: whether `creature` blocks, and which attacker. Option 0
    /// is `None` (it doesn't block) only when that is legal: declining can
    /// leave a creature with menace blocked by one creature (CR 702.111b).
    /// The others are the attackers of the defending player that it can
    /// block, in the order they were declared.
    DeclareBlocker {
        creature: ObjectId,
        attackers: Vec<Option<ObjectId>>,
    },
    /// CR 510.1c: where the next point of `source`'s combat damage goes,
    /// with `remaining` points left to assign. `recipients` are the
    /// creatures blocking it, in the order they blocked, and, for an
    /// attacker with trample that has assigned lethal damage to every
    /// blocker, the player it attacks last (CR 702.19b) if still in the game
    /// (CR 800.4e). One point per decision; there is no decline.
    AssignDamage {
        source: ObjectId,
        remaining: u32,
        recipients: Vec<Target>,
    },
    /// CR 603.3b: which of the player's pending triggered abilities goes on
    /// the stack next, as (source, ability), in the order they triggered.
    /// The first chosen ends up lowest and resolves last. Asked while two
    /// or more wait, even when they are the same ability (L4); there is no
    /// decline.
    OrderTriggers {
        triggers: Vec<(ObjectId, AbilityRef)>,
    },
    /// CR 732.2a: the player holding priority found a loop only they made
    /// choices in (L13). Option 0 declines and plays on; option `i` repeats
    /// it `counts[i - 1]` times.
    ProposeShortcut { counts: Vec<u64> },
    /// CR 732.2b: accept the shortcut with option 0 (`proposed` iterations;
    /// `None` for a mandatory loop that never ends, CR 732.4), or shorten
    /// it to `stops[i - 1]` iterations and act there (CR 732.2b).
    RespondShortcut {
        proposed: Option<u64>,
        stops: Vec<u64>,
    },
    /// CR 616.1, CR 616.1e: which of the replacement effects that would
    /// apply to a card the player draws applies first, in battlefield
    /// order and, within a permanent, printed order (M7). Asked only while
    /// two or more apply, even when they are the same ability; there is no
    /// decline.
    ChooseReplacement { options: Vec<ReplacementOption> },
    /// CR 707.10c, CR 115.7d: target `index` of the copy `spell`: option 0
    /// keeps `current`, option k picks `options[k - 1]`. Asked only while
    /// some other target is legal; there is no decline.
    ChangeTarget {
        spell: ObjectId,
        index: u8,
        current: Target,
        options: Vec<Target>,
    },
    /// CR 508.4: which player `creature`, put onto the battlefield
    /// attacking, attacks; asked of the active player. `players` are their
    /// opponents still in the game, in turn order from them (CR 802.3),
    /// asked only while two or more can be (decided 4 of plan E4h, S2); there
    /// is no decline. No planeswalker is offered: `lower` still refuses
    /// planeswalker cards (plan E4h, decided 1); the old engine lists them
    /// after the players.
    ChooseAttacked {
        creature: ObjectId,
        players: Vec<PlayerId>,
    },
}

impl DecisionKind {
    /// The kind's name (the old engine's variant name).
    pub fn tag(&self) -> &'static str {
        match self {
            DecisionKind::Mulligan { .. } => "Mulligan",
            DecisionKind::BottomCard { .. } => "BottomCard",
            DecisionKind::Priority { .. } => "Priority",
            DecisionKind::Discard { .. } => "Discard",
            DecisionKind::ChooseMode { .. } => "ChooseMode",
            DecisionKind::ChooseCost { .. } => "ChooseCost",
            DecisionKind::ChooseNumber { .. } => "ChooseNumber",
            DecisionKind::ChooseSymbolPay { .. } => "ChooseSymbolPay",
            DecisionKind::ChooseTarget { .. } => "ChooseTarget",
            DecisionKind::PayMana { .. } => "PayMana",
            DecisionKind::ManaStep { .. } => "ManaStep",
            DecisionKind::Optional { .. } => "Optional",
            DecisionKind::ChooseCard { .. } => "ChooseCard",
            DecisionKind::ChooseName { .. } => "ChooseName",
            DecisionKind::ChooseMana { .. } => "ChooseMana",
            DecisionKind::LegendRule { .. } => "LegendRule",
            DecisionKind::CommanderZone { .. } => "CommanderZone",
            DecisionKind::DeclareAttacker { .. } => "DeclareAttacker",
            DecisionKind::DeclareBlocker { .. } => "DeclareBlocker",
            DecisionKind::AssignDamage { .. } => "AssignDamage",
            DecisionKind::OrderTriggers { .. } => "OrderTriggers",
            DecisionKind::ProposeShortcut { .. } => "ProposeShortcut",
            DecisionKind::RespondShortcut { .. } => "RespondShortcut",
            DecisionKind::ChooseReplacement { .. } => "ChooseReplacement",
            DecisionKind::ChangeTarget { .. } => "ChangeTarget",
            DecisionKind::ChooseAttacked { .. } => "ChooseAttacked",
        }
    }
}

/// A decision awaiting a [`Choice`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub kind: DecisionKind,
    /// The rule that asks for the decision.
    pub cr: CrRef,
}

impl PendingDecision {
    pub fn option_count(&self) -> usize {
        match &self.kind {
            DecisionKind::Mulligan { .. } => 2,
            DecisionKind::BottomCard { cards, .. } | DecisionKind::Discard { cards, .. } => {
                cards.len()
            }
            DecisionKind::Priority { actions } => actions.len(),
            DecisionKind::ChooseMode { modes, .. } => modes.len(),
            DecisionKind::ChooseCost { options, .. } => options.len(),
            DecisionKind::ChooseNumber { min, max, .. } => {
                usize::try_from(max.saturating_sub(*min) + 1).unwrap_or(usize::MAX)
            }
            DecisionKind::ChooseSymbolPay { options, .. } => options.len(),
            DecisionKind::ChooseTarget { targets, .. } => targets.len(),
            // The last option pays by hand.
            DecisionKind::PayMana { plans, .. } => plans.len() + 1,
            DecisionKind::ManaStep { steps, .. } => steps.len(),
            DecisionKind::Optional { .. } => 2,
            DecisionKind::ChooseCard { cards, .. } => cards.len(),
            DecisionKind::ChooseName { names, .. } => names.len(),
            DecisionKind::ChooseMana { options, .. } => options.len(),
            DecisionKind::LegendRule { candidates } => candidates.len(),
            DecisionKind::CommanderZone { .. } => 2,
            DecisionKind::DeclareAttacker { targets, .. } => targets.len(),
            DecisionKind::DeclareBlocker { attackers, .. } => attackers.len(),
            DecisionKind::AssignDamage { recipients, .. } => recipients.len(),
            DecisionKind::OrderTriggers { triggers } => triggers.len(),
            DecisionKind::ProposeShortcut { counts } => counts.len() + 1,
            DecisionKind::RespondShortcut { stops, .. } => stops.len() + 1,
            DecisionKind::ChooseReplacement { options } => options.len(),
            // Option 0 keeps the target.
            DecisionKind::ChangeTarget { options, .. } => options.len() + 1,
            DecisionKind::ChooseAttacked { players, .. } => players.len(),
        }
    }

    /// Whether option 0 declines: keeping a hand, passing priority, choosing
    /// no more modes, targets or cards, taking no shortcut, or saying no.
    /// Accepting a shortcut is no decline.
    pub fn has_decline(&self) -> bool {
        match &self.kind {
            DecisionKind::Mulligan { .. }
            | DecisionKind::Priority { .. }
            // Tapping or untapping too: the old engine's `has_decline` is
            // true for any yes/no question (decided 9 of plan E4h).
            | DecisionKind::Optional { .. }
            // Option 0 leaves the commander to go where it was going.
            | DecisionKind::CommanderZone { .. }
            | DecisionKind::ProposeShortcut { .. } => true,
            DecisionKind::ChooseMode { modes, .. } => modes.first() == Some(&None),
            DecisionKind::ChooseTarget { targets, .. } => targets.first() == Some(&None),
            DecisionKind::DeclareAttacker { targets, .. } => targets.first() == Some(&None),
            DecisionKind::DeclareBlocker { attackers, .. } => attackers.first() == Some(&None),
            DecisionKind::ChooseCard { cards, .. } => cards.first() == Some(&None),
            DecisionKind::BottomCard { .. }
            | DecisionKind::Discard { .. }
            | DecisionKind::ChooseCost { .. }
            | DecisionKind::ChooseNumber { .. }
            | DecisionKind::ChooseSymbolPay { .. }
            | DecisionKind::PayMana { .. }
            | DecisionKind::ManaStep { .. }
            | DecisionKind::ChooseName { .. }
            | DecisionKind::ChooseMana { .. }
            | DecisionKind::LegendRule { .. }
            | DecisionKind::AssignDamage { .. }
            | DecisionKind::OrderTriggers { .. }
            | DecisionKind::RespondShortcut { .. }
            | DecisionKind::ChooseReplacement { .. }
            | DecisionKind::ChooseAttacked { .. }
            // Option 0 keeps the target; it declines nothing (the old
            // engine's `has_decline` is false for it too).
            | DecisionKind::ChangeTarget { .. } => false,
        }
    }
}

/// Why a choice was rejected. The game does not change.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ChoiceError {
    #[error("no decision is pending (the game is over)")]
    NoDecision,
    #[error("choice answers decision {got:?} but decision {expected:?} is pending")]
    WrongDecision {
        expected: DecisionId,
        got: DecisionId,
    },
    #[error("option {option} is out of range; decision {decision:?} has {count} options")]
    OutOfRange {
        decision: DecisionId,
        option: u32,
        count: usize,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cr;

    fn pending(kind: DecisionKind) -> PendingDecision {
        PendingDecision {
            id: DecisionId(0),
            player: PlayerId(0),
            kind,
            cr: cr::PRIORITY,
        }
    }

    #[test]
    fn counts_tags_and_declines() {
        let id = ObjectId {
            index: 0,
            generation: 0,
        };
        let cases = [
            (
                DecisionKind::Mulligan { mulligans_taken: 0 },
                "Mulligan",
                2,
                true,
            ),
            (
                DecisionKind::BottomCard {
                    remaining: 1,
                    cards: vec![id; 3],
                },
                "BottomCard",
                3,
                false,
            ),
            (
                DecisionKind::Priority {
                    actions: vec![Action::Pass, Action::PlayLand(id)],
                },
                "Priority",
                2,
                true,
            ),
            (
                DecisionKind::Discard {
                    remaining: 2,
                    cards: vec![id; 9],
                },
                "Discard",
                9,
                false,
            ),
            (
                DecisionKind::ChooseMode {
                    spell: id,
                    modes: vec![Some(0), Some(2)],
                },
                "ChooseMode",
                2,
                false,
            ),
            (
                DecisionKind::ChooseMode {
                    spell: id,
                    modes: vec![None, Some(1)],
                },
                "ChooseMode",
                2,
                true,
            ),
            (
                DecisionKind::ChooseCost {
                    spell: id,
                    options: vec![CastCost::Normal, CastCost::Alternative(0)],
                },
                "ChooseCost",
                2,
                false,
            ),
            (
                DecisionKind::Optional {
                    source: id,
                    kind: OptionalKind::Kicker,
                },
                "Optional",
                2,
                true,
            ),
            (
                DecisionKind::ChooseTarget {
                    spell: id,
                    slot: 0,
                    targets: vec![Some(Target::Player(PlayerId(1))), None],
                },
                "ChooseTarget",
                2,
                false,
            ),
            (
                DecisionKind::ChooseTarget {
                    spell: id,
                    slot: 1,
                    targets: vec![None, Some(Target::Object(id))],
                },
                "ChooseTarget",
                2,
                true,
            ),
            (
                DecisionKind::PayMana {
                    spell: id,
                    plans: vec![
                        PaymentPlan {
                            activations: SmallVec::new(),
                            spend: [0, 0, 0, 1, 0, 0],
                        };
                        2
                    ],
                },
                "PayMana",
                3,
                false,
            ),
            (
                DecisionKind::ManaStep {
                    spell: id,
                    steps: vec![ManaStep::Spend(ManaType::Red)],
                },
                "ManaStep",
                1,
                false,
            ),
            (
                DecisionKind::Optional {
                    source: id,
                    kind: OptionalKind::PayUnless,
                },
                "Optional",
                2,
                true,
            ),
            (
                DecisionKind::ChooseCard {
                    source: id,
                    purpose: Purpose::Search,
                    cards: vec![None, Some(id), Some(id)],
                },
                "ChooseCard",
                3,
                true,
            ),
            (
                DecisionKind::ChooseCard {
                    source: id,
                    purpose: Purpose::Discard,
                    cards: vec![Some(id); 2],
                },
                "ChooseCard",
                2,
                false,
            ),
            (
                DecisionKind::ChooseName {
                    source: id,
                    names: vec![Some(DefId(0)), Some(DefId(1)), None],
                },
                "ChooseName",
                3,
                false,
            ),
            (
                DecisionKind::ChooseMana {
                    source: id,
                    options: vec![[1, 0, 0, 0, 0, 0], [0, 0, 0, 0, 1, 0]],
                },
                "ChooseMana",
                2,
                false,
            ),
            (
                DecisionKind::OrderTriggers {
                    triggers: vec![
                        (
                            id,
                            AbilityRef {
                                card: DefId(0),
                                face: 0,
                                slot: crate::card::AbilitySlot::Printed(0),
                            },
                        );
                        2
                    ],
                },
                "OrderTriggers",
                2,
                false,
            ),
            (
                DecisionKind::ProposeShortcut {
                    counts: vec![10, 34],
                },
                "ProposeShortcut",
                3,
                true,
            ),
            (
                DecisionKind::RespondShortcut {
                    proposed: None,
                    stops: vec![0, 10, 100, 1000, 1_000_000, 1_000_000_000],
                },
                "RespondShortcut",
                7,
                false,
            ),
            (
                DecisionKind::ChooseReplacement {
                    options: vec![
                        ReplacementOption {
                            source: id,
                            ability: AbilityRef {
                                card: DefId(0),
                                face: 0,
                                slot: crate::card::AbilitySlot::Printed(0),
                            },
                        };
                        2
                    ],
                },
                "ChooseReplacement",
                2,
                false,
            ),
            (
                DecisionKind::ChangeTarget {
                    spell: id,
                    index: 0,
                    current: Target::Player(PlayerId(1)),
                    options: vec![Target::Player(PlayerId(0)), Target::Object(id)],
                },
                "ChangeTarget",
                3,
                false,
            ),
            (
                DecisionKind::ChooseAttacked {
                    creature: id,
                    players: vec![PlayerId(1), PlayerId(3)],
                },
                "ChooseAttacked",
                2,
                false,
            ),
        ];
        for (kind, tag, count, decline) in cases {
            assert_eq!(kind.tag(), tag);
            let d = pending(kind);
            assert_eq!(
                (d.option_count(), d.has_decline()),
                (count, decline),
                "{tag}"
            );
        }
    }
}
