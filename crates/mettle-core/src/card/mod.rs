//! Compiled card definitions and the card pool.

pub(crate) mod effect;
pub(crate) mod filter;
mod input;
mod lower;
mod lower_effect;
mod lower_static;
#[cfg(test)]
mod lower_tests;
mod pool;
pub(crate) mod tokens;

use std::collections::BTreeSet;

use mettle_types::{CardType, Color, Colors, ManaCost, PlayerId, Supertype};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::cost::{CostShape, ManaShape};
use crate::counters::CounterKind;
use crate::ids::{DefId, NameId};
use crate::state::PlayerRule;
use effect::{Cond, Eff, Qty};

/// A unit of mana any of the five colors can fill (CR 106.1a): bit i is
/// `ManaType::ALL[i]`.
pub(crate) const ANY_COLOR: u8 = 0b1_1111;

/// H12: every outcome of adding mana by one of `alternatives`, each a list
/// of units (see [`ANY_COLOR`]), in descending [W, U, B, R, G, C] order (so
/// one mana of any color comes out W, U, B, R, G), as the old engine's
/// `mana_output` and `expand_bags`.
pub(crate) fn expand_bags(alternatives: &[Vec<u8>]) -> SmallVec<[ManaBag; 1]> {
    let mut out: Vec<ManaBag> = Vec::new();
    for units in alternatives {
        let mut bags: Vec<ManaBag> = vec![[0; 6]];
        for unit in units {
            let mut next = Vec::new();
            for bag in &bags {
                for t in ManaType::ALL
                    .iter()
                    .filter(|t| unit & (1 << t.index()) != 0)
                {
                    let mut b = *bag;
                    b[t.index()] += 1;
                    next.push(b);
                }
            }
            next.sort_unstable();
            next.dedup();
            bags = next;
        }
        out.extend(bags);
    }
    out.sort_unstable_by(|a, b| b.cmp(a));
    out.dedup();
    out.into_iter().collect()
}
use filter::{Filter, Rel, TargetKind, TargetSpec};

pub use input::{CardInput, FaceInput, Layout, Unsupported};
pub(crate) use lower::lower;
pub use pool::CardPool;
pub(crate) use pool::Names;

/// The six types of mana (CR 106.1a, 106.1b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaType {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaType {
    pub const ALL: [ManaType; 6] = [
        ManaType::White,
        ManaType::Blue,
        ManaType::Black,
        ManaType::Red,
        ManaType::Green,
        ManaType::Colorless,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The type of mana a color's mana is (CR 106.1a).
    pub(crate) fn of_color(c: Color) -> ManaType {
        match c {
            Color::White => ManaType::White,
            Color::Blue => ManaType::Blue,
            Color::Black => ManaType::Black,
            Color::Red => ManaType::Red,
            Color::Green => ManaType::Green,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            ManaType::White => "{W}",
            ManaType::Blue => "{U}",
            ManaType::Black => "{B}",
            ManaType::Red => "{R}",
            ManaType::Green => "{G}",
            ManaType::Colorless => "{C}",
        }
    }
}

/// Counts of mana by [`ManaType`], in that order.
pub type ManaBag = [u8; 6];

/// An ability the rules give an object without it being printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EngineAbility {
    /// A basic land type's intrinsic "{T}: Add {X}" (CR 305.6).
    BasicLandMana(ManaType),
}

/// Where an ability comes from on its face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AbilitySlot {
    /// The i-th printed ability (keywords count).
    Printed(u16),
    /// A triggered ability a keyword makes (ward, cumulative upkeep): the
    /// old engine's index, the number of printed abilities plus the order
    /// it was made in (L1).
    Keyword(u16),
    /// A triggered ability a copy effect grants (CR 707.9a): the old engine's
    /// hidden index, after the printed and keyword-made abilities.
    Granted(u16),
    Engine(EngineAbility),
}

impl AbilitySlot {
    /// The ability's number as labels and summaries show it ("ability n"):
    /// the old engine's index plus one (L1). An ability the engine adds
    /// itself has no number, 0.
    pub fn number(self) -> u16 {
        match self {
            AbilitySlot::Printed(i) | AbilitySlot::Keyword(i) | AbilitySlot::Granted(i) => {
                i.saturating_add(1)
            }
            AbilitySlot::Engine(_) => 0,
        }
    }
}

/// A reference to one ability of one face of one definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AbilityRef {
    pub card: DefId,
    pub face: u8,
    pub slot: AbilitySlot,
}

/// The zone an activated ability works from (CR 113.6b, 113.6m; decided 3
/// of plan E4g): the battlefield, unless it says otherwise. The other zones an
/// ability can work from are plan E4's (lowering refuses them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum AbilityZone {
    Battlefield,
    /// Its controller's hand: a card's channel ability, a Spirit Guide's.
    Hand,
}

/// What mana a mana ability adds may be spent on (CR 106.6; decided 7 of
/// plan E4g): only spells its filter matches, read with the mana's player
/// as "you", and whether a spell it pays for can't be countered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManaRestriction {
    pub(crate) spells: Filter,
    /// "... and that spell can't be countered" (CR 101.2).
    pub(crate) uncounterable: bool,
}

/// A mana ability (CR 605.1a) with its outcomes precomputed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaAbilityDef {
    pub slot: AbilitySlot,
    /// Every distinct outcome of one activation; empty when they are the
    /// game's to work out (`is_dynamic`), which `Game::mana_ability_bags`
    /// does.
    pub bags: SmallVec<[ManaBag; 1]>,
    /// J12: the cost is exactly {T}, the effect is only mana and life or
    /// damage for its controller, and the mana has no restriction; only
    /// these pay for costs (decided 7).
    pub tap_only: bool,
    /// What activating it costs (CR 605.3b): paid first, over the effect.
    pub(crate) cost: CostShape,
    /// What it does: adds mana (CR 106.3) and maybe more.
    pub(crate) effect: Eff,
    /// Where it works from (CR 113.6b, 113.6m; decided 3 of plan E4g).
    pub(crate) zone: AbilityZone,
    /// "Activate only if [condition]" (CR 602.5, CR 602.1b; decided 5 of
    /// plan E4g): judged as it is offered, as a payment source and as a
    /// spell's cost is judged payable, not as it is activated.
    pub(crate) condition: Option<Cond>,
    /// What the mana it adds may be spent on (CR 106.6; decided 7 of plan
    /// E4g): `None` for mana that pays for anything.
    pub(crate) restriction: Option<ManaRestriction>,
}

impl ManaAbilityDef {
    /// Whether its outcomes are the game's to work out (S5, decided 6 of
    /// plan E4g): its mana depends on the game, or a condition picks it.
    /// Then `bags` is empty and `Game::mana_ability_bags` works them out.
    pub(crate) fn is_dynamic(&self) -> bool {
        self.effect
            .mana_steps()
            .any(|e| !matches!(e, Eff::AddMana { .. }))
    }
}

