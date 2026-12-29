//! The effect task (decided 4, H2). A spell's effect runs as one task: what
//! the effect refers to ([`EffectCtx`]) and a stack of [`Frame`]s, each
//! naming a node of the effect tree by its path (decided 3). Frames run last
//! in, first out, one per step. A frame that changes the game pushes the
//! frames that come next as it changes it; a frame that asks pushes itself
//! back and hands the task to `decide`, logging nothing and changing nothing.
//! So running the task again after a concession asks only that step again
//! (Q55), and `Game::check_rerun` proves it at every decision.

mod costs;
mod hands;
mod library;
mod mana;
mod objects;
mod pick;
mod refs;

use std::sync::Arc;

use mettle_types::{Colors, CrRef};
use smallvec::{SmallVec, smallvec};

pub(crate) use pick::{AfterPick, Pick};

use crate::card::effect::{Dest, Eff, Path};
use crate::card::{AbilityRef, AbilitySlot, CardPool, EngineAbility, Keywords, ManaBag};
use crate::cost::{CostReq, CostShape};
use crate::cr;
use crate::decision::{DecisionKind, OptionalKind, PendingDecision};
use crate::engine::{ManualPayTask, Task};
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::escapes::{self, EscapeFrame};
use crate::procs::replace::Applied;
use crate::state::{Duration, RuleEnd, Target, TriggerInfo, ZoneId};

/// A resumable effect: its context and its frames, the last on top.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct EffectTask {
    pub(crate) ctx: EffectCtx,
    pub(crate) frames: SmallVec<[Frame; 4]>,
}

impl EffectTask {
    /// The whole effect of `ctx`'s ability, from its root.
    pub(crate) fn new(ctx: EffectCtx) -> EffectTask {
        EffectTask {
            ctx,
            frames: smallvec![Frame::Run(Path::new())],
        }
    }

    /// A task that pays `shape` for `payer` (J7): mana first, then the other
    /// parts in printed order. Casting's PayOther pushes it; the mana of
    /// `shape` has no open symbol (the frame sizes X from the context).
    pub(crate) fn paying(ctx: EffectCtx, payer: PlayerId, shape: &CostShape) -> EffectTask {
        EffectTask {
            ctx,
            frames: smallvec![Frame::Pay {
                who: payer,
                shape: Arc::new(shape.clone()),
                next: 0,
            }],
        }
    }

    /// Pays `cost` for `who` before the frames already queued (the old
    /// engine's `push_costs`): the cost's frame goes on top. A mana ability
    /// pushes its cost over its effect; the frame takes the cost it is given.
    pub(crate) fn push_costs(&mut self, who: PlayerId, cost: CostShape) {
        if cost.mana.is_empty() && cost.parts.is_empty() {
            return;
        }
        self.frames.push(Frame::Pay {
            who,
            shape: Arc::new(cost),
            next: 0,
        });
    }
}

/// Everything an effect refers to while it resolves (H1, H4).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct EffectCtx {
    /// The spell whose effect this is (CR 608.2).
    pub(crate) source: ObjectId,
    pub(crate) controller: PlayerId,
    /// The ability whose effect runs.
    pub(crate) ability: AbilityRef,
    /// (slot, target) for the targets still legal as it began to resolve
    /// (CR 608.2b), in the order chosen.
    pub(crate) targets: SmallVec<[(u8, Target); 2]>,
    /// The chosen modes, ascending (CR 700.2a).
    pub(crate) modes: SmallVec<[u8; 2]>,
    /// The announced X (CR 107.3); 0 where none was announced.
    pub(crate) x: u32,
    /// The player "each player" is at (H8).
    pub(crate) each: Option<PlayerId>,
    /// The outcome a payment fixed for a mana ability (J12, the old engine's
    /// `forced_mana`): the mana it adds, whatever it could add.
    pub(crate) forced_mana: Option<ManaBag>,
    /// (name store, name): the card names chosen; `None` names a card that
    /// is not in this game (decided 11).
    pub(crate) names: SmallVec<[(u8, Option<DefId>); 1]>,
    /// What the effect knew of each object it moved, as it moved it (CR 608.2h).
    pub(crate) lki: SmallVec<[(ObjectId, Known); 2]>,
    /// (remembered name, objects): what this resolution has remembered,
    /// read before the source's link (CR 607.2a; plan E4e, decided 5).
    pub(crate) remembered: SmallVec<[(u8, SmallVec<[ObjectId; 2]>); 1]>,
    /// The cards each seat discarded during this effect, by seat.
    pub(crate) discarded: SmallVec<[u32; 8]>,
    /// What a triggered ability saw as it triggered (CR 603.2, L6, L7):
    /// "that player", "that spell", "that much". Boxed: most effects are no
    /// triggered ability's.
    pub(crate) trigger: Option<Box<TriggerInfo>>,
    /// The replacement effects that have applied to the event this effect
    /// replaces, its own included (CR 614.5, decided 8): the moves this
    /// effect makes carry them, so none of them applies again.
    pub(crate) applied: Applied,
    /// CR 614.1c: the move this effect replaced was to put `source` onto the
    /// battlefield tapped, so this effect's move of it there does too
    /// (decided 11 of plan E4f).
    pub(crate) outer_tapped: bool,
    /// CR 400.7j: the object `source` became when this effect moved it to a
    /// public zone, which the rest of the effect can find (the old engine's
    /// `follow_source`). A mana ability whose cost sacrificed or exiled its
    /// source asks for its mana from there (S4 of plan E4g).
    pub(crate) moved_source: Option<ObjectId>,
}

impl EffectCtx {
    /// The context of `controller`'s `ability` of `source`, nothing chosen.
    pub(crate) fn new(source: ObjectId, controller: PlayerId, ability: AbilityRef) -> EffectCtx {
        EffectCtx {
            source,
            controller,
            ability,
            targets: SmallVec::new(),
            modes: SmallVec::new(),
            x: 0,
            each: None,
            forced_mana: None,
            names: SmallVec::new(),
            lki: SmallVec::new(),
            remembered: SmallVec::new(),
            discarded: SmallVec::new(),
            trigger: None,
            applied: SmallVec::new(),
            outer_tapped: false,
            moved_source: None,
        }
    }

    /// CR 400.7j: notes that this effect moved `old` to `to` as `new`; if
    /// `old` is the source and `to` a public zone, the source is found there.
    pub(crate) fn follow_source(&mut self, old: ObjectId, new: ObjectId, to: ZoneId) {
        let public = !matches!(to, ZoneId::Hand(_) | ZoneId::Library(_));
        if public && (old == self.source || Some(old) == self.moved_source) {
            self.moved_source = Some(new);
        }
    }

