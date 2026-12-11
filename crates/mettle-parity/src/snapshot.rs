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
    /// `PutOnTop`, …) while `source`'s effect resolves; `None` stops.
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
    /// An old-engine kind mettle-core does not have yet (the tag says which).
    Other,
}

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

/// An action offered at priority, its objects by name and place. `Activate`
/// exists only in the old engine so far.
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
                source: old_ref(g, *source),
                purpose: format!("{purpose:?}"),
                cards: cards.iter().map(|c| c.map(|id| old_ref(g, id))).collect(),
            },
            K::ChooseMana { source, options } => DecisionDetail::ChooseMana {
                source: old_ref(g, *source),
                options: options.clone(),
            },
            K::ChooseName { source, names } => DecisionDetail::ChooseName {
                source: old_ref(g, *source),
                names: names
                    .iter()
                    .map(|n| n.map(|d| g.card_pool().get(d).name.clone()))
                    .collect(),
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
                        // Minimal arm (E3b task 6): the old engine's index is
                        // the ability's index on the face, the slot's number.
                        // Tasks 9 and 10 own the parity detail.
                        A::Activate { source, ability } => ActionSnapshot::Activate {
                            source: new_ref(g, source),
                            ability: match ability.slot {
                                mettle_core::AbilitySlot::Printed(i)
                                | mettle_core::AbilitySlot::Keyword(i) => {
                                    u8::try_from(i).unwrap_or(u8::MAX)
                                }
                                mettle_core::AbilitySlot::Engine(_) => u8::MAX,
                            },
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
            // As the old side: the tag and the labels are compared; the
            // detail comes with plan E3b task 10.
            K::ChooseCost { .. } | K::ChooseNumber { .. } | K::ChooseSymbolPay { .. } => {
                DecisionDetail::Other
            }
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

/// An object's card name in mettle-core; `?` if it is gone.
fn new_name(g: &mettle_core::Game, id: mettle_core::ObjectId) -> String {
    g.state()
        .object(id)
        .map_or("?", |o| g.pool().card_name(o.card()))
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

/// An old-engine object by name and place.
fn old_ref(g: &kiln_engine::Game, id: mettle_types::ObjectId) -> ObjRef {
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

/// A permanent, in battlefield order, with the damage marked on it (CR 120.3e).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PermanentSummary {
    pub name: String,
    pub owner: u8,
    pub controller: u8,
    pub tapped: bool,
    pub damage: u32,
}

/// An item on the stack (CR 405.1): its name, its controller, its targets
/// (CR 115.1), each by name and place as it is now, and its modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StackSummary {
    pub name: String,
    pub controller: u8,
    pub targets: Vec<TargetRef>,
    /// `Some(i)`: activated ability `i` of the source; `None`: a spell.
    pub ability: Option<u8>,
    /// The chosen modes (CR 700.2a), ascending.
    pub modes: Vec<u8>,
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
    pub exile: Vec<String>,
    pub stack: Vec<StackSummary>,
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
        let battlefield = g
            .objects_in(ZoneId::Battlefield)
            .into_iter()
            .filter_map(|id| {
                let o = g.object(id)?;
                Some(PermanentSummary {
                    name: name(id),
                    owner: o.owner.0,
                    controller: o.controller.0,
                    tapped: o.tapped,
                    damage: o.damage,
                })
            })
            .collect();
        let stack = g
            .stack_items()
            .iter()
            .map(|item| StackSummary {
                name: name(item.object),
                controller: item.controller.0,
                targets: item.targets.iter().map(|t| old_target(g, *t)).collect(),
                ability: item.ability,
                modes: item.modes.to_vec(),
            })
            .collect();
        let turn = g.turn();
        PublicSummary {
            turn: turn.number,
            active: turn.active.0,
            step: format!("{:?}", turn.step),
            players,
            battlefield,
            exile: names(ZoneId::Exile),
            stack,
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
        let battlefield = s
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|id| {
                let o = s.object(*id)?;
                Some(PermanentSummary {
                    name: name(*id),
                    owner: o.owner().0,
                    controller: o.controller().0,
                    tapped: o.tapped(),
                    damage: o.damage(),
                })
            })
            .collect();
        let stack = s
            .stack()
            .iter()
            .map(|item| StackSummary {
                name: name(item.object()),
                controller: item.controller().0,
                targets: item
                    .cast()
                    .targets()
                    .iter()
                    .map(|t| new_target(g, *t))
                    .collect(),
                // mettle-core's stack holds only spells until plan E3b.
                ability: None,
                modes: item.cast().modes().to_vec(),
            })
            .collect();
        let turn = s.turn();
        PublicSummary {
            turn: turn.number(),
            active: turn.active().0,
            step: format!("{:?}", turn.step()),
            players,
            battlefield,
            exile: names(ZoneId::Exile),
            stack,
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
/// of a call before any `PlayerLeft`).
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
    out
}

/// How a game ended: `win P{n} turn {t}`, `draw turn {t}`,
/// `aborted {reason:?} turn {t}`, or `none` while it goes on; and who left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EndSnapshot {
    pub result: String,
    pub eliminations: Vec<EliminationSnapshot>,
}

impl EndSnapshot {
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

/// The old engine names a mana ability by its position among the face's mana
/// abilities; the new core names it by reference (Q50). `u8::MAX` if the
/// reference is not to the definition and face `source` has now (Q55), so
/// it matches no old index.
fn new_ability_index(
    g: &mettle_core::Game,
    source: mettle_core::ObjectId,
    r: mettle_core::AbilityRef,
) -> u8 {
    g.state()
        .object(source)
        .filter(|o| o.card() == r.card && o.face().face == r.face)
        .and_then(|o| g.pool().get(o.card()).faces().get(usize::from(r.face)))
        .and_then(|f| f.mana_abilities().iter().position(|m| m.slot == r.slot))
        .map_or(u8::MAX, |i| u8::try_from(i).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use super::*;
    use crate::cards::{CardSets, E3_CARDS, card_sets_e3};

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
        old.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
        new.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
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
}
