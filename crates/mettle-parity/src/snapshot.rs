//! What the two engines are compared on, in the same plain form for both: the
//! pending decision, the state (hidden zones included), and how the game
//! ended. Objects are named by their cards' names and their places (zone and
//! position, [`ObjRef`]), never by their ids; so are the spells a decision is
//! about (plan E3a, decided 16).

use std::collections::BTreeMap;

use mettle_types::PlayerId;
use serde::Serialize;

/// A pending decision: its id (both engines number decisions from 0, one
/// per decision asked), its kind, who decides, the rule that asks, the option
/// labels in option order (F9), and its payload ([`DecisionDetail`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DecisionSnapshot {
    pub id: u64,
    pub tag: String,
    pub player: u8,
    pub decider: u8,
    pub cr: String,
    pub labels: Vec<String>,
    pub detail: DecisionDetail,
}

/// What a decision carries besides its labels, in one form for both engines:
/// its numbers, and the objects its options refer to by name and place, in
/// option order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DecisionDetail {
    Mulligan {
        mulligans_taken: u32,
    },
    BottomCard {
        remaining: u32,
        cards: Vec<ObjRef>,
    },
    Discard {
        remaining: u32,
        cards: Vec<ObjRef>,
    },
    Priority {
        actions: Vec<ActionSnapshot>,
    },
    /// The next mode of modal `spell` (CR 700.2a); `None` is "no more modes".
    ChooseMode {
        spell: ObjRef,
        modes: Vec<Option<u8>>,
    },
    /// A target for slot `slot` of `spell`, which is on the stack while it
    /// is cast (CR 601.2a, 601.2c).
    ChooseTarget {
        spell: ObjRef,
        slot: u8,
        targets: Vec<Option<TargetRef>>,
    },
    /// How to pay for `spell`: the one being cast (CR 601.2h), or the one
    /// resolving when its effect asks for a payment (CR 118.12a).
    PayMana {
        spell: ObjRef,
        plans: Vec<PlanSnapshot>,
    },
    /// One step of paying for `spell` by hand (CR 601.2g).
    ManaStep {
        spell: ObjRef,
        steps: Vec<StepSnapshot>,
    },
    /// A yes/no question while `source`'s effect resolves (CR 608.2d);
    /// `kind` is the variant's name: `May`, `IfDoes` or `PayUnless`.
    Optional {
        source: ObjRef,
        kind: String,
    },
    /// The next card for `purpose` (the variant's name: `Search`,
    /// `PutOnTop`, …) while `source`'s effect resolves; `None` stops. For
    /// `BeginOnBattlefield`, the next card of the opening hand to take an
    /// action with (CR 103.6), `None` (`Stop`) first and `source` the first
    /// of the cards, in the hand: both engines ask it so.
    ChooseCard {
        source: ObjRef,
        purpose: String,
        cards: Vec<Option<ObjRef>>,
    },
    /// The mana `source`'s effect adds (CR 106.4): one outcome per option,
    /// W U B R G C.
    ChooseMana {
        source: ObjRef,
        options: Vec<[u8; 6]>,
    },
    /// A card name while `source`'s effect resolves (CR 201.4): card names,
    /// then `None`, a card not in this game.
    ChooseName {
        source: ObjRef,
        names: Vec<Option<String>>,
    },
    /// How to cast `spell` (CR 601.2b): the cost of each option, by the
    /// variant's name (`Normal`, `Alternative(0)`, …).
    ChooseCost {
        spell: ObjRef,
        options: Vec<String>,
    },
    /// The number `source` is cast or activated for (CR 107.3a): option i is
    /// `min + i`, up to `max`.
    ChooseNumber {
        source: ObjRef,
        min: i64,
        max: i64,
    },
    /// How one hybrid or Phyrexian `symbol` of `spell`'s cost is paid
    /// (CR 601.2b, 107.4e, 107.4f): the options by the variant's name
    /// (`Mana(White)`, `TwoGeneric`, `TwoLife`).
    ChooseSymbolPay {
        spell: ObjRef,
        symbol: String,
        options: Vec<String>,
    },
    /// Whether `creature` attacks and whom (CR 508.1a): `None` (no attack),
    /// then the seats it may attack. No planeswalker (plan E4a, decided 13).
    DeclareAttacker {
        creature: ObjRef,
        targets: Vec<Option<u8>>,
    },
    /// Which player `creature`, put onto the battlefield attacking, attacks
    /// (CR 508.4): the seats in option order. No planeswalker (plan E4h,
    /// decided 1).
    ChooseAttacked {
        creature: ObjRef,
        players: Vec<u8>,
    },
    /// Whether `creature` blocks and which attacker (CR 509.1a), by place;
    /// `None` (no block) only when it is legal.
    DeclareBlocker {
        creature: ObjRef,
        attackers: Vec<Option<ObjRef>>,
    },
    /// Where the next point of `source`'s combat damage goes (CR 510.1c),
    /// `remaining` points left: blockers by place, or the attacked player.
    AssignDamage {
        source: ObjRef,
        remaining: u32,
        recipients: Vec<TargetRef>,
    },
    /// Whether the owner of `commander` puts it into the command zone
    /// instead: from `to`, where it is (CR 903.9a), or instead of moving to
    /// `to` (CR 903.9b).
    CommanderZone {
        commander: ObjRef,
        to: String,
    },
    /// The legendary permanent to keep among `candidates`, by place
    /// (CR 704.5j).
    LegendRule {
        candidates: Vec<ObjRef>,
    },
    /// The next of the player's triggered abilities to put on the stack
    /// (CR 603.3b), in the order they triggered: each by the name of the
    /// definition its ability belongs to (its source may be gone) and the
    /// ability's number, the old engine's index plus one (plan E4b, L1).
    OrderTriggers {
        triggers: Vec<(String, u16)>,
    },
    /// Whether to take a shortcut through a loop (CR 732.2a): option 0
    /// plays on, option `i` repeats it `counts[i - 1]` times.
    ProposeShortcut {
        counts: Vec<u64>,
    },
    /// Whether to accept a shortcut of `proposed` iterations (`None`: a
    /// mandatory loop that never ends, CR 732.4) or shorten it to a stop
    /// (CR 732.2b, 732.5).
    RespondShortcut {
        proposed: Option<u64>,
        stops: Vec<u64>,
    },
    /// Which of the replacement effects that would apply to a draw applies
    /// (CR 616.1, 614.11), in the old engine's order: each by its source,
    /// by name and place, and the number of its replacement ability, 1-based
    /// as in `OrderTriggers` (the old engine's index plus one, mettle-core's
    /// `AbilitySlot::number`; plan E4c, decided 19).
    ChooseReplacement {
        options: Vec<(ObjRef, u8)>,
    },
    /// Whether to change target `index` of the copy of a spell, `spell`,
    /// from `current` (option 0 keeps it) to one of `options` (CR 115.7d,
    /// 707.10c; plan E4d, decided 12).
    ChangeTarget {
        spell: ObjRef,
        index: u8,
        current: TargetRef,
        options: Vec<TargetRef>,
    },
    /// An old-engine kind mettle-core does not have (the tag says which).
    Other,
}

/// What both summaries show in place of the name of a card exiled face down
/// (CR 406.3), which nobody may look at (plan E4c, decided 14).
pub const FACE_DOWN: &str = "(face down)";

/// An object by name and place: its zone and its index in that zone's order,
/// a library counted from the top (0 is the top card); `gone` and 0 when it
/// no longer exists. Two same-named cards differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObjRef {
    pub name: String,
    pub zone: String,
    pub index: usize,
}

/// A target: a seat, or an object by name and place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TargetRef {
    Player(u8),
    Object(ObjRef),
}

/// A payment plan: each activation (source, its mana ability's position
/// among the face's mana abilities, the outcome), then the mana spent from
/// the pool, W U B R G C.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanSnapshot {
    pub activations: Vec<(ObjRef, u8, [u8; 6])>,
    pub spend: [u32; 6],
}

/// One step of paying by hand; a spend names its mana symbol (`{R}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum StepSnapshot {
    Activate {
        source: ObjRef,
        ability: u8,
        bag: [u8; 6],
    },
    Spend(String),
}

/// An action offered at priority, its objects by name and place. `ability` is
/// the old engine's index (plan E3b, decided 12): `ActivateMana`'s among the
/// face's mana abilities, `Activate`'s among the face's abilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ActionSnapshot {
    Pass,
    PlayLand(ObjRef),
    ActivateMana { source: ObjRef, ability: u8 },
    Cast(ObjRef),
    Activate { source: ObjRef, ability: u8 },
}

impl DecisionSnapshot {
    pub fn of_old(g: &kiln_engine::Game) -> Option<Self> {
        use kiln_engine::{Action as A, DecisionKind as K, ManaStep as M};
        let d = g.pending()?;
        let refs = |ids: &[mettle_types::ObjectId]| ids.iter().map(|id| old_ref(g, *id)).collect();
        let detail = match &d.kind {
            K::Mulligan { mulligans_taken } => DecisionDetail::Mulligan {
                mulligans_taken: *mulligans_taken,
            },
            K::BottomCard { remaining, cards } => DecisionDetail::BottomCard {
                remaining: *remaining,
                cards: refs(cards),
            },
            K::Discard { remaining, cards } => DecisionDetail::Discard {
                remaining: *remaining,
                cards: refs(cards),
            },
            K::Priority { actions } => DecisionDetail::Priority {
                actions: actions
                    .iter()
                    .map(|a| match *a {
                        A::Pass => ActionSnapshot::Pass,
                        A::PlayLand(id) => ActionSnapshot::PlayLand(old_ref(g, id)),
                        A::ActivateMana { source, ability } => ActionSnapshot::ActivateMana {
                            source: old_ref(g, source),
                            ability,
                        },
                        A::Cast(id) => ActionSnapshot::Cast(old_ref(g, id)),
                        A::Activate { source, ability } => ActionSnapshot::Activate {
                            source: old_ref(g, source),
                            ability,
                        },
                    })
                    .collect(),
            },
            K::ChooseMode { spell, modes } => DecisionDetail::ChooseMode {
                spell: old_ref(g, *spell),
                modes: modes.clone(),
            },
            K::ChooseTarget {
                spell,
                slot,
                targets,
            } => DecisionDetail::ChooseTarget {
                spell: old_ref(g, *spell),
                slot: *slot,
                targets: targets
                    .iter()
                    .map(|t| t.map(|t| old_target(g, t)))
                    .collect(),
            },
            K::PayMana { spell, plans } => DecisionDetail::PayMana {
                spell: old_ref(g, *spell),
                plans: plans
                    .iter()
                    .map(|plan| PlanSnapshot {
                        activations: plan
                            .activations
                            .iter()
                            .map(|&(source, ability, bag)| (old_ref(g, source), ability, bag))
                            .collect(),
                        spend: plan.spend,
                    })
                    .collect(),
            },
            K::ManaStep { spell, steps } => DecisionDetail::ManaStep {
                spell: old_ref(g, *spell),
                steps: steps
                    .iter()
                    .map(|s| match *s {
                        M::Activate {
                            source,
                            ability,
                            bag,
                        } => StepSnapshot::Activate {
                            source: old_ref(g, source),
                            ability,
                            bag,
                        },
                        M::Spend(m) => StepSnapshot::Spend(m.symbol().to_owned()),
                    })
                    .collect(),
            },
            K::Optional { source, kind } => DecisionDetail::Optional {
                source: old_ref(g, *source),
                kind: format!("{kind:?}"),
            },
            K::ChooseCard {
                source,
                purpose,
                cards,
            } => DecisionDetail::ChooseCard {
                source: old_source(g, *source),
                purpose: format!("{purpose:?}"),
                cards: cards.iter().map(|c| c.map(|id| old_ref(g, id))).collect(),
            },
            // CR 400.7j: both engines ask from where a mana ability's cost
            // moved its source (S4 of plan E4g), so the place is compared.
            K::ChooseMana { source, options } => DecisionDetail::ChooseMana {
                source: old_ref(g, *source),
                options: options.clone(),
            },
            K::ChooseName { source, names } => DecisionDetail::ChooseName {
                source: old_ref(g, *source),
                names: names
                    .iter()
                    .filter(|n| !old_name_is_hidden(g, **n))
                    .map(|n| n.map(|d| g.card_pool().get(d).name.clone()))
                    .collect(),
            },
            K::ChooseCost { spell, options } => DecisionDetail::ChooseCost {
                spell: old_ref(g, *spell),
                options: options.iter().map(|c| format!("{c:?}")).collect(),
            },
            K::ChooseNumber { source, min, max } => DecisionDetail::ChooseNumber {
                source: old_ref(g, *source),
                min: *min,
                max: *max,
            },
            K::ChooseSymbolPay {
                spell,
                symbol,
                options,
            } => DecisionDetail::ChooseSymbolPay {
                spell: old_ref(g, *spell),
                symbol: symbol.to_string(),
                options: options.iter().map(|p| format!("{p:?}")).collect(),
            },
            K::DeclareAttacker {
                creature,
                targets,
                planeswalkers,
            } => DecisionDetail::DeclareAttacker {
                creature: old_ref(g, *creature),
                targets: old_attack_targets(targets, planeswalkers),
            },
            K::ChooseAttacked {
                creature,
                players,
                planeswalkers,
            } => DecisionDetail::ChooseAttacked {
                creature: old_ref(g, *creature),
                players: {
                    no_planeswalkers(planeswalkers);
                    players.iter().map(|p| p.0).collect()
                },
            },
            K::DeclareBlocker {
                creature,
                attackers,
            } => DecisionDetail::DeclareBlocker {
                creature: old_ref(g, *creature),
                attackers: attackers
                    .iter()
                    .map(|a| a.map(|id| old_ref(g, id)))
                    .collect(),
            },
            K::AssignDamage {
                source,
                remaining,
                recipients,
            } => DecisionDetail::AssignDamage {
                source: old_ref(g, *source),
                remaining: *remaining,
                recipients: recipients
                    .iter()
                    .map(|r| match *r {
                        kiln_engine::DamageRecipient::Creature(id) => {
                            TargetRef::Object(old_ref(g, id))
                        }
                        kiln_engine::DamageRecipient::Player(p) => TargetRef::Player(p.0),
                    })
                    .collect(),
            },
            K::LegendRule { candidates } => DecisionDetail::LegendRule {
                candidates: refs(candidates),
            },
            K::CommanderZone { commander, to } => DecisionDetail::CommanderZone {
                commander: old_ref(g, *commander),
                to: old_zone(*to),
            },
            K::OrderTriggers { triggers } => DecisionDetail::OrderTriggers {
                triggers: triggers
                    .iter()
                    .map(|&(_, def, ability)| {
                        (g.card_pool().get(def).name.clone(), u16::from(ability) + 1)
                    })
                    .collect(),
            },
            K::ProposeShortcut { counts } => DecisionDetail::ProposeShortcut {
                counts: counts.clone(),
            },
            K::RespondShortcut { proposed, stops } => DecisionDetail::RespondShortcut {
                proposed: *proposed,
                stops: stops.clone(),
            },
            // The definition each option carries is its source's, which the
            // source's name stands for.
            K::ChooseReplacement { options } => DecisionDetail::ChooseReplacement {
                options: options
                    .iter()
                    .map(|&(source, _, ability)| (old_ref(g, source), ability.saturating_add(1)))
                    .collect(),
            },
            K::ChangeTarget {
                spell,
                index,
                current,
                options,
            } => DecisionDetail::ChangeTarget {
                spell: old_ref(g, *spell),
                index: *index,
                current: old_target(g, *current),
                options: options.iter().map(|t| old_target(g, *t)).collect(),
            },
            _ => DecisionDetail::Other,
        };
        Some(DecisionSnapshot {
            id: d.id.0,
            tag: old_tag(&d.kind).to_owned(),
            player: d.player.0,
            decider: g.decider().unwrap_or(d.player).0,
            cr: d.cr.to_string(),
            labels: (0..d.option_count())
                .filter(|i| !old_option_is_hidden_name(g, u32::try_from(*i).unwrap_or(u32::MAX)))
                .map(|i| g.option_label(i).unwrap_or_default())
                .collect(),
            detail,
        })
    }