/// An action a player may take with the card from their opening hand once
/// the mulligans are done (CR 103.6; decided 8 of plan E4g): its effect runs
/// with the card in the hand as its source, outside the stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpeningHandDef {
    pub(crate) slot: AbilitySlot,
    /// "... and you're not the starting player": the starting player can't
    /// take it.
    pub(crate) not_starting_player: bool,
    pub(crate) effect: Eff,
}

/// One compiled face. Types and subtypes are small integers; names are ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceDef {
    pub(crate) name: NameId,
    pub(crate) mana_cost: Option<ManaCost>,
    /// Bit i is `CardType::ALL[i]`.
    pub(crate) types: u16,
    /// Bit i is `Supertype::ALL[i]`.
    pub(crate) supertypes: u8,
    /// Subtype ids from the pool's subtype table, sorted.
    pub(crate) subtypes: Vec<u32>,
    pub(crate) colors: Colors,
    pub(crate) power: Option<i32>,
    pub(crate) toughness: Option<i32>,
    pub(crate) loyalty: Option<i32>,
    pub(crate) mana_abilities: Vec<ManaAbilityDef>,
    /// The mana cost's symbols, parsed once at lowering (design 5.3). None
    /// for lands and for faces without a cost (CR 202.1a).
    pub(crate) cost: Option<ManaShape>,
    pub(crate) keywords: Keywords,
    /// Protection from each of these (CR 702.16a): a source matching one
    /// can't target it, damage it, enchant it, equip it or be blocked by it
    /// (DEBT, CR 702.16b to CR 702.16f).
    pub(crate) protection: Vec<Filter>,
    /// What the spell does, for an instant or a sorcery.
    pub(crate) spell: Option<SpellDef>,
    /// The activated abilities that use the stack (CR 602), in printed order;
    /// the mana abilities are in `mana_abilities` (CR 605.1a).
    pub(crate) activated: Vec<ActivatedDef>,
    /// The triggered abilities (CR 603), printed ones in printed order, then
    /// the ones keywords make (L1).
    pub(crate) triggered: Vec<TriggeredDef>,
    /// The static abilities that change the rules (CR 604.1), in printed
    /// order (decided 4).
    pub(crate) statics: Vec<StaticDef>,
    /// The replacement effects (CR 614.1), in printed order (decided 4).
    pub(crate) replacements: Vec<ReplacementDef>,
    /// The static abilities that change characteristics (CR 613), in printed
    /// order (plan E4d, decided 7).
    pub(crate) layers: Vec<LayerStaticDef>,
    /// What an Aura of this face can enchant (CR 702.5a, CR 303.4a).
    pub(crate) enchant: Option<TargetKind>,
    /// The name the cards an opponent's search finds are exiled and linked
    /// under (CR 607.2a; plan E4e, decided 7).
    pub(crate) search_exile: Option<u8>,
    /// The triggered abilities a copy effect of this face grants (CR 707.9a),
    /// slots `Granted`; the face itself doesn't have them.
    pub(crate) granted: Vec<TriggeredDef>,
    /// Its action from an opening hand (CR 103.6; decided 8 of plan E4g):
    /// at most one, as the old engine reads one (lowering refuses a second).
    pub(crate) opening_hand: Vec<OpeningHandDef>,
}

/// A static ability that changes characteristics (CR 613.1), compiled: one
/// ability, one or more parts, each in one layer (plan E4d, decided 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LayerStaticDef {
    /// `Printed(i)` for the face's i-th ability: the old engine's index.
    pub(crate) slot: AbilitySlot,
    /// In printed order; once the ability starts applying it keeps applying
    /// to the same objects (CR 613.6).
    pub(crate) parts: Vec<LayerPart>,
}

/// One part of a layer static ability: what it applies to and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LayerPart {
    pub(crate) affected: Filter,
    pub(crate) change: LayerChange,
}

/// What a layer static ability changes (plan E4d, decided 7), by layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerChange {
    /// Layer 4 (CR 613.1d): a land type, and the mana ability it gives if
    /// it is a basic land type (CR 305.6); `replace` takes the land's other
    /// land types and abilities away (CR 305.7).
    LandType {
        subtype: u32,
        mana: Option<ManaType>,
        replace: bool,
    },
    /// Layer 4: card types in addition to the others (CR 613.1d).
    AddTypes(u16),
    /// Layer 6: no abilities (CR 613.1f).
    LoseAllAbilities,
    /// Layer 7b: a base power and toughness (CR 613.4b).
    SetBasePt { power: BasePt, toughness: BasePt },
    /// Layer 7c: +N/+M (CR 613.4c).
    Pump { power: i32, toughness: i32 },
}

/// A base power or toughness (CR 613.4b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BasePt {
    Fixed(i32),
    /// The object's mana value (CR 202.3), as the layers see its definition.
    ManaValue,
}

/// The layers the engine applies, in order (CR 613.1d to CR 613.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Layer {
    /// Layer 4.
    Type,
    /// Layer 6.
    Ability,
    /// Layer 7b.
    SetPt,
    /// Layer 7c.
    ModifyPt,
}

impl LayerChange {
    /// The layer the change applies in.
    pub(crate) fn layer(self) -> Layer {
        match self {
            LayerChange::LandType { .. } | LayerChange::AddTypes(_) => Layer::Type,
            LayerChange::LoseAllAbilities => Layer::Ability,
            LayerChange::SetBasePt { .. } => Layer::SetPt,
            LayerChange::Pump { .. } => Layer::ModifyPt,
        }
    }
}

/// A static ability (CR 604.1) of the kinds the E4c cards use (decided 4),
/// compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StaticDef {
    /// `Printed(i)` for the face's i-th ability: the old engine's index (M1).
    pub(crate) slot: AbilitySlot,
    pub(crate) rule: RuleStatic,
    /// "During your turn": it counts only while its source's controller is
    /// the active player (decided 5).
    pub(crate) your_turn: bool,
}

/// What a static ability changes (decided 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RuleStatic {
    /// "This spell can't be countered" (CR 113.6g).
    CantBeCountered,
    /// "Skip your draw step" (CR 614.10).
    SkipDraw { who: Rel },
    /// "This doesn't untap during your untap step" or the same of the
    /// permanents a filter names (CR 502.3).
    DoesntUntap(EnterFilter),
    /// "Creatures entering don't cause abilities to trigger" (CR 604.1).
    CreaturesEnteringDontTrigger,
    /// "[who] can't cast [spells]" (CR 101.2, CR 601.3).
    CantCast { who: Rel, spells: Filter },
    /// "[who] can't activate abilities of [sources]" (CR 101.2).
    CantActivate { who: Rel, sources: Filter },
    /// "[who] have [a player rule]" (CR 604.1).
    Player { who: Rel, rule: PlayerRule },
    /// "You control your opponents while they're searching" (CR 723.2).
    ControlSearches,
    /// "You may play the cards exiled with this" (CR 607.2a), spending mana
    /// as though it were any color if `any_color` (CR 609.4b).
    PlayExiled { any_color: bool },
}

/// The objects a rule names: the source itself, or the objects of a filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EnterFilter {
    This,
    Other(Filter),
}

