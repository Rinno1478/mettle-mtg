//! The task stack. Rules procedures are tasks kept in the game's state; the
//! engine runs the top task until a decision is pending or the game is over.
//! A task that asks a decision first pushes itself back, so the task on top
//! is always the one that asked, and the answer goes to its procedure.

use mettle_types::CrRef;
use smallvec::SmallVec;

use crate::card::AbilityRef;
use crate::cost::CostReq;
use crate::decision::{DecisionKind, PendingDecision};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::EffectTask;
use crate::procs::loops::ShortcutTask;
use crate::procs::replace::DrawTask;
use crate::state::{GameResult, PlayerState, Target};

type Players = SmallVec<[PlayerId; 8]>;

/// A suspended rules procedure.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Task {
    /// CR 103.5: draw the opening hands.
    OpeningHands,
    /// CR 103.5: players who have not kept declare, in turn order.
    MulliganRound,
    /// CR 103.5: `order[next]` declares; `takers` have chosen to mulligan.
    MulliganDeclare {
        order: Players,
        next: usize,
        takers: Players,
    },
    /// CR 103.5: `player` puts `remaining` more cards on the bottom.
    MulliganBottom {
        player: PlayerId,
        remaining: u32,
    },
    /// CR 500.1: the next turn begins.
    BeginTurn,
    BeginStep,
    /// CR 514.1: the cleanup step's discard to maximum hand size.
    Cleanup,
    /// CR 704.3: state-based actions are performed, then checked again.
    Sba(SbaTask),
    /// CR 500.5: the current step ends.
    EndStep,
    /// CR 117.5: `checked` means state-based actions were already performed
    /// for this grant of priority.
    Priority {
        checked: bool,
    },
    /// CR 601.2: casting a spell, from its targets to becoming cast.
    Cast(CastTask),
    /// CR 601.2g: paying a mana cost by hand, a spell's or one its effect
    /// asks for (H12).
    ManualPay(ManualPayTask),
    /// CR 608.1: the top item of the stack resolves.
    Resolve,
    /// CR 608.2c: a spell's effect, one frame at a time (decided 4). Boxed,
    /// so the other tasks don't take its size (R7).
    Effect(Box<EffectTask>),
    /// CR 608.2n: once its effect is done, the spell goes to its owner's
    /// graveyard (decided 5).
    FinishSpell {
        spell: ObjectId,
    },
    /// CR 608.2n: once its effect is done, the ability ceases to exist: the
    /// topmost stack item of `source` for `ability` is removed (J11).
    FinishAbility {
        source: ObjectId,
        ability: AbilityRef,
    },
    /// CR 601.2h: a payment plan's last step, after its mana abilities have
    /// run (decided 8): `player` spends `spend` from their pool, for the
    /// spell being cast if there is one (CR 106.6).
    SpendMana {
        player: PlayerId,
        spend: [u32; 6],
        spell: Option<ObjectId>,
    },
    /// CR 508.1: the active player declares their attackers, one creature
    /// at a time (K2).
    DeclareAttackers(AttackTask),
    /// CR 509.1: each defending player declares their blockers, one
    /// creature at a time (K3).
    DeclareBlockers(BlockTask),
    /// CR 510.1: the creatures assign their combat damage (one point at a
    /// time when there is a choice), then all of it is dealt (CR 510.2).
    CombatDamage(DamageTask),
    /// CR 603.3b: before a player receives priority, the pending triggered
    /// abilities are put on the stack, the active player's first, then each
    /// other player's in turn order (CR 101.4).
    PutTriggers(PutTriggersTask),
    /// CR 732.2: a loop was found as a player was to receive priority (the
    /// priority is under this task): its shortcut is proposed, answered by
    /// each other player, then taken (L13).
    Shortcut(ShortcutTask),
    /// CR 121.2, CR 614.11: one card drawn that a replacement effect may
    /// change (decided 9).
    Draw(DrawTask),
    /// CR 103.6: the actions from an opening hand, once the mulligans are
    /// done: the player `next` seats after the starting player takes theirs
    /// (decided 8 of plan E4g).
    Pregame {
        next: u8,
    },
    // The test-only variants come last, so the production variants number
    // the same in every build (the derived hash counts them).
    /// Test only: changes the game (P1 gains 1 life), then asks. It breaks the
    /// rule that a procedure changes nothing before it asks.
    #[cfg(test)]
    TestBumpThenAsk,
    /// Test only: logs an event, then asks. It breaks the rule that asking
    /// records nothing.
    #[cfg(test)]
    TestLogThenAsk,
}