    pub fn of_new(g: &mettle_core::Game) -> Option<Self> {
        use mettle_core::{Action as A, DecisionKind as K, ManaStep as M};
        let d = g.pending()?;
        let refs = |ids: &[mettle_core::ObjectId]| ids.iter().map(|id| new_ref(g, *id)).collect();
        let detail = match &d.kind {
            K::Mulligan { mulligans_taken } => DecisionDetail::Mulligan {
                mulligans_taken: *mulligans_taken,
            },
            K::BottomCard { remaining, cards } => DecisionDetail::BottomCard {
                remaining: *remaining,
                cards: refs(cards),
            },
            K::Discard { remaining, cards } => DecisionDetail::Discard {
                remaining: *remaining,
                cards: refs(cards),
            },
            K::Priority { actions } => DecisionDetail::Priority {
                actions: actions
                    .iter()
                    .map(|a| match *a {
                        A::Pass => ActionSnapshot::Pass,
                        A::PlayLand(id) => ActionSnapshot::PlayLand(new_ref(g, id)),
                        A::Cast { card, .. } => ActionSnapshot::Cast(new_ref(g, card)),
                        A::ActivateMana { source, ability } => ActionSnapshot::ActivateMana {
                            source: new_ref(g, source),
                            ability: new_ability_index(g, source, ability),
                        },
                        A::Activate { source, ability } => ActionSnapshot::Activate {
                            source: new_ref(g, source),
                            ability: new_activated_index(ability),
                        },
                    })
                    .collect(),
            },
            K::ChooseMode { spell, modes } => DecisionDetail::ChooseMode {
                spell: new_ref(g, *spell),
                modes: modes.clone(),
            },
            K::ChooseTarget {
                spell,
                slot,
                targets,
            } => DecisionDetail::ChooseTarget {
                spell: new_ref(g, *spell),
                slot: *slot,
                targets: targets
                    .iter()
                    .map(|t| t.map(|t| new_target(g, t)))
                    .collect(),
            },
            K::PayMana { spell, plans } => DecisionDetail::PayMana {
                spell: new_ref(g, *spell),
                plans: plans
                    .iter()
                    .map(|plan| PlanSnapshot {
                        activations: plan
                            .activations
                            .iter()
                            .map(|&(source, ability, bag)| {
                                (
                                    new_ref(g, source),
                                    new_ability_index(g, source, ability),
                                    bag,
                                )
                            })
                            .collect(),
                        spend: plan.spend,
                    })
                    .collect(),
            },
            K::ManaStep { spell, steps } => DecisionDetail::ManaStep {
                spell: new_ref(g, *spell),
                steps: steps
                    .iter()
                    .map(|s| match *s {
                        M::Activate {
                            source,
                            ability,
                            bag,
                        } => StepSnapshot::Activate {
                            source: new_ref(g, source),
                            ability: new_ability_index(g, source, ability),
                            bag,
                        },
                        M::Spend(m) => StepSnapshot::Spend(m.symbol().to_owned()),
                    })
                    .collect(),
            },
            K::Optional { source, kind } => DecisionDetail::Optional {
                source: new_ref(g, *source),
                kind: format!("{kind:?}"),
            },
            K::ChooseCard {
                source,
                purpose,
                cards,
            } => DecisionDetail::ChooseCard {
                source: new_ref(g, *source),
                purpose: format!("{purpose:?}"),
                cards: cards.iter().map(|c| c.map(|id| new_ref(g, id))).collect(),
            },
            K::ChooseMana { source, options } => DecisionDetail::ChooseMana {
                source: new_ref(g, *source),
                options: options.clone(),
            },
            K::ChooseName { source, names } => DecisionDetail::ChooseName {
                source: new_ref(g, *source),
                names: names
                    .iter()
                    .map(|n| n.map(|d| g.pool().card_name(d).to_owned()))
                    .collect(),
            },
            K::ChooseCost { spell, options } => DecisionDetail::ChooseCost {
                spell: new_ref(g, *spell),
                options: options.iter().map(|c| format!("{c:?}")).collect(),
            },
            K::ChooseNumber { source, min, max } => DecisionDetail::ChooseNumber {
                source: new_ref(g, *source),
                min: i64::from(*min),
                max: i64::from(*max),
            },
            K::ChooseSymbolPay {
                spell,
                symbol,
                options,
            } => DecisionDetail::ChooseSymbolPay {
                spell: new_ref(g, *spell),
                symbol: symbol.to_string(),
                options: options.iter().map(|p| format!("{p:?}")).collect(),
            },
            K::LegendRule { candidates } => DecisionDetail::LegendRule {
                candidates: refs(candidates),
            },
            K::CommanderZone { commander, to } => DecisionDetail::CommanderZone {
                commander: new_ref(g, *commander),
                to: new_zone(*to),
            },
            K::DeclareAttacker { creature, targets } => DecisionDetail::DeclareAttacker {
                creature: new_ref(g, *creature),
                targets: targets.iter().map(|t| t.map(|p| p.0)).collect(),
            },
            K::DeclareBlocker {
                creature,
                attackers,
            } => DecisionDetail::DeclareBlocker {
                creature: new_ref(g, *creature),
                attackers: attackers
                    .iter()
                    .map(|a| a.map(|id| new_ref(g, id)))
                    .collect(),
            },
            K::AssignDamage {
                source,
                remaining,
                recipients,
            } => DecisionDetail::AssignDamage {
                source: new_ref(g, *source),
                remaining: *remaining,
                recipients: recipients.iter().map(|t| new_target(g, *t)).collect(),
            },
            K::OrderTriggers { triggers } => DecisionDetail::OrderTriggers {
                triggers: triggers
                    .iter()
                    .map(|&(_, ability)| {
                        (
                            g.pool().card_name(ability.card).to_owned(),
                            ability.slot.number(),
                        )
                    })
                    .collect(),
            },
            K::ProposeShortcut { counts } => DecisionDetail::ProposeShortcut {
                counts: counts.clone(),
            },
            K::RespondShortcut { proposed, stops } => DecisionDetail::RespondShortcut {
                proposed: *proposed,
                stops: stops.clone(),
            },
            K::ChooseReplacement { options } => DecisionDetail::ChooseReplacement {
                options: options
                    .iter()
                    .map(|o| {
                        let number = u8::try_from(o.ability.slot.number()).unwrap_or(u8::MAX);
                        (new_ref(g, o.source), number)
                    })
                    .collect(),
            },
            K::ChangeTarget {
                spell,
                index,
                current,
                options,
            } => DecisionDetail::ChangeTarget {
                spell: new_ref(g, *spell),
                index: *index,
                current: new_target(g, *current),
                options: options.iter().map(|t| new_target(g, *t)).collect(),
            },
            K::ChooseAttacked { creature, players } => DecisionDetail::ChooseAttacked {
                creature: new_ref(g, *creature),
                players: players.iter().map(|p| p.0).collect(),
            },
        };
        Some(DecisionSnapshot {
            id: d.id.0,
            tag: d.kind.tag().to_owned(),
            player: d.player.0,
            decider: g.decider().unwrap_or(d.player).0,
            cr: d.cr.to_string(),
            labels: g.option_labels(),
            detail,
        })
    }
}

/// An object's card name in the old engine; `?` if it is gone.
fn old_name(g: &kiln_engine::Game, id: mettle_types::ObjectId) -> String {
    g.object_name(id).unwrap_or("?").to_owned()
}

/// An object's name in mettle-core: its copiable definition's, which is what
/// a copy copies (CR 707.2; plan E4d, decided 18), as the old engine's name
/// is; `?` if it is gone.
fn new_name(g: &mettle_core::Game, id: mettle_core::ObjectId) -> String {
    g.copiable_def(id)
        .map_or("?", |def| g.pool().card_name(def))
        .to_owned()
}

/// A zone's name, the same for both engines: `Library(P1)`, `Hand(P1)`,
/// `Graveyard(P1)`, `Battlefield`, `Stack`, `Exile` or `Command`.
fn zone_name(kind: &str, owner: Option<PlayerId>) -> String {
    match owner {
        Some(p) => format!("{kind}({p})"),
        None => kind.to_owned(),
    }
}

fn old_zone(z: kiln_engine::ZoneId) -> String {
    use kiln_engine::ZoneId as Z;
    match z {
        Z::Library(p) => zone_name("Library", Some(p)),
        Z::Hand(p) => zone_name("Hand", Some(p)),
        Z::Graveyard(p) => zone_name("Graveyard", Some(p)),
        Z::Battlefield => zone_name("Battlefield", None),
        Z::Stack => zone_name("Stack", None),
        Z::Exile => zone_name("Exile", None),
        Z::Command => zone_name("Command", None),
    }
}

fn new_zone(z: mettle_core::ZoneId) -> String {
    use mettle_core::ZoneId as Z;
    match z {
        Z::Library(p) => zone_name("Library", Some(p)),
        Z::Hand(p) => zone_name("Hand", Some(p)),
        Z::Graveyard(p) => zone_name("Graveyard", Some(p)),
        Z::Battlefield => zone_name("Battlefield", None),
        Z::Stack => zone_name("Stack", None),
        Z::Exile => zone_name("Exile", None),
        Z::Command => zone_name("Command", None),
    }
}

/// An object that no longer exists (or is in no zone's order).
fn gone(name: String) -> ObjRef {
    ObjRef {
        name,
        zone: "gone".to_owned(),
        index: 0,
    }
}

/// `id`'s index among `order` (a zone's objects, bottom first) as [`ObjRef`]
/// counts it: from the top in a library, else in zone order.
fn place_index<T: PartialEq>(order: &[T], id: &T, library: bool) -> Option<usize> {
    let i = order.iter().position(|x| x == id)?;
    Some(if library { order.len() - 1 - i } else { i })
}

/// Whether a name the old engine offers is one of its hidden definitions of a
/// basic land type a card gives (CR 305.6, "Mountain (intrinsic)"), which no
/// card is called; mettle-core has none, so the parity view leaves them out
/// of a name choice (plan E4d, Task 9).
fn old_name_is_hidden(g: &kiln_engine::Game, name: Option<kiln_engine::DefId>) -> bool {
    name.is_some_and(|d| g.card_pool().get(d).name.ends_with("(intrinsic)"))
}

/// Whether option `i` of the old engine's pending decision names a hidden
/// definition ([`old_name_is_hidden`]).
fn old_option_is_hidden_name(g: &kiln_engine::Game, i: u32) -> bool {
    match g.pending().map(|d| &d.kind) {
        Some(kiln_engine::DecisionKind::ChooseName { names, .. }) => names
            .get(i as usize)
            .is_some_and(|n| old_name_is_hidden(g, *n)),
        _ => false,
    }
}

/// The option of mettle-core's decision that answers the old engine's
/// `option`: the same, but in a name choice, minus the hidden definitions
/// before it, and naming a hidden definition is naming a name not in this
/// game (the last option) (plan E4d, Task 9).
pub fn new_option_for_old(g: &kiln_engine::Game, option: u32) -> u32 {
    let Some(kiln_engine::DecisionKind::ChooseName { names, .. }) = g.pending().map(|d| &d.kind)
    else {
        return option;
    };
    let hidden = |i: usize| names.get(i).is_some_and(|n| old_name_is_hidden(g, *n));
    let before = (0..option as usize).filter(|i| hidden(*i)).count() as u32;
    if hidden(option as usize) {
        // The visible options, then the name not in this game.
        let visible = names.len() - (0..names.len()).filter(|i| hidden(*i)).count();
        return u32::try_from(visible).unwrap_or(u32::MAX).saturating_sub(1);
    }
    option - before
}

/// An old-engine object by name and place.
pub(crate) fn old_ref(g: &kiln_engine::Game, id: mettle_types::ObjectId) -> ObjRef {
    let place = g.object(id).and_then(|o| {
        let library = matches!(o.zone, kiln_engine::ZoneId::Library(_));
        Some((o.zone, place_index(&g.objects_in(o.zone), &id, library)?))
    });
    match place {
        Some((zone, index)) => ObjRef {
            name: old_name(g, id),
            zone: old_zone(zone),
            index,
        },
        None => gone(old_name(g, id)),
    }
}