/// A replacement effect (CR 614.1) of the kinds the E4c cards use (decided
/// 4), compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplacementDef {
    /// `Printed(i)` for the face's i-th ability: the old engine's index (M1).
    pub(crate) slot: AbilitySlot,
    pub(crate) kind: Replacement,
}

/// What a replacement effect replaces, and with what (decided 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Replacement {
    /// "[Objects] enter tapped" (CR 614.1d).
    EntersTapped(EnterFilter),
    /// "This enters with [amount] [counter] counters on it" (CR 614.1c,
    /// CR 107.3m).
    EntersWithCounters { counter: CounterKind, amount: Qty },
    /// "If this would enter, [effect] instead" (CR 614.1a, CR 614.12).
    EnterInstead(Eff),
    /// "If [player] would draw a card, [effect] instead" (CR 614.11).
    Draw {
        by: Rel,
        except_first_in_draw_step: bool,
        condition: Option<Cond>,
        instead: Eff,
    },
}

impl Replacement {
    /// What happens instead, if the replacement runs an effect.
    pub(crate) fn effect(&self) -> Option<&Eff> {
        match self {
            Replacement::EnterInstead(e) | Replacement::Draw { instead: e, .. } => Some(e),
            Replacement::EntersTapped(_) | Replacement::EntersWithCounters { .. } => None,
        }
    }
}

impl FaceDef {
    /// The static abilities that change the rules (CR 604.1), in printed
    /// order.
    pub(crate) fn statics(&self) -> &[StaticDef] {
        &self.statics
    }

    /// The replacement effects (CR 614.1), in printed order.
    pub(crate) fn replacements(&self) -> &[ReplacementDef] {
        &self.replacements
    }

    /// The static abilities that change characteristics (CR 613), in printed
    /// order.
    pub(crate) fn layers(&self) -> &[LayerStaticDef] {
        &self.layers
    }

    /// What an Aura of this face can enchant (CR 702.5a).
    pub(crate) fn enchant(&self) -> Option<&TargetKind> {
        self.enchant.as_ref()
    }

    /// The printed power, for parity's summary (plan E4d, decided 18).
    pub fn power(&self) -> Option<i32> {
        self.power
    }

    /// The name under which the cards a search finds are linked (decided 7).
    pub(crate) fn search_exile(&self) -> Option<u8> {
        self.search_exile
    }

    /// The abilities a copy effect of this face grants (CR 707.9a).
    pub(crate) fn granted(&self) -> &[TriggeredDef] {
        &self.granted
    }

    /// Every effect of every ability of the face, mana abilities,
    /// replacements, granted abilities and actions from an opening hand
    /// included.
    pub(crate) fn effects(&self) -> impl Iterator<Item = &Eff> {
        self.spell
            .iter()
            .map(|s| &s.effect)
            .chain(self.activated.iter().map(|a| &a.effect))
            .chain(self.mana_abilities.iter().map(|m| &m.effect))
            .chain(self.triggered.iter().map(|t| &t.effect))
            .chain(self.replacements.iter().filter_map(|r| r.kind.effect()))
            .chain(self.granted.iter().map(|t| &t.effect))
            .chain(self.opening_hand.iter().map(|o| &o.effect))
    }

    pub fn name(&self) -> NameId {
        self.name
    }

    pub fn is_land(&self) -> bool {
        self.has_type(CardType::Land)
    }

    pub fn mana_abilities(&self) -> &[ManaAbilityDef] {
        &self.mana_abilities
    }

    pub(crate) fn has_type(&self, t: CardType) -> bool {
        self.types & type_bit(t) != 0
    }
}

pub(crate) const fn type_bit(t: CardType) -> u16 {
    let mut i = 0;
    while i < CardType::ALL.len() {
        if CardType::ALL[i] as u8 == t as u8 {
            return 1 << i;
        }
        i += 1;
    }
    1
}

pub(crate) fn supertype_bit(t: Supertype) -> u8 {
    let i = Supertype::ALL.iter().position(|x| *x == t).unwrap_or(0);
    1 << i
}

/// The keyword abilities the engine runs (CR 702); protection is not a bit
/// but a list of filters on the face (CR 702.16a). Plan E4 adds the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Keywords(u32);

impl Keywords {
    /// No keyword.
    pub(crate) const NONE: Keywords = Keywords(0);
    /// CR 702.3
    pub(crate) const DEFENDER: Keywords = Keywords(1);
    /// CR 702.61a
    pub(crate) const SPLIT_SECOND: Keywords = Keywords(1 << 1);
    /// CR 702.2
    pub(crate) const DEATHTOUCH: Keywords = Keywords(1 << 2);
    /// CR 702.4
    pub(crate) const DOUBLE_STRIKE: Keywords = Keywords(1 << 3);
    /// CR 702.7
    pub(crate) const FIRST_STRIKE: Keywords = Keywords(1 << 4);
    /// CR 702.8
    pub(crate) const FLASH: Keywords = Keywords(1 << 5);
    /// CR 702.9
    pub(crate) const FLYING: Keywords = Keywords(1 << 6);
    /// CR 702.10
    pub(crate) const HASTE: Keywords = Keywords(1 << 7);
    /// CR 702.11
    pub(crate) const HEXPROOF: Keywords = Keywords(1 << 8);
    /// CR 702.12
    pub(crate) const INDESTRUCTIBLE: Keywords = Keywords(1 << 9);
    /// CR 702.15
    pub(crate) const LIFELINK: Keywords = Keywords(1 << 10);
    /// CR 702.111
    pub(crate) const MENACE: Keywords = Keywords(1 << 11);
    /// CR 702.17
    pub(crate) const REACH: Keywords = Keywords(1 << 12);
    /// CR 702.18
    pub(crate) const SHROUD: Keywords = Keywords(1 << 13);
    /// CR 702.19
    pub(crate) const TRAMPLE: Keywords = Keywords(1 << 14);
    /// CR 702.20
    pub(crate) const VIGILANCE: Keywords = Keywords(1 << 15);

    pub(crate) fn has(self, k: Keywords) -> bool {
        self.0 & k.0 == k.0
    }

    pub(crate) fn with(self, k: Keywords) -> Keywords {
        Keywords(self.0 | k.0)
    }
}

/// The spell ability of an instant or sorcery (CR 113.3a), compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpellDef {
    /// The printed ability it is: `AbilitySlot::Printed(i)`.
    pub(crate) slot: AbilitySlot,
    /// The target slots, in order (CR 601.2c).
    pub(crate) targets: SmallVec<[TargetSpec; 1]>,
    pub(crate) effect: Eff,
    /// Per mode, the target slots it uses; empty unless the effect is Modal.
    pub(crate) mode_masks: SmallVec<[u32; 3]>,
    /// The alternative costs, in printed order (CR 118.9); `Alternative(i)`
    /// names the i-th.
    pub(crate) alternatives: Vec<AltCostDef>,
    /// The additional costs, paid whatever cost is chosen (CR 118.8).
    pub(crate) additional: CostShape,
    /// The first kicker cost (CR 702.33a); a later kicker is ignored, as in
    /// the old engine.
    pub(crate) kicker: Option<CostShape>,
}

