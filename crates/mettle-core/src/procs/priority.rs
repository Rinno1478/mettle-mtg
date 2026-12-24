//! Priority (CR 117): the actions a player may take, the one judge of
//! whether they may take one now, and the answer.

use crate::cr;
use crate::decision::{Action, DecisionKind, PendingDecision};
use crate::engine::{PutTriggersTask, SbaTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::procs::cast::CastWhen;
use crate::state::{GameObject, ZoneId};

/// Why a player may not take an action now (design §5.4). An action is
/// legal when [`Game::check_action`] finds no refusal: the priority action
/// list and castability are both "no refusal", so one judge serves both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// CR 117.1: only the player with priority may take an action.
    NoPriority,
    /// CR 601.3, CR 305.1: a rule must allow the play; E2's rules allow
    /// playing and casting cards from the player's own hand (CR 302.1,
    /// CR 304.1, CR 307.1).
    NotInHand,
    /// CR 117.1a, CR 307.1, CR 305.1: a noninstant spell, or a land, needs a
    /// main phase of the player's own turn with the stack empty.
    SorceryTiming,
    /// CR 305.2: the player has already played a land this turn.
    NoLandPlayLeft,
    /// CR 305.1: only a land card is played as a land.
    NotALand,
    /// CR 305.1, CR 305.9: a land is played, never cast.
    IsALand,
    /// CR 712.11: a spell is cast front face up (another face comes with
    /// multi-face layouts, after the switch).
    Face,
    /// CR 601.2c: target slot `slot` has no legal target.
    NoLegalTarget { slot: u8 },
    /// CR 700.2a: fewer usable modes than the minimum. A mode is usable when
    /// each of its target slots has a legal target (H13); a modal spell's
    /// slots are judged only through its modes.
    NotEnoughModes,
    /// CR 202.1b, CR 118.6: a card with no mana cost has an unpayable cost.
    NoManaCost,
    /// CR 601.2h, CR 118.3: the mana pool and the mana sources can't pay the cost.
    CannotPay,
    /// CR 602.2: only a permanent's controller activates its abilities.
    NotYourPermanent,
    /// CR 605.1a: the permanent has no such mana ability (the cost of one it
    /// has that can't be paid is `CannotPay`).
    CannotActivate,
    /// CR 602.5b: an ability that may be activated only once each turn has
    /// been this turn.
    OncePerTurn,
    /// CR 602.1b: "activate only if [condition]" and the condition is false.
    ConditionFalse,
    /// CR 702.61a: a spell with split second is on the stack, so no spell is
    /// cast and no ability but a mana ability is activated.
    SplitSecond,
    /// CR 602.2: the permanent has no activated ability of that name (not a
    /// mana ability, which `ActivateMana` names).
    NoSuchAbility,
    /// CR 302.6: a creature's {T} or {Q} ability, and it has not been under
    /// its controller's control since their turn began (and has no haste,
    /// CR 702.10c).
    SummoningSick,
    /// CR 101.2, CR 601.3: a static ability of `source` says the player
    /// can't cast this spell.
    CantCast { source: ObjectId },
    /// CR 101.2: a static ability of `source` says the player can't
    /// activate abilities of this permanent.
    CantActivate { source: ObjectId },
}