/// A mettle-core object by name and place.
fn new_ref(g: &mettle_core::Game, id: mettle_core::ObjectId) -> ObjRef {
    let s = g.state();
    let place = s.zone_of(id).and_then(|z| {
        let library = matches!(z, mettle_core::ZoneId::Library(_));
        Some((z, place_index(s.zone(z), &id, library)?))
    });
    match place {
        Some((zone, index)) => ObjRef {
            name: new_name(g, id),
            zone: new_zone(zone),
            index,
        },
        None => gone(new_name(g, id)),
    }
}

/// The `source` of a `ChooseCard` decision, by name and place, with an old
/// source in a graveyard shown as gone. It was written for a permanent that
/// left the battlefield as the cost of its own activated ability (a
/// sacrificed Test Fetch), a new object in a graveyard (CR 400.7), whose
/// mettle-core source was gone. Since plan E4g mettle-core's pick asks from
/// where its own effect moved the source (`EffectCtx::source_now`), as the
/// old engine does, and no run takes this branch any more: instrumented in
/// plan E4g's Task 8c, the smoke suites, the e3b gate and the e4g gate never
/// took it. It would compare a pick whose effect moved its own source to a
/// graveyard wrongly, showing a source both engines follow as gone on the
/// old side only. It stays until the first card that reaches it, which
/// removes it or narrows it to a source a cost moved (Q56, plan E5).
/// mettle-core's side is [`new_ref`] as it is. A mana ability's `ChooseMana`
/// is compared by place: there both follow the source (CR 400.7j, S4 of plan
/// E4g).
fn old_source(g: &kiln_engine::Game, id: mettle_types::ObjectId) -> ObjRef {
    let r = old_ref(g, id);
    if r.zone.starts_with("Graveyard") {
        gone("?".to_owned())
    } else {
        r
    }
}

/// The players an old `DeclareAttacker` offers (CR 508.1a, 508.1b), with
/// no planeswalker ([`no_planeswalkers`]).
fn old_attack_targets(
    players: &[Option<PlayerId>],
    planeswalkers: &[mettle_types::ObjectId],
) -> Vec<Option<u8>> {
    no_planeswalkers(planeswalkers);
    players.iter().map(|p| p.map(|p| p.0)).collect()
}

/// Checks that an old `DeclareAttacker` or `ChooseAttacked` (CR 508.1a,
/// 508.4) offers no planeswalker. Its planeswalkers, options after the
/// players, are never offered with the suites' cards, which have no
/// planeswalker (plan E4a, decided 13; plan E4h, decided 1), and mettle-core
/// offers none, so one here is an error of the comparison, not a difference
/// to compare.
fn no_planeswalkers(planeswalkers: &[mettle_types::ObjectId]) {
    assert!(
        planeswalkers.is_empty(),
        "the old engine offers to attack planeswalkers {planeswalkers:?}, which the suites' cards never make (plan E4a, decided 13; plan E4h, decided 1)"
    );
}

/// Counters by kind name, in name order (plan E4a, decided 15).
fn sorted_counters(counters: impl IntoIterator<Item = (String, u32)>) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = counters.into_iter().collect();
    out.sort();
    out
}

/// The name the card IR gives a kind of counter (its serde name), which
/// mettle-core's `CounterKind::name` gives too.
fn old_counter_name(kind: mettle_cards::ir::CounterKind) -> String {
    match serde_json::to_value(kind) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{kind:?}"),
    }
}

/// An old-engine target. An ability on the stack (never one in E2) is named
/// by its source, `StackAbility({ability})` and which of the identical ones
/// it is, so it matches no target mettle-core can give.
fn old_target(g: &kiln_engine::Game, t: kiln_engine::Target) -> TargetRef {
    use kiln_engine::Target as T;
    match t {
        T::Player(p) => TargetRef::Player(p.0),
        T::Object(id) => TargetRef::Object(old_ref(g, id)),
        T::StackAbility {
            source,
            ability,
            nth,
        } => TargetRef::Object(ObjRef {
            name: old_name(g, source),
            zone: format!("StackAbility({ability})"),
            index: usize::from(nth),
        }),
    }
}

/// A mettle-core target.
fn new_target(g: &mettle_core::Game, t: mettle_core::Target) -> TargetRef {
    match t {
        mettle_core::Target::Player(p) => TargetRef::Player(p.0),
        mettle_core::Target::Object(id) => TargetRef::Object(new_ref(g, id)),
    }
}

/// The name of an old decision kind: every variant, by name.
pub fn old_tag(k: &kiln_engine::DecisionKind) -> &'static str {
    use kiln_engine::DecisionKind as K;
    match k {
        K::Mulligan { .. } => "Mulligan",
        K::BottomCard { .. } => "BottomCard",
        K::Priority { .. } => "Priority",
        K::ChooseTarget { .. } => "ChooseTarget",
        K::PayMana { .. } => "PayMana",
        K::ManaStep { .. } => "ManaStep",
        K::DeclareAttacker { .. } => "DeclareAttacker",
        K::DeclareBlocker { .. } => "DeclareBlocker",
        K::AssignDamage { .. } => "AssignDamage",
        K::Discard { .. } => "Discard",
        K::LegendRule { .. } => "LegendRule",
        K::CommanderZone { .. } => "CommanderZone",
        K::Optional { .. } => "Optional",
        K::ChooseCard { .. } => "ChooseCard",
        K::ChooseMana { .. } => "ChooseMana",
        K::ChooseName { .. } => "ChooseName",
        K::ChooseNumber { .. } => "ChooseNumber",
        K::ChoosePlayer { .. } => "ChoosePlayer",
        K::ChooseAttacked { .. } => "ChooseAttacked",
        K::Vote { .. } => "Vote",
        K::ChooseColor { .. } => "ChooseColor",
        K::ChooseMode { .. } => "ChooseMode",
        K::OrderTriggers { .. } => "OrderTriggers",
        K::ProposeShortcut { .. } => "ProposeShortcut",
        K::RespondShortcut { .. } => "RespondShortcut",
        K::ChangeTarget { .. } => "ChangeTarget",
        K::ChooseReplacement { .. } => "ChooseReplacement",
        K::ChooseCost { .. } => "ChooseCost",
        K::ChooseSymbolPay { .. } => "ChooseSymbolPay",
    }
}

/// One player's state. Zones by card names in zone order: the hand as held,
/// the library and the graveyard bottom first (the top is last). Mana in
/// W U B R G C order. Lands played this turn (CR 305.2) and mulligans taken
/// (CR 103.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayerSummary {
    pub in_game: bool,
    pub life: i64,
    pub hand: Vec<String>,
    pub library: Vec<String>,
    pub graveyard: Vec<String>,
    pub mana_pool: [u32; 6],
    pub lands_played: u32,
    pub mulligans: u32,
}

/// A permanent, in battlefield order, with the damage marked on it (CR 120.3e)
/// and what anyone sees of it as a creature (plan E4a, decided 15): its
/// power and toughness now, with its counters (CR 613.4c; `None` without
/// printed ones), its counters by kind name in name order (CR 122.1),
/// whether it is a token (CR 111.1), the player it attacks (CR 506.2) and
/// the attacking creature it blocks, by place (CR 506.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PermanentSummary {
    pub name: String,
    pub owner: u8,
    pub controller: u8,
    pub tapped: bool,
    pub damage: u32,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub counters: Vec<(String, u32)>,
    pub token: bool,
    pub attacking: Option<u8>,
    pub blocking: Option<ObjRef>,
}

/// An item on the stack (CR 405.1): its name, its controller, its targets
/// (CR 115.1), each by name and place as it is now, and its modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StackSummary {
    pub name: String,
    pub controller: u8,
    pub targets: Vec<TargetRef>,
    /// `Some(i)`: ability `i` of the source (its definition's index);
    /// `None`: a spell.
    pub ability: Option<u8>,
    /// Whether the ability is a triggered one (CR 603.3), a delayed one
    /// included (CR 603.7); false for a spell or an activated ability
    /// (plan E4b, decided 22).
    pub triggered: bool,
    /// The chosen modes (CR 700.2a), ascending.
    pub modes: Vec<u8>,
}

/// One row of the commander table (CR 903.3): the card's name, its owner,
/// the times it was cast from the command zone (CR 903.8) and the combat
/// damage it has dealt to each seat (CR 903.10a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommanderSummary {
    pub name: String,
    pub owner: usize,
    pub casts: u32,
    pub damage: Vec<u32>,
}

/// What both engines show of a game: the public zones (CR 400.2) and, since
/// this is a test oracle, the hidden ones too (hands and libraries, in
/// order). `stack` holds the stack's items, bottom first (CR 405.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicSummary {
    pub turn: u32,
    pub active: u8,
    pub step: String,
    pub players: Vec<PlayerSummary>,
    pub battlefield: Vec<PermanentSummary>,
    /// Exile by card names in zone order; a card exiled face down, which
    /// nobody may look at (CR 406.3), as [`FACE_DOWN`].
    pub exile: Vec<String>,
    pub stack: Vec<StackSummary>,
    /// The command zone by card names in zone order (CR 408).
    pub command: Vec<String>,
    /// The commander table, in setup order; empty outside Commander games.
    pub commanders: Vec<CommanderSummary>,
}

fn seat(i: usize) -> PlayerId {
    PlayerId(u8::try_from(i).unwrap_or(u8::MAX))
}

impl PublicSummary {
    pub fn of_old(g: &kiln_engine::Game) -> Self {
        use kiln_engine::ZoneId;
        let name = |id| old_name(g, id);
        let names = |zone| g.objects_in(zone).into_iter().map(name).collect();
        let players = (0..g.player_count())
            .map(seat)
            .map(|p| {
                let s = g.player_state(p);
                PlayerSummary {
                    in_game: s.in_game(),
                    life: s.life,
                    hand: names(ZoneId::Hand(p)),
                    library: names(ZoneId::Library(p)),
                    graveyard: names(ZoneId::Graveyard(p)),
                    mana_pool: s.pool.0,
                    lands_played: s.lands_played,
                    mulligans: s.mulligans,
                }
            })
            .collect();
        // What any seat sees of a permanent (CR 400.2), read once from the
        // first seat's view: the old engine tells who attacks and blocks
        // only there. Its name is `old_name`'s, the object's name now.
        let view = g.view(PlayerId(0));
        let battlefield = g
            .objects_in(ZoneId::Battlefield)
            .into_iter()
            .filter_map(|id| {
                let seen = view.object(id)?;
                Some(PermanentSummary {
                    name: seen.name,
                    owner: seen.owner.0,
                    controller: seen.controller.0,
                    tapped: seen.tapped,
                    damage: seen.damage,
                    power: seen.power,
                    toughness: seen.toughness,
                    counters: sorted_counters(
                        seen.counters
                            .iter()
                            .map(|(k, n)| (old_counter_name(*k), *n)),
                    ),
                    // A token copy is a token though what it copies is a card
                    // (CR 707.2, 111.1): the object's own definition says, as
                    // in mettle-core, not the view's copied one.
                    token: g.object_def(id).map_or(seen.token, |def| def.token),
                    attacking: seen.attacking.map(|p| p.0),
                    blocking: seen.blocking.map(|a| old_ref(g, a)),
                })
            })
            .collect();
        let stack = g
            .stack_items()
            .iter()
            .map(|item| StackSummary {
                // An ability is named by its definition: its source may be
                // gone (a Test Fetch sacrifices itself).
                name: match item.ability {
                    Some(_) => g.card_pool().get(item.source_def).name.clone(),
                    None => name(item.object),
                },
                controller: item.controller.0,
                targets: item.targets.iter().map(|t| old_target(g, *t)).collect(),
                ability: item.ability,
                // The old engine marks each triggered item, delayed ones too,
                // with what triggered it.
                triggered: item.trigger.is_some(),
                modes: item.modes.to_vec(),
            })
            .collect();
        // A card exiled face down shows no name (decided 14): the old
        // engine's view hides exactly those in exile, from every seat
        // (CR 406.3; its `face_down` list is not public).
        let exile = g
            .objects_in(ZoneId::Exile)
            .into_iter()
            .map(|id| {
                if view.can_see(id) {
                    name(id)
                } else {
                    FACE_DOWN.to_owned()
                }
            })
            .collect();
        let commanders = g
            .commanders()
            .iter()
            .enumerate()
            .map(|(i, c)| CommanderSummary {
                name: g.card_pool().get(c.def).name.clone(),
                owner: usize::from(c.owner.0),
                casts: c.casts,
                damage: (0..g.player_count())
                    .map(|p| g.commander_damage(i, seat(p)))
                    .collect(),
            })
            .collect();
        let command = names(ZoneId::Command);
        let turn = g.turn();
        PublicSummary {
            turn: turn.number,
            active: turn.active.0,
            step: format!("{:?}", turn.step),
            players,
            battlefield,
            exile,
            stack,
            command,
            commanders,
        }
    }

