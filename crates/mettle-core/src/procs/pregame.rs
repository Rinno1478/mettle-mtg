//! The actions from an opening hand (CR 103.6; decided 8 of plan E4g), as
//! the old engine takes them (`pregame_step`): once the mulligans are done
//! and before the first turn, the starting player, then each other player in
//! turn order, may begin the game with cards of their opening hand on the
//! battlefield, one card at a time and in any order, until they stop. Only
//! a game whose pool has such a card has this task (`Game::new`).

use crate::cr;
use crate::decision::{DecisionKind, PendingDecision, Purpose};
use crate::engine::Task;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, EffectTask};
use crate::state::ZoneId;

impl Game {
    /// The player `next` seats after the starting player in turn order, every
    /// seat counted as the game began (the old engine fixes the order then);
    /// `None` after the last.
    fn pregame_player(&self, next: u8) -> Option<PlayerId> {
        let seats = self.state().player_count();
        let next = usize::from(next);
        if next >= seats {
            return None;
        }
        let start = usize::from(self.state().turn().starting_player().0);
        u8::try_from((start + next) % seats).ok().map(PlayerId)
    }

    /// The cards in `p`'s hand whose action from an opening hand `p` may
    /// take, in hand order: the starting player takes none that says "and
    /// you're not the starting player" (CR 103.6).
    fn pregame_candidates(&self, p: PlayerId) -> Vec<ObjectId> {
        let starting = self.state().turn().starting_player() == p;
        self.state()
            .zone(ZoneId::Hand(p))
            .iter()
            .copied()
            .filter(|&id| {
                self.chars(id)
                    .and_then(|c| c.opening_hand())
                    .is_some_and(|o| !(starting && o.not_starting_player))
            })
            .collect()
    }

    /// The pregame task: asks the player `next` seats after the starting
    /// player which card to begin the game with, `Stop` first. A player who
    /// left the game or has no such card is not asked (S8).
    pub(crate) fn pregame(&mut self, next: u8) {
        let Some(p) = self.pregame_player(next) else {
            return;
        };
        let candidates = if self.in_game(p) {
            self.pregame_candidates(p)
        } else {
            Vec::new()
        };
        let Some(&source) = candidates.first() else {
            self.push_task(Task::Pregame {
                next: next.saturating_add(1),
            });
            return;
        };
        let cards = std::iter::once(None)
            .chain(candidates.into_iter().map(Some))
            .collect();
        let kind = DecisionKind::ChooseCard {
            source,
            purpose: Purpose::BeginOnBattlefield,
            cards,
        };
        self.decide(p, kind, cr::OPENING_HAND, Task::Pregame { next });
    }

    /// `Stop` ends the player's actions; a card's action runs as an effect
    /// with the card as its source, and the same player is asked again once
    /// it is done (CR 103.6: any such actions, in any order).
    pub(crate) fn pregame_answer(&mut self, next: u8, decision: PendingDecision, option: usize) {
        let DecisionKind::ChooseCard { cards, .. } = decision.kind else {
            unreachable!("the pregame asked {:?}", decision.kind);
        };
        let Some(card) = cards[option] else {
            self.push_task(Task::Pregame {
                next: next.saturating_add(1),
            });
            return;
        };
        self.push_task(Task::Pregame { next });
        let Some(ability) = self
            .chars(card)
            .and_then(|c| c.opening_hand().map(|o| c.ability(o.slot)))
        else {
            return;
        };
        let ctx = EffectCtx::new(card, decision.player, ability);
        self.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::Task;
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::state::ZoneId;
    use crate::testing::{WASTES, def_e4g, e4f, e4g, put, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// Each decision's tag, player and labels, from the first to the first
    /// priority, answering 0 (keep) to each before it.
    fn to_first_priority(g: &mut Game) -> Vec<(&'static str, PlayerId, Vec<String>)> {
        let mut seen = Vec::new();
        while let Some(d) = g.pending() {
            let tag = d.kind.tag();
            seen.push((tag, d.player, g.option_labels()));
            if tag == "Priority" {
                break;
            }
            g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        seen
    }

    fn has_pregame(g: &mut Game) -> bool {
        let tasks = g.state_mut().procedure_mut().tasks();
        tasks.iter().any(|t| matches!(t, Task::Pregame { .. }))
    }

    #[test] // decided 8 of plan E4g, CR 103.6
    fn no_pregame_without_opening_hand_cards() {
        assert!(!e4f().has_opening_hand_actions());
        assert!(e4g().has_opening_hand_actions());
        let s = setup(vec![vec![WASTES; 20]; 2], Some(P1));
        let mut e4f_game = Game::new(e4f(), &s).unwrap_or_else(|e| panic!("{e}"));
        let mut e4g_game = Game::new(e4g(), &s).unwrap_or_else(|e| panic!("{e}"));
        assert!(!has_pregame(&mut e4f_game));
        // Between the first turn and the mulligans.
        let tasks = e4g_game.state_mut().procedure_mut().tasks();
        assert_eq!(tasks[..2], [Task::BeginTurn, Task::Pregame { next: 0 }]);
        // The first decisions are as they were; with no such card in a hand
        // the pregame asks nothing either.
        let before = to_first_priority(&mut e4f_game);
        let tags: Vec<(&str, PlayerId)> = before.iter().map(|(t, p, _)| (*t, *p)).collect();
        assert_eq!(tags, [("Mulligan", P1), ("Mulligan", P2), ("Priority", P1)]);
        assert_eq!(to_first_priority(&mut e4g_game), before);
        assert!(!has_pregame(&mut e4g_game));
        assert!(e4f_game.check_invariants().is_ok());
        assert!(e4g_game.check_invariants().is_ok());
    }

    #[test] // CR 103.6, CR 800.4a
    fn a_player_who_left_is_not_asked() {
        // P1 starts; P2 and P3 each have a Test Caverns in hand.
        let s = setup(vec![vec![WASTES; 20]; 3], Some(P1));
        let mut g = Game::new(e4g(), &s).unwrap_or_else(|e| panic!("{e}"));
        let caverns = def_e4g("Test Caverns");
        put(&mut g, caverns, P2, ZoneId::Hand(P2));
        put(&mut g, caverns, P3, ZoneId::Hand(P3));
        while g.pending().is_some_and(|d| d.kind.tag() == "Mulligan") {
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.kind.tag(), d.player), ("ChooseCard", P2));
        // Only the decider sees the question, with its labels.
        for p in [P1, P2, P3] {
            g.audit_view(p).unwrap_or_else(|e| panic!("{e}"));
            let decision = g.view(p).snapshot().decision;
            let labels = decision.map(|d| d.labels);
            let want = (p == P2).then(|| {
                vec![
                    "Stop".to_owned(),
                    "Begin the game with Test Caverns".to_owned(),
                ]
            });
            assert_eq!(labels, want, "{p}");
        }
        // P2 concedes: P3 is asked next (CR 800.4a).
        assert!(g.concede(P2));
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.kind.tag(), d.player), ("ChooseCard", P3));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.kind.tag(), d.player), ("Priority", P1));
        assert!(g.check_invariants().is_ok());
    }
}