/// An activated ability that uses the stack (CR 602.2), compiled: its cost,
/// its targets and effect, and the limits on activating it (J10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedDef {
    /// The printed ability it is: `AbilitySlot::Printed(i)`, `i` the ability's
    /// index on the face (keywords and static abilities count).
    pub slot: AbilitySlot,
    /// The activation cost (CR 602.2b).
    pub(crate) cost: CostShape,
    /// The target slots, in order (CR 601.2c via CR 602.2b).
    pub(crate) targets: Vec<TargetSpec>,
    pub(crate) effect: Eff,
    /// Per mode, the target slots it uses; empty unless the effect is Modal.
    pub(crate) mode_masks: Vec<u32>,
    /// "Activate only as a sorcery" (CR 602.5d).
    pub(crate) sorcery: bool,
    /// "Activate only once each turn" (CR 602.5b).
    pub(crate) once_per_turn: bool,
    /// "Activate only if [condition]" (CR 602.1b).
    pub(crate) condition: Option<Cond>,
    /// Where it works from (CR 113.6b, 113.6m; decided 3 of plan E4g).
    pub(crate) zone: AbilityZone,
    /// "This ability costs {1} less to activate for each [quantity]"
    /// (CR 602.2b, CR 601.2f; decided 4 of plan E4g): `Game::ability_shape`
    /// takes it from the cost's generic mana.
    pub(crate) reduction: Option<Qty>,
}

/// An alternative cost (CR 118.9): a cost that may be paid rather than the
/// mana cost, when its condition holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AltCostDef {
    pub(crate) cost: CostShape,
    pub(crate) condition: Option<Cond>,
}

/// A triggered ability (CR 603.1), compiled: what it triggers on, its
/// intervening "if" (CR 603.4), its targets and its effect (decided 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggeredDef {
    /// `Printed(i)` for the face's i-th ability, `Keyword(n)` for one a
    /// keyword makes (L1).
    pub(crate) slot: AbilitySlot,
    pub(crate) when: TriggerWhen,
    /// CR 603.4: checked as it triggers and again as it resolves.
    pub(crate) cond: Option<Cond>,
    /// The target slots, in order (CR 603.3d, CR 601.2c).
    pub(crate) targets: Vec<TargetSpec>,
    pub(crate) effect: Eff,
    /// Per mode, the target slots it uses; empty unless the effect is Modal
    /// (CR 700.2b; decided 10 of plan E4h).
    pub(crate) mode_masks: Vec<u32>,
    /// "It still resolves if its target becomes illegal" (an exception to
    /// CR 608.2b).
    pub(crate) resolves_anyway: bool,
}

/// What a triggered ability triggers on (CR 603.2): the kinds the E4b cards
/// use, read as the old engine reads them (decided 4, L2). A player relation
/// is to the ability's controller.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TriggerWhen {
    /// An object matching the filter enters the battlefield (CR 603.6a).
    Enters(Filter),
    /// An object matching the filter dies (CR 700.4); it looks back in time
    /// (CR 603.10a), so the filter holds only what a departed object still
    /// has (decided 6).
    Dies(Filter),
    /// A player casts a spell matching `spell` (CR 601.2i).
    /// With `first_each_turn`, only the caster's first such spell each turn.
    Cast {
        by: Rel,
        spell: Filter,
        first_each_turn: bool,
    },
    /// A player draws a card (CR 121.1), maybe not the first one of their
    /// draw step (CR 504.1). With `second_each_turn`, only the second card
    /// that player draws this turn: each card is its own draw (CR 121.2),
    /// so drawing several triggers it once (decided 13 of plan E4h, S11).
    Draws {
        by: Rel,
        except_first_in_draw_step: bool,
        second_each_turn: bool,
    },
    /// A player gains life (CR 119.9).
    GainsLife(Rel),
    /// A player loses life (CR 119.3).
    LosesLife(Rel),
    /// A player taps an object matching `what` for mana (CR 605.1b).
    TapsForMana { by: Rel, what: Filter },
    /// A step of a player's turn begins (CR 603.2b).
    BeginningOf { step: StepName, whose: Rel },
    /// An object matching `what` becomes the target of a spell or ability a
    /// player controls (CR 702.21a).
    BecomesTarget { by: Rel, what: Filter },
    /// A permanent matching the filter becomes tapped (CR 603.2e): only
    /// "this" (decided 9 of plan E4g, S9). Entering tapped is no becoming
    /// tapped (CR 110.5b).
    BecomesTapped(Filter),
    /// A creature matching the filter is declared as an attacker, once for
    /// each (CR 508.3a, CR 603.2c; decided 3 of plan E4h, S1): one put onto
    /// the battlefield attacking never attacked (CR 508.4). Judged on the
    /// attacker as it is, whoever controls it; "this" alone, as the old
    /// engine reads it. A filter reading "attacking" is refused, and so is
    /// an intervening "if this is tapped" (plan E4): the old engine judges
    /// the trigger in the middle of the declaration (CR 508.1k, CR 508.1m).
    Attacks(Filter),
    /// A source matching the filter deals combat damage to a player, once
    /// for each such damage event (CR 510.3a, CR 603.2c: in the first-strike
    /// damage step and in the regular one each). "This" alone (decided 6 of
    /// plan E4h, S4).
    DealsCombatDamageToPlayer(Filter),
}

impl TriggerWhen {
    /// The kind's bit (decided 5).
    pub(crate) fn kind(&self) -> TriggerKinds {
        match self {
            TriggerWhen::Enters(_) => TriggerKinds::ENTERS,
            TriggerWhen::Dies(_) => TriggerKinds::DIES,
            TriggerWhen::Cast { .. } => TriggerKinds::CAST,
            TriggerWhen::Draws { .. } => TriggerKinds::DRAWS,
            TriggerWhen::GainsLife(_) => TriggerKinds::GAINS_LIFE,
            TriggerWhen::LosesLife(_) => TriggerKinds::LOSES_LIFE,
            TriggerWhen::TapsForMana { .. } => TriggerKinds::TAPS_FOR_MANA,
            TriggerWhen::BeginningOf { .. } => TriggerKinds::BEGINNING_OF,
            TriggerWhen::BecomesTarget { .. } => TriggerKinds::BECOMES_TARGET,
            TriggerWhen::BecomesTapped(_) => TriggerKinds::BECOMES_TAPPED,
            TriggerWhen::Attacks(_) => TriggerKinds::ATTACKS,
            TriggerWhen::DealsCombatDamageToPlayer(_) => TriggerKinds::COMBAT_DAMAGE_TO_PLAYER,
        }
    }
}

/// The step a "beginning of" trigger names (CR 603.2b). `Main` is either
/// main phase, as in the old engine's `step_is`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum StepName {
    Upkeep,
    Draw,
    PrecombatMain,
    PostcombatMain,
    Main,
    BeginningOfCombat,
    End,
}