    /// The object the source is now, where this effect can still find it
    /// (CR 400.7j).
    pub(crate) fn source_now(&self) -> ObjectId {
        self.moved_source.unwrap_or(self.source)
    }

    /// The context of a triggered ability that saw `info` as it triggered
    /// (the old engine's `trigger_ctx`), nothing chosen.
    pub(crate) fn triggered(
        source: ObjectId,
        controller: PlayerId,
        ability: AbilityRef,
        info: TriggerInfo,
    ) -> EffectCtx {
        EffectCtx {
            trigger: Some(Box::new(info)),
            ..EffectCtx::new(source, controller, ability)
        }
    }

    /// What `id` last was on the battlefield, when it is the object this
    /// trigger looked back at: a dies trigger's object (CR 603.10a), or the
    /// source of a mana ability its own cost sacrificed (CR 113.7a, 608.2h).
    pub(crate) fn looked_back_at(&self, id: ObjectId) -> Option<Known> {
        let (seen, known) = self.trigger.as_ref()?.lki?;
        (seen == id).then_some(known)
    }
}

/// What an effect knows of an object (CR 608.2h): its values now, or its
/// last known information once it is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Known {
    pub(crate) power: i32,
    pub(crate) toughness: i32,
    pub(crate) controller: PlayerId,
    pub(crate) owner: PlayerId,
    pub(crate) card: DefId,
    /// Its mana value when this was known: a spell on the stack counts the
    /// X chosen for it (CR 202.3e).
    pub(crate) mana_value: u32,
    /// What it last was, for a look back (CR 603.10a; decided 14): the
    /// definition it had after layer 1, and its types, supertypes and
    /// colors and whether it had its abilities, after the layers.
    pub(crate) copiable: DefId,
    pub(crate) types: u16,
    pub(crate) supertypes: u8,
    pub(crate) colors: Colors,
    pub(crate) abilities: bool,
    /// Its keywords after the layers (CR 608.2h).
    pub(crate) keywords: Keywords,
    /// Whether it was tapped (CR 110.5; decided 10 of plan E4g): what "if
    /// this is tapped" reads once its source has left (CR 608.2h).
    pub(crate) tapped: bool,
}

/// One step of an effect. A `path` names the effect node the step is about.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Frame {
    /// Runs the node at the path.
    Run(Path),
    /// "Each player" (H8): the node's child runs for `players[next]`, then
    /// for the players after, with `each` bound to that player; `outer` is
    /// the `each` to restore at the end.
    ForEach {
        path: Path,
        players: SmallVec<[PlayerId; 8]>,
        next: u8,
        outer: Option<PlayerId>,
    },
    /// Asks `who` the yes/no question of the node (H7).
    Ask {
        path: Path,
        who: PlayerId,
        kind: OptionalKind,
    },
    /// After an "if they do" node's action: its `then` (child 1) if `did`,
    /// else its `otherwise` (child 2).
    IfDoesThen { path: Path, did: bool },
    /// A pick in progress (H5).
    Pick(Pick),
    /// Asks `who` to name a card for name store `store` (H11).
    ChooseName { who: PlayerId, store: u8 },
    /// Asks `who` which of `options` to add (H12, CR 106.4).
    Mana {
        who: PlayerId,
        options: SmallVec<[ManaBag; 5]>,
    },
    /// `who` pays `shape` part by part (J7, CR 601.2h): `next` 0 is the mana,
    /// `next` i + 1 the part i. The frame of the next part is pushed before
    /// this one's part is paid, so what asks does so from the top and a
    /// concession asks it again (decided 7, KD-3).
    Pay {
        who: PlayerId,
        shape: Arc<CostShape>,
        next: u8,
    },
    /// Asks `who` how to pay the mana `req`; asked again after a concession
    /// (decided 7). `except` is the source whose {T} is part of the cost.
    PayMana {
        who: PlayerId,
        req: CostReq,
        except: Option<ObjectId>,
    },
    /// After paying: if `payer` left before paying in full, the cost was
    /// not paid (CR 800.4f) and child 0 runs.
    UnlessPaid { path: Path, payer: PlayerId },
    /// A step of a card-specific procedure (decided 13).
    Escape(EscapeFrame),
    /// `who` draws `left` more cards, one at a time (CR 121.2): the rest of
    /// a sequence of draws, after a draw a replacement effect changed
    /// (CR 614.11a, decided 9).
    Draws { who: PlayerId, left: u32 },
    /// Puts `ids` at `to` (`who` controls what enters), once the owner of
    /// each commander among them has said whether it goes to the command
    /// zone instead (CR 903.9b), and then `who` has chosen what each Aura
    /// among them with two or more possible hosts enchants (CR 303.4f;
    /// ruling R-5a of plan E4h), each asked in `ids` order; nothing moves
    /// before the last answer. `hosts` holds the hosts chosen, as (Aura,
    /// host). A later plan adds the "as it enters" choices (CR 614.12),
    /// asked between the two.
    Place {
        ids: SmallVec<[ObjectId; 2]>,
        to: Dest,
        who: PlayerId,
        hosts: SmallVec<[(ObjectId, ObjectId); 1]>,
    },
    /// CR 707.10c: `chooser` keeps or changes target number `index` of the
    /// copy `copy` (decided 12). Asked, or passed over, one target at a
    /// time; the answer pushes the frame of the next.
    ChangeTargets {
        copy: ObjectId,
        index: u8,
        chooser: PlayerId,
    },
    /// CR 508.4: the token `creature`, made tapped, attacks a player the
    /// active player chooses, asked while two or more can be attacked
    /// (decided 4 of plan E4h, S2).
    EnterAttacking { creature: ObjectId },
    /// CR 608.2d: the effect's controller chooses whether `ids`, the
    /// objects on the battlefield as the effect ran, tap or untap (CR
    /// 701.26a; decided 9 of plan E4h, S8). The question is about the
    /// first of them.
    TapOrUntap { ids: SmallVec<[ObjectId; 2]> },
}

/// What running one frame did. `Asked`: the frame pushed itself back and
/// handed the task to `decide` (decided 4), so `effect_step` stops.
/// `Yielded`: the frame put the task back under another task, a draw a
/// replacement effect may change (CR 614.11a), so `effect_step` stops too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Continue,
    Asked,
    Yielded,
}