/// One check of state-based actions (CR 704.3): the legend-rule groups to
/// ask, then what the answers kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct SbaTask {
    /// The groups to ask (controller, same-name legendary permanents), found
    /// once, when the check starts; `None` before.
    pub(crate) groups: Option<Vec<(PlayerId, Vec<ObjectId>)>>,
    /// The legendary permanents the answers keep, one per group in order:
    /// the group asked next is `groups[kept.len()]`.
    pub(crate) kept: Vec<ObjectId>,
}

/// The declaration of attackers (CR 508.1): the creatures to ask about,
/// fixed when the step starts, and what the answers declared so far.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct AttackTask {
    /// The creatures that can attack, in battlefield order (CR 508.1a).
    pub(crate) candidates: Vec<ObjectId>,
    /// The index in `candidates` of the creature asked next.
    pub(crate) next: usize,
    /// The attacks declared so far: the creature and the player it attacks.
    pub(crate) declared: Vec<(ObjectId, PlayerId)>,
}

/// The declaration of blockers (CR 509.1): the defending players in turn
/// order, fixed when the step starts, the creatures of the one deciding,
/// and what the answers chose so far (K3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct BlockTask {
    /// The players being attacked, from the one after the active player
    /// (CR 802.4).
    pub(crate) defenders: Vec<PlayerId>,
    /// The index in `defenders` of the player deciding.
    pub(crate) defender: usize,
    /// Whether `candidates` was found for that player.
    pub(crate) started: bool,
    /// The untapped creatures that player controls, in battlefield order,
    /// found when their turn to declare comes (CR 509.1a).
    pub(crate) candidates: Vec<ObjectId>,
    /// The index in `candidates` of the creature asked next.
    pub(crate) next: usize,
    /// The blocks chosen so far, every defending player's: the blocker and
    /// the attacker it blocks, in the order chosen. The first `declared` are
    /// the finished defenders' (CR 802.4); the rest are the one deciding's.
    pub(crate) chosen: Vec<(ObjectId, ObjectId)>,
    /// How many of `chosen` belong to defenders who finished.
    pub(crate) declared: usize,
}

/// One combat damage step's assignment (CR 510.1): the combatants that
/// assign damage in it, which of the attackers among them is deciding, and
/// what has been assigned so far. Nothing is dealt until all of it is
/// assigned (CR 510.2), so asking again changes nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct DamageTask {
    /// The attackers, then the blockers, that assign damage in this step
    /// (CR 510.4), fixed when the step starts.
    pub(crate) participants: Vec<ObjectId>,
    /// The index among the participants still attacking of the creature
    /// assigning.
    pub(crate) idx: usize,
    /// The points that creature has left to assign, once it has started.
    pub(crate) remaining: Option<u32>,
    /// What is assigned: source, recipient and amount, merged per source
    /// and recipient in the order first assigned.
    pub(crate) assignments: Vec<(ObjectId, Target, u32)>,
}

/// One round of putting the pending triggered abilities on the stack
/// (CR 603.3b): the players in APNAP order, fixed when the round starts, and
/// the one whose triggers go on next (L4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct PutTriggersTask {
    /// Whether the round has started: `order` is found then.
    pub(crate) started: bool,
    /// The players in the game in turn order from the active player
    /// (CR 101.4).
    pub(crate) order: Players,
    /// The index in `order` of the player whose triggers go on next.
    pub(crate) next: usize,
}

/// `caster` is casting `spell` (already on the stack, CR 601.2a); `stage` is
/// what comes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CastTask {
    pub(crate) spell: ObjectId,
    pub(crate) caster: PlayerId,
    pub(crate) stage: CastStage,
}

/// The stages of casting a spell, in order (CR 601.2b–i).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CastStage {
    /// CR 601.2b, CR 700.2a: a modal spell's modes, one per decision until
    /// no more are chosen (H13, decided 12); other spells skip it.
    Modes,
    /// CR 601.2b, CR 118.9: which cost the spell is cast for (J2).
    Cost,
    /// CR 601.2b, CR 702.33a: whether to pay the kicker cost (J3).
    Kicker,
    /// CR 601.2b, CR 107.3a: the value of X (J4, plan E3b task 5).
    X,
    /// CR 601.2b: how each hybrid and Phyrexian symbol is paid (J5, plan
    /// E3b task 5).
    Symbols,
    /// CR 601.2c: target slot `slot` and the slots after it.
    Targets { slot: u8 },
    /// CR 601.2f–h: the total cost; pay its mana.
    Pay,
    /// CR 601.2h: pay the other parts of the total cost (J7).
    PayOther,
    /// CR 601.2i: the spell becomes cast.
    Done,
}