/// One bit per [`TriggerWhen`] kind: the kinds of trigger a definition, or
/// a game's cards, have (decided 5). An event of a kind no card of the game
/// has triggers nothing, so detection skips it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct TriggerKinds(u16);

impl TriggerKinds {
    pub(crate) const ENTERS: TriggerKinds = TriggerKinds(1);
    pub(crate) const DIES: TriggerKinds = TriggerKinds(1 << 1);
    pub(crate) const CAST: TriggerKinds = TriggerKinds(1 << 2);
    pub(crate) const DRAWS: TriggerKinds = TriggerKinds(1 << 3);
    pub(crate) const GAINS_LIFE: TriggerKinds = TriggerKinds(1 << 4);
    pub(crate) const LOSES_LIFE: TriggerKinds = TriggerKinds(1 << 5);
    pub(crate) const TAPS_FOR_MANA: TriggerKinds = TriggerKinds(1 << 6);
    pub(crate) const BEGINNING_OF: TriggerKinds = TriggerKinds(1 << 7);
    pub(crate) const BECOMES_TARGET: TriggerKinds = TriggerKinds(1 << 8);
    pub(crate) const BECOMES_TAPPED: TriggerKinds = TriggerKinds(1 << 9);
    pub(crate) const ATTACKS: TriggerKinds = TriggerKinds(1 << 10);
    pub(crate) const COMBAT_DAMAGE_TO_PLAYER: TriggerKinds = TriggerKinds(1 << 11);

    /// Whether every kind of `k` is here.
    pub(crate) fn has(self, k: TriggerKinds) -> bool {
        self.0 & k.0 == k.0
    }

    pub(crate) fn with(self, k: TriggerKinds) -> TriggerKinds {
        TriggerKinds(self.0 | k.0)
    }
}

/// One bit per kind of static ability or replacement effect a game's cards
/// can hold (decided 5): the rule-changing ones a game reads from the
/// battlefield or the library's draws. A game whose cards hold none of a kind
/// skips the check for it. What only the entering card's own definition
/// says (it enters tapped, with counters, or "instead", and "can't be
/// countered") has no bit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct StaticKinds(u16);

impl StaticKinds {
    /// "Creatures [of a kind] enter tapped" (CR 614.1d): a permanent's
    /// replacement of other objects entering.
    pub(crate) const ENTERS_TAPPED_OTHER: StaticKinds = StaticKinds(1);
    /// "If [player] would draw a card" (CR 614.11).
    pub(crate) const DRAW: StaticKinds = StaticKinds(1 << 1);
    /// "Skip your draw step" (CR 614.10).
    pub(crate) const SKIP_DRAW: StaticKinds = StaticKinds(1 << 2);
    /// "Doesn't untap during your untap step" (CR 502.3).
    pub(crate) const DOESNT_UNTAP: StaticKinds = StaticKinds(1 << 3);
    /// "Creatures entering don't cause abilities to trigger" (CR 604.1).
    pub(crate) const NO_ENTER_TRIGGERS: StaticKinds = StaticKinds(1 << 4);
    /// "[Player] can't cast spells" (CR 101.2).
    pub(crate) const CANT_CAST: StaticKinds = StaticKinds(1 << 5);
    /// "[Player] can't activate abilities" (CR 101.2).
    pub(crate) const CANT_ACTIVATE: StaticKinds = StaticKinds(1 << 6);
    /// A static ability that changes characteristics (CR 613, plan E4d): the
    /// battlefield's characteristics need the layers.
    pub(crate) const LAYERS: StaticKinds = StaticKinds(1 << 7);
    /// "You have [a player rule]" (CR 604.1; plan E4e).
    pub(crate) const PLAYER_RULES: StaticKinds = StaticKinds(1 << 8);
    /// "You control [a player] while they're searching" (CR 723.2).
    pub(crate) const SEARCH_CONTROL: StaticKinds = StaticKinds(1 << 9);
    /// "You may play cards exiled with this" (CR 607.2a).
    pub(crate) const PLAY_EXILED: StaticKinds = StaticKinds(1 << 10);

    /// Whether every kind of `k` is here.
    pub(crate) fn has(self, k: StaticKinds) -> bool {
        self.0 & k.0 == k.0
    }

    pub(crate) fn with(self, k: StaticKinds) -> StaticKinds {
        StaticKinds(self.0 | k.0)
    }
}

impl StaticDef {
    /// The kind's bit, if the kind has one.
    fn kind(&self) -> StaticKinds {
        match self.rule {
            RuleStatic::CantBeCountered => StaticKinds::default(),
            RuleStatic::SkipDraw { .. } => StaticKinds::SKIP_DRAW,
            RuleStatic::DoesntUntap(_) => StaticKinds::DOESNT_UNTAP,
            RuleStatic::CreaturesEnteringDontTrigger => StaticKinds::NO_ENTER_TRIGGERS,
            RuleStatic::CantCast { .. } => StaticKinds::CANT_CAST,
            RuleStatic::CantActivate { .. } => StaticKinds::CANT_ACTIVATE,
            RuleStatic::Player { .. } => StaticKinds::PLAYER_RULES,
            RuleStatic::ControlSearches => StaticKinds::SEARCH_CONTROL,
            RuleStatic::PlayExiled { .. } => StaticKinds::PLAY_EXILED,
        }
    }
}

impl ReplacementDef {
    /// The kind's bit, if the kind has one: a replacement of other objects
    /// entering (a permanent's, read from the battlefield) or of a draw.
    fn kind(&self) -> StaticKinds {
        match &self.kind {
            Replacement::EntersTapped(EnterFilter::Other(_)) => StaticKinds::ENTERS_TAPPED_OTHER,
            Replacement::Draw { .. } => StaticKinds::DRAW,
            Replacement::EntersTapped(EnterFilter::This)
            | Replacement::EntersWithCounters { .. }
            | Replacement::EnterInstead(_) => StaticKinds::default(),
        }
    }
}

/// CR 205.3i: the land types (the old engine's list). Their names are
/// compared only as a pool is built, to find their subtype ids.
pub(crate) const LAND_TYPES: [&str; 17] = [
    "Cave",
    "Desert",
    "Forest",
    "Gate",
    "Island",
    "Lair",
    "Locus",
    "Mine",
    "Mountain",
    "Plains",
    "Planet",
    "Power-Plant",
    "Sphere",
    "Swamp",
    "Tower",
    "Town",
    "Urza's",
];

/// A compiled card: its layout and faces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDef {
    pub(crate) layout: Layout,
    pub(crate) faces: Vec<FaceDef>,
    /// A token's definition (CR 111.1), made from the card that creates it
    /// (decided 7).
    pub(crate) token: bool,
    /// The token definitions this card can create (decided 7), sorted.
    pub(crate) creates: Vec<DefId>,
    /// [`CardDef::color_identity`], computed at lowering.
    pub(crate) color_identity: Colors,
}