/// The path of child `i` of the node at `path`.
fn child(path: &Path, i: u8) -> Path {
    let mut p = path.clone();
    p.push(i);
    p
}

/// The effect node at `path` of `ability`'s effect, if there is one.
fn node<'p>(pool: &'p CardPool, ability: AbilityRef, path: &[u8]) -> Option<&'p Eff> {
    // CR 305.6: the mana ability a basic land type gave a land is the pool's,
    // whatever the land's own definition (decided 7).
    if let AbilitySlot::Engine(EngineAbility::BasicLandMana(t)) = ability.slot {
        return path
            .iter()
            .try_fold(&pool.intrinsic(t).effect, |e, &i| e.child(i));
    }
    let face = pool
        .get(ability.card)
        .faces()
        .get(usize::from(ability.face))?;
    // A spell's effect, an activated ability's (J11), a mana ability's (J12),
    // a triggered ability's (E4b decided 4), an action from an opening hand
    // (CR 103.6, decided 8 of plan E4g) or what a replacement effect does
    // instead (decided 8): the slots of a face's abilities are all different.
    let slot = ability.slot;
    let root = if let Some(spell) = face.spell.as_ref().filter(|s| s.slot == slot) {
        &spell.effect
    } else if let Some(a) = face.activated.iter().find(|a| a.slot == slot) {
        &a.effect
    } else if let Some(m) = face.mana_abilities.iter().find(|m| m.slot == slot) {
        &m.effect
    } else if let Some(t) = pool.triggered_ability(ability) {
        &t.effect
    } else if let Some(o) = face.opening_hand.iter().find(|o| o.slot == slot) {
        &o.effect
    } else {
        face.replacements()
            .iter()
            .find(|r| r.slot == slot)?
            .kind
            .effect()?
    };
    path.iter().try_fold(root, |e, &i| e.child(i))
}

impl Game {
    /// Runs the top frame (decided 4). While frames remain the task goes
    /// back on the task stack, unless the frame asked (the task then went
    /// with the decision) or the game is over.
    pub(crate) fn effect_step(&mut self, mut t: Box<EffectTask>) {
        let Some(frame) = t.frames.pop() else {
            return;
        };
        let flow = self.run_frame(&mut t, frame);
        if flow == Flow::Continue && !t.frames.is_empty() && self.result().is_none() {
            self.push_task(Task::Effect(t));
        }
    }

    /// Runs one popped frame; every frame kind's code returns [`Flow`].
    fn run_frame(&mut self, t: &mut EffectTask, frame: Frame) -> Flow {
        match frame {
            Frame::Run(path) => {
                // The tree stays in the pool; the copy of the `Arc` lets the
                // game change while a node is borrowed.
                let pool = self.runtime().shared_pool();
                match node(&pool, t.ctx.ability, &path) {
                    Some(e) => self.run_node(t, &path, e),
                    None => Flow::Continue,
                }
            }
            Frame::ForEach {
                path,
                players,
                next,
                outer,
            } => {
                match players.get(usize::from(next)).copied() {
                    Some(p) => {
                        let body = child(&path, 0);
                        t.frames.push(Frame::ForEach {
                            path,
                            players,
                            next: next.saturating_add(1),
                            outer,
                        });
                        t.ctx.each = Some(p);
                        t.frames.push(Frame::Run(body));
                    }
                    None => t.ctx.each = outer,
                }
                Flow::Continue
            }
            // H7: asked even of a player who left; `ask_again` then drops
            // the step (decided 6), as the old engine asks once too.
            Frame::Ask { path, who, kind } => {
                let source = t.ctx.source;
                let frame = Frame::Ask { path, who, kind };
                let kind = DecisionKind::Optional { source, kind };
                self.effect_ask(t, frame, who, kind, cr::RESOLUTION_CHOICE)
            }
            Frame::IfDoesThen { path, did } => {
                t.frames
                    .push(Frame::Run(child(&path, if did { 1 } else { 2 })));
                Flow::Continue
            }
            Frame::Pick(p) => self.pick_step(t, p),
            Frame::ChooseName { who, store } => self.ask_name(t, who, store),
            Frame::Mana { who, options } => self.ask_mana(t, who, options),
            Frame::Pay { who, shape, next } => self.pay_step(t, who, &shape, next),
            Frame::PayMana { who, req, except } => self.ask_payment(t, who, req, except),
            Frame::UnlessPaid { path, payer } => {
                self.unless_paid(t, &path, payer);
                Flow::Continue
            }
            Frame::Escape(f) => (escapes::procedure(f.id).step)(self, t, f),
            Frame::Draws { who, left } => self.draws(t, who, left),
            Frame::Place {
                ids,
                to,
                who,
                hosts,
            } => self.place_frame(t, ids, to, who, hosts),
            Frame::ChangeTargets {
                copy,
                index,
                chooser,
            } => self.change_target_step(t, copy, index, chooser),
            Frame::EnterAttacking { creature } => self.enter_attacking_step(t, creature),
            // Decided 9 of plan E4h: both are offered, whatever the objects'
            // status; option 0 taps, option 1 untaps.
            Frame::TapOrUntap { ids } => {
                let source = ids[0];
                let who = t.ctx.controller;
                let kind = DecisionKind::Optional {
                    source,
                    kind: OptionalKind::TapOrUntap,
                };
                let frame = Frame::TapOrUntap { ids };
                self.effect_ask(t, frame, who, kind, cr::RESOLUTION_CHOICE)
            }
        }
    }

    /// Puts `frame` back on top and asks `who` (decided 4): the effect task
    /// goes with the decision, and nothing is logged or changed.
    pub(crate) fn effect_ask(
        &mut self,
        t: &mut EffectTask,
        frame: Frame,
        who: PlayerId,
        kind: DecisionKind,
        cr: CrRef,
    ) -> Flow {
        t.frames.push(frame);
        let task = EffectTask {
            ctx: t.ctx.clone(),
            frames: std::mem::take(&mut t.frames),
        };
        self.decide(who, kind, cr, Task::Effect(Box::new(task)));
        Flow::Asked
    }