/// `payer` pays `remaining` one step at a time (CR 601.2g): what is left of
/// `spell`'s mana cost, or of a cost `spell`'s effect asks for ("unless",
/// H12), whose effect goes on under this task once it is paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ManualPayTask {
    pub(crate) spell: ObjectId,
    pub(crate) payer: PlayerId,
    pub(crate) remaining: CostReq,
    /// The total cost of a spell or ability being cast or activated: running
    /// out of steps rewinds it (KD-2). An effect's or a mana ability's
    /// payment never does (decided 10).
    pub(crate) for_cast: bool,
    /// The source whose own {T} or {Q} is part of the cost: it can't also
    /// pay for it (J7).
    pub(crate) except: Option<ObjectId>,
}

impl Game {
    /// Runs tasks until a decision is pending or the game is over.
    pub(crate) fn run(&mut self) {
        while self.state().pending().is_none() && self.state().result().is_none() {
            let Some(task) = self.state_mut().procedure_mut().pop_task() else {
                unreachable!("the task stack never empties while the game runs");
            };
            match task {
                Task::OpeningHands => self.opening_hands(),
                Task::MulliganRound => self.mulligan_round(),
                Task::MulliganDeclare {
                    order,
                    next,
                    takers,
                } => self.mulligan_declare(order, next, takers),
                Task::MulliganBottom { player, remaining } => {
                    self.mulligan_bottom(player, remaining);
                }
                Task::BeginTurn => self.begin_turn(),
                Task::BeginStep => self.begin_step(),
                Task::EndStep => self.end_step(),
                Task::Cleanup => self.cleanup(),
                Task::Sba(t) => self.sba(t),
                Task::Priority { checked } => self.priority(checked),
                Task::Cast(t) => self.cast_step(t),
                Task::ManualPay(t) => self.manual_pay_step(t),
                Task::Resolve => self.resolve_top(),
                Task::Effect(t) => self.effect_step(t),
                Task::FinishSpell { spell } => self.finish_spell(spell),
                Task::FinishAbility { source, ability } => self.finish_ability(source, ability),
                Task::SpendMana {
                    player,
                    spend,
                    spell,
                } => self.spend_mana_for(player, spend, spell),
                Task::DeclareAttackers(t) => self.attack_step(t),
                Task::DeclareBlockers(t) => self.block_step(t),
                Task::CombatDamage(t) => self.damage_step(t),
                Task::PutTriggers(t) => self.put_triggers_step(t),
                Task::Shortcut(t) => self.shortcut_step(t),
                Task::Draw(t) => self.draw_task_step(t),
                Task::Pregame { next } => self.pregame(next),
                #[cfg(test)]
                Task::TestBumpThenAsk => self.test_bump_then_ask(),
                #[cfg(test)]
                Task::TestLogThenAsk => self.test_log_then_ask(),
            }
        }
    }

    /// Gives the answer to the procedure of the task that asked.
    pub(crate) fn answer(&mut self, task: &Task, decision: PendingDecision, option: usize) {
        // One arm per task: the owning procedure handles its own decision.
        match task {
            Task::Priority { .. } => self.priority_answer(decision, option),
            Task::Cleanup => self.cleanup_answer(decision, option),
            Task::MulliganDeclare {
                order,
                next,
                takers,
            } => self.mulligan_answer(order.clone(), *next, takers.clone(), decision, option),
            Task::MulliganBottom { player, remaining } => {
                self.mulligan_bottom_answer(*player, *remaining, decision, option);
            }
            Task::Sba(t) => self.sba_answer(t.clone(), decision, option),
            Task::Cast(t) => self.cast_answer(*t, decision, option),
            Task::ManualPay(t) => self.manual_pay_answer(*t, decision, option),
            Task::Effect(t) => self.effect_answer(t.clone(), &decision, option),
            Task::DeclareAttackers(t) => self.attack_answer(t.clone(), decision, option),
            Task::DeclareBlockers(t) => self.block_answer(t.clone(), decision, option),
            Task::CombatDamage(t) => self.damage_answer(t.clone(), decision, option),
            Task::PutTriggers(t) => self.put_triggers_answer(t.clone(), &decision, option),
            Task::Shortcut(t) => self.shortcut_answer(t.clone(), &decision, option),
            Task::Draw(t) => self.draw_answer(t, &decision.kind, option),
            Task::Pregame { next } => self.pregame_answer(*next, decision, option),
            #[cfg(test)]
            Task::TestBumpThenAsk | Task::TestLogThenAsk => {}
            Task::OpeningHands
            | Task::MulliganRound
            | Task::BeginTurn
            | Task::BeginStep
            | Task::EndStep
            | Task::Resolve
            | Task::FinishSpell { .. }
            | Task::FinishAbility { .. }
            | Task::SpendMana { .. } => {
                unreachable!("{task:?} asks no decision")
            }
        }
    }

