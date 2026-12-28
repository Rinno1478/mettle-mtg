//! Events the game emits when event logging is on.

use serde::{Deserialize, Serialize};

use crate::card::{AbilityRef, ManaBag};
use crate::counters::CounterKind;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{LossReason, ManaPool, Step, Target, ZoneId};

/// One thing that happened. Logging never changes the game's value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    GameStarted {
        starting_player: PlayerId,
    },
    Mulligan {
        player: PlayerId,
        count: u32,
    },
    Kept {
        player: PlayerId,
        hand_size: u32,
    },
    TurnBegan {
        number: u32,
        active: PlayerId,
        own_turn: u32,
    },
    StepBegan {
        step: Step,
    },
    /// The object `old` became `new` in another zone (CR 400.7).
    ZoneChange {
        card: DefId,
        owner: PlayerId,
        from: ZoneId,
        to: ZoneId,
        old: ObjectId,
        new: ObjectId,
    },
    /// CR 121.1: `player` drew the card that is now `object`;
    /// `first_in_draw_step` marks the first card the active player drew in
    /// their draw step (CR 504.1), the one "except the first one they draw
    /// in each of their draw steps" leaves out (L2).
    Drew {
        player: PlayerId,
        object: ObjectId,
        first_in_draw_step: bool,
    },
    Shuffled {
        player: PlayerId,
    },
    LandPlayed {
        player: PlayerId,
        object: ObjectId,
    },
    Tapped {
        object: ObjectId,
    },
    Untapped {
        object: ObjectId,
    },
    /// CR 508.1: `object` was declared as an attacker of `defending` (logged
    /// after it taps, CR 508.1f).
    AttackerDeclared {
        object: ObjectId,
        defending: PlayerId,
    },
    /// CR 508.4: `object`, put onto the battlefield attacking, attacks
    /// `defending`. It was never declared, so it never "attacked" (no
    /// attack trigger, CR 508.3a).
    EnteredAttacking {
        object: ObjectId,
        defending: PlayerId,
    },
    /// CR 509.1: `blocker` was declared as a blocker of `attacker`. Every
    /// block is logged once every defending player has chosen (CR 802.4),
    /// in the order chosen.
    BlockerDeclared {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    ManaAdded {
        player: PlayerId,
        mana: ManaBag,
    },
    /// CR 601.2i: the spell `object` became cast.
    SpellCast {
        player: PlayerId,
        object: ObjectId,
        card: DefId,
    },
    /// CR 733.1: a cast that could not be completed was reversed (KD-2).
    CastRewound {
        player: PlayerId,
        object: ObjectId,
    },
    /// CR 608.1: the spell `object` resolved.
    Resolved {
        object: ObjectId,
        card: DefId,
    },
    /// CR 608.2b: every target of the spell `object` was illegal, so it did
    /// not resolve.
    DidNotResolve {
        object: ObjectId,
        card: DefId,
    },
    /// CR 120.3: `source` dealt `amount` damage to `target`; `combat` is
    /// combat damage (CR 510.2), as opposed to other damage (CR 120.1).
    Damage {
        source: ObjectId,
        target: Target,
        amount: u32,
        combat: bool,
    },
    /// CR 702.16e: `amount` damage `source` would have dealt to `target` was
    /// prevented, as `target` has protection from `source`.
    DamagePrevented {
        source: ObjectId,
        target: Target,
        amount: u32,
    },
    /// CR 119.3
    LifeLost {
        player: PlayerId,
        amount: u32,
    },
    /// CR 119.3
    LifeGained {
        player: PlayerId,
        amount: u32,
    },
    /// CR 122.1: `amount` counters of kind `counter` were put on `object`.
    CountersPut {
        object: ObjectId,
        counter: CounterKind,
        amount: u32,
    },
    /// CR 122.1: `amount` counters were removed from `object`; never 0.
    CountersRemoved {
        object: ObjectId,
        counter: CounterKind,
        amount: u32,
    },
    /// CR 111.2: `player` created the token `object` of definition `card`;
    /// it enters the battlefield with no zone change (CR 111.1).
    TokenCreated {
        player: PlayerId,
        object: ObjectId,
        card: DefId,
    },
    /// CR 707.10: `object` is a copy of the spell `of`, put on the stack
    /// above it. It was not cast (no `SpellCast`).
    CopyCreated {
        object: ObjectId,
        of: ObjectId,
    },
    /// CR 701.3a: the Aura or Equipment `object` was attached to `to`; not
    /// logged when it was attached to it already (CR 701.3b).
    Attached {
        object: ObjectId,
        to: ObjectId,
    },
    /// CR 701.8a: `object` was destroyed, by an effect or by lethal damage
    /// (CR 704.5g).
    Destroyed {
        object: ObjectId,
    },
    /// CR 701.9a: `player` discarded the card that is now `object` in their
    /// graveyard (logged after its zone change, H10).
    Discarded {
        player: PlayerId,
        object: ObjectId,
    },
    /// CR 701.21a: `object` was sacrificed (logged before its zone change, H9).
    Sacrificed {
        object: ObjectId,
    },
    /// CR 701.6a: the spell `object` was countered (logged before it moves
    /// to its owner's graveyard, H9), or an ability whose source is
    /// `object` was (logged once it has left the stack, L10).
    Countered {
        object: ObjectId,
    },
    /// CR 104.2b: an effect said that `player` wins the game (logged before
    /// the game ends, H9).
    WonByEffect {
        player: PlayerId,
    },
    /// CR 701.23a: `player` searched their library and found `found` cards
    /// (logged even for 0, before the cards found move, H11).
    Searched {
        player: PlayerId,
        found: u32,
    },
    /// CR 701.20a: `player` revealed these cards (their ids before they move).
    Revealed {
        player: PlayerId,
        objects: Vec<ObjectId>,
    },
    /// CR 701.22a: `player` scried `count` cards; never 0 (CR 701.22b, decided 10).
    Scried {
        player: PlayerId,
        count: u32,
    },
    /// CR 201.4: `player` chose the name of `name`; `None` is a card that is
    /// not in this game (decided 11).
    Chose {
        player: PlayerId,
        name: Option<DefId>,
    },
    PlayerLost {
        player: PlayerId,
        reason: LossReason,
    },
    PlayerLeft {
        player: PlayerId,
    },
    GameOver,
    /// CR 702.26b: `object` phased out; it is treated as though it does not
    /// exist. The old engine logs nothing (Q54).
    PhasedOut {
        object: ObjectId,
    },
    /// CR 702.26c: `object` phased in; not an entry, so nothing triggers
    /// (CR 702.26d).
    PhasedIn {
        object: ObjectId,
    },
    /// CR 602.2b (applying CR 601.2i): the activated ability `ability` of
    /// `source` became activated, its cost paid.
    AbilityActivated {
        player: PlayerId,
        source: ObjectId,
        ability: AbilityRef,
    },
    /// CR 603.2: the triggered ability `ability` of `source` triggered,
    /// controlled by `controller` (CR 603.3a). It is logged before the event
    /// that triggered it (L2); `source` may be gone (CR 603.10a).
    Triggered {
        source: ObjectId,
        ability: AbilityRef,
        controller: PlayerId,
    },
    /// The triggered ability `ability` of `source` was removed and did
    /// nothing: as it was to be put on the stack, a target slot had no legal
    /// target (CR 603.3d); or as it resolved, its intervening "if" condition
    /// was false (CR 603.4).
    TriggerRemoved {
        source: ObjectId,
        ability: AbilityRef,
    },
    /// CR 614.1a, CR 614.6: the replacement effect `ability` of `source`
    /// replaced an event, which never happens; the replacement's effect is
    /// pushed as an effect task. Logged for a replacement that runs an
    /// effect (a permanent's own "if this would enter, … instead", and a draw
    /// replacement, CR 614.11), not for one that only changes how a
    /// permanent enters (tapped, with counters: M4, M5). A replaced draw's
    /// effect runs next, before the rest of the effect that drew. When the
    /// replaced event is an effect putting the card onto the battlefield, the
    /// replacement's effect runs after that effect finishes, as in the old
    /// engine; CR 614.6 has it happen in the event's place (plan E4c, Q55).
    Replaced {
        source: ObjectId,
        ability: AbilityRef,
    },
    /// CR 106.12a: `player` tapped `source` for mana, a mana ability with
    /// {T} in its cost (CR 106.12), and it added `produced`. Logged after
    /// that mana, each time the ability adds mana, and only in a game whose
    /// cards have a "taps for mana" trigger (`GameCards::trigger_kinds`,
    /// decided 5). The old engine logs it whenever its card pool has any
    /// triggered ability or ward (its pool-wide `has_triggers`, L9), so its
    /// event log can hold it where this one does not (Q54 (k)).
    TappedForMana {
        player: PlayerId,
        source: ObjectId,
        produced: ManaPool,
    },
    /// CR 115.1, CR 702.21a: the permanent `target` became a target of a
    /// spell or ability `controller` controls: the spell `source`
    /// (`ability` is `None`), or the ability `ability` of `source`. Logged
    /// once per permanent it targets, as the spell becomes cast or the
    /// ability activated or put on the stack, and only in a game whose
    /// cards have a "becomes the target" trigger, ward included
    /// (`GameCards::trigger_kinds`, decided 5). The old engine logs it
    /// whenever its card pool has any triggered ability or ward (its
    /// pool-wide `has_triggers`, L5), so its event log can hold it where
    /// this one does not (Q54 (k)).
    BecameTarget {
        target: ObjectId,
        source: ObjectId,
        ability: Option<AbilityRef>,
        controller: PlayerId,
    },
    /// CR 732.2c: a shortcut repeated a loop `iterations` times at once;
    /// `proposer` is `None` for a mandatory loop (CR 732.4). The life totals
    /// and mana pools it changed log no event of their own (L13).
    ShortcutTaken {
        proposer: Option<PlayerId>,
        iterations: u64,
    },
    /// CR 104.4b, CR 732.4: a loop of mandatory actions that never ends and
    /// nobody stopped; the game is a draw (logged before it ends).
    LoopDraw,
}