    /// Runs the effect node `e` at `path` (H2–H4, H7, H8, G6).
    fn run_node(&mut self, t: &mut EffectTask, path: &Path, e: &Eff) -> Flow {
        match e {
            // CR 608.2c: in written order; each child, its questions
            // included, is done before the next starts.
            Eff::Seq(effects) => {
                for i in (0..effects.len()).rev() {
                    let i = u8::try_from(i).unwrap_or(u8::MAX);
                    t.frames.push(Frame::Run(child(path, i)));
                }
            }
            // CR 700.2a: the modes chosen as it was cast, in printed order.
            Eff::Modal { .. } => {
                for &m in t.ctx.modes.iter().rev() {
                    t.frames.push(Frame::Run(child(path, m)));
                }
            }
            // CR 608.2d: the controller chooses.
            Eff::May(_) => t.frames.push(Frame::Ask {
                path: path.clone(),
                who: t.ctx.controller,
                kind: OptionalKind::May,
            }),
            Eff::If { cond, .. } => {
                let branch = if self.condition(&t.ctx, cond) { 0 } else { 1 };
                t.frames.push(Frame::Run(child(path, branch)));
            }
            // CR 118.12: `who` chooses whether to take the action; one
            // they can't take goes to `otherwise`, unasked (H7).
            Eff::IfDoes { who, action, .. } => {
                let who = self.player_ref(&t.ctx, who).unwrap_or(t.ctx.controller);
                t.frames.push(if self.can_do(&t.ctx, who, action) {
                    Frame::Ask {
                        path: path.clone(),
                        who,
                        kind: OptionalKind::IfDoes,
                    }
                } else {
                    Frame::IfDoesThen {
                        path: path.clone(),
                        did: false,
                    }
                });
            }
            // H8, CR 101.4: the players in the game in turn order from the
            // active player, fixed now.
            Eff::ForEachPlayer { players: rel, .. } => {
                let you = t.ctx.controller;
                let players = self
                    .turn_order_from(self.state().turn().active())
                    .into_iter()
                    .filter(|p| rel.holds(you, *p))
                    .collect();
                t.frames.push(Frame::ForEach {
                    path: path.clone(),
                    players,
                    next: 0,
                    outer: t.ctx.each,
                });
            }
            Eff::DealDamage { to, amount } => self.damage_effect(&t.ctx, to, amount),
            Eff::Destroy(set) => self.destroy_set(&mut t.ctx, set),
            Eff::Exile {
                what,
                face_down,
                remember,
            } => self.exile(t, what, *face_down, *remember),
            Eff::Move { what, to } => self.move_set(t, what, *to),
            Eff::Counter(set) => self.counter(&mut t.ctx, set),
            Eff::Untap(set) => self.untap_set(&t.ctx, set),
            Eff::PutCounters {
                what,
                counter,
                amount,
            } => {
                let n = self.amount(&t.ctx, amount);
                for id in self.set_now(&t.ctx, what) {
                    self.put_counters(id, *counter, n);
                }
            }
            Eff::RemoveCounters {
                what,
                counter,
                amount,
            } => {
                let n = self.amount(&t.ctx, amount);
                for id in self.set_now(&t.ctx, what) {
                    self.take_counters(id, *counter, n);
                }
            }
            Eff::CreateToken {
                token,
                count,
                controller,
                attacking,
            } => self.create_token_effect(t, *token, count, controller, *attacking),
            Eff::Amass { subtype, count } => self.amass(t, *subtype, count),
            Eff::WinGame(who) => self.win_game(&t.ctx, who),
            Eff::LoseGame(who) => self.lose_game(&t.ctx, who),
            // CR 603.7a: made now, with this effect's context; it runs its
            // effect (child 0) when it triggers.
            Eff::Delayed { when, .. } => self.make_delayed(&t.ctx, when, child(path, 0)),
            Eff::Unless { payer, cost, .. } => self.unless(t, path, payer, cost),
            // CR 118.12: the payer pays what they can (J7).
            Eff::Pay { who, cost } => self.pay_effect(t, who, cost),
            Eff::AddMana { to, bags } => self.add_mana(t, to.as_ref(), bags),
            Eff::AddManaX { to, kind, amount } => {
                let n = u8::try_from(self.amount(&t.ctx, amount)).unwrap_or(u8::MAX);
                self.add_mana(t, to.as_ref(), &mana::x_mana_bags(*kind, n));
            }
            // S5 5: a payment's outcome is added as it is; otherwise the
            // outcomes are worked out now.
            Eff::AddManaDynamic { to, spec } => {
                let bags = match t.ctx.forced_mana {
                    Some(_) => SmallVec::new(),
                    None => self.dynamic_bags(&t.ctx, spec),
                };
                self.add_mana(t, to.as_ref(), &bags);
            }
            Eff::AddManaProduced { to } => {
                let bags = mana::produced_bags(&t.ctx);
                self.add_mana(t, to.as_ref(), &bags);
            }
            Eff::Draw { who, amount } => {
                let n = self.amount(&t.ctx, amount);
                if let Some(p) = self.player_ref(&t.ctx, who) {
                    return self.draws(t, p, n);
                }
            }
            Eff::GainLife { who, amount } => {
                let n = self.amount(&t.ctx, amount);
                if let Some(p) = self.player_ref(&t.ctx, who) {
                    self.gain_life(p, n);
                }
            }
            Eff::LoseLife { who, amount } => {
                let n = self.amount(&t.ctx, amount);
                if let Some(p) = self.player_ref(&t.ctx, who) {
                    self.lose_life(p, n);
                }
            }
            Eff::Sacrifice { who, what } => self.sacrifice(t, who, what),
            Eff::Discard { who, what } => self.discard(t, who, what),
            Eff::MoveCards {
                who,
                from,
                count,
                to,
            } => self.move_cards(t, who, *from, count, *to),
            Eff::Search {
                who,
                filter,
                count,
                to,
                reveal,
            } => self.search(t, who, filter, *count, *to, *reveal),
            // CR 701.24a
            Eff::Shuffle(who) => {
                if let Some(p) = self.player_ref(&t.ctx, who) {
                    self.shuffle_library(p);
                }
            }
            Eff::Scry { who, amount } => self.scry(t, who, amount),
            Eff::LookAtTop {
                who,
                count,
                take,
                rest,
            } => self.look_at_top(t, who, count, take.as_ref(), *rest),
            Eff::RevealUntil {
                who,
                filter,
                found_to,
                rest_to,
            } => self.reveal_until(t, who, filter, *found_to, *rest_to),
            // H11: the player "each player" is at, else the controller.
            Eff::ChooseName { store } => t.frames.push(Frame::ChooseName {
                who: t.ctx.each.unwrap_or(t.ctx.controller),
                store: *store,
            }),
            Eff::Escape(id) => (escapes::procedure(*id).start)(self, t),
            // CR 611.2c, CR 611.2d: the set is fixed as the effect resolves
            // and the amounts are worked out once (N9).
            Eff::Pump {
                what,
                power,
                toughness,
            } => {
                let set = self.set_now(&t.ctx, what).into_iter().collect();
                let clamp =
                    |v: i64| i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX });
                let (power, toughness) = (
                    clamp(self.quantity(&t.ctx, power)),
                    clamp(self.quantity(&t.ctx, toughness)),
                );
                self.pump(set, power, toughness);
            }
            Eff::GainKeywords { what, keywords } => {
                let set = self.set_now(&t.ctx, what).into_iter().collect();
                self.grant_keywords(set, *keywords);
            }
            // CR 613.1b: the controller of the effect gains control.
            Eff::GainControl {
                what,
                until_end_of_turn,
            } => {
                let duration = if *until_end_of_turn {
                    Duration::EndOfTurn
                } else {
                    Duration::Permanent
                };
                let to = t.ctx.controller;
                for id in self.set_now(&t.ctx, what) {
                    self.gain_control(id, to, duration);
                }
            }
            // CR 701.3a, CR 702.6a: the source attaches to the chosen target,
            // if the target is still legal as it resolves; nothing else
            // happens (N12).
            Eff::Attach => {
                let host = t
                    .ctx
                    .targets
                    .iter()
                    .find_map(|&(slot, target)| match target {
                        Target::Object(h) if slot == 0 => Some(h),
                        _ => None,
                    });
                if let Some(host) = host {
                    self.attach(t.ctx.source, host);
                }
            }
            // CR 707.2, CR 111.2: a token that is a copy of each object (decided
            // 11), with the exception's keywords (CR 707.9a).
            Eff::CreateTokenCopy { of, keywords } => {
                let you = t.ctx.controller;
                for id in self.set_now(&t.ctx, of) {
                    self.create_token_copy(id, you, *keywords);
                }
            }
            // CR 707.10: a copy of each spell, on top of the stack (decided
            // 12). With new targets, its controller then chooses them, copy
            // by copy (CR 707.10c, N15): the frames go the other way, the
            // last copy's first, as the old engine's do.
            Eff::CopySpell { what, new_targets } => {
                let you = t.ctx.controller;
                for id in self.set_now(&t.ctx, what) {
                    if let Some(copy) = self.copy_spell(id, you)
                        && *new_targets
                    {
                        t.frames.push(Frame::ChangeTargets {
                            copy,
                            index: 0,
                            chooser: you,
                        });
                    }
                }
            }
            Eff::PhaseOut(what) => self.phase_out_effect(&t.ctx, what),
            // CR 611.2a: no event and no decision.
            Eff::PlayerRule {
                who,
                rule,
                until_end_of_turn,
            } => {
                if let Some(p) = self.player_ref(&t.ctx, who) {
                    let end = if *until_end_of_turn {
                        RuleEnd::EndOfTurn
                    } else {
                        RuleEnd::NextTurnOf(t.ctx.controller)
                    };
                    self.state_mut().player_mut(p).add_rule(*rule, end);
                }
            }
            Eff::CopyCard { what, remember } => self.copy_cards(&mut t.ctx, what, *remember),
            Eff::Cast(what) => return self.cast_effect(t, what),
            // CR 707.5, CR 614.1c: what to copy is chosen as it would enter.
            Eff::EnterAsCopy { of, except } => self.enter_as_copy(t, of, except),
            // CR 500.8: whoever controls the effect, the turn gets it.
            Eff::AdditionalCombatPhase => self.state_mut().turn_mut().add_extra_combat(),
            // CR 601.3, decided 7 of plan E4h (S5): a permission for the
            // effect's controller, for each card (its target, still in a
            // graveyard, CR 608.2b).
            Eff::MayCastThisTurn(what) => {
                let you = t.ctx.controller;
                for id in self.set_now(&t.ctx, what) {
                    self.state_mut().turn_mut().permit_cast(id, you);
                }
            }
            // CR 701.20a, decided 8 of plan E4h (S7).
            Eff::Reveal(what) => self.reveal(&t.ctx, what),
            // CR 701.26a, decided 9 of plan E4h (S8).
            Eff::Tap(what) => self.tap_set(&t.ctx, what),
            Eff::TapOrUntap(what) => self.tap_or_untap(t, what),
            // CR 400.7, CR 111.8, decided 11 of plan E4h (S9).
            Eff::Flicker(what) => self.flicker(t, what),
        }
        Flow::Continue
    }

    /// The answer to the question the top frame asked (H5, H7, H12). The
    /// frames that come next go on with the change the answer makes
    /// (decided 4).
    pub(crate) fn effect_answer(
        &mut self,
        mut t: Box<EffectTask>,
        decision: &PendingDecision,
        option: usize,
    ) {
        match (t.frames.pop(), &decision.kind) {
            (Some(Frame::Ask { path, who, kind }), DecisionKind::Optional { .. }) => {
                let yes = option == 1;
                let effect = child(&path, 0);
                match kind {
                    OptionalKind::May => {
                        if yes {
                            t.frames.push(Frame::Run(effect));
                        }
                    }
                    // The action first, then `then` or `otherwise`.
                    OptionalKind::IfDoes => {
                        t.frames.push(Frame::IfDoesThen { path, did: yes });
                        if yes {
                            t.frames.push(Frame::Run(effect));
                        }
                    }
                    // CR 118.12a: not paid, the effect happens; paid, it doesn't.
                    OptionalKind::PayUnless => {
                        if yes {
                            self.will_pay(&mut t, path, who);
                        } else {
                            t.frames.push(Frame::Run(effect));
                        }
                    }
                    // CR 702.33a: asked as a spell is cast, never by an effect.
                    OptionalKind::Kicker => unreachable!("an effect asked for the kicker"),
                    // Asked by its own frame, never by `Ask`.
                    OptionalKind::TapOrUntap => unreachable!("a node asked to tap or untap"),
                }
            }
            // CR 701.26a: option 0 taps, option 1 untaps.
            (Some(Frame::TapOrUntap { ids }), DecisionKind::Optional { .. }) => {
                self.tapped_or_untapped(&ids, option == 1);
            }
            (Some(Frame::Pick(p)), DecisionKind::ChooseCard { cards, .. }) => {
                self.pick_answer(&mut t, p, cards[option]);
            }
            // CR 903.9b: recorded, then the frame runs again.
            (Some(frame @ Frame::Place { .. }), DecisionKind::CommanderZone { commander, .. }) => {
                self.state_mut()
                    .commanders_mut()
                    .answer(*commander, option == 1);
                t.frames.push(frame);
            }
            // CR 303.4f: the host chosen is recorded, then the frame runs again.
            (
                Some(Frame::Place {
                    ids,
                    to,
                    who,
                    mut hosts,
                }),
                DecisionKind::ChooseCard { source, cards, .. },
            ) => {
                hosts.extend(cards[option].map(|host| (*source, host)));
                t.frames.push(Frame::Place {
                    ids,
                    to,
                    who,
                    hosts,
                });
            }
            (Some(Frame::ChooseName { who, store }), DecisionKind::ChooseName { names, .. }) => {
                self.name_chosen(&mut t, who, store, names[option]);
            }
            (Some(Frame::Mana { who, .. }), DecisionKind::ChooseMana { options, .. }) => {
                self.mana_added(&t.ctx, who, &options[option]);
            }
            // The effect goes back first, so a payment by hand runs above
            // it and the effect goes on once it is done (the old engine's
            // order, E:622-645).
            (Some(Frame::PayMana { who, req, except }), DecisionKind::PayMana { spell, plans }) => {
                if !t.frames.is_empty() {
                    self.push_task(Task::Effect(t));
                }
                let pay = ManualPayTask {
                    spell: *spell,
                    payer: who,
                    remaining: req,
                    for_cast: false,
                    except,
                };
                return self.pay_mana_answer(plans, option, pay);
            }
            // CR 707.10c: option 0 keeps the target; then the next target.
            (
                Some(Frame::ChangeTargets {
                    copy,
                    index,
                    chooser,
                }),
                DecisionKind::ChangeTarget { options, .. },
            ) => {
                if let Some(&new) = option.checked_sub(1).and_then(|i| options.get(i)) {
                    self.change_target(copy, index, new);
                }
                t.frames.push(Frame::ChangeTargets {
                    copy,
                    index: index.saturating_add(1),
                    chooser,
                });
            }
            // CR 508.4: the token attacks the player chosen.
            (
                Some(Frame::EnterAttacking { creature }),
                DecisionKind::ChooseAttacked { players, .. },
            ) => self.enter_attacking(creature, players[option]),
            // A card-specific procedure answers its own questions (decided 13).
            (Some(Frame::Escape(f)), _) => {
                (escapes::procedure(f.id).answer)(self, &mut t, f, decision, option);
            }
            (frame, kind) => unreachable!("effect frame {frame:?} answered with {kind:?}"),
        }
        if !t.frames.is_empty() {
            self.push_task(Task::Effect(t));
        }
    }

    /// Decided 6: the player the top frame asked left the game, so that
    /// step is dropped and the effect goes on (CR 800.4a, CR 608.2c). A
    /// player who left doesn't pay a cost they were asked to choose whether
    /// to pay (CR 800.4f), so the "unless" effect happens (CR 118.12a). One
    /// who chose to pay is not asked how (`ask_payment`), and the
    /// `UnlessPaid` frame under the payment lets the effect happen. A pick
    /// of theirs is dropped like any other step.
    pub(crate) fn skip_effect_step(&mut self, mut t: Box<EffectTask>) {
        if let Some(Frame::Ask {
            path,
            kind: OptionalKind::PayUnless,
            ..
        }) = t.frames.pop()
        {
            t.frames.push(Frame::Run(child(&path, 0)));
        }
        if !t.frames.is_empty() && self.result().is_none() {
            self.push_task(Task::Effect(t));
        }
    }
}

