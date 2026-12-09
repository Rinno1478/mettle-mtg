//! What the two engines are compared on, in the same plain form for both: the
//! pending decision, the state (hidden zones included), and how the game
//! ended. Objects are named by their cards' names, never by their ids.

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
/// its numbers, and the objects its options refer to by name, in option
/// order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DecisionDetail {
    Mulligan {
        mulligans_taken: u32,
    },
    BottomCard {
        remaining: u32,
        cards: Vec<String>,
    },
    Discard {
        remaining: u32,
        cards: Vec<String>,
    },
    Priority {
        actions: Vec<ActionSnapshot>,
    },
    /// The casting decisions. Only `of_new` fills them so far; `of_old`
    /// still gives `Other` for them until the snapshots are reworked.
    ChooseTarget {
        slot: u8,
        targets: Vec<Option<TargetRef>>,
    },
    PayMana {
        plans: Vec<PlanSnapshot>,
    },
    ManaStep {
        steps: Vec<StepSnapshot>,
    },
    /// A kind mettle-core does not have yet (the tag says which).
    Other,
}

/// A target: a seat, or an object by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TargetRef {
    Player(u8),
    Object(String),
}

/// A payment plan: each activation (source by name, its mana ability's
/// position among the face's mana abilities, the outcome), then the mana
/// spent from the pool, W U B R G C.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanSnapshot {
    pub activations: Vec<(String, u8, [u8; 6])>,
    pub spend: [u32; 6],
}

/// One step of paying by hand; a spend names its mana symbol (`{R}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum StepSnapshot {
    Activate {
        source: String,
        ability: u8,
        bag: [u8; 6],
    },
    Spend(String),
}

/// An action offered at priority, its objects by name. `Activate` exists
/// only in the old engine so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ActionSnapshot {
    Pass,
    PlayLand(String),
    ActivateMana { source: String, ability: u8 },
    Cast(String),
    Activate { source: String, ability: u8 },
}

