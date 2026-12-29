//! The cleanup step (CR 514).

use crate::cr;
use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::Task;
use crate::game::Game;
use crate::procs::MoveRequest;
use crate::state::{RuleEnd, ZoneId};

impl Game {
    /// CR 514.1: the active player discards down to the maximum hand size,
    /// one card at a time; then damage wears off and the effects that last
    /// until end of turn end (CR 514.2). No player receives priority
    /// (CR 514.3), unless a state-based action would be performed or an
    /// ability has triggered: then they do, and another cleanup step follows
    /// (CR 514.3a).
    pub(crate) fn cleanup(&mut self) {
        let active = self.state().turn().active();
        let max = self.state().rules().max_hand_size as usize;
        let hand = self.state().zone(ZoneId::Hand(active));
        if self.in_game(active) && hand.len() > max {
            let remaining = u32::try_from(hand.len() - max).unwrap_or(u32::MAX);
            let cards = hand.to_vec();
            self.decide(
                active,
                DecisionKind::Discard { remaining, cards },
                cr::CLEANUP_DISCARD,
                Task::Cleanup,
            );
        } else {
            // CR 514.2: damage marked on permanents is removed and the
            // effects that last until end of turn end, at the same time;
            // those with nothing left to affect go too (N8), and so do the
            // permissions to cast a card this turn (decided 7 of plan E4h).
            self.state_mut().clear_damage();
            self.end_turn_effects();
            self.end_player_rules(RuleEnd::EndOfTurn);
            self.state_mut().turn_mut().end_cast_permissions();
            self.prune_links();
            // CR 514.3a: the check (CR 704.3) and the triggers come before
            // the priority, which `Task::Priority` does first (CR 117.5);
            // when everyone passes with the stack empty the step ends
            // (CR 500.2) and, with `extra_cleanup` set, another begins. The
            // end of the step is not pushed here: the passes push it.
            if self.sba_would_act() || !self.state().pending_triggers().is_empty() {
                self.state_mut().turn_mut().set_extra_cleanup(true);
                self.push_task(Task::Priority { checked: false });
            } else {
                self.push_task(Task::EndStep);
            }
        }
    }

    /// CR 701.9a: the chosen card goes to its owner's graveyard; then the
    /// hand size is checked again.
    pub(crate) fn cleanup_answer(&mut self, decision: PendingDecision, option: usize) {
        let DecisionKind::Discard { cards, .. } = decision.kind else {
            unreachable!("cleanup asked {:?}", decision.kind);
        };
        self.move_object(MoveRequest::new(
            cards[option],
            ZoneId::Graveyard(decision.player),
        ));
        self.push_task(Task::Cleanup);
    }
}

#[cfg(test)]
mod tests {
    use crate::counters::CounterKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::{Step, ZoneId};
    use crate::testing::{
        FOREST, MURDER, cast, def_e4d, e4d, main_phase_in, pass_until, pass_until_resolved, put,
        zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const BF: ZoneId = ZoneId::Battlefield;

    fn cleanups(g: &Game) -> usize {
        g.events()
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    Event::StepBegan {
                        step: Step::Cleanup
                    }
                )
            })
            .count()
    }

    #[test] // CR 514.3a: a state-based action in cleanup gives priority, then another cleanup
    fn a_death_in_cleanup_gives_priority_and_another_cleanup() {
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        let bear = put(&mut g, def_e4d("Test Bear"), P1, BF);
        put(&mut g, def_e4d("Test Growth"), P1, ZoneId::Hand(P1));
        put(&mut g, FOREST, P1, BF);
        cast(&mut g, "Test Growth", &["Target Test Bear (P1)"]);
        pass_until_resolved(&mut g);
        // 5/5 with two -1/-1 counters: 3/3 until the cleanup step.
        g.put_counters(bear, CounterKind::MINUS_ONE, 2);
        g.ask_again();
        assert!(g.state().zone(BF).contains(&bear));
        pass_until(&mut g, |g| {
            g.state().turn().step() == Step::Cleanup
                && g.pending().is_some_and(|d| d.kind.tag() == "Priority")
        });
        // CR 514.2: the +3/+3 ended; CR 704.5f: the Bear died; CR 514.3a:
        // the active player received priority in the cleanup step.
        assert_eq!(g.state().turn().number(), 1);
        assert_eq!(g.pending().map(|d| d.player), Some(P1));
        assert!(!g.state().zone(BF).contains(&bear));
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Growth", "Test Bear"]
        );
        assert_eq!(cleanups(&g), 1);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // Everyone passes: the cleanup step begins again, quietly this time.
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(cleanups(&g), 2);
        assert!(!g.state().turn().extra_cleanup());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 514.3: nothing to do, no priority (G8)
    fn a_quiet_cleanup_gives_no_priority() {
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        while g.state().turn().number() == 1 {
            assert!(
                g.state().turn().step() != Step::Cleanup,
                "priority in the cleanup step"
            );
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(cleanups(&g), 1);
    }
}
