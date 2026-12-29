//! The one filter form (decided 19, design §5.3): what an object must be to
//! be targeted, counted, searched for, acted on or seen by a trigger, with
//! every string compiled away at lowering. `Game::matches` is its one judge.

use mettle_types::{Color, Colors};
use smallvec::SmallVec;

use crate::ids::PlayerId;

/// A relation to the controller of the spell or ability (CR 109.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Rel {
    Any,
    You,
    Opponent,
}

impl Rel {
    /// Whether player `p` stands in this relation to `you`.
    pub(crate) fn holds(self, you: PlayerId, p: PlayerId) -> bool {
        match self {
            Rel::Any => true,
            Rel::You => p == you,
            Rel::Opponent => p != you,
        }
    }
}

/// Object characteristics a filter tests; an empty field doesn't restrict.
/// "Any of" fields match when the object has one of the listed values; "not"
/// fields match when it has none of them (the old engine's `matches_filter`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct Filter {
    /// Any of these card types; bit i is `CardType::ALL[i]`. 0 = no restriction.
    pub(crate) types: u16,
    /// None of these card types.
    pub(crate) not_types: u16,
    /// Any of these supertypes; bit i is `Supertype::ALL[i]`.
    pub(crate) supertypes: u8,
    /// None of these supertypes.
    pub(crate) not_supertypes: u8,
    /// Any of these subtypes, ids from the pool's subtype table.
    pub(crate) subtypes: SmallVec<[u32; 2]>,
    /// None of these subtypes ("non-Aura").
    pub(crate) not_subtypes: SmallVec<[u32; 2]>,
    /// Any of these colors (CR 105.2); an empty set matches nothing, as in
    /// the old engine.
    pub(crate) color: Option<Colors>,
    pub(crate) controller: Option<Rel>,
    pub(crate) owner: Option<Rel>,
    /// Where the objects are; None = the battlefield.
    pub(crate) zone: Option<FilterZone>,
    /// Named the card name kept in this name store of the ability.
    pub(crate) named: Option<u8>,
    /// Only the source of the spell or ability ("this", "~"): judged against
    /// the context's source (decided 10); with no context, nothing matches.
    /// Lowering keeps it to triggers and object sets.
    pub(crate) this: bool,
    /// Any object but the source ("other", "another"); with no context, it
    /// excludes nothing (the old `matches_filter`).
    pub(crate) other: bool,
    /// Only the object the context's source is attached to ("enchanted
    /// creature", "equipped creature"; CR 303.4b, CR 301.5a); with no
    /// context, nothing matches.
    pub(crate) attached: bool,
    /// "With mana value N or less" (CR 202.3). Lowering keeps it to
    /// chosen-from sets: `Game::matches` judges it, `fits_chars` doesn't.
    pub(crate) max_mana_value: Option<u32>,
    /// Only a creature that is attacking (CR 506.4, CR 508.4): one of the
    /// combat's attackers, whoever controls it (decided 5 of plan E4h, S3).
    /// Lowering keeps it to object sets and targets, those of effects and
    /// also of sacrifice costs and an Aura's enchant ability (CR 702.5a):
    /// `Game::matches` judges it, `fits_chars` doesn't.
    pub(crate) attacking: bool,
}

impl Filter {
    /// The characteristics part of the one filter judge (decided 4, 19): card
    /// types, supertypes, subtypes, color and the controller's relation (CR
    /// 109.5), for an object controlled by `controller` and a filter read from
    /// `you`. Types, supertypes and subtypes match any one listed, "not"
    /// fields none. `subtypes` is sorted. `Chars::fits` and the layers'
    /// `Characteristics::fits` both call this: there is no second body.
    pub(crate) fn fits_chars(
        &self,
        types: u16,
        supertypes: u8,
        subtypes: &[u32],
        colors: Colors,
        controller: PlayerId,
        you: PlayerId,
    ) -> bool {
        if (self.types != 0 && types & self.types == 0) || types & self.not_types != 0 {
            return false;
        }
        if (self.supertypes != 0 && supertypes & self.supertypes == 0)
            || supertypes & self.not_supertypes != 0
        {
            return false;
        }
        let has = |s: &u32| subtypes.binary_search(s).is_ok();
        if !self.subtypes.is_empty() && !self.subtypes.iter().any(has) {
            return false;
        }
        if self.not_subtypes.iter().any(has) {
            return false;
        }
        if self.color.is_some_and(|wanted| {
            !Color::ALL
                .into_iter()
                .any(|c| wanted.contains(c) && colors.contains(c))
        }) {
            return false;
        }
        self.controller.is_none_or(|r| r.holds(you, controller))
    }
}

/// The zones a filter can look in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FilterZone {
    Battlefield,
    Library,
    Graveyard,
    Hand,
}

/// What a target slot accepts (CR 115.1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TargetKind {
    /// CR 115.4: a creature, player, planeswalker or battle.
    Any,
    Player(Rel),
    /// A permanent matching the filter.
    Object(Filter),
    /// A spell on the stack matching the filter (CR 115.1, CR 115.5).
    Spell(Filter),
}

/// One target slot of a spell: exactly one target, or up to `up_to` of them
/// (CR 115.1, CR 601.2c; J8).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TargetSpec {
    pub(crate) kind: TargetKind,
    /// `None` = exactly one target; `Some(n)` = from 0 to n (never 0: lowering
    /// refuses a slot that allows no target).
    pub(crate) up_to: Option<u8>,
}