#[cfg(test)]
mod tests {
    use smallvec::smallvec;

    use super::pick::AfterPick;
    use super::{EffectCtx, EffectTask, Frame, Pick};
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::decision::{DecisionKind, OptionalKind, Purpose};
    use crate::engine::Task;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{Commander, GameObject, PlayerState, Step, ZoneId};
    use crate::testing::{
        BOLT, FOREST, ISLAND, MOUNTAIN, MURDER, SWAMP, WALL, cast, choose, commander_table, def,
        def_cmd, extra, extra_def, main_phase_in, pass_until, pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// The events from the first `Resolved` of `card` on.
    pub(super) fn from_resolved(g: &Game, card: DefId) -> &[Event] {
        let at = g
            .events()
            .iter()
            .position(|e| matches!(e, Event::Resolved { card: c, .. } if *c == card));
        &g.events()[at.unwrap_or_else(|| panic!("{card:?} did not resolve: {:?}", g.events()))..]
    }

    pub(super) fn hand(g: &Game, p: PlayerId) -> usize {
        g.state().zone(ZoneId::Hand(p)).len()
    }

    pub(super) fn library(g: &Game, p: PlayerId) -> Vec<ObjectId> {
        g.state().zone(ZoneId::Library(p)).to_vec()
    }

    pub(super) fn life(g: &Game, p: PlayerId) -> i64 {
        g.state().player(p).map_or(0, PlayerState::life)
    }

    pub(super) fn pending_tag(g: &Game) -> Option<(&'static str, PlayerId)> {
        g.pending().map(|d| (d.kind.tag(), d.player))
    }

    /// Puts `p`'s hand into their graveyard, then `cards` into their hand
    /// in this order, and asks the pending decision again.
    pub(super) fn set_hand(g: &mut Game, p: PlayerId, cards: &[DefId]) {
        for id in g.state().zone(ZoneId::Hand(p)).to_vec() {
            g.move_object(MoveRequest::new(id, ZoneId::Graveyard(p)));
        }
        for card in cards {
            put(g, *card, p, ZoneId::Hand(p));
        }
        g.ask_again();
    }

    /// `players` players with 20 Murders each; P1 casts the test-only card
    /// `name` with `land` in play, and everyone passes until it resolves.
    fn resolve(players: usize, name: &str, land: DefId) -> Game {
        let mut g = main_phase_in(extra(), players, vec![MURDER; 20]);
        put(&mut g, extra_def(name), P1, ZoneId::Hand(P1));
        put(&mut g, land, P1, ZoneId::Battlefield);
        cast(&mut g, name, &[]);
        pass_until_resolved(&mut g);
        g
    }

    /// Checks that the pending decision asks the same when asked again
    /// (Q55), then applies the option with this label.
    pub(super) fn answer(g: &mut Game, label: &str) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(g, label);
    }