impl DecisionSnapshot {
    pub fn of_old(g: &kiln_engine::Game) -> Option<Self> {
        use kiln_engine::{Action as A, DecisionKind as K};
        let d = g.pending()?;
        let names =
            |ids: &[mettle_types::ObjectId]| ids.iter().map(|id| old_name(g, *id)).collect();
        let detail = match &d.kind {
            K::Mulligan { mulligans_taken } => DecisionDetail::Mulligan {
                mulligans_taken: *mulligans_taken,
            },
            K::BottomCard { remaining, cards } => DecisionDetail::BottomCard {
                remaining: *remaining,
                cards: names(cards),
            },
            K::Discard { remaining, cards } => DecisionDetail::Discard {
                remaining: *remaining,
                cards: names(cards),
            },
            K::Priority { actions } => DecisionDetail::Priority {
                actions: actions
                    .iter()
                    .map(|a| match *a {
                        A::Pass => ActionSnapshot::Pass,
                        A::PlayLand(id) => ActionSnapshot::PlayLand(old_name(g, id)),
                        A::ActivateMana { source, ability } => ActionSnapshot::ActivateMana {
                            source: old_name(g, source),
                            ability,
                        },
                        A::Cast(id) => ActionSnapshot::Cast(old_name(g, id)),
                        A::Activate { source, ability } => ActionSnapshot::Activate {
                            source: old_name(g, source),
                            ability,
                        },
                    })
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
        use mettle_core::{Action as A, DecisionKind as K};
        let d = g.pending()?;
        let names = |ids: &[mettle_core::ObjectId]| ids.iter().map(|id| new_name(g, *id)).collect();
        let detail = match &d.kind {
            K::Mulligan { mulligans_taken } => DecisionDetail::Mulligan {
                mulligans_taken: *mulligans_taken,
            },
            K::BottomCard { remaining, cards } => DecisionDetail::BottomCard {
                remaining: *remaining,
                cards: names(cards),
            },
            K::Discard { remaining, cards } => DecisionDetail::Discard {
                remaining: *remaining,
                cards: names(cards),
            },
            K::Priority { actions } => DecisionDetail::Priority {
                actions: actions
                    .iter()
                    .map(|a| match *a {
                        A::Pass => ActionSnapshot::Pass,
                        A::PlayLand(id) => ActionSnapshot::PlayLand(new_name(g, id)),
                        A::Cast { card, .. } => ActionSnapshot::Cast(new_name(g, card)),
                        A::ActivateMana { source, ability } => ActionSnapshot::ActivateMana {
                            source: new_name(g, source),
                            ability: new_ability_index(g, source, ability),
                        },
                    })
                    .collect(),
            },
            K::ChooseTarget { slot, targets, .. } => DecisionDetail::ChooseTarget {
                slot: *slot,
                targets: targets
                    .iter()
                    .map(|t| {
                        t.map(|t| match t {
                            mettle_core::Target::Player(p) => TargetRef::Player(p.0),
                            mettle_core::Target::Object(id) => TargetRef::Object(new_name(g, id)),
                        })
                    })
                    .collect(),
            },
            K::PayMana { plans, .. } => DecisionDetail::PayMana {
                plans: plans
                    .iter()
                    .map(|plan| PlanSnapshot {
                        activations: plan
                            .activations
                            .iter()
                            .map(|&(source, ability, bag)| {
                                (
                                    new_name(g, source),
                                    new_ability_index(g, source, ability),
                                    bag,
                                )
                            })
                            .collect(),
                        spend: plan.spend,
                    })
                    .collect(),
            },
            K::ManaStep { steps, .. } => DecisionDetail::ManaStep {
                steps: steps
                    .iter()
                    .map(|s| match *s {
                        mettle_core::ManaStep::Activate {
                            source,
                            ability,
                            bag,
                        } => StepSnapshot::Activate {
                            source: new_name(g, source),
                            ability: new_ability_index(g, source, ability),
                            bag,
                        },
                        mettle_core::ManaStep::Spend(m) => {
                            StepSnapshot::Spend(m.symbol().to_owned())
                        }
                    })
                    .collect(),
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

/// An object's card name in mettle-core; `?` if it is gone.
fn new_name(g: &mettle_core::Game, id: mettle_core::ObjectId) -> String {
    g.state()
        .object(id)
        .map_or("?", |o| g.pool().card_name(o.card()))
        .to_owned()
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
/// W U B R G C order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayerSummary {
    pub in_game: bool,
    pub life: i64,
    pub hand: Vec<String>,
    pub library: Vec<String>,
    pub graveyard: Vec<String>,
    pub mana_pool: [u32; 6],
}

/// A permanent, in battlefield order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PermanentSummary {
    pub name: String,
    pub owner: u8,
    pub controller: u8,
    pub tapped: bool,
}

/// What both engines show of a game: the public zones (CR 400.2) and, since
/// this is a test oracle, the hidden ones too (hands and libraries, in
/// order). `stack` counts the objects in the stack zone (CR 405).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicSummary {
    pub turn: u32,
    pub active: u8,
    pub step: String,
    pub players: Vec<PlayerSummary>,
    pub battlefield: Vec<PermanentSummary>,
    pub exile: Vec<String>,
    pub stack: usize,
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
                })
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
            stack: g.objects_in(ZoneId::Stack).len(),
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
                })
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
            stack: s.zone(ZoneId::Stack).len(),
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
/// abilities; the new core names it by reference (Q50).
fn new_ability_index(
    g: &mettle_core::Game,
    source: mettle_core::ObjectId,
    r: mettle_core::AbilityRef,
) -> u8 {
    g.state()
        .object(source)
        .and_then(|o| {
            g.pool()
                .get(o.card())
                .faces()
                .get(usize::from(o.face().face))
        })
        .and_then(|f| f.mana_abilities().iter().position(|m| m.slot == r.slot))
        .map_or(u8::MAX, |i| u8::try_from(i).unwrap_or(u8::MAX))
}