impl Game {
    /// Every reason `p` may not take `action` now; empty when they may
    /// (design §5.4), so the result alone says whether the action is legal.
    /// All the independent reasons are returned together. A card that is not
    /// in the hand, is a land or has no mana cost is refused for that reason
    /// alone. Whether a cast can be paid is the costly check, made only when
    /// nothing else refused it.
    pub(crate) fn check_action(&self, p: PlayerId, action: &Action) -> Vec<Refusal> {
        let mut refusals = Vec::new();
        if self.state().turn().priority() != Some(p) {
            refusals.push(Refusal::NoPriority);
        }
        match *action {
            Action::Pass => {}
            Action::PlayLand(id) => {
                if self.state().zone_of(id) != Some(ZoneId::Hand(p)) {
                    refusals.push(Refusal::NotInHand);
                    return refusals;
                }
                if !self.chars(id).is_some_and(|c| c.is_land()) {
                    refusals.push(Refusal::NotALand);
                }
                if !self.sorcery_timing(p) {
                    refusals.push(Refusal::SorceryTiming);
                }
                if self.state().player(p).is_none_or(|s| s.lands_played() >= 1) {
                    refusals.push(Refusal::NoLandPlayLeft);
                }
            }
            Action::Cast { card, face } => {
                // CR 702.61a: no spell is cast under split second.
                if self.split_second_on_stack() {
                    refusals.push(Refusal::SplitSecond);
                }
                self.cast_refusals(p, card, face, CastWhen::Priority, &mut refusals);
            }
            Action::Activate { source, ability } => {
                self.activate_refusals(p, source, ability, &mut refusals);
            }
            Action::ActivateMana { source, ability } => {
                let yours = self.state().zone_of(source) == Some(ZoneId::Battlefield)
                    && self.state().object(source).map(GameObject::controller) == Some(p);
                if !yours {
                    refusals.push(Refusal::NotYourPermanent);
                } else if let Some(why) = self.mana_refusal(source, ability) {
                    refusals.push(why);
                }
            }
        }
        refusals
    }

    /// CR 117.1a, CR 307.1: `p`'s main phase with the stack empty.
    pub(crate) fn sorcery_timing(&self, p: PlayerId) -> bool {
        let turn = self.state().turn();
        turn.active() == p && turn.step().is_main() && self.state().stack_is_empty()
    }

    /// A player receives priority (CR 117.1).
    pub(crate) fn priority(&mut self, checked: bool) {
        if !checked {
            // CR 117.5, CR 704.3: state-based actions are performed before a
            // player would receive priority, then the triggered abilities
            // waiting are put on the stack (CR 603.3b; decided 8). Pushed in
            // reverse: the last runs first.
            self.push_task(Task::Priority { checked: true });
            self.push_task(Task::PutTriggers(PutTriggersTask::default()));
            self.push_task(Task::Sba(SbaTask::default()));
            return;
        }
        let turn = self.state().turn();
        let active = turn.active();
        let holder = match turn.priority() {
            Some(p) if self.in_game(p) => p,
            Some(p) => self.next_in_game(p),
            // CR 117.3a: the active player, or the next player in turn order
            // if the active player left the game (CR 800.4j).
            None if self.in_game(active) => active,
            None => self.next_in_game(active),
        };
        self.state_mut().turn_mut().set_priority(Some(holder));
        // CR 732, L13: a state that repeats is a loop; its shortcut comes
        // first, then this priority again.
        if let Some(t) = self.loop_check(holder) {
            self.push_task(Task::Priority { checked: true });
            self.shortcut_step(t);
            return;
        }
        let actions = self.priority_actions(holder);
        self.decide(
            holder,
            DecisionKind::Priority { actions },
            cr::PRIORITY,
            Task::Priority { checked: true },
        );
    }

    /// The actions `p` may take, those [`Game::check_action`] does not
    /// refuse, in the old engine's order (G1): Pass; then the hand in hand
    /// order, a land as `PlayLand` and any other card as `Cast`; then each
    /// permanent `p` controls (battlefield order) with each of its mana
    /// abilities (definition order), then its other activated abilities
    /// (definition order; J10). Under split second (CR 702.61a, J9) only Pass
    /// and the mana abilities remain.
    fn priority_actions(&self, p: PlayerId) -> Vec<Action> {
        let mut actions = vec![Action::Pass];
        let split_second = self.split_second_on_stack();
        let mut offer = |action: Action| {
            if self.check_action(p, &action).is_empty() {
                actions.push(action);
            }
        };
        let hand = if split_second {
            &[][..]
        } else {
            self.state().zone(ZoneId::Hand(p))
        };
        for &id in hand {
            if self.chars(id).is_some_and(|c| c.is_land()) {
                offer(Action::PlayLand(id));
            } else {
                offer(Action::Cast { card: id, face: 0 });
            }
        }
        for &id in self.state().zone(ZoneId::Battlefield) {
            if self.state().object(id).is_none_or(|o| o.controller() != p) {
                continue;
            }
            let Some(c) = self.chars(id) else {
                continue;
            };
            for m in c.mana_abilities() {
                offer(Action::ActivateMana {
                    source: id,
                    ability: c.ability(m.slot),
                });
            }
            if split_second {
                continue;
            }
            for a in c.activated() {
                offer(Action::Activate {
                    source: id,
                    ability: c.ability(a.slot),
                });
            }
        }
        actions
    }