impl CardDef {
    /// CR 903.4: the input's color identity with the faces' colors (which
    /// hold a color indicator) and the colors of their mana costs.
    pub fn color_identity(&self) -> Colors {
        self.color_identity
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn faces(&self) -> &[FaceDef] {
        &self.faces
    }

    pub fn front(&self) -> &FaceDef {
        &self.faces[0]
    }

    /// Whether this is a token's definition (CR 111.1).
    pub fn is_token(&self) -> bool {
        self.token
    }

    /// The token definitions this card can create (decided 7).
    pub fn creates(&self) -> &[DefId] {
        &self.creates
    }

    /// Whether a face has an activated ability, mana ability or not, that
    /// works from a hand (CR 113.6b, 113.6m; the old engine's
    /// `has_hand_abilities`): only then are a card's abilities looked at in
    /// its owner's hand.
    pub(crate) fn has_hand_abilities(&self) -> bool {
        self.faces.iter().any(|f| {
            f.mana_abilities.iter().any(|m| m.zone == AbilityZone::Hand)
                || f.activated.iter().any(|a| a.zone == AbilityZone::Hand)
        })
    }

    /// The kinds of trigger its faces have, the ones keywords make and copy
    /// effects grant included (decided 5).
    pub(crate) fn trigger_kinds(&self) -> TriggerKinds {
        self.faces
            .iter()
            .flat_map(|f| f.triggered.iter().chain(f.granted()))
            .fold(TriggerKinds::default(), |k, t| k.with(t.when.kind()))
    }

    /// The kinds of static ability and replacement effect its faces have
    /// (decided 5).
    pub(crate) fn static_kinds(&self) -> StaticKinds {
        self.faces.iter().fold(StaticKinds::default(), |k, f| {
            let k = f.statics.iter().fold(k, |k, s| k.with(s.kind()));
            let k = f.replacements.iter().fold(k, |k, r| k.with(r.kind()));
            if f.layers.is_empty() {
                k
            } else {
                k.with(StaticKinds::LAYERS)
            }
        })
    }

    /// The kinds of trigger of the delayed triggered abilities its effects
    /// can make (decided 5, 12).
    pub(crate) fn delayed_trigger_kinds(&self) -> TriggerKinds {
        self.faces
            .iter()
            .flat_map(FaceDef::effects)
            .fold(TriggerKinds::default(), |k, e| k.with(e.delayed_kinds()))
    }
}

/// The definitions in play in one game: the decks' cards (sorted, no
/// duplicates), each seat's deck size, the order of their names and the
/// kinds of trigger they have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameCards {
    defs: BTreeSet<DefId>,
    deck_sizes: Vec<usize>,
    /// Every name of a face of `defs`, with its place among them in the
    /// order of the names as strings; sorted by `NameId` (design 5.3: no
    /// string is compared while the game runs).
    name_ranks: Vec<(NameId, u32)>,
    /// The kinds of trigger of `defs` together, with those of the delayed
    /// triggers their effects make (decided 5, 12).
    trigger_kinds: TriggerKinds,
    /// Whether this turn's spells are recorded ([`records_casts_of`]).
    records_casts: bool,
    /// The kinds of static ability and replacement effect of `defs` together
    /// (decided 5).
    static_kinds: StaticKinds,
}

/// The kinds of static ability and replacement effect of `defs` together
/// (decided 5).
fn static_kinds_of(pool: &CardPool, defs: &BTreeSet<DefId>) -> StaticKinds {
    defs.iter()
        .filter_map(|d| pool.find(*d))
        .fold(StaticKinds::default(), |k, d| k.with(d.static_kinds()))
}

/// The kinds of trigger of `defs` together, delayed ones included (decided
/// 5, 12).
fn kinds_of(pool: &CardPool, defs: &BTreeSet<DefId>) -> TriggerKinds {
    defs.iter()
        .filter_map(|d| pool.find(*d))
        .fold(TriggerKinds::default(), |k, d| {
            k.with(d.trigger_kinds()).with(d.delayed_trigger_kinds())
        })
}

/// Whether a definition of `defs` has a triggered ability of its own, the
/// ones its keywords make and copy effects grant included, delayed ones not
/// (decided 9). Only then are the turn's spells recorded, and the loop key
/// hashes them, so recording more could change when a shortcut is offered.
/// The old engine's `tracks_spells` (`card.rs`) is wider in two ways: it is
/// judged over the whole card pool, where `defs` are only the game's cards,
/// and besides a triggered ability it counts the conditions that count the
/// turn's spells, which `lower` still refuses. So in a game whose decks
/// hold no such card, beside a pool that does, the old engine records spells
/// and mettle-core doesn't (Q55).
fn records_casts_of(pool: &CardPool, defs: &BTreeSet<DefId>) -> bool {
    defs.iter()
        .filter_map(|d| pool.find(*d))
        .any(|d| d.trigger_kinds() != TriggerKinds::default())
}

/// The names of the faces of `defs` with their places in string order,
/// sorted by `NameId`.
fn rank_names(pool: &CardPool, defs: &BTreeSet<DefId>) -> Vec<(NameId, u32)> {
    let mut names: Vec<NameId> = defs
        .iter()
        .filter_map(|d| pool.find(*d))
        .flat_map(|d| d.faces().iter().map(FaceDef::name))
        .collect();
    // One string per NameId (the pool interns them), so equal names are
    // equal ids and sit side by side.
    names.sort_unstable_by(|a, b| pool.name(*a).cmp(pool.name(*b)));
    names.dedup();
    let mut ranks: Vec<(NameId, u32)> = names
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name, u32::try_from(i).unwrap_or(u32::MAX)))
        .collect();
    ranks.sort_unstable();
    ranks
}

impl GameCards {
    /// The decks' cards and the tokens they can create (design 5.3, decided
    /// 7); a token makes no token, so one step closes the set. A DefId the
    /// pool lacks makes nothing (setup refuses such a deck).
    #[cfg(test)]
    pub(crate) fn from_decks(pool: &CardPool, decks: &[Vec<DefId>]) -> GameCards {
        GameCards::with_commanders(pool, decks, &[])
    }

    /// [`Self::from_decks`] with each seat's commanders, which are cards of
    /// the game too; the deck sizes don't count them (CR 903.6).
    pub(crate) fn with_commanders(
        pool: &CardPool,
        decks: &[Vec<DefId>],
        commanders: &[Vec<DefId>],
    ) -> GameCards {
        let mut defs: BTreeSet<DefId> = decks.iter().chain(commanders).flatten().copied().collect();
        let made: Vec<DefId> = defs
            .iter()
            .filter_map(|d| pool.find(*d))
            .flat_map(|d| d.creates().iter().copied())
            .collect();
        defs.extend(made);
        GameCards {
            name_ranks: rank_names(pool, &defs),
            trigger_kinds: kinds_of(pool, &defs),
            records_casts: records_casts_of(pool, &defs),
            static_kinds: static_kinds_of(pool, &defs),
            defs,
            deck_sizes: decks.iter().map(Vec::len).collect(),
        }
    }

    pub(crate) fn contains(&self, def: DefId) -> bool {
        self.defs.contains(&def)
    }

