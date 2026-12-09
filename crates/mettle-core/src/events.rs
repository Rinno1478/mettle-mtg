//! Events the game emits when event logging is on.

use serde::{Deserialize, Serialize};

use crate::card::ManaBag;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{LossReason, Step, ZoneId};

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
    Drew {
        player: PlayerId,
        object: ObjectId,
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
    PlayerLost {
        player: PlayerId,
        reason: LossReason,
    },
    PlayerLeft {
        player: PlayerId,
    },
    GameOver,
}