    pub fn of_new(g: &mettle_core::Game) -> Self {
        use mettle_core::ZoneId;
        let s = g.state();
        let name = |id| new_name(g, id);
        let names = |zone| s.zone(zone).iter().copied().map(name).collect();
        let players = (0..s.player_count())
            .map(seat)
            .filter_map(|p| {
                let ps = s.player(p)?;
                Some(PlayerSummary {
                    in_game: ps.in_game(),
                    life: ps.life(),
                    hand: names(ZoneId::Hand(p)),
                    library: names(ZoneId::Library(p)),
                    graveyard: names(ZoneId::Graveyard(p)),
                    mana_pool: ps.mana_pool().0,
                    lands_played: ps.lands_played(),
                    mulligans: ps.mulligans(),
                })
            })
            .collect();
        // What any seat sees of a permanent (CR 400.2), read once from the
        // first seat's view: mettle-core tells a permanent's power and
        // toughness only there. Its name is the card's, as `new_name` gives.
        let view = g.view(PlayerId(0));
        let battlefield = s
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|id| {
                let seen = view.object(*id)?;
                // The old engine's view shows a power and toughness only for
                // a definition that prints them (decided 18): an enchantment
                // an effect made a creature shows none.
                let prints_pt = g
                    .copiable_def(*id)
                    .is_some_and(|def| g.pool().get(def).front().power().is_some());
                Some(PermanentSummary {
                    name: new_name(g, *id),
                    owner: seen.owner.0,
                    controller: seen.controller.0,
                    tapped: seen.tapped,
                    damage: seen.damage,
                    power: seen.power.filter(|_| prints_pt),
                    toughness: seen.toughness.filter(|_| prints_pt),
                    counters: sorted_counters(
                        seen.counters.iter().map(|(k, n)| (k.name().to_owned(), *n)),
                    ),
                    token: seen.token,
                    attacking: seen.attacking.map(|p| p.0),
                    blocking: seen.blocking.map(|a| new_ref(g, a)),
                })
            })
            .collect();
        let stack = s
            .stack()
            .iter()
            .map(|item| StackSummary {
                name: match item.kind() {
                    mettle_core::StackItemKind::Spell => name(item.object()),
                    mettle_core::StackItemKind::Ability { ability }
                    | mettle_core::StackItemKind::Triggered { ability } => {
                        g.pool().card_name(ability.card).to_owned()
                    }
                },
                controller: item.controller().0,
                targets: item
                    .cast()
                    .targets()
                    .iter()
                    .map(|t| new_target(g, *t))
                    .collect(),
                // The old engine's item has the ability's index for a
                // triggered ability too; `triggered` tells them apart.
                ability: match item.kind() {
                    mettle_core::StackItemKind::Spell => None,
                    mettle_core::StackItemKind::Ability { ability }
                    | mettle_core::StackItemKind::Triggered { ability } => {
                        Some(new_activated_index(ability))
                    }
                },
                triggered: matches!(item.kind(), mettle_core::StackItemKind::Triggered { .. }),
                modes: item.cast().modes().to_vec(),
            })
            .collect();
        // A card exiled face down shows no name (decided 14, CR 406.3).
        let exile = s
            .zone(ZoneId::Exile)
            .iter()
            .map(|&id| {
                if s.object(id).is_some_and(|o| o.face().face_down) {
                    FACE_DOWN.to_owned()
                } else {
                    name(id)
                }
            })
            .collect();
        let commanders = s
            .commanders()
            .list()
            .iter()
            .map(|c| CommanderSummary {
                name: g.pool().card_name(c.def()).to_owned(),
                owner: usize::from(c.owner().0),
                casts: c.casts(),
                damage: (0..s.player_count())
                    .map(|p| c.damage_to(seat(p)))
                    .collect(),
            })
            .collect();
        let command = names(ZoneId::Command);
        let turn = s.turn();
        PublicSummary {
            turn: turn.number(),
            active: turn.active().0,
            step: format!("{:?}", turn.step()),
            players,
            battlefield,
            exile,
            stack,
            command,
            commanders,
        }
    }
}

/// A player leaving the game. Players eliminated together share a `group`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EliminationSnapshot {
    pub player: u8,
    pub reason: String,
    pub turn: u32,
    pub own_turn: u32,
    pub group: u32,
}

/// The old engine's eliminations, read from its event log: the turn number
/// and each player's own turns come from `TurnBegan`, and consecutive
/// `PlayerLost` events are one group (the old `players_lose` logs every loss
/// of a call before any `PlayerLeft`). The losses of a group happen at once
/// (CR 704.3), so a group is in seat order, as mettle-core records
/// it; the old engine logs them in the order it found them (plan E4h, Task
/// 9: a player at 0 life before one with 21 commander damage, in the
/// e4h-real gate's `p4-real-pass300-keep700-concede0-random` game 106).
pub fn old_eliminations(events: &[kiln_engine::Event]) -> Vec<EliminationSnapshot> {
    use kiln_engine::Event;
    let mut out = Vec::new();
    let mut turn = 0;
    let mut own: BTreeMap<u8, u32> = BTreeMap::new();
    let mut groups = 0;
    let mut in_group = false;
    for e in events {
        match e {
            Event::TurnBegan { number, active } => {
                turn = *number;
                *own.entry(active.0).or_default() += 1;
                in_group = false;
            }
            Event::PlayerLost { player, reason } => {
                if !in_group {
                    groups += 1;
                    in_group = true;
                }
                out.push(EliminationSnapshot {
                    player: player.0,
                    reason: format!("{reason:?}"),
                    turn,
                    own_turn: own.get(&player.0).copied().unwrap_or(0),
                    group: groups - 1,
                });
            }
            _ => in_group = false,
        }
    }
    out.sort_by_key(|e| (e.group, e.player));
    out
}

/// How a game ended: `win P{n} turn {t}`, `draw turn {t}`,
/// `aborted {reason:?} turn {t}`, or `none` while it goes on; and who left.
/// The harness writes `capped at {n} decisions` for a game it stopped at its
/// decision cap ([`EndSnapshot::capped`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EndSnapshot {
    pub result: String,
    pub eliminations: Vec<EliminationSnapshot>,
}

/// How a capped game's result begins.
const CAPPED: &str = "capped at ";

impl EndSnapshot {
    /// A game the harness stopped after `decisions` decisions, every one of
    /// them matched, which neither engine had ended: `capped at {decisions}
    /// decisions`, with the players who had left by then (plan E4b, Task 10).
    pub fn capped(decisions: u64, eliminations: Vec<EliminationSnapshot>) -> Self {
        EndSnapshot {
            result: format!("{CAPPED}{decisions} decisions"),
            eliminations,
        }
    }

    /// Whether the harness stopped this game at its decision cap.
    pub fn is_capped(&self) -> bool {
        self.result.starts_with(CAPPED)
    }

    pub fn of_old(g: &kiln_engine::Game) -> Self {
        use kiln_engine::GameResult as R;
        let result = match g.result() {
            None => "none".to_owned(),
            Some(R::Win { player, turn }) => format!("win {player} turn {turn}"),
            // The old engine has no reason for a draw.
            Some(R::Draw { turn }) => format!("draw turn {turn}"),
            Some(R::Aborted { reason, turn }) => format!("aborted {reason:?} turn {turn}"),
        };
        EndSnapshot {
            result,
            eliminations: old_eliminations(g.events()),
        }
    }

    pub fn of_new(g: &mettle_core::Game) -> Self {
        use mettle_core::GameResult as R;
        let result = match g.result() {
            None => "none".to_owned(),
            Some(R::Win { winner, turn }) => format!("win {winner} turn {turn}"),
            Some(R::Draw { turn, .. }) => format!("draw turn {turn}"),
            Some(R::Aborted { reason, turn }) => format!("aborted {reason:?} turn {turn}"),
        };
        EndSnapshot {
            result,
            eliminations: g
                .eliminations()
                .iter()
                .map(|e| EliminationSnapshot {
                    player: e.player.0,
                    reason: format!("{:?}", e.reason),
                    turn: e.turn,
                    own_turn: e.own_turn,
                    group: e.group,
                })
                .collect(),
        }
    }
}

/// The old engine names a mana ability by its position among the mana
/// abilities the object has after the layers (N1); the new core names it by
/// reference (Q50), whose position in `Game::mana_abilities_of` is that
/// (plan E4d, decided 18). `u8::MAX` if the reference is not to one of them
/// (Q55), so it matches no old index.
fn new_ability_index(
    g: &mettle_core::Game,
    source: mettle_core::ObjectId,
    r: mettle_core::AbilityRef,
) -> u8 {
    g.mana_abilities_of(source)
        .iter()
        .position(|m| *m == r)
        .map_or(u8::MAX, |i| u8::try_from(i).unwrap_or(u8::MAX))
}