    /// The kinds of trigger the game's cards have, tokens and the delayed
    /// triggers their effects make included (decided 5, 12): an event of
    /// another kind triggers nothing.
    pub(crate) fn trigger_kinds(&self) -> TriggerKinds {
        self.trigger_kinds
    }

    /// Whether the game keeps this turn's spells ([`records_casts_of`]).
    pub(crate) fn records_casts(&self) -> bool {
        self.records_casts
    }

    /// The kinds of static ability and replacement effect the game's cards
    /// have, tokens included (decided 5): a game with none of a kind skips
    /// the check for it.
    pub(crate) fn static_kinds(&self) -> StaticKinds {
        self.static_kinds
    }

    /// The place of `name` among the names of the game's definitions in
    /// the order of the strings, so ranks compare as the names do. Every
    /// object's card is in the game (invariant (2)), so every name an
    /// object has is ranked; any other name is `u32::MAX`.
    pub(crate) fn name_rank(&self, name: NameId) -> u32 {
        let found = self.name_ranks.binary_search_by_key(&name, |(n, _)| *n);
        debug_assert!(found.is_ok(), "{name:?} is no name of the game's cards");
        found.map_or(u32::MAX, |i| self.name_ranks[i].1)
    }

    pub(crate) fn deck_size(&self, seat: PlayerId) -> usize {
        self.deck_sizes
            .get(usize::from(seat.0))
            .copied()
            .unwrap_or(0)
    }

    /// Test only: the tokens a card put into a game by `testing::put` can
    /// create.
    #[cfg(test)]
    pub(crate) fn add_creates(&mut self, pool: &CardPool, tokens: &[DefId]) {
        self.defs.extend(tokens.iter().copied());
        self.name_ranks = rank_names(pool, &self.defs);
        self.trigger_kinds = kinds_of(pool, &self.defs);
        self.records_casts = records_casts_of(pool, &self.defs);
        self.static_kinds = static_kinds_of(pool, &self.defs);
    }

    /// Test only: one more `def` in `seat`'s deck, for an object a test
    /// creates in the middle of a game (`testing::put`).
    #[cfg(test)]
    pub(crate) fn add(&mut self, pool: &CardPool, def: DefId, seat: PlayerId) {
        self.defs.insert(def);
        if let Some(n) = self.deck_sizes.get_mut(usize::from(seat.0)) {
            *n += 1;
        }
        self.name_ranks = rank_names(pool, &self.defs);
        self.trigger_kinds = kinds_of(pool, &self.defs);
        self.records_casts = records_casts_of(pool, &self.defs);
        self.static_kinds = static_kinds_of(pool, &self.defs);
    }
}

#[cfg(test)]
mod tests {
    use mettle_types::{CardType, Color, Colors};
    use smallvec::SmallVec;

    use super::effect::Eff;
    use super::{
        AbilitySlot, CardPool, EngineAbility, FaceDef, Keywords, ManaType, TriggerKinds, type_bit,
    };
    use crate::cost::CostPart;
    use crate::game::Game;
    use crate::ids::{DefId, NameId, PlayerId};
    use crate::testing::{
        PLAINS, card, def_a, def_e4b, def_e4d, e4a, e4b, e4c, e4d, e4d_with, setup, synthetic,
    };

    #[test] // CR 903.4, decided 9 of plan E4f
    fn color_identity_joins_the_input_the_colors_and_the_cost() {
        let red = synthetic("Test Partner Red");
        assert_eq!(red.color_identity, Colors::COLORLESS);
        let mut mixed = card(
            "Test Mixed",
            "{1}{G}",
            "Creature — Test",
            Some((1, 1)),
            vec![],
        );
        mixed.color_identity = Colors::single(Color::Blue);
        mixed.faces[0].colors = Colors::COLORLESS;
        // A color indicator: the face's color alone, matched by no mana
        // cost and no identity of the input.
        let mut marked = card(
            "Test Marked",
            "{1}",
            "Creature — Test",
            Some((1, 1)),
            vec![],
        );
        marked.faces[0].colors = Colors::single(Color::White);
        let pool = CardPool::from_inputs(&[red, mixed, marked]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            pool.get(DefId(0)).color_identity(),
            Colors::single(Color::Red)
        );
        assert_eq!(
            pool.get(DefId(1)).color_identity(),
            Colors::single(Color::Blue).union(Colors::single(Color::Green))
        );
        assert_eq!(
            pool.get(DefId(2)).color_identity(),
            Colors::single(Color::White)
        );
    }

    #[test] // decided 5
    fn game_cards_know_their_trigger_kinds() {
        let pool = e4b();
        let (herald, bond) = (def_e4b("Test Herald"), def_e4b("Test Bond"));
        assert_eq!(pool.get(herald).trigger_kinds(), TriggerKinds::ENTERS);
        assert_eq!(pool.get(bond).trigger_kinds(), TriggerKinds::GAINS_LIFE);
        assert_eq!(
            pool.get(def_e4b("Test Bear")).trigger_kinds(),
            TriggerKinds::default()
        );
        let deck = vec![herald, bond, PLAINS, PLAINS];
        let g = Game::setup(e4b(), &setup(vec![deck.clone(), deck], Some(PlayerId(0))))
            .unwrap_or_else(|e| panic!("{e}"));
        let kinds = g.runtime().cards().trigger_kinds();
        assert_eq!(kinds, TriggerKinds::ENTERS.with(TriggerKinds::GAINS_LIFE));
        assert!(kinds.has(TriggerKinds::ENTERS) && !kinds.has(TriggerKinds::DIES));
        // No E4a card has a triggered ability, its tokens included.
        let all: Vec<DefId> = e4a().nameable().collect();
        assert!(all.contains(&def_a("Test Treasure Maker")));
        let g = Game::setup(e4a(), &setup(vec![all; 2], Some(PlayerId(0))))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(g.runtime().cards().trigger_kinds(), TriggerKinds::default());
    }