    #[test] // CR 608.2c, CR 121.2, CR 119.3, CR 608.2n
    fn sign_makes_its_target_draw_then_lose_life() {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        let sign = def("Test Sign");
        put(&mut g, sign, P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        }
        let before = hand(&g, P2);
        cast(&mut g, "Test Sign", &["Target P2"]);
        pass_until_resolved(&mut g);
        assert_eq!((hand(&g, P2), life(&g, P2)), (before + 2, 18));
        let drew = |e: &Event| matches!(e, Event::Drew { player: P2, .. });
        let events = from_resolved(&g, sign);
        assert!(
            matches!(
                events,
                [
                    Event::Resolved { .. },
                    Event::ZoneChange {
                        from: ZoneId::Library(P2),
                        to: ZoneId::Hand(P2),
                        ..
                    },
                    d1,
                    Event::ZoneChange {
                        from: ZoneId::Library(P2),
                        to: ZoneId::Hand(P2),
                        ..
                    },
                    d2,
                    Event::LifeLost {
                        player: P2,
                        amount: 2
                    },
                    Event::ZoneChange {
                        from: ZoneId::Stack,
                        to: ZoneId::Graveyard(P1),
                        ..
                    },
                ] if drew(d1) && drew(d2)
            ),
            "{events:?}"
        );
    }