    pub(crate) fn push_task(&mut self, task: Task) {
        self.state_mut().procedure_mut().push_task(task);
    }

    /// Pushes `resume` (the task the answer goes to), then asks `player` a
    /// decision; the next decision id goes with it. The only way to ask.
    /// Asking must change nothing: running `resume` again (a concession does
    /// that) must ask the same decision, which `Game::check_rerun` proves.
    pub(crate) fn decide(&mut self, player: PlayerId, kind: DecisionKind, cr: CrRef, resume: Task) {
        let procedure = self.state_mut().procedure_mut();
        procedure.push_task(resume);
        procedure.ask(player, kind, cr);
    }

    /// Ends the game: the pending decision and every task are dropped.
    pub(crate) fn end_game(&mut self, result: GameResult) {
        self.state_mut().procedure_mut().end(result);
        self.log(Event::GameOver);
    }

    /// Whether `p` is a seat of the game and still in it.
    pub(crate) fn in_game(&self, p: PlayerId) -> bool {
        self.state().player(p).is_some_and(PlayerState::in_game)
    }

    pub(crate) fn players_in_game(&self) -> usize {
        self.state().seats().filter(|p| self.in_game(*p)).count()
    }

    /// The players in the game in turn order, from `from` (included if in the game).
    pub(crate) fn turn_order_from(&self, from: PlayerId) -> SmallVec<[PlayerId; 8]> {
        let n = self.state().player_count();
        (0..n)
            .map(|i| PlayerId(u8::try_from((usize::from(from.0) + i) % n).unwrap_or(0)))
            .filter(|p| self.in_game(*p))
            .collect()
    }

    /// The next player in turn order after `p` who is in the game (`p` if
    /// nobody else is).
    pub(crate) fn next_in_game(&self, p: PlayerId) -> PlayerId {
        let n = self.state().player_count();
        (1..=n)
            .map(|i| PlayerId(u8::try_from((usize::from(p.0) + i) % n).unwrap_or(0)))
            .find(|q| self.in_game(*q))
            .unwrap_or(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{LossReason, PlayerStatus};
    use crate::testing::{lands, mixed, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);
    const P4: PlayerId = PlayerId(3);

    fn four_players_without_p3() -> Game {
        let mut g = Game::setup(lands(), &setup(vec![mixed(10); 4], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.state_mut()
            .player_mut(P3)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        g
    }

    #[test] // CR 800.4j: players who left are skipped
    fn turn_order_skips_players_who_left() {
        let g = four_players_without_p3();
        assert_eq!(g.turn_order_from(P2).as_slice(), &[P2, P4, P1]);
        assert_eq!(g.turn_order_from(P3).as_slice(), &[P4, P1, P2]);
        assert_eq!(g.next_in_game(P2), P4);
        assert_eq!(g.next_in_game(P4), P1);
        assert_eq!(g.players_in_game(), 3);
    }

    #[test]
    fn decide_numbers_decisions_and_end_game_drops_them() {
        let mut g = four_players_without_p3();
        let ask = |g: &mut Game| {
            g.decide(
                P1,
                DecisionKind::Priority {
                    actions: vec![crate::decision::Action::Pass],
                },
                crate::cr::PRIORITY,
                Task::BeginTurn,
            );
            g.pending().map(|d| d.id.0)
        };
        assert_eq!(ask(&mut g), Some(0));
        assert_eq!(ask(&mut g), Some(1));
        let result = GameResult::Aborted {
            reason: crate::state::AbortReason::TurnLimit,
            turn: 0,
        };
        g.end_game(result);
        assert!(g.pending().is_none());
        assert_eq!(g.result(), Some(&result));
        assert_eq!(g.state_mut().procedure_mut().pop_task(), None);
        assert_eq!(g.events().last(), Some(&Event::GameOver));
    }
}