    /// The holder's answer.
    pub(crate) fn priority_answer(&mut self, decision: PendingDecision, option: usize) {
        let DecisionKind::Priority { actions } = decision.kind else {
            unreachable!("priority asked {:?}", decision.kind);
        };
        let p = decision.player;
        match actions[option] {
            Action::Pass => {
                self.state_mut().turn_mut().add_pass();
                let passes = self.state().turn().passes() as usize;
                if passes >= self.players_in_game() {
                    // CR 117.4: all players passed in succession.
                    self.state_mut().turn_mut().reset_passes();
                    if self.state().stack_is_empty() {
                        // CR 500.2: with the stack empty the step ends.
                        self.push_task(Task::EndStep);
                    } else {
                        // CR 405.5: the top item resolves; then priority
                        // (CR 117.3b), state-based actions first (CR 117.5).
                        self.push_task(Task::Priority { checked: false });
                        self.push_task(Task::Resolve);
                    }
                } else {
                    // CR 117.3d: the next player in turn order receives priority.
                    let next = self.next_in_game(p);
                    self.state_mut().turn_mut().set_priority(Some(next));
                    self.push_task(Task::Priority { checked: false });
                }
            }
            Action::PlayLand(id) => {
                // CR 116.2a: a special action, no stack; CR 117.3c: the
                // player keeps priority.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.state_mut().player_mut(p).play_land();
                // CR 305.1: the player who plays it controls it.
                if let Some(new) = self
                    .move_object(MoveRequest::new(id, ZoneId::Battlefield).controller(p))
                    .moved()
                {
                    self.log(Event::LandPlayed {
                        player: p,
                        object: new,
                    });
                }
            }
            Action::Cast { card, face } => {
                // CR 117.3c: the caster receives priority after casting.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.begin_cast(p, card, face);
            }
            Action::ActivateMana { source, ability } => {
                // CR 605.3b: a mana ability uses no stack; CR 117.3c.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.activate_mana(source, ability, None);
            }
            Action::Activate { source, ability } => {
                // CR 602.2a: the ability goes on the stack; CR 117.3c: its
                // controller receives priority after.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.begin_activate(p, source, ability);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{LossReason, PlayerStatus, Step};
    use crate::testing::{lands, mixed, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 800.4j, CR 117.4
    fn priority_skips_players_who_left_and_their_passes_are_not_awaited() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        let mut seen = Vec::new();
        for _ in 0..3 {
            let d = g.pending().unwrap_or_else(|| panic!("over"));
            seen.push((d.player, g.state().turn().step()));
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            seen,
            vec![(P1, Step::Upkeep), (P3, Step::Upkeep), (P1, Step::Draw)]
        );
        assert_eq!(g.decisions_applied(), 3);
    }

    #[test] // CR 117.3a, CR 800.4j
    fn with_the_active_player_gone_the_next_player_gets_priority() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        g.state_mut()
            .player_mut(P1)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        // P1 (holding priority as it left) and P2 pass: two passes end the
        // step, and the draw step's first priority skips P1.
        for _ in 0..2 {
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, g.state().turn().step()), (P2, Step::Draw));
    }
}