    #[test] // CR 608.2d
    fn may_asks_the_controller_and_yes_runs_it() {
        let maybe = extra_def("Test Maybe");
        for (label, drawn) in [("Yes", 1), ("No", 0)] {
            let mut g = resolve(2, "Test Maybe", ISLAND);
            let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            let DecisionKind::Optional { source, kind } = d.kind else {
                panic!("{d:?}");
            };
            assert_eq!(kind, OptionalKind::May);
            assert_eq!(g.state().object(source).map(GameObject::card), Some(maybe));
            assert_eq!((d.player, d.cr.to_string()), (P1, "608.2d".to_owned()));
            assert_eq!(g.option_labels(), ["No", "Yes"]);
            let before = hand(&g, P1);
            answer(&mut g, label);
            assert_eq!(hand(&g, P1), before + drawn, "{label}");
            assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Maybe"]);
            assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        }
    }

    #[test] // CR 608.2d, CR 118.12
    fn if_does_runs_then_after_the_action() {
        let offer = extra_def("Test Offer");
        let mut g = resolve(2, "Test Offer", SWAMP);
        assert!(matches!(
            g.pending().map(|d| &d.kind),
            Some(DecisionKind::Optional {
                kind: OptionalKind::IfDoes,
                ..
            })
        ));
        assert_eq!(g.option_labels(), ["No", "Yes"]);
        let before = hand(&g, P1);
        answer(&mut g, "Yes");
        assert_eq!((hand(&g, P1), life(&g, P1)), (before + 2, 18));
        let events = from_resolved(&g, offer);
        let lost = events.iter().position(|e| {
            matches!(
                e,
                Event::LifeLost {
                    player: P1,
                    amount: 2
                }
            )
        });
        let drew = events
            .iter()
            .position(|e| matches!(e, Event::Drew { player: P1, .. }));
        assert!(lost.is_some() && lost < drew, "{events:?}");

        let mut g = resolve(2, "Test Offer", SWAMP);
        let before = hand(&g, P1);
        answer(&mut g, "No");
        assert_eq!((hand(&g, P1), life(&g, P1)), (before, 20));
        assert!(
            !from_resolved(&g, offer)
                .iter()
                .any(|e| matches!(e, Event::LifeLost { .. } | Event::Drew { .. }))
        );
    }

    #[test] // CR 101.4, H8
    fn for_each_player_goes_in_turn_order_from_the_active_player() {
        let round = extra_def("Test Round");
        let mut g = main_phase_in(extra(), 3, vec![MURDER; 20]);
        pass_until(&mut g, |g| {
            let turn = g.state().turn();
            turn.number() == 2
                && turn.step() == Step::PrecombatMain
                && pending_tag(g) == Some(("Priority", P2))
        });
        put(&mut g, round, P2, ZoneId::Hand(P2));
        put(&mut g, FOREST, P2, ZoneId::Battlefield);
        cast(&mut g, "Test Round", &[]);
        pass_until_resolved(&mut g);
        let drew: Vec<PlayerId> = from_resolved(&g, round)
            .iter()
            .filter_map(|e| match e {
                Event::Drew { player, .. } => Some(*player),
                _ => None,
            })
            .collect();
        assert_eq!(drew, [P2, P3, P1]);
    }