/// The old engine's index of an activated ability: its place among the
/// face's abilities as written, which is the slot's number (plan E3b, decided
/// 12). `u8::MAX` for an ability the engine adds itself, so it matches no old
/// index.
fn new_activated_index(r: mettle_core::AbilityRef) -> u8 {
    match r.slot {
        mettle_core::AbilitySlot::Printed(i)
        | mettle_core::AbilitySlot::Keyword(i)
        | mettle_core::AbilitySlot::Granted(i) => u8::try_from(i).unwrap_or(u8::MAX),
        mettle_core::AbilitySlot::Engine(_) => u8::MAX,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use super::*;
    use crate::cards::{
        CardSets, E3_CARDS, card_sets_e3, card_sets_e3b, card_sets_e4a, card_sets_e4b,
        card_sets_e4d, card_sets_e4f, card_sets_e4g, card_sets_e4h,
    };

    /// A two-player game in both engines with these decks (new DefIds).
    fn games(
        cards: &CardSets,
        decks: &[Vec<u32>],
        seed: u64,
    ) -> (kiln_engine::Game, mettle_core::Game) {
        let old = kiln_engine::Game::new(
            Arc::clone(&cards.old),
            &kiln_engine::GameSetup {
                rules: kiln_engine::GameRules {
                    starting_life: 20,
                    starting_hand_size: 7,
                    max_hand_size: 7,
                    turn_limit: Some(30),
                    log_events: true,
                },
                decks: decks
                    .iter()
                    .map(|d| d.iter().map(|i| cards.old_ids[*i as usize]).collect())
                    .collect(),
                seed,
                first_player: None,
                commanders: Vec::new(),
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let new = mettle_core::Game::new(
            Arc::clone(&cards.new),
            &mettle_core::GameSetup {
                rules: mettle_core::GameRules::default(),
                options: mettle_core::GameOptions {
                    log_events: true,
                    limits: mettle_core::GameLimits {
                        max_turns: Some(30),
                        ..mettle_core::GameLimits::default()
                    },
                },
                decks: decks
                    .iter()
                    .map(|d| d.iter().map(|i| mettle_core::DefId(*i)).collect())
                    .collect(),
                seed,
                first_player: None,
                commanders: Vec::new(),
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
        (old, new)
    }

    /// Both engines' snapshots, which must agree.
    fn snapshot(old: &kiln_engine::Game, new: &mettle_core::Game) -> DecisionSnapshot {
        let n = DecisionSnapshot::of_new(new).expect("mettle-core asks something");
        assert_eq!(DecisionSnapshot::of_old(old).as_ref(), Some(&n));
        n
    }

    fn apply(old: &mut kiln_engine::Game, new: &mut mettle_core::Game, option: u32) {
        let new_option = new_option_for_old(old, option);
        old.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
        new.apply_option(new_option)
            .unwrap_or_else(|e| panic!("{e}"));
    }

    /// The first option whose label starts with `prefix`.
    fn option(d: &DecisionSnapshot, prefix: &str) -> Option<u32> {
        let i = d.labels.iter().position(|l| l.starts_with(prefix))?;
        u32::try_from(i).ok()
    }

    fn obj(name: &str, zone: &str, index: usize) -> ObjRef {
        ObjRef {
            name: name.to_owned(),
            zone: zone.to_owned(),
            index,
        }
    }

    fn def(cards: &CardSets, name: &str) -> u32 {
        cards
            .new
            .by_name(name)
            .map_or_else(|| panic!("no {name:?} in the E3a pool"), |d| d.0)
    }

    /// Five spells, each asking one of the new kinds while it is cast or
    /// resolves: modes (CR 700.2a), a search (CR 701.23a), an "unless" payment
    /// (CR 118.12a), mana of any color (CR 106.4) and a card name (CR 201.4).
    /// The pilot casts on its own turn, with an empty stack, a spell whose kind
    /// has not come up yet; targets the other player (whose untapped lands let
    /// Test Tax ask whether to pay); names a card of the deck.
    #[test]
    fn new_decision_kinds_are_compared_by_place() {
        let cards = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
        let spells = [
            ("Test Command", "ChooseMode"),
            ("Test Tutor", "ChooseCard"),
            ("Test Tax", "Optional"),
            ("Test Prism", "ChooseMana"),
            ("Test Consult", "ChooseName"),
        ];
        let cycle = [
            "Test Swamp",
            "Test Island",
            "Test Swamp",
            "Test Command",
            "Test Island",
            "Test Tutor",
            "Test Tax",
            "Test Prism",
            "Test Swamp",
            "Test Consult",
        ]
        .map(|n| def(&cards, n));
        let deck: Vec<u32> = (0..40).map(|i| cycle[i % cycle.len()]).collect();
        let (mut old, mut new) = games(&cards, &[deck.clone(), deck], 7);
        // The first decision of each new kind, with the state it was asked in.
        let mut seen: BTreeMap<String, (DecisionSnapshot, PublicSummary)> = BTreeMap::new();
        while seen.len() < spells.len() {
            assert!(
                new.result().is_none(),
                "the game ended before every kind came up: {:?}",
                seen.keys().collect::<Vec<_>>()
            );
            let d = snapshot(&old, &new);
            if let DecisionDetail::ChooseTarget { spell, .. }
            | DecisionDetail::PayMana { spell, .. }
            | DecisionDetail::ManaStep { spell, .. } = &d.detail
            {
                // The spell being cast or resolving, on the stack (CR 601.2a).
                assert_eq!(spell.zone, "Stack", "{d:?}");
            }
            if spells.iter().any(|(_, tag)| *tag == d.tag) {
                seen.entry(d.tag.clone())
                    .or_insert_with(|| (d.clone(), PublicSummary::of_new(&new)));
            }
            let s = new.state();
            let mine = s.turn().active().0 == d.player && s.stack().is_empty();
            let choice = match d.tag.as_str() {
                "Priority" if mine => spells
                    .iter()
                    .filter(|(_, tag)| !seen.contains_key(*tag))
                    .find_map(|(name, _)| option(&d, &format!("Cast {name}")))
                    .or_else(|| option(&d, "Play "))
                    .unwrap_or(0),
                "ChooseTarget" => {
                    option(&d, &format!("Target {}", PlayerId(1 - d.player))).unwrap_or(0)
                }
                // A name in the deck: Test Consult reveals only down to it.
                "ChooseName" => option(&d, "Name Test Swamp").unwrap_or(0),
                _ => 0,
            };
            apply(&mut old, &mut new, choice);
        }
        let first = |tag: &str| seen.get(tag).unwrap_or_else(|| panic!("no {tag}")).clone();

        // Modes: the spell by name and place; Test Command's two modes
        // without a creature to destroy (CR 700.2a), in ascending order.
        let (mode, _) = first("ChooseMode");
        assert_eq!(
            mode.detail,
            DecisionDetail::ChooseMode {
                spell: obj("Test Command", "Stack", 0),
                modes: vec![Some(1), Some(2)],
            }
        );

        // The search: every card of the library, top first, the top one at
        // index 0 (CR 701.23a).
        let (search, at) = first("ChooseCard");
        let me = usize::from(search.player);
        let zone = format!("Library({})", PlayerId(search.player));
        let library: Vec<Option<ObjRef>> = at.players[me]
            .library
            .iter()
            .rev()
            .enumerate()
            .map(|(i, name)| Some(obj(name, &zone, i)))
            .collect();
        assert!(!library.is_empty());
        assert_eq!(
            search.detail,
            DecisionDetail::ChooseCard {
                source: obj("Test Tutor", "Stack", 0),
                purpose: "Search".to_owned(),
                cards: library,
            }
        );

        // Whether to pay for Test Tax (CR 118.12a): asked of its target.
        let (unless, _) = first("Optional");
        assert_eq!(unless.labels, ["Don't pay", "Pay"]);
        assert_eq!(
            unless.detail,
            DecisionDetail::Optional {
                source: obj("Test Tax", "Stack", 0),
                kind: "PayUnless".to_owned(),
            }
        );

        // One mana of any color from the resolving Test Prism: W, U, B, R,
        // G (CR 106.4).
        let (mana, _) = first("ChooseMana");
        assert_eq!(
            mana.detail,
            DecisionDetail::ChooseMana {
                source: obj("Test Prism", "Stack", 0),
                options: (0..5)
                    .map(|c| {
                        let mut bag = [0; 6];
                        bag[c] = 1;
                        bag
                    })
                    .collect(),
            }
        );

        // Every card of the pool by name, then a card not in this game,
        // asked by the resolving Test Consult (CR 201.4).
        let (name, _) = first("ChooseName");
        let mut names: Vec<Option<String>> =
            E3_CARDS.iter().map(|n| Some((*n).to_owned())).collect();
        names.push(None);
        assert_eq!(
            name.detail,
            DecisionDetail::ChooseName {
                source: obj("Test Consult", "Stack", 0),
                names,
            }
        );
    }

    /// The old engine's name choice lists the hidden definitions of the basic
    /// land types a card gives (Test Moon, Test Crypt); the parity view
    /// leaves them out, and an option of the old engine maps to the same
    /// name in mettle-core's, a hidden one to the name not in this game
    /// (plan E4d, Task 9).
    #[test] // CR 201.4
    fn name_choices_leave_out_the_old_engines_hidden_land_types() {
        let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
        let cycle =
            ["Test Swamp", "Test Island", "Test Swamp", "Test Consult"].map(|n| def(&cards, n));
        let deck: Vec<u32> = (0..40).map(|i| cycle[i % cycle.len()]).collect();
        let (mut old, mut new) = games(&cards, &[deck.clone(), deck], 7);
        let hidden = |old: &kiln_engine::Game| match old.pending().map(|d| &d.kind) {
            Some(kiln_engine::DecisionKind::ChooseName { names, .. }) => names
                .iter()
                .enumerate()
                .filter(|(_, n)| {
                    n.is_some_and(|d| old.card_pool().get(d).name.ends_with("(intrinsic)"))
                })
                .map(|(i, _)| i as u32)
                .collect::<Vec<u32>>(),
            _ => Vec::new(),
        };
        let mut checked = false;
        for _ in 0..4000 {
            if new.result().is_some() {
                break;
            }
            let d = snapshot(&old, &new);
            let choice = match d.tag.as_str() {
                "Priority" if new.state().stack().is_empty() => option(&d, "Cast Test Consult")
                    .or_else(|| option(&d, "Play "))
                    .unwrap_or(0),
                "ChooseTarget" => {
                    option(&d, &format!("Target {}", PlayerId(1 - d.player))).unwrap_or(0)
                }
                "ChooseName" => {
                    // Two hidden definitions (Mountain, Swamp) in the old list.
                    let hid = hidden(&old);
                    assert_eq!(hid.len(), 2, "{d:?}");
                    let DecisionDetail::ChooseName { names, .. } = &d.detail else {
                        panic!("{d:?}")
                    };
                    assert_eq!(
                        names.len() + 2,
                        old.pending()
                            .map_or(0, kiln_engine::PendingDecision::option_count)
                    );
                    // A hidden definition is the name not in this game.
                    let last = u32::try_from(names.len() - 1).expect("a few names");
                    assert_eq!(new_option_for_old(&old, hid[0]), last);
                    assert_eq!(new_option_for_old(&old, hid[1]), last);
                    // Visible options keep their place minus the hidden ones before.
                    let swamp = option(&d, "Name Test Swamp").expect("Test Swamp");
                    let old_swamp = (0..old
                        .pending()
                        .map_or(0, kiln_engine::PendingDecision::option_count))
                        .find(|i| old.option_label(*i).as_deref() == Some("Name Test Swamp"))
                        .and_then(|i| u32::try_from(i).ok())
                        .expect("Test Swamp in the old list");
                    assert_eq!(new_option_for_old(&old, old_swamp), swamp);
                    checked = true;
                    old_swamp
                }
                _ => 0,
            };
            apply(&mut old, &mut new, choice);
            if checked {
                // Both go on from the same name.
                snapshot(&old, &new);
                break;
            }
        }
        assert!(checked, "no name was chosen");
    }

    /// Q55: an ability reference names its definition and face; one of
    /// another definition or face is not the source's, even with the same slot.
    #[test]
    fn new_ability_index_checks_the_card_and_face() {
        let cards = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
        let swamp = def(&cards, "Test Swamp");
        let (_, new) = games(&cards, &[vec![swamp; 40], vec![swamp; 40]], 7);
        let s = new.state();
        let source = *s
            .zone(mettle_core::ZoneId::Hand(PlayerId(0)))
            .first()
            .expect("an opening hand");
        let card = s.object(source).expect("a card in hand").card();
        let slot = new.pool().get(card).front().mana_abilities()[0].slot;
        let r = mettle_core::AbilityRef {
            card,
            face: 0,
            slot,
        };
        assert_eq!(new_ability_index(&new, source, r), 0);
        let plains = mettle_core::DefId(def(&cards, "Test Plains"));
        assert_eq!(
            new_ability_index(&new, source, mettle_core::AbilityRef { card: plains, ..r }),
            u8::MAX
        );
        assert_eq!(
            new_ability_index(&new, source, mettle_core::AbilityRef { face: 1, ..r }),
            u8::MAX
        );
    }

    /// The seats' decks cycle through `cycle` (names of the E3b pool).
    fn cycle_deck(cards: &CardSets, cycle: &[&str]) -> Vec<u32> {
        let ids: Vec<u32> = cycle.iter().map(|n| def(cards, n)).collect();
        (0..40).map(|i| ids[i % ids.len()]).collect()
    }

    /// The pilot of the two tests below, on its turn with an empty stack: an
    /// activation of `activate` if one is offered, else a land, else the first
    /// of `casts` that is offered; on the other player's turn, a Test Will
    /// over a spell on the stack; otherwise the first option.
    fn pilot(
        new: &mettle_core::Game,
        d: &DecisionSnapshot,
        activate: &[&str],
        casts: &[&str],
    ) -> u32 {
        if d.tag != "Priority" {
            return 0;
        }
        let s = new.state();
        if s.turn().active().0 == d.player && s.stack().is_empty() {
            activate
                .iter()
                .find_map(|a| option(d, &format!("Activate {a}")))
                .or_else(|| option(d, "Play "))
                .or_else(|| casts.iter().find_map(|c| option(d, &format!("Cast {c}"))))
                .unwrap_or(0)
        } else if s.turn().active().0 != d.player && !s.stack().is_empty() {
            option(d, "Cast Test Will").unwrap_or(0)
        } else {
            0
        }
    }

    /// Games of E3b cards, played to the end of the turn limit in both
    /// engines; at each decision the two snapshots agree ([`snapshot`]). The
    /// first decision of each kind the E3b plan adds is kept: the cost to cast
    /// for (CR 601.2b), X (CR 107.3a), how to pay a hybrid or Phyrexian
    /// symbol (CR 601.2b, 107.4e, 107.4f), whether to kick (CR 702.33a), and
    /// the actions that activate abilities (CR 602.2, 605.3a).
    #[test]
    fn new_decisions_snapshot_alike() {
        let cards = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(
            &cards,
            &[
                "Test Island",
                "Test Island",
                "Test Will",
                "Test Island",
                "Test Probe",
                "Test Mountain",
                "Test Fireball",
                "Test Island",
                "Test Kicker Bolt",
                "Test Totem",
                "Test Rock",
                "Test Signet",
                "Test Mountain",
                "Test Island",
                "Test Flare",
                // Blue, and never cast by the pilot: Test Will's other blue card.
                "Test Insight",
                "Test Island",
            ],
        );
        let keys = [
            "ChooseCost",
            "ChooseNumber",
            "ChooseSymbolPay",
            "Kicker",
            "Activate",
            "ActivateMana",
        ];
        let mut seen: BTreeMap<&str, DecisionSnapshot> = BTreeMap::new();
        for seed in 0..60 {
            if seen.len() == keys.len() {
                break;
            }
            let (mut old, mut new) = games(&cards, &[deck.clone(), deck.clone()], seed);
            while new.result().is_none() {
                let d = snapshot(&old, &new);
                let mut kinds = Vec::new();
                match &d.detail {
                    DecisionDetail::ChooseCost { .. } => kinds.push("ChooseCost"),
                    DecisionDetail::ChooseNumber { .. } => kinds.push("ChooseNumber"),
                    DecisionDetail::ChooseSymbolPay { .. } => kinds.push("ChooseSymbolPay"),
                    DecisionDetail::Optional { kind, .. } if kind == "Kicker" => {
                        kinds.push("Kicker");
                    }
                    DecisionDetail::Priority { actions } => {
                        for a in actions {
                            match a {
                                ActionSnapshot::Activate { .. } => kinds.push("Activate"),
                                ActionSnapshot::ActivateMana { source, .. }
                                    if source.name != "Test Island"
                                        && source.name != "Test Mountain" =>
                                {
                                    kinds.push("ActivateMana");
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                for k in kinds {
                    seen.entry(k).or_insert_with(|| d.clone());
                }
                let choice = pilot(
                    &new,
                    &d,
                    &["Test Totem"],
                    &[
                        "Test Probe",
                        "Test Fireball",
                        "Test Kicker Bolt",
                        "Test Flare",
                        "Test Totem",
                        "Test Rock",
                        "Test Signet",
                    ],
                );
                apply(&mut old, &mut new, choice);
                assert_eq!(
                    PublicSummary::of_old(&old),
                    PublicSummary::of_new(&new),
                    "seed {seed}"
                );
            }
        }
        let first = |k: &str| seen.get(k).unwrap_or_else(|| panic!("no {k}")).clone();

        // Which cost: Test Will's mana cost or its alternative (the 0th).
        let cost = first("ChooseCost");
        assert_eq!(
            cost.detail,
            DecisionDetail::ChooseCost {
                spell: obj("Test Will", "Stack", 1),
                options: vec!["Normal".to_owned(), "Alternative(0)".to_owned()],
            }
        );
        assert_eq!(cost.labels, ["Pay the mana cost", "Pay alternative cost 1"]);
        // X is always asked: option i is X = i.
        let x = first("ChooseNumber");
        let DecisionDetail::ChooseNumber { source, min, max } = &x.detail else {
            panic!("{x:?}")
        };
        assert_eq!(
            (source.name.as_str(), source.zone.as_str(), *min),
            ("Test Fireball", "Stack", 0)
        );
        assert_eq!(x.labels.len(), usize::try_from(*max).unwrap_or(0) + 1);
        assert_eq!(x.labels[0], "Choose 0");
        // A Phyrexian symbol: mana or 2 life.
        let pay = first("ChooseSymbolPay");
        assert!(
            matches!(&pay.detail, DecisionDetail::ChooseSymbolPay { spell, symbol, options }
                if spell.name == "Test Probe" && symbol == "{U/P}"
                    && options == &["Mana(Blue)", "TwoLife"]),
            "{pay:?}"
        );
        assert_eq!(pay.labels, ["Pay {U/P} with {U}", "Pay {U/P} with 2 life"]);
        // The kicker: option 0 declines.
        let kicker = first("Kicker");
        assert_eq!(kicker.labels, ["Don't kick", "Kick"]);
        assert_eq!(
            kicker.detail,
            DecisionDetail::Optional {
                source: obj("Test Kicker Bolt", "Stack", 0),
                kind: "Kicker".to_owned(),
            }
        );
        // Activations are offered by index: a Test Totem's two abilities
        // (activated abilities 1 and 2), a mana ability of Test Rock, Signet.
        let DecisionDetail::Priority { actions } = &first("Activate").detail else {
            panic!("a priority decision")
        };
        assert!(actions.iter().any(|a| matches!(a,
            ActionSnapshot::Activate { source, ability: 0 } if source.name == "Test Totem")));
        let mana = first("ActivateMana");
        assert!(
            mana.labels
                .iter()
                .any(|l| l.starts_with("Tap Test Rock for ")
                    || l.starts_with("Activate Test Signet for ")),
            "{:?}",
            mana.labels
        );
    }

    /// An ability on the stack is named by its definition and has the
    /// ability's index; the same holds after its source is gone (Test Fetch
    /// sacrifices itself as a cost, CR 602.2b, 113.7a).
    #[test]
    fn stack_summaries_name_the_ability() {
        let cards = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(
            &cards,
            &[
                "Test Island",
                "Test Fetch",
                "Test Island",
                "Test Totem",
                "Test Island",
                "Test Island",
            ],
        );
        let mut found: BTreeMap<String, (StackSummary, PublicSummary)> = BTreeMap::new();
        for seed in 0..30 {
            if found.len() == 2 {
                break;
            }
            let (mut old, mut new) = games(&cards, &[deck.clone(), deck.clone()], seed);
            while new.result().is_none() {
                let d = snapshot(&old, &new);
                let (at_old, at_new) = (PublicSummary::of_old(&old), PublicSummary::of_new(&new));
                assert_eq!(at_old, at_new, "seed {seed}");
                for item in at_new.stack.iter().filter(|i| i.ability.is_some()) {
                    found
                        .entry(item.name.clone())
                        .or_insert_with(|| (item.clone(), at_new.clone()));
                }
                let choice = pilot(
                    &new,
                    &d,
                    &["Test Fetch", "Test Totem ability 2"],
                    &["Test Totem"],
                );
                apply(&mut old, &mut new, choice);
            }
        }
        let (fetch, at) = found
            .get("Test Fetch")
            .unwrap_or_else(|| panic!("no Fetch"))
            .clone();
        assert_eq!(fetch.ability, Some(0));
        // The Fetch is gone from the battlefield, but the ability is named.
        assert!(at.battlefield.iter().all(|p| p.name != "Test Fetch"));
        let (totem, _) = found
            .get("Test Totem")
            .unwrap_or_else(|| panic!("no Totem"))
            .clone();
        assert_eq!(totem.ability, Some(1));
        assert_eq!(totem.modes, Vec::<u8>::new());
    }

    /// A sacrificed Test Petal asks its color from the graveyard it went to
    /// (CR 400.7j, S4 of plan E4g): both engines' snapshots agree, by place,
    /// and a source still on the battlefield is compared by place too.
    #[test]
    fn a_sacrificed_sources_choose_mana_compares_equal() {
        let cards = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(&cards, &["Test Petal", "Test Island", "Test Prism"]);
        let (mut old, mut new) = games(&cards, &[deck.clone(), deck], 7);
        let (mut graveyard_seen, mut stack_seen) = (false, false);
        while new.result().is_none() && !(graveyard_seen && stack_seen) {
            let d = snapshot(&old, &new);
            let s = new.state();
            let mine = s.turn().active().0 == d.player && s.stack().is_empty();
            let choice = if d.tag == "Priority" && mine {
                option(&d, "Activate Test Petal")
                    .or_else(|| option(&d, "Play "))
                    .or_else(|| option(&d, "Cast Test Petal"))
                    .or_else(|| option(&d, "Cast Test Prism"))
                    .unwrap_or(0)
            } else {
                0
            };
            if let DecisionDetail::ChooseMana { source, .. } = &d.detail {
                if source.name == "Test Petal" {
                    assert!(source.zone.starts_with("Graveyard"), "{d:?}");
                    graveyard_seen = true;
                } else {
                    stack_seen = true;
                    // Test Prism resolving: on the stack, by place.
                    assert_eq!(source.zone, "Stack", "{d:?}");
                }
            }
            apply(&mut old, &mut new, choice);
        }
        assert!(
            graveyard_seen && stack_seen,
            "{graveyard_seen} {stack_seen}"
        );
    }

    /// The pilot of the E4a tests below: on its turn with an empty stack, a
    /// land, else the first of `casts` offered; attacks with every creature
    /// it may (the first player offered); blocks with every creature that
    /// can (the first attacker offered); the first target of `targets`'
    /// labels offered; otherwise the first option.
    fn creature_pilot(
        new: &mettle_core::Game,
        d: &DecisionSnapshot,
        casts: &[&str],
        targets: &[&str],
    ) -> u32 {
        let s = new.state();
        let mine = s.turn().active().0 == d.player && s.stack().is_empty();
        match &d.detail {
            DecisionDetail::Priority { .. } if mine && s.turn().step().is_main() => {
                option(d, "Play ")
                    .or_else(|| casts.iter().find_map(|c| option(d, &format!("Cast {c}"))))
                    .unwrap_or(0)
            }
            DecisionDetail::DeclareAttacker { targets, .. } => {
                targets.iter().position(Option::is_some).map_or(0, index)
            }
            DecisionDetail::DeclareBlocker { attackers, .. } => {
                attackers.iter().position(Option::is_some).map_or(0, index)
            }
            DecisionDetail::ChooseTarget { .. } => targets
                .iter()
                .find_map(|t| option(d, &format!("Target {t}")))
                .unwrap_or(0),
            _ => 0,
        }
    }

    fn index(i: usize) -> u32 {
        u32::try_from(i).unwrap_or(0)
    }

    /// Games of E4a creatures in both engines, every creature attacking and
    /// blocking whenever it may: at each decision the snapshots agree, and
    /// so do the states. The first decision of each combat kind is kept:
    /// whether a creature attacks and whom (CR 508.1a), whether one blocks
    /// and what (CR 509.1a), where one point of combat damage goes (CR
    /// 510.1c), and which legendary permanent stays (CR 704.5j).
    #[test]
    fn combat_decisions_snapshot_alike() {
        let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(
            &cards,
            &[
                "Test Forest",
                "Test Plains",
                "Test Bear",
                "Test Forest",
                "Test Champion",
                "Test Plains",
                "Test Rhino",
                "Test Forest",
                "Test Champion",
                "Test Ogre",
                "Test Mountain",
            ],
        );
        let casts = ["Test Champion", "Test Rhino", "Test Ogre", "Test Bear"];
        let keys = [
            "DeclareAttacker",
            "DeclareBlocker",
            "AssignDamage",
            "LegendRule",
        ];
        let mut seen: BTreeMap<&str, (DecisionSnapshot, PublicSummary)> = BTreeMap::new();
        for seed in 0..40 {
            if seen.len() == keys.len() {
                break;
            }
            let (mut old, mut new) = games(&cards, &[deck.clone(), deck.clone()], seed);
            while new.result().is_none() {
                let d = snapshot(&old, &new);
                if let Some(k) = keys.iter().find(|k| **k == d.tag) {
                    seen.entry(k)
                        .or_insert_with(|| (d.clone(), PublicSummary::of_new(&new)));
                }
                let choice = creature_pilot(&new, &d, &casts, &[]);
                apply(&mut old, &mut new, choice);
                assert_eq!(
                    PublicSummary::of_old(&old),
                    PublicSummary::of_new(&new),
                    "seed {seed}"
                );
            }
        }
        let first = |k: &str| seen.get(k).unwrap_or_else(|| panic!("no {k}")).clone();
        let on_battlefield = |at: &PublicSummary, r: &ObjRef| {
            r.zone == "Battlefield"
                && at
                    .battlefield
                    .get(r.index)
                    .is_some_and(|p| p.name == r.name)
        };

        // An attacker: no attack (option 0), then the one other player
        // (CR 508.1a, CR 508.1b); no planeswalker in E4a (decided 13).
        let (attack, at) = first("DeclareAttacker");
        let DecisionDetail::DeclareAttacker { creature, targets } = &attack.detail else {
            panic!("{attack:?}")
        };
        assert!(on_battlefield(&at, creature), "{attack:?}");
        assert_eq!(targets, &[None, Some(1 - attack.player)]);
        assert_eq!(
            attack.labels,
            [
                format!("{} doesn't attack", creature.name),
                format!("{} attacks {}", creature.name, PlayerId(1 - attack.player)),
            ]
        );
        // A blocker: no block when legal, then attackers by place (CR 509.1a).
        let (block, at) = first("DeclareBlocker");
        let DecisionDetail::DeclareBlocker {
            creature,
            attackers,
        } = &block.detail
        else {
            panic!("{block:?}")
        };
        assert!(on_battlefield(&at, creature), "{block:?}");
        assert_eq!(attackers.first(), Some(&None));
        assert!(attackers.len() > 1, "{block:?}");
        for a in attackers.iter().flatten() {
            assert!(on_battlefield(&at, a), "{block:?}");
            assert!(at.battlefield[a.index].attacking.is_some(), "{block:?}");
        }
        // One point of damage: its source, what is left, and each
        // recipient by place, a blocker before the player (CR 510.1c,
        // CR 702.19b).
        let (assign, at) = first("AssignDamage");
        let DecisionDetail::AssignDamage {
            source,
            remaining,
            recipients,
        } = &assign.detail
        else {
            panic!("{assign:?}")
        };
        assert!(on_battlefield(&at, source), "{assign:?}");
        assert!(*remaining > 0);
        assert_eq!(recipients.len(), assign.labels.len());
        assert!(
            recipients.iter().any(|r| matches!(r, TargetRef::Object(b)
                if on_battlefield(&at, b) && at.battlefield[b.index].blocking.as_ref() == Some(source))),
            "{assign:?}"
        );
        // The legend rule: the same player's two Test Champions, in
        // battlefield order (CR 704.5j).
        let (legend, at) = first("LegendRule");
        let DecisionDetail::LegendRule { candidates } = &legend.detail else {
            panic!("{legend:?}")
        };
        assert_eq!(candidates.len(), 2);
        assert!(candidates[0].index < candidates[1].index);
        for c in candidates {
            assert_eq!(c.name, "Test Champion");
            assert!(on_battlefield(&at, c), "{legend:?}");
            assert_eq!(at.battlefield[c.index].controller, legend.player);
        }
        assert_eq!(
            legend.labels,
            ["Keep Test Champion [1]", "Keep Test Champion [2]"]
        );
    }

    /// Games of E4a cards with counters, tokens and combat, seeds 0 to 39 in
    /// both engines: +1/+1 counters go on a creature of the caster's, -1/-1
    /// counters on the other player's Test Rhino, Test Battery's ability is
    /// activated when nothing else is done, and every creature attacks and
    /// blocks whenever it may. `each` gets the seed and both games after
    /// every answer; once it returns true, the games stop at the end of
    /// that one.
    fn creature_games(mut each: impl FnMut(u64, &kiln_engine::Game, &mettle_core::Game) -> bool) {
        let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(
            &cards,
            &[
                "Test Forest",
                "Test Swamp",
                "Test Bear",
                "Test Mountain",
                "Test Growth Counter",
                "Test Forest",
                "Test Treasure Maker",
                "Test Swamp",
                "Test Wither",
                "Test Battery",
                "Test Ogre",
                "Test Mountain",
                "Test Forest",
                "Test Rhino",
            ],
        );
        let mut stop = false;
        for seed in 0..40 {
            if stop {
                break;
            }
            let (mut old, mut new) = games(&cards, &[deck.clone(), deck.clone()], seed);
            while new.result().is_none() {
                let d = snapshot(&old, &new);
                // +1/+1 counters go on a creature of the caster's; -1/-1
                // counters on the other player's Test Rhino, the one
                // creature here they leave alive (CR 704.5f), so Test
                // Wither is cast only when there is one.
                let them = PlayerId(1 - d.player);
                let rhino = PublicSummary::of_new(&new)
                    .battlefield
                    .iter()
                    .any(|p| p.name == "Test Rhino" && p.controller == them.0);
                let casts: Vec<&str> = [
                    "Test Growth Counter",
                    "Test Wither",
                    "Test Treasure Maker",
                    "Test Battery",
                    "Test Rhino",
                    "Test Ogre",
                    "Test Bear",
                ]
                .into_iter()
                .filter(|c| rhino || *c != "Test Wither")
                .collect();
                let wither = matches!(&d.detail, DecisionDetail::ChooseTarget { spell, .. }
                    if spell.name == "Test Wither");
                let targets = if wither {
                    vec![format!("Test Rhino ({them})")]
                } else {
                    let me = PlayerId(d.player);
                    vec![format!("Test Ogre ({me})"), format!("Test Bear ({me})")]
                };
                let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
                let mut choice = creature_pilot(&new, &d, &casts, &targets);
                if d.tag == "Priority" && choice == 0 && new.state().stack().is_empty() {
                    choice = option(&d, "Activate Test Battery ability 1").unwrap_or(0);
                }
                apply(&mut old, &mut new, choice);
                stop |= each(seed, &old, &new);
            }
        }
    }

    /// Games of E4a cards with counters, tokens and combat: at each decision
    /// both states agree, on the battlefield's power and toughness, counters,
    /// tokens, attackers and blockers too (decided 15); and each of these
    /// shows up.
    #[test] // CR 122.1, CR 111.1, CR 506.2, CR 506.3, CR 613.4c
    fn summaries_show_creatures() {
        let mut seen: BTreeMap<&str, PermanentSummary> = BTreeMap::new();
        creature_games(|seed, old, new| {
            let (o, n) = (PublicSummary::of_old(old), PublicSummary::of_new(new));
            assert_eq!(o, n, "seed {seed}");
            for p in n.battlefield {
                let mut keys = Vec::new();
                for (kind, _) in &p.counters {
                    keys.push(match kind.as_str() {
                        "+1/+1" => "+1/+1",
                        "-1/-1" => "-1/-1",
                        "charge" => "charge",
                        _ => "other counter",
                    });
                }
                if p.token {
                    keys.push("token");
                }
                if p.attacking.is_some() {
                    keys.push("attacking");
                }
                if p.blocking.is_some() {
                    keys.push("blocking");
                }
                if p.name == "Test Bear" && p.power != Some(2) {
                    keys.push("changed power");
                }
                for k in keys {
                    seen.entry(k).or_insert_with(|| p.clone());
                }
            }
            seen.len() == 7
        });
        let first = |k: &str| {
            seen.get(k)
                .unwrap_or_else(|| panic!("no {k}: {seen:?}"))
                .clone()
        };
        assert!(!seen.contains_key("other counter"), "{seen:?}");
        // Two +1/+1 counters: power and toughness with them (CR 613.4c).
        let grown = first("+1/+1");
        assert_eq!(grown.counters, [("+1/+1".to_owned(), 2)]);
        let printed = |name: &str| match name {
            "Test Bear" => (2, 2),
            "Test Ogre" => (3, 2),
            "Test Rhino" => (4, 3),
            other => panic!("{other}"),
        };
        let (p, t) = printed(&grown.name);
        assert_eq!((grown.power, grown.toughness), (Some(p + 2), Some(t + 2)));
        let withered = first("-1/-1");
        assert_eq!(withered.counters, [("-1/-1".to_owned(), 2)]);
        assert_eq!(
            (withered.name.as_str(), withered.power, withered.toughness),
            ("Test Rhino", Some(2), Some(1))
        );
        let charged = first("charge");
        assert_eq!(charged.name, "Test Battery");
        assert_eq!((charged.power, charged.toughness), (None, None));
        let changed = first("changed power");
        assert_ne!(changed.counters, []);
        // A Treasure is a token (CR 111.1), with no power.
        let token = first("token");
        assert_eq!(
            (token.name.as_str(), token.power, token.counters.len()),
            ("Treasure", None, 0)
        );
        // An attacker shows the player it attacks; a blocker the attacker
        // it blocks, by place (K11).
        let attacker = first("attacking");
        assert!(attacker.attacking.is_some_and(|p| p != attacker.controller));
        let blocker = first("blocking");
        let blocked = blocker.blocking.unwrap_or_else(|| panic!("a blocker"));
        assert_eq!(blocked.zone, "Battlefield");
    }

    /// The battlefield as the summaries showed it until plan E4b: what
    /// seat 0's view shows of each permanent (plan E4a, decided 15), read
    /// for every summary. The summaries now read the engines directly
    /// (plan E4b, Task 1) and must say the same.
    fn battlefield_from_view_old(g: &kiln_engine::Game) -> Vec<PermanentSummary> {
        let view = g.view(PlayerId(0));
        g.objects_in(kiln_engine::ZoneId::Battlefield)
            .into_iter()
            .filter_map(|id| {
                let o = g.object(id)?;
                let seen = view.object(id)?;
                Some(PermanentSummary {
                    name: old_name(g, id),
                    owner: o.owner.0,
                    controller: o.controller.0,
                    tapped: o.tapped,
                    damage: o.damage,
                    power: seen.power,
                    toughness: seen.toughness,
                    counters: sorted_counters(
                        seen.counters
                            .iter()
                            .map(|(k, n)| (old_counter_name(*k), *n)),
                    ),
                    token: seen.token,
                    attacking: seen.attacking.map(|p| p.0),
                    blocking: seen.blocking.map(|a| old_ref(g, a)),
                })
            })
            .collect()
    }

    /// [`battlefield_from_view_old`] for mettle-core.
    fn battlefield_from_view_new(g: &mettle_core::Game) -> Vec<PermanentSummary> {
        let s = g.state();
        let view = g.view(PlayerId(0));
        s.zone(mettle_core::ZoneId::Battlefield)
            .iter()
            .filter_map(|id| {
                let o = s.object(*id)?;
                let seen = view.object(*id)?;
                Some(PermanentSummary {
                    name: new_name(g, *id),
                    owner: o.owner().0,
                    controller: o.controller().0,
                    tapped: o.tapped(),
                    damage: o.damage(),
                    power: seen.power,
                    toughness: seen.toughness,
                    counters: sorted_counters(
                        seen.counters.iter().map(|(k, n)| (k.name().to_owned(), *n)),
                    ),
                    token: seen.token,
                    attacking: seen.attacking.map(|p| p.0),
                    blocking: seen.blocking.map(|a| new_ref(g, a)),
                })
            })
            .collect()
    }

    /// Plan E4b, Task 1: in the games of [`summaries_show_creatures`], with
    /// counters, tokens, attackers and blockers on the battlefield, each
    /// engine's summary is the one built from seat 0's view.
    #[test] // CR 122.1, CR 111.1, CR 506.2, CR 506.3, CR 613.4c
    fn summaries_are_the_same_as_from_the_view() {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        creature_games(|seed, old, new| {
            let (o, n) = (PublicSummary::of_old(old), PublicSummary::of_new(new));
            assert_eq!(o.battlefield, battlefield_from_view_old(old), "seed {seed}");
            assert_eq!(n.battlefield, battlefield_from_view_new(new), "seed {seed}");
            for p in &n.battlefield {
                if !p.counters.is_empty() {
                    seen.insert("counters");
                }
                if p.power.is_some() {
                    seen.insert("power");
                }
                if p.token {
                    seen.insert("token");
                }
                if p.attacking.is_some() {
                    seen.insert("attacking");
                }
                if p.blocking.is_some() {
                    seen.insert("blocking");
                }
            }
            seen.len() == 5
        });
        assert_eq!(seen.len(), 5, "{seen:?}");
    }

    /// Test Treasure Maker's Treasures (CR 111.10a): one is activated at
    /// priority, sacrificing itself as its cost, and its color is asked from
    /// the graveyard the token is in until state-based actions (CR 400.7j,
    /// CR 704.5d; S4 of plan E4g): the snapshots agree, by place.
    #[test] // CR 111.10a, CR 106.4, CR 605.3b
    fn a_treasures_color_choice_snapshots_alike() {
        let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(
            &cards,
            &["Test Mountain", "Test Treasure Maker", "Test Mountain"],
        );
        let (mut old, mut new) = games(&cards, &[deck.clone(), deck], 7);
        let mut asked = None;
        while new.result().is_none() && asked.is_none() {
            let d = snapshot(&old, &new);
            if let DecisionDetail::ChooseMana { .. } = &d.detail {
                asked = Some(d.clone());
            }
            let s = new.state();
            let mine = s.turn().active().0 == d.player && s.stack().is_empty();
            let choice = if d.tag == "Priority" && mine && s.turn().step().is_main() {
                option(&d, "Activate Treasure")
                    .or_else(|| option(&d, "Play "))
                    .or_else(|| option(&d, "Cast Test Treasure Maker"))
                    .unwrap_or(0)
            } else {
                0
            };
            apply(&mut old, &mut new, choice);
        }
        let asked = asked.unwrap_or_else(|| panic!("no Treasure was activated"));
        let DecisionDetail::ChooseMana { source, options } = asked.detail else {
            panic!("{asked:?}");
        };
        assert_eq!(
            (source.name.as_str(), source.zone.as_str()),
            ("Treasure", "Graveyard(P1)")
        );
        let colors: Vec<[u8; 6]> = (0..5)
            .map(|c| {
                let mut bag = [0; 6];
                bag[c] = 1;
                bag
            })
            .collect();
        assert_eq!(options, colors);
    }

    #[test] // decided 15
    fn counters_are_listed_by_kind_name() {
        let named = |kinds: &[(&str, u32)]| -> Vec<(String, u32)> {
            sorted_counters(kinds.iter().map(|(k, n)| ((*k).to_owned(), *n)))
        };
        assert_eq!(
            named(&[("charge", 1), ("-1/-1", 2), ("+1/+1", 3)]),
            [
                ("+1/+1".to_owned(), 3),
                ("-1/-1".to_owned(), 2),
                ("charge".to_owned(), 1)
            ]
        );
    }

    #[test] // decided 13
    #[should_panic(expected = "decided 13")]
    fn an_old_attack_on_a_planeswalker_is_an_error() {
        let pw = mettle_types::ObjectId {
            index: 4,
            generation: 0,
        };
        let _ = old_attack_targets(&[None, Some(PlayerId(1))], &[pw]);
    }

    /// Games of Test Mourners in both engines (plan E4b), every creature
    /// attacking and blocking whenever it may: a creature dying triggers
    /// each other Mourner (CR 603.10a), so a player with two of them puts
    /// two triggers on the stack in the order they choose (CR 603.3b). At
    /// each decision the snapshots agree, and so do the states; the first
    /// order decision is kept.
    #[test] // CR 603.3b, CR 603.10a, plan E4b decided 22
    fn trigger_decisions_snapshot_alike() {
        let cards = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(
            &cards,
            &[
                "Test Swamp",
                "Test Mourner",
                "Test Swamp",
                "Test Mourner",
                "Test Swamp",
                "Test Bear",
                "Test Forest",
            ],
        );
        let casts = ["Test Mourner", "Test Bear"];
        let mut seen: Option<(DecisionSnapshot, PublicSummary)> = None;
        for seed in 0..40 {
            if seen.is_some() {
                break;
            }
            let (mut old, mut new) = games(&cards, &[deck.clone(), deck.clone()], seed);
            while new.result().is_none() && seen.is_none() {
                let d = snapshot(&old, &new);
                if d.tag == "OrderTriggers" {
                    seen = Some((d.clone(), PublicSummary::of_new(&new)));
                }
                let choice = creature_pilot(&new, &d, &casts, &[]);
                apply(&mut old, &mut new, choice);
                assert_eq!(
                    PublicSummary::of_old(&old),
                    PublicSummary::of_new(&new),
                    "seed {seed}"
                );
            }
        }
        let (order, _) = seen.unwrap_or_else(|| panic!("no OrderTriggers"));
        // Each trigger by its ability's definition name and number (the old
        // index plus one), in the order they triggered; no decline.
        let DecisionDetail::OrderTriggers { triggers } = &order.detail else {
            panic!("{order:?}")
        };
        assert!(triggers.len() >= 2, "{order:?}");
        assert!(
            triggers
                .iter()
                .all(|t| *t == ("Test Mourner".to_owned(), 1)),
            "{order:?}"
        );
        assert_eq!(order.cr, "603.3b");
        assert_eq!(order.labels.len(), triggers.len());
        assert!(
            order
                .labels
                .iter()
                .all(|l| l == "Put Test Mourner ability 1 on the stack"),
            "{order:?}"
        );
    }

    /// Games of Test Heralds and Test Pingers in both engines (plan E4b):
    /// the Herald's enters trigger on the stack is marked triggered
    /// (CR 603.3), the Pinger's activated ability is not (CR 602.2), and
    /// both summaries agree on it.
    #[test] // CR 603.3, CR 602.2, plan E4b decided 22
    fn summaries_mark_triggered_abilities() {
        let cards = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_deck(
            &cards,
            &[
                "Test Plains",
                "Test Mountain",
                "Test Herald",
                "Test Plains",
                "Test Pinger",
                "Test Mountain",
            ],
        );
        let mut found: BTreeMap<String, StackSummary> = BTreeMap::new();
        // A trigger is on the stack before its controller chooses its
        // targets (CR 603.3d): only a sighting with them counts.
        let done = |found: &BTreeMap<String, StackSummary>| found.len() == 2;
        for seed in 0..40 {
            if done(&found) {
                break;
            }
            let (mut old, mut new) = games(&cards, &[deck.clone(), deck.clone()], seed);
            while new.result().is_none() && !done(&found) {
                let d = snapshot(&old, &new);
                let at = PublicSummary::of_new(&new);
                assert_eq!(PublicSummary::of_old(&old), at, "seed {seed}");
                for item in at.stack.iter().filter(|i| i.ability.is_some()) {
                    if item.triggered && item.targets.is_empty() {
                        continue;
                    }
                    found
                        .entry(item.name.clone())
                        .or_insert_with(|| item.clone());
                }
                let mut choice = creature_pilot(&new, &d, &["Test Herald", "Test Pinger"], &[]);
                if d.tag == "Priority" && choice == 0 && new.state().stack().is_empty() {
                    choice = option(&d, "Activate Test Pinger ability 1").unwrap_or(0);
                }
                apply(&mut old, &mut new, choice);
            }
        }
        let herald = found
            .get("Test Herald")
            .unwrap_or_else(|| panic!("no Herald trigger"));
        assert_eq!((herald.ability, herald.triggered), (Some(0), true));
        assert_eq!(herald.targets.len(), 1, "{herald:?}");
        let pinger = found
            .get("Test Pinger")
            .unwrap_or_else(|| panic!("no Pinger ability"));
        assert_eq!((pinger.ability, pinger.triggered), (Some(0), false));
    }

    /// Both engines' games with these decks and commanders (new DefIds), at
    /// 40 life.
    fn commander_games(
        cards: &CardSets,
        decks: &[Vec<u32>],
        commanders: &[Vec<u32>],
        seed: u64,
    ) -> (kiln_engine::Game, mettle_core::Game) {
        let old_of = |d: &Vec<u32>| d.iter().map(|i| cards.old_ids[*i as usize]).collect();
        let new_of = |d: &Vec<u32>| d.iter().map(|i| mettle_core::DefId(*i)).collect();
        let old = kiln_engine::Game::new(
            Arc::clone(&cards.old),
            &kiln_engine::GameSetup {
                rules: kiln_engine::GameRules {
                    starting_life: 40,
                    starting_hand_size: 7,
                    max_hand_size: 7,
                    turn_limit: Some(40),
                    log_events: true,
                },
                decks: decks.iter().map(old_of).collect(),
                seed,
                first_player: None,
                commanders: commanders.iter().map(old_of).collect(),
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let new = mettle_core::Game::new(
            Arc::clone(&cards.new),
            &mettle_core::GameSetup {
                rules: mettle_core::GameRules::commander(),
                options: mettle_core::GameOptions {
                    log_events: true,
                    limits: mettle_core::GameLimits {
                        max_turns: Some(40),
                        ..mettle_core::GameLimits::default()
                    },
                },
                decks: decks.iter().map(new_of).collect(),
                seed,
                first_player: None,
                commanders: commanders.iter().map(new_of).collect(),
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
        (old, new)
    }

    #[test] // CR 903.6, CR 408.3; plan E4f, decided 3
    fn the_summaries_carry_the_command_zone_and_the_commanders() {
        let cards = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
        let deck = vec![def(&cards, "Test Forest"); 40];
        let commanders = [
            vec![def(&cards, "Test Commander")],
            vec![
                def(&cards, "Test Partner Red"),
                def(&cards, "Test Partner Blue"),
            ],
        ];
        let (old, new) = commander_games(&cards, &[deck.clone(), deck], &commanders, 7);
        let s = PublicSummary::of_new(&new);
        assert_eq!(PublicSummary::of_old(&old), s);
        assert_eq!(
            s.command,
            ["Test Commander", "Test Partner Red", "Test Partner Blue"]
        );
        let entry = |name: &str, owner| CommanderSummary {
            name: name.to_owned(),
            owner,
            casts: 0,
            damage: vec![0, 0],
        };
        assert_eq!(
            s.commanders,
            [
                entry("Test Commander", 0),
                entry("Test Partner Red", 1),
                entry("Test Partner Blue", 1),
            ]
        );
    }

    /// P0 casts its commander, destroys it (CR 903.9a), takes the command
    /// zone, casts it again and puts it on top of its library (CR 903.9b).
    #[test] // CR 903.9a, CR 903.9b
    fn a_commander_zone_decision_has_the_same_detail_on_both_sides() {
        let cards = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
        let cycle = [
            "Test Forest",
            "Test Swamp",
            "Test Island",
            "Test Forest",
            "Test Murder",
            "Test Swamp",
            "Test Tuck",
            "Test Island",
        ]
        .map(|n| def(&cards, n));
        let deck: Vec<u32> = (0..40).map(|i| cycle[i % cycle.len()]).collect();
        let forests = vec![def(&cards, "Test Forest"); 40];
        let commanders = [vec![def(&cards, "Test Commander")], Vec::new()];
        let (mut old, mut new) = commander_games(&cards, &[deck, forests], &commanders, 7);
        let mut asked = Vec::new();
        while asked.len() < 2 {
            assert!(new.result().is_none(), "the game ended: {asked:?}");
            let d = snapshot(&old, &new);
            assert_eq!(PublicSummary::of_old(&old), PublicSummary::of_new(&new));
            let choice = match d.tag.as_str() {
                "Priority" if d.player == 0 => {
                    let spell = if asked.is_empty() {
                        "Cast Test Murder"
                    } else {
                        "Cast Test Tuck"
                    };
                    let there = !PublicSummary::of_new(&new).battlefield.is_empty()
                        && new.state().stack().is_empty()
                        && PublicSummary::of_new(&new)
                            .battlefield
                            .iter()
                            .any(|p| p.name == "Test Commander");
                    option(&d, "Cast Test Commander")
                        .or_else(|| option(&d, spell).filter(|_| there))
                        .or_else(|| option(&d, "Play "))
                        .unwrap_or(0)
                }
                "ChooseTarget" => d
                    .labels
                    .iter()
                    .position(|l| l.contains("Test Commander"))
                    .map_or(0, |i| i as u32),
                "CommanderZone" => {
                    let summary = PublicSummary::of_new(&new);
                    asked.push((d.clone(), summary));
                    1
                }
                _ => 0,
            };
            apply(&mut old, &mut new, choice);
        }
        let (died, _) = &asked[0];
        assert_eq!(died.cr, "903.9a");
        assert_eq!(
            died.detail,
            DecisionDetail::CommanderZone {
                commander: obj("Test Commander", "Graveyard(P1)", 0),
                to: "Graveyard(P1)".to_owned(),
            }
        );
        let (tucked, at) = &asked[1];
        assert_eq!(tucked.cr, "903.9b");
        assert!(
            matches!(
                &tucked.detail,
                DecisionDetail::CommanderZone { commander, to }
                    if commander.zone == "Battlefield" && to == "Library(P1)"
            ),
            "{:?}",
            tucked.detail
        );
        assert_eq!(at.commanders[0].casts, 2);
        assert_eq!(PublicSummary::of_old(&old), PublicSummary::of_new(&new));
    }

    /// After the mulligans, the player who does not start is asked which
    /// card of its opening hand to begin the game with (CR 103.6): `Stop`,
    /// then each Test Caverns of the hand by place, the first of them the
    /// decision's source. It begins with one, exiles a card of its hand for
    /// it, is asked again and stops; the starting player is never asked.
    #[test] // CR 103.6, CR 103.6a
    fn a_begin_on_battlefield_decision_has_the_same_detail_on_both_sides() {
        let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
        let cycle = ["Test Caverns", "Test Forest"].map(|n| def(&cards, n));
        let deck: Vec<u32> = (0..40).map(|i| cycle[i % cycle.len()]).collect();
        let (mut old, mut new) = games(&cards, &[deck.clone(), deck], 7);
        let starter = new.state().turn().starting_player().0;
        let mut asked = Vec::new();
        loop {
            let d = snapshot(&old, &new);
            assert_eq!(PublicSummary::of_old(&old), PublicSummary::of_new(&new));
            if d.tag == "Priority" {
                break;
            }
            let choice = match &d.detail {
                DecisionDetail::ChooseCard { purpose, .. } if purpose == "BeginOnBattlefield" => {
                    asked.push((d.clone(), PublicSummary::of_new(&new)));
                    // Begin with the first Caverns, then stop.
                    u32::from(asked.len() == 1)
                }
                // The card to exile: a Forest.
                DecisionDetail::ChooseCard { cards, .. } => cards
                    .iter()
                    .position(|c| c.as_ref().is_some_and(|c| c.name == "Test Forest"))
                    .map_or(0, |i| u32::try_from(i).unwrap_or(0)),
                _ => 0,
            };
            apply(&mut old, &mut new, choice);
        }
        assert_eq!(asked.len(), 2, "{asked:?}");
        for (d, s) in &asked {
            assert_ne!(d.player, starter);
            assert_eq!((d.tag.as_str(), d.cr.as_str()), ("ChooseCard", "103.6"));
            let zone = format!("Hand({})", PlayerId(d.player));
            let held: Vec<ObjRef> = s.players[usize::from(d.player)]
                .hand
                .iter()
                .enumerate()
                .filter(|(_, name)| *name == "Test Caverns")
                .map(|(i, name)| obj(name, &zone, i))
                .collect();
            let mut labels = vec!["Stop".to_owned()];
            labels.extend(
                held.iter()
                    .map(|_| "Begin the game with Test Caverns".to_owned()),
            );
            assert_eq!(d.labels, labels);
            assert_eq!(
                d.detail,
                DecisionDetail::ChooseCard {
                    source: held[0].clone(),
                    purpose: "BeginOnBattlefield".to_owned(),
                    cards: std::iter::once(None)
                        .chain(held.into_iter().map(Some))
                        .collect(),
                }
            );
        }
        // The first Caverns is on the battlefield with a luck counter, and a
        // Forest of the hand is exiled (CR 103.6a).
        let s = PublicSummary::of_new(&new);
        let caverns: Vec<&PermanentSummary> = s
            .battlefield
            .iter()
            .filter(|p| p.name == "Test Caverns")
            .collect();
        assert_eq!(caverns.len(), 1, "{s:?}");
        assert_eq!(caverns[0].counters, [("luck".to_owned(), 1)]);
        assert_eq!(s.exile, ["Test Forest"], "{s:?}");
    }

    /// Plays both games, each decision and state the same in both, with
    /// `choose` picking each option, until it returns `None`: that decision
    /// and the state then. `None` when the game ends first or after `limit`
    /// decisions.
    fn drive(
        old: &mut kiln_engine::Game,
        new: &mut mettle_core::Game,
        limit: usize,
        mut choose: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Option<u32>,
    ) -> Option<(DecisionSnapshot, PublicSummary)> {
        for _ in 0..limit {
            if new.result().is_some() {
                return None;
            }
            let d = snapshot(old, new);
            let s = PublicSummary::of_new(new);
            assert_eq!(PublicSummary::of_old(old), s);
            match choose(&d, &s) {
                Some(o) => apply(old, new, o),
                None => return Some((d, s)),
            }
        }
        None
    }

    /// Whether `d` is seat 0's priority in its own main phase with an empty
    /// stack.
    fn own_main(d: &DecisionSnapshot, s: &PublicSummary) -> bool {
        d.tag == "Priority"
            && d.player == 0
            && s.active == 0
            && s.step.ends_with("Main")
            && s.stack.is_empty()
    }

    /// A deck of 40 cycling through `cycle` (E4h names).
    fn cycle_of(cards: &CardSets, cycle: &[&str]) -> Vec<u32> {
        let ids: Vec<u32> = cycle.iter().map(|n| def(cards, n)).collect();
        (0..40).map(|i| ids[i % ids.len()]).collect()
    }

    /// Seat 0's commander Test Blossom attacks in a 3-player game, and its
    /// trigger's Warrior token enters attacking: seat 0 chooses which of the
    /// other two it attacks, in turn order from it (CR 508.4).
    #[test] // CR 508.4, CR 508.3a; plan E4h, Task 7
    fn a_choose_attacked_decision_has_the_same_detail_on_both_sides() {
        let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
        let mountains = cycle_of(&cards, &["Test Mountain"]);
        let forests = cycle_of(&cards, &["Test Forest"]);
        let commanders = [vec![def(&cards, "Test Blossom")], Vec::new(), Vec::new()];
        let (mut old, mut new) = commander_games(
            &cards,
            &[mountains, forests.clone(), forests],
            &commanders,
            7,
        );
        let asked = drive(&mut old, &mut new, 3000, |d, s| match &d.detail {
            DecisionDetail::ChooseAttacked { .. } => None,
            _ if own_main(d, s) => Some(
                option(d, "Cast Test Blossom")
                    .or_else(|| option(d, "Play "))
                    .unwrap_or(0),
            ),
            DecisionDetail::DeclareAttacker { creature, .. } if creature.name == "Test Blossom" => {
                option(d, "Test Blossom attacks P2")
            }
            DecisionDetail::Optional { kind, .. } if kind == "May" => option(d, "Yes"),
            _ => Some(0),
        });
        let (d, s) = asked.unwrap_or_else(|| panic!("no ChooseAttacked"));
        let at = s.battlefield.len() - 1;
        let token = &s.battlefield[at];
        assert!(token.token && token.controller == 0, "{s:?}");
        assert_eq!(
            (d.tag.as_str(), d.cr.as_str(), d.player),
            ("ChooseAttacked", "508.4", 0)
        );
        assert_eq!(
            d.labels,
            [
                format!("{} attacks P2", token.name),
                format!("{} attacks P3", token.name)
            ]
        );
        assert_eq!(
            d.detail,
            DecisionDetail::ChooseAttacked {
                creature: obj(&token.name, "Battlefield", at),
                players: vec![1, 2],
            }
        );
    }

    /// Seat 0 sacrifices its Test Petal for mana, then its commander Test
    /// Seeker deals combat damage to seat 1: its trigger targets the Petal in
    /// seat 0's graveyard (CR 115.1, 510.3a), alike in both engines, as an
    /// option and on the stack.
    #[test] // CR 510.3a, CR 115.1, CR 400.7; plan E4h, Task 7
    fn a_graveyard_target_has_the_same_detail_on_both_sides() {
        let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_of(
            &cards,
            &["Test Island", "Test Swamp", "Test Petal", "Test Island"],
        );
        let forests = cycle_of(&cards, &["Test Forest"]);
        let commanders = [vec![def(&cards, "Test Seeker")], Vec::new()];
        let (mut old, mut new) = commander_games(&cards, &[deck, forests], &commanders, 7);
        let target = drive(&mut old, &mut new, 3000, |d, s| match &d.detail {
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Seeker" => None,
            _ if own_main(d, s) => Some(
                option(d, "Cast Test Petal")
                    .or_else(|| option(d, "Tap Test Petal"))
                    .or_else(|| option(d, "Activate Test Petal"))
                    .or_else(|| option(d, "Cast Test Seeker"))
                    .or_else(|| option(d, "Play "))
                    .unwrap_or(0),
            ),
            DecisionDetail::DeclareAttacker { creature, .. } if creature.name == "Test Seeker" => {
                option(d, "Test Seeker attacks P2")
            }
            _ => Some(0),
        });
        let (d, s) = target.unwrap_or_else(|| panic!("no target asked"));
        // Every artifact card of seat 0's graveyard, by place.
        let petals: Vec<Option<TargetRef>> = s.players[0]
            .graveyard
            .iter()
            .enumerate()
            .filter(|(_, n)| *n == "Test Petal")
            .map(|(i, n)| Some(TargetRef::Object(obj(n, "Graveyard(P1)", i))))
            .collect();
        assert!(!petals.is_empty(), "{s:?}");
        let DecisionDetail::ChooseTarget { targets, .. } = &d.detail else {
            panic!("{d:?}")
        };
        assert_eq!(targets, &petals);
        let Some(Some(petal)) = petals.first().cloned() else {
            panic!("{petals:?}")
        };
        apply(&mut old, &mut new, 0);
        let s = PublicSummary::of_new(&new);
        assert_eq!(PublicSummary::of_old(&old), s);
        let top = s.stack.last().unwrap_or_else(|| panic!("{s:?}"));
        assert_eq!(
            (top.name.as_str(), top.triggered, &top.targets[..]),
            ("Test Seeker", true, &[petal][..])
        );
    }

    /// Seat 0 casts Test Pester and says yes to its trigger's "you may": both
    /// engines ask whether to tap or untap the target (CR 608.2d), whatever
    /// its state (S8), the target being the question's source.
    #[test] // CR 608.2d, CR 701.26a; plan E4h, Task 7
    fn a_tap_or_untap_decision_has_the_same_detail_on_both_sides() {
        let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
        let deck = cycle_of(&cards, &["Test Island", "Test Pester"]);
        let forests = cycle_of(&cards, &["Test Forest"]);
        let (mut old, mut new) = games(&cards, &[deck, forests], 7);
        let asked = drive(&mut old, &mut new, 3000, |d, s| match &d.detail {
            DecisionDetail::Optional { kind, .. } if kind == "TapOrUntap" => None,
            DecisionDetail::Optional { kind, .. } if kind == "May" => option(d, "Yes"),
            _ if own_main(d, s) => Some(
                option(d, "Cast Test Pester")
                    .or_else(|| option(d, "Play "))
                    .unwrap_or(0),
            ),
            _ => Some(0),
        });
        let (d, _) = asked.unwrap_or_else(|| panic!("no TapOrUntap"));
        assert_eq!((d.tag.as_str(), d.player), ("Optional", 0));
        assert_eq!(d.labels, ["Tap", "Untap"]);
        assert!(
            matches!(&d.detail, DecisionDetail::Optional { source, kind }
                if source.zone == "Battlefield" && kind == "TapOrUntap"),
            "{d:?}"
        );
    }
}