    #[test] // design 5.3
    fn name_rank_orders_like_the_names() {
        let pool = e4a();
        let deck: Vec<DefId> = pool.nameable().collect();
        let g = Game::setup(e4a(), &setup(vec![deck; 2], Some(PlayerId(0))))
            .unwrap_or_else(|e| panic!("{e}"));
        let cards = g.runtime().cards();
        // Every name of the game's definitions, the tokens' too.
        let mut names: Vec<NameId> = (0..pool.len())
            .map(|i| DefId(u32::try_from(i).unwrap_or_else(|e| panic!("{e}"))))
            .filter(|d| cards.contains(*d))
            .flat_map(|d| pool.get(d).faces().iter().map(FaceDef::name))
            .collect();
        names.sort_unstable();
        names.dedup();
        assert!(names.iter().any(|n| pool.name(*n) == "Treasure"));
        let mut by_string = names.clone();
        by_string.sort_by(|a, b| pool.name(*a).cmp(pool.name(*b)));
        // The ids alone are in another order, so the ranks are not the ids.
        assert_ne!(names, by_string);
        let mut by_rank = names.clone();
        by_rank.sort_by_key(|n| cards.name_rank(*n));
        assert_eq!(by_rank, by_string);
        // One rank per name, from 0 on.
        let mut ranks: Vec<u32> = names.iter().map(|n| cards.name_rank(*n)).collect();
        ranks.sort_unstable();
        let count = u32::try_from(names.len()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ranks, (0..count).collect::<Vec<_>>());
    }
    #[test] // decided 2, decided 7, N14: the Copy token is the pool's, after the tokens
    fn the_copy_token_is_there_only_with_a_token_copy() {
        let pool = e4d();
        // 131 inputs, Treasure, Clue, Beast Token, Zombie Army Token (131 to
        // 134), then the Copy token.
        assert_eq!(pool.len(), 136);
        assert_eq!(pool.card_name(DefId(134)), "Zombie Army Token");
        let copy = pool
            .copy_token()
            .unwrap_or_else(|| panic!("a card makes token copies"));
        assert_eq!(copy, DefId(135));
        assert_eq!(pool.by_name("Copy token"), Some(copy));
        let def = pool.get(copy);
        let face = def.front();
        assert!(def.is_token());
        assert!(face.has_type(CardType::Creature));
        assert_eq!(face.types, type_bit(CardType::Creature));
        assert_eq!((face.power, face.toughness), (Some(0), Some(0)));
        assert!(face.subtypes.is_empty() && face.mana_cost.is_none());
        assert_eq!(face.colors, Colors::COLORLESS);
        assert!(
            face.activated.is_empty()
                && face.triggered.is_empty()
                && face.mana_abilities.is_empty()
                && face.statics.is_empty()
                && face.replacements.is_empty()
                && face.layers().is_empty()
                && face.keywords == Keywords::default()
        );
        // CR 111.2: the card that makes copies can create the token, so it is
        // in a game with the card; a token is no card name (CR 201.4).
        assert_eq!(pool.get(def_e4d("Test Reflection")).creates(), [copy]);
        assert!(pool.get(def_e4d("Test Usurper")).creates().is_empty());
        assert!(!pool.nameable().any(|d| d == copy));
        // A pool whose cards make no token copy has none.
        assert_eq!(e4c().copy_token(), None);
        assert_eq!(e4c().by_name("Copy token"), None);
        // The tokens' order doesn't move it: made last, whatever else makes
        // tokens (a card of the extra YAML that amasses is a later input).
        let more = e4d_with(
            "- name: Test Mustering\n  cost: \"{1}{B}\"\n  types: Sorcery\n  abilities:\n    - spell:\n        effect: { amass: { subtype: Orc, amount: 1 } }\n",
        );
        assert_eq!(more.card_name(DefId(132)), "Treasure");
        assert_eq!(more.copy_token(), Some(DefId(more.len() as u32 - 1)));
        assert_eq!(
            more.card_name(DefId(more.len() as u32 - 2)),
            "Orc Army Token"
        );
    }

    #[test] // CR 305.6, decided 7: the basic land types' mana abilities, one each
    fn one_intrinsic_mana_ability_per_basic_land_type() {
        let pool = e4d();
        for (t, bag) in [
            (ManaType::White, [1, 0, 0, 0, 0, 0]),
            (ManaType::Blue, [0, 1, 0, 0, 0, 0]),
            (ManaType::Black, [0, 0, 1, 0, 0, 0]),
            (ManaType::Red, [0, 0, 0, 1, 0, 0]),
            (ManaType::Green, [0, 0, 0, 0, 1, 0]),
        ] {
            let ability = pool.intrinsic(t);
            assert_eq!(
                ability.slot,
                AbilitySlot::Engine(EngineAbility::BasicLandMana(t))
            );
            assert_eq!(ability.bags.as_slice(), [bag], "{t:?}");
            assert!(ability.tap_only, "{t:?}");
            assert_eq!(ability.cost.parts.as_slice(), [CostPart::Tap], "{t:?}");
            assert!(ability.cost.mana.is_empty(), "{t:?}");
            assert_eq!(
                ability.effect,
                Eff::AddMana {
                    to: None,
                    bags: SmallVec::from_slice(&[bag])
                },
                "{t:?}"
            );
        }
    }

    #[test] // CR 305.6: the table is the shape a basic land bakes in
    fn the_intrinsic_ability_is_a_basic_lands_own() {
        let pool = e4d();
        let land = pool.get(PLAINS).front();
        assert_eq!(
            land.mana_abilities(),
            std::slice::from_ref(pool.intrinsic(ManaType::White))
        );
    }

    #[test] // CR 205.3i: the land types, found by name as the pool is built
    fn the_pool_knows_the_seventeen_land_types() {
        let pool = e4d();
        let id = |name: &str| pool.subtype_id(name).unwrap_or_else(|| panic!("{name}"));
        for land_type in ["Mountain", "Swamp", "Forest", "Plains", "Island"] {
            assert!(pool.is_land_type(id(land_type)), "{land_type}");
        }
        for other in ["Aura", "Bear", "Army"] {
            assert!(!pool.is_land_type(id(other)), "{other}");
        }
        // A subtype the pool never interned is no land type.
        assert!(!pool.is_land_type(u32::MAX));
        assert_eq!(super::LAND_TYPES.len(), 17);
    }
    #[test] // CR 613.1d, CR 613.1f, CR 613.4b, CR 613.4c: each change's layer
    fn a_layer_change_knows_its_layer() {
        use super::{BasePt, Layer, LayerChange};
        let land = LayerChange::LandType {
            subtype: 0,
            mana: None,
            replace: false,
        };
        let set = LayerChange::SetBasePt {
            power: BasePt::Fixed(1),
            toughness: BasePt::ManaValue,
        };
        let pump = LayerChange::Pump {
            power: 1,
            toughness: 1,
        };
        let layers = [
            land.layer(),
            LayerChange::AddTypes(0).layer(),
            LayerChange::LoseAllAbilities.layer(),
            set.layer(),
            pump.layer(),
        ];
        assert_eq!(
            layers,
            [
                Layer::Type,
                Layer::Type,
                Layer::Ability,
                Layer::SetPt,
                Layer::ModifyPt
            ]
        );
        // Applied in this order (CR 613.1).
        assert!(layers.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test] // decided 3, 7: each of plan E4e's kinds is a bit of its own
    fn plan_e4e_static_kinds_are_apart() {
        use super::StaticKinds;

        let new = [
            StaticKinds::PLAYER_RULES,
            StaticKinds::SEARCH_CONTROL,
            StaticKinds::PLAY_EXILED,
        ];
        let mut seen = [
            StaticKinds::ENTERS_TAPPED_OTHER,
            StaticKinds::DRAW,
            StaticKinds::SKIP_DRAW,
            StaticKinds::DOESNT_UNTAP,
            StaticKinds::NO_ENTER_TRIGGERS,
            StaticKinds::CANT_CAST,
            StaticKinds::CANT_ACTIVATE,
            StaticKinds::LAYERS,
        ]
        .into_iter()
        .fold(StaticKinds::default(), StaticKinds::with);
        for k in new {
            assert!(!seen.has(k), "{k:?}");
            seen = seen.with(k);
        }
    }
}