    #[test] // Q55, decided 4, CR 800.4a
    fn an_effect_question_is_asked_again_after_another_player_concedes() {
        let mut g = main_phase_in(extra(), 3, vec![MURDER; 20]);
        put(&mut g, extra_def("Test Maybe"), P1, ZoneId::Hand(P1));
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        answer(&mut g, "Cast Test Maybe");
        answer(&mut g, "Pay with Test Island");
        for _ in 0..3 {
            answer(&mut g, "Pass");
        }
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let asked = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert!(matches!(asked.kind, DecisionKind::Optional { .. }));
        let (cards, deck) = (hand(&g, P1), library(&g, P1));
        assert!(g.concede(P3));
        let again = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (again.player, &again.kind, again.cr),
            (asked.player, &asked.kind, asked.cr)
        );
        assert!(again.id.0 > asked.id.0);
        assert_eq!((hand(&g, P1), library(&g, P1)), (cards, deck));
        answer(&mut g, "Yes");
        assert_eq!(hand(&g, P1), cards + 1);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 6, CR 800.4a
    fn a_controller_who_leaves_at_a_may_ends_the_effect() {
        let maybe = extra_def("Test Maybe");
        let mut g = resolve(3, "Test Maybe", ISLAND);
        assert_eq!(pending_tag(&g), Some(("Optional", P1)));
        assert!(g.concede(P1));
        assert_eq!(pending_tag(&g), Some(("Priority", P2)));
        assert!(g.state().objects().all(|(_, o)| o.owner() != P1));
        assert!(g.state().stack().is_empty());
        assert!(
            !from_resolved(&g, maybe)
                .iter()
                .any(|e| matches!(e, Event::Drew { .. }))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 6, CR 800.4f, CR 118.12a
    fn skipping_a_step_drops_the_asking_frame_and_an_unpaid_cost_lets_the_effect_happen() {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        let source = g.state().zone(ZoneId::Library(P1))[0];
        let ability = AbilityRef {
            card: BOLT,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let task = |frames: Vec<Frame>| {
            Box::new(EffectTask {
                ctx: EffectCtx::new(source, P1, ability),
                frames: frames.into_iter().collect(),
            })
        };
        let ask = |kind| Frame::Ask {
            path: smallvec![1],
            who: P2,
            kind,
        };
        let top_frames = |g: &mut Game| match g.state_mut().procedure_mut().pop_task() {
            Some(Task::Effect(t)) => Some(t.frames.into_vec()),
            _ => None,
        };
        // Not asked whether to pay, they don't pay: the effect (child 0) runs.
        g.skip_effect_step(task(vec![ask(OptionalKind::PayUnless)]));
        assert_eq!(top_frames(&mut g), Some(vec![Frame::Run(smallvec![1, 0])]));
        // Another question is dropped, and the frames under it go on.
        g.skip_effect_step(task(vec![Frame::Run(smallvec![2]), ask(OptionalKind::May)]));
        assert_eq!(top_frames(&mut g), Some(vec![Frame::Run(smallvec![2])]));
        // So is a pick (H5).
        let pick = Pick::exact(
            P2,
            Purpose::Discard,
            smallvec![source],
            1,
            AfterPick::Discard,
        );
        g.skip_effect_step(task(vec![Frame::Run(smallvec![3]), Frame::Pick(pick)]));
        assert_eq!(top_frames(&mut g), Some(vec![Frame::Run(smallvec![3])]));
        // With nothing left, no effect task goes back.
        g.skip_effect_step(task(vec![ask(OptionalKind::IfDoes)]));
        assert_eq!(top_frames(&mut g), None);
    }

    #[test] // decided 3, decided 4: a triggered ability's effect is found by its slot
    fn node_finds_a_triggered_abilitys_effect() {
        use crate::card::effect::{Eff, PlayerSel, Qty};
        use crate::testing::{def_e4b, e4b};
        let pool = e4b();
        let watcher = AbilityRef {
            card: def_e4b("Test Watcher"),
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let draw = Eff::Draw {
            who: PlayerSel::You,
            amount: Qty::Fixed(1),
        };
        assert_eq!(
            super::node(&pool, watcher, &[]),
            Some(&Eff::May(Box::new(draw.clone())))
        );
        assert_eq!(super::node(&pool, watcher, &[0]), Some(&draw));
        let none = AbilityRef {
            slot: AbilitySlot::Printed(1),
            ..watcher
        };
        assert_eq!(super::node(&pool, none, &[]), None);
    }

    #[test] // G6, CR 120.3a, Q55
    fn damage_logs_damage_before_life_lost() {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        cast(&mut g, "Test Bolt", &["Target P2"]);
        pass_until_resolved(&mut g);
        let events = from_resolved(&g, BOLT);
        let at = events
            .iter()
            .position(|e| matches!(e, Event::Damage { amount: 3, .. }))
            .unwrap_or_else(|| panic!("no damage: {events:?}"));
        assert!(
            matches!(
                events.get(at + 1),
                Some(Event::LifeLost {
                    player: P2,
                    amount: 3
                })
            ),
            "{events:?}"
        );
    }

    #[test] // G7, CR 704.5g, CR 701.8a, Q55
    fn state_based_actions_log_destroyed_before_the_zone_change() {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        g.state_mut().add_damage(wall, 4);
        g.sba(crate::engine::SbaTask::default());
        let events = g.events();
        let at = events
            .iter()
            .position(|e| matches!(e, Event::Destroyed { object } if *object == wall))
            .unwrap_or_else(|| panic!("not destroyed: {events:?}"));
        assert!(
            matches!(
                events.get(at + 1),
                Some(Event::ZoneChange { old, to: ZoneId::Graveyard(P2), .. }) if *old == wall
            ),
            "{events:?}"
        );
    }

    /// Test Recall ("return all creatures to their owners' hands"), cast by
    /// P1 with two commanders on the battlefield, resolving: the first
    /// question is pending.
    fn recall(commanders: &[&[&str]], names: &[(PlayerId, &str)]) -> (Game, Vec<ObjectId>) {
        let mut g = commander_table(commanders);
        let ids: Vec<ObjectId> = names
            .iter()
            .map(|&(owner, name)| {
                let card = g
                    .state()
                    .commanders()
                    .list()
                    .iter()
                    .find(|c| c.owner() == owner && c.def() == def_cmd(name))
                    .and_then(Commander::object)
                    .unwrap_or_else(|| panic!("no {name}"));
                g.move_object(MoveRequest::new(card, ZoneId::Battlefield).controller(owner))
                    .moved()
                    .unwrap_or_else(|| panic!("no move"))
            })
            .collect();
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        put(&mut g, def_cmd("Test Recall"), P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Recall", &[]);
        pass_until_resolved(&mut g);
        (g, ids)
    }

    fn commander_asked(g: &Game) -> Option<(PlayerId, ObjectId)> {
        let d = g.pending()?;
        match d.kind {
            DecisionKind::CommanderZone { commander, .. } => Some((d.player, commander)),
            _ => None,
        }
    }

    #[test] // CR 903.9b, decided 7 of plan E4f
    fn place_asks_each_commander_before_anything_moves() {
        let (mut g, ids) = recall(
            &[&["Test Partner Red", "Test Partner Blue"], &[]],
            &[(P1, "Test Partner Red"), (P1, "Test Partner Blue")],
        );
        assert_eq!(commander_asked(&g), Some((P1, ids[0])));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let from = g.events().len();
        choose(&mut g, "Put Test Partner Red into hand");
        assert_eq!(commander_asked(&g), Some((P1, ids[1])));
        for &id in &ids {
            assert_eq!(g.state().zone_of(id), Some(ZoneId::Battlefield));
        }
        assert_eq!(g.events().len(), from);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Put Test Partner Blue into the command zone");
        let moves: Vec<ZoneId> = g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    old,
                    to,
                    from: ZoneId::Battlefield,
                    ..
                } if ids.contains(old) => Some(*to),
                _ => None,
            })
            .collect();
        assert_eq!(moves, [ZoneId::Hand(P1), ZoneId::Command]);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 903.9b, CR 800.4a: the others are still asked and moved
    fn a_leaver_does_not_end_the_other_commanders_move() {
        let (mut g, ids) = recall(
            &[&[], &["Test Commander"], &["Test Titan"]],
            &[(P2, "Test Commander"), (P3, "Test Titan")],
        );
        assert_eq!(commander_asked(&g), Some((P2, ids[0])));
        assert!(g.concede(P2));
        assert_eq!(commander_asked(&g), Some((P3, ids[1])));
        choose(&mut g, "Put Test Titan into hand");
        assert!(zone_names(&g, ZoneId::Hand(P3)).contains(&"Test Titan".to_owned()));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
