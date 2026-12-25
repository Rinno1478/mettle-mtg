//! Declaring blockers (CR 509.1): each defending player, one creature at a
//! time (K3), each offered only what the declaration vessel accepts
//! (decided 10).

use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::{BlockTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{Attacker, ZoneId};

impl Game {
    /// CR 802.4: the players being attacked, in turn order from the one
    /// after the active player, fixed as the step starts. Each one's
    /// creatures are found when their turn to declare comes.
    pub(crate) fn block_task(&self) -> BlockTask {
        let active = self.state().turn().active();
        let attacked: Vec<PlayerId> = self
            .state()
            .combat()
            .map(|c| c.attackers().iter().map(Attacker::defending).collect())
            .unwrap_or_default();
        let defenders = self
            .turn_order_from(self.next_in_game(active))
            .into_iter()
            .filter(|p| *p != active && attacked.contains(p))
            .collect();
        BlockTask {
            defenders,
            ..BlockTask::default()
        }
    }

    /// The attackers attacking `defender`, in the order declared.
    fn attackers_of(&self, defender: PlayerId) -> Vec<ObjectId> {
        self.state()
            .combat()
            .map(|c| {
                c.attackers()
                    .iter()
                    .filter(|a| a.defending() == defender)
                    .map(Attacker::object)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Asks the next defending creature that has a choice; once every
    /// defending player has chosen, declares the blocks.
    pub(crate) fn block_step(&mut self, mut t: BlockTask) {
        while let Some(&d) = t.defenders.get(t.defender) {
            if !self.in_game(d) {
                // Deviation from the old engine (decided R5', KD-6 in Task 8):
                // a defending player who left the game before finishing
                // declares nothing (CR 800.4a): their pairs so far are
                // dropped, and the others still declare theirs (CR 509.1a).
                // The old engine drops the whole declaration when the one
                // deciding leaves and a block option exists; it logs pairs
                // that named an object which left before their defender
                // finished. A defender who finished keeps their blocks
                // (below), as the old engine does.
                t.chosen.truncate(t.declared);
                t.defender += 1;
                t.started = false;
                continue;
            }
            if !t.started {
                t.candidates = self.block_candidates(d);
                t.next = 0;
                t.started = true;
            }
            let attackers = self.attackers_of(d);
            while let Some(&creature) = t.candidates.get(t.next) {
                // A creature that has since left the game is not asked (a
                // player who conceded took theirs along, CR 800.4a).
                let mut refusals = Vec::new();
                self.blocker_refusals(d, creature, &mut refusals);
                if !refusals.is_empty() {
                    t.next += 1;
                    continue;
                }
                let rest = &t.candidates[t.next + 1..];
                let options = self.block_options(d, creature, &attackers, &t.chosen, rest);
                if !is_a_choice(&options) {
                    t.next += 1;
                    continue;
                }
                self.decide(
                    d,
                    DecisionKind::DeclareBlocker {
                        creature,
                        attackers: options,
                    },
                    crate::cr::DECLARE_BLOCKER,
                    Task::DeclareBlockers(t),
                );
                return;
            }
            self.finish_defender(d, &mut t);
            t.defender += 1;
            t.started = false;
        }
        self.declare_blocks(&t.chosen);
    }

    /// CR 509.1a: the untapped creatures `d` controls, in battlefield
    /// order.
    fn block_candidates(&self, d: PlayerId) -> Vec<ObjectId> {
        self.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .copied()
            .filter(|&id| {
                let mut refusals = Vec::new();
                self.blocker_refusals(d, id, &mut refusals);
                refusals.is_empty()
            })
            .collect()
    }

    /// What `creature` may answer, with `chosen` blocked so far and `rest`
    /// of `d`'s candidates still to be asked: no block (option 0), unless
    /// not blocking would strand a menace attacker (CR 702.111b), then each
    /// attacker of `d`'s it can block with the declaration still legal.
    fn block_options(
        &self,
        d: PlayerId,
        creature: ObjectId,
        attackers: &[ObjectId],
        chosen: &[(ObjectId, ObjectId)],
        rest: &[ObjectId],
    ) -> Vec<Option<ObjectId>> {
        let mut options: Vec<Option<ObjectId>> = Vec::new();
        if self.block_can_complete(d, chosen, rest) {
            options.push(None);
        }
        for &attacker in attackers {
            let mut refusals = Vec::new();
            self.pair_refusals(d, creature, attacker, &mut refusals);
            if !refusals.is_empty() {
                continue;
            }
            let mut trial = chosen.to_vec();
            trial.push((creature, attacker));
            if self.block_can_complete(d, &trial, rest) {
                options.push(Some(attacker));
            }
        }
        debug_assert!(
            !options.is_empty(),
            "menace feasibility always leaves an option"
        );
        options
    }

    /// Whether `d`, when their turn to declare comes with nothing blocked,
    /// is asked about a creature: the first candidate that has a block
    /// choice is asked (`block_step`).
    fn asked_to_block(&self, d: PlayerId) -> bool {
        let candidates = self.block_candidates(d);
        let attackers = self.attackers_of(d);
        candidates.iter().enumerate().any(|(i, &creature)| {
            is_a_choice(&self.block_options(d, creature, &attackers, &[], &candidates[i + 1..]))
        })
    }

    /// The defending players still to be asked about a block after
    /// `departed`, in the block order of the declaration now running
    /// (CR 802.4): the defenders from the later of `departed` and the one
    /// deciding onward, other than `departed`, still in the game, who are
    /// the one deciding (once they have started) or have a creature with a
    /// block choice (CR 509.1a). So the one deciding is left out when they
    /// come before `departed` in that order. Empty when no declaration of
    /// blockers is running or `departed` is no defending player in it.
    /// mettle-parity's KD-6 reads
    /// it just before a concession (plan E4b, decided 20): each defender's
    /// blocks are judged apart (CR 802.4b), so the pairs others chose don't
    /// change what a later defender is offered.
    pub fn defenders_after(&self, departed: PlayerId) -> Vec<PlayerId> {
        let Some(Task::DeclareBlockers(t)) = self.state().top_task() else {
            return Vec::new();
        };
        let Some(at) = t.defenders.iter().position(|&p| p == departed) else {
            return Vec::new();
        };
        t.defenders
            .iter()
            .enumerate()
            .skip(at.max(t.defender))
            .filter(|&(i, &p)| {
                p != departed
                    && self.in_game(p)
                    && ((i == t.defender && t.started) || self.asked_to_block(p))
            })
            .map(|(_, &p)| p)
            .collect()
    }

    /// CR 802.4: `d` has answered for every creature, so their blocks are
    /// declared. A block whose creature or attacker has left the game by
    /// now (CR 506.4) is not one.
    fn finish_defender(&self, d: PlayerId, t: &mut BlockTask) {
        let here = |g: &Game, id| g.state().zone_of(id) == Some(ZoneId::Battlefield);
        let kept: Vec<(ObjectId, ObjectId)> = t.chosen[t.declared..]
            .iter()
            .copied()
            .filter(|&(b, a)| here(self, b) && here(self, a))
            .collect();
        // CR 802.4b: each defending player's blocks are judged apart.
        debug_assert!(
            self.block_refusals(d, &kept).is_empty(),
            "the declared blockers are illegal: {kept:?}"
        );
        t.chosen.truncate(t.declared);
        t.chosen.extend(kept);
        t.declared = t.chosen.len();
    }

    /// CR 509.1: every defending player has finished, so the blocks
    /// declared are logged, in the order chosen, and recorded. A declared
    /// block stays declared when its creature or attacker leaves the game
    /// afterwards (a player conceded, CR 800.4a): its attacker, if still in
    /// combat, is blocked all the same (CR 509.1h), and the pair is
    /// recorded only if both are still on the battlefield (CR 506.4,
    /// CR 509.1g). Where mettle-core differs from the old engine is in
    /// `block_step` (decided R5', KD-6 in Task 8): a defender who left
    /// before finishing declares nothing, and a block that named an object
    /// gone before its defender finished is not declared.
    fn declare_blocks(&mut self, chosen: &[(ObjectId, ObjectId)]) {
        for &(blocker, attacker) in chosen {
            self.log(Event::BlockerDeclared { blocker, attacker });
        }
        for &(blocker, attacker) in chosen {
            self.state_mut().declare_blocker(blocker, attacker);
        }
    }

    /// The answer for the creature asked about: the attacker it blocks, or
    /// none (option 0, when it is offered).
    pub(crate) fn block_answer(
        &mut self,
        mut t: BlockTask,
        decision: PendingDecision,
        option: usize,
    ) {
        let DecisionKind::DeclareBlocker {
            creature,
            attackers,
        } = decision.kind
        else {
            unreachable!("the declaration of blockers asked {:?}", decision.kind);
        };
        if let Some(attacker) = attackers[option] {
            t.chosen.push((creature, attacker));
        }
        t.next += 1;
        self.push_task(Task::DeclareBlockers(t));
    }
}

/// Whether a creature's options make a choice: with no legal block (only
/// option 0, no block), it is not asked.
fn is_a_choice(options: &[Option<ObjectId>]) -> bool {
    options != [None]
}

#[cfg(test)]
mod tests {
    use super::super::BlockRefusal;
    use crate::decision::DecisionKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{Step, ZoneId};
    use crate::testing::{choose, def_a, e4a, main_phase_in, pass_until, put, ready};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    fn game(players: usize) -> Game {
        main_phase_in(e4a(), players, vec![def_a("Test Beast Gift"); 20])
    }

    /// An attacker of P1's, free to attack.
    fn attacker(g: &mut Game, name: &str) -> ObjectId {
        let id = put(g, def_a(name), P1, ZoneId::Battlefield);
        ready(g, id);
        id
    }

    fn defender(g: &mut Game, name: &str, who: PlayerId) -> ObjectId {
        put(g, def_a(name), who, ZoneId::Battlefield)
    }

    fn asks_blocker(g: &Game) -> bool {
        g.pending()
            .is_some_and(|d| matches!(d.kind, DecisionKind::DeclareBlocker { .. }))
    }

    /// Declares each attack by label, then passes priority until the first
    /// blocker is asked about (or the declare blockers step's priority).
    fn to_blocks(g: &mut Game, attacks: &[&str]) {
        pass_until(g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareAttacker")
        });
        for a in attacks {
            while !g.option_labels().contains(&(*a).to_owned()) {
                g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
            }
            choose(g, a);
        }
        pass_until(g, |g| {
            asks_blocker(g)
                || (g.state().turn().step() == Step::DeclareBlockers
                    && g.pending().is_some_and(|d| d.kind.tag() == "Priority"))
        });
    }

    fn declared(g: &Game, from: usize) -> Vec<(ObjectId, ObjectId)> {
        g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::BlockerDeclared { blocker, attacker } => Some((*blocker, *attacker)),
                _ => None,
            })
            .collect()
    }

    #[test] // CR 802.4, K3
    fn defenders_declare_in_turn_order_after_the_active_player() {
        let mut g = game(3);
        let sentry = attacker(&mut g, "Test Sentry");
        let raider = attacker(&mut g, "Test Raider");
        let bear = defender(&mut g, "Test Bear", P2);
        let ogre = defender(&mut g, "Test Ogre", P3);
        let wall = defender(&mut g, "Test Wall", P3);
        to_blocks(
            &mut g,
            &["Test Sentry attacks P3", "Test Raider attacks P2"],
        );
        let d = g
            .pending()
            .cloned()
            .unwrap_or_else(|| panic!("no decision"));
        assert_eq!((d.player, d.cr.to_string()), (P2, "509.1a".to_owned()));
        assert_eq!(
            g.option_labels(),
            [
                "Test Bear doesn't block",
                "Test Bear blocks Test Raider (P1)"
            ]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Test Bear doesn't block");
        // P2 has no more creatures: every one of P3's is asked next, in battlefield order.
        let d = g
            .pending()
            .cloned()
            .unwrap_or_else(|| panic!("no decision"));
        assert_eq!(d.player, P3);
        assert_eq!(
            g.option_labels(),
            [
                "Test Ogre doesn't block",
                "Test Ogre blocks Test Sentry (P1)"
            ]
        );
        choose(&mut g, "Test Ogre doesn't block");
        assert_eq!(
            g.option_labels(),
            [
                "Test Wall doesn't block",
                "Test Wall blocks Test Sentry (P1)"
            ]
        );
        choose(&mut g, "Test Wall doesn't block");
        assert!(!asks_blocker(&g));
        assert_eq!(g.state().turn().step(), Step::DeclareBlockers);
        let _ = (sentry, raider, bear, ogre, wall);
    }

    #[test] // CR 702.9b, CR 702.17b, K3
    fn flying_needs_flying_or_reach_to_block() {
        let mut g = game(2);
        attacker(&mut g, "Test Bird");
        defender(&mut g, "Test Bear", P2);
        defender(&mut g, "Test Archer", P2);
        to_blocks(&mut g, &["Test Bird attacks P2"]);
        // The Bear can't block it: it is not asked.
        assert_eq!(
            g.option_labels(),
            [
                "Test Archer doesn't block",
                "Test Archer blocks Test Bird (P1)"
            ]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        assert!(
            g.pending()
                .is_some_and(crate::decision::PendingDecision::has_decline)
        );
    }

    #[test] // CR 702.16f
    fn protection_from_red_is_not_blocked_by_red() {
        let mut g = game(2);
        attacker(&mut g, "Test Paladin");
        defender(&mut g, "Test Ogre", P2);
        defender(&mut g, "Test Bear", P2);
        to_blocks(&mut g, &["Test Paladin attacks P2"]);
        assert_eq!(
            g.option_labels(),
            [
                "Test Bear doesn't block",
                "Test Bear blocks Test Paladin (P1)"
            ]
        );
    }

    #[test] // CR 702.111b, K3
    fn menace_needs_two_blockers() {
        // One candidate can't block it: not asked.
        let mut g = game(2);
        attacker(&mut g, "Test Brute");
        defender(&mut g, "Test Bear", P2);
        to_blocks(&mut g, &["Test Brute attacks P2"]);
        assert!(!asks_blocker(&g));
        // Two candidates: the first may block; the second then has only the block.
        let mut g = game(2);
        let brute = attacker(&mut g, "Test Brute");
        let bear = defender(&mut g, "Test Bear", P2);
        defender(&mut g, "Test Ogre", P2);
        to_blocks(&mut g, &["Test Brute attacks P2"]);
        assert_eq!(
            g.option_labels(),
            [
                "Test Bear doesn't block",
                "Test Bear blocks Test Brute (P1)"
            ]
        );
        choose(&mut g, "Test Bear blocks Test Brute (P1)");
        assert_eq!(g.option_labels(), ["Test Ogre blocks Test Brute (P1)"]);
        assert!(g.pending().is_some_and(|d| !d.has_decline()));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        let from = g.events().len();
        choose(&mut g, "Test Ogre blocks Test Brute (P1)");
        assert_eq!(declared(&g, from).len(), 2);
        let blockers = g
            .state()
            .combat()
            .and_then(|c| c.attacker(brute))
            .map(|a| a.blockers().len());
        assert_eq!(blockers, Some(2));
        let _ = bear;
        // The first one declining leaves the second no block: not asked.
        let mut g = game(2);
        attacker(&mut g, "Test Brute");
        defender(&mut g, "Test Bear", P2);
        defender(&mut g, "Test Ogre", P2);
        to_blocks(&mut g, &["Test Brute attacks P2"]);
        choose(&mut g, "Test Bear doesn't block");
        assert!(!asks_blocker(&g));
    }

    #[test] // CR 509.1h, CR 802.4, K3
    fn blocks_are_logged_after_every_defender_has_chosen() {
        let mut g = game(3);
        let sentry = attacker(&mut g, "Test Sentry");
        let raider = attacker(&mut g, "Test Raider");
        let bear = defender(&mut g, "Test Bear", P2);
        let ogre = defender(&mut g, "Test Ogre", P3);
        to_blocks(
            &mut g,
            &["Test Sentry attacks P3", "Test Raider attacks P2"],
        );
        let from = g.events().len();
        choose(&mut g, "Test Bear blocks Test Raider (P1)");
        assert_eq!(declared(&g, from), []);
        choose(&mut g, "Test Ogre blocks Test Sentry (P1)");
        assert_eq!(declared(&g, from), [(bear, raider), (ogre, sentry)]);
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        for (a, b) in [(raider, bear), (sentry, ogre)] {
            let at = combat.attacker(a).unwrap_or_else(|| panic!("no attacker"));
            assert!(at.blocked());
            assert_eq!(at.blockers(), [b]);
            assert_eq!(combat.blocking(b), Some(a));
        }
        // K11: the view shows what a creature blocks.
        assert_eq!(
            g.view(P1).object(bear).map(|o| o.blocking),
            Some(Some(raider))
        );
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(g.state().turn().step(), Step::DeclareBlockers);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 10, CR 509.1a, CR 702.9b, CR 702.16f, CR 702.111b, CR 802.4b
    fn the_block_vessel_names_what_is_illegal() {
        let mut g = game(3);
        let bird = attacker(&mut g, "Test Bird");
        let paladin = attacker(&mut g, "Test Paladin");
        let brute = attacker(&mut g, "Test Brute");
        let raider = attacker(&mut g, "Test Raider");
        let elsewhere = attacker(&mut g, "Test Sentry");
        let bear = defender(&mut g, "Test Bear", P2);
        let ogre = defender(&mut g, "Test Ogre", P2);
        let tapped = defender(&mut g, "Test Bear", P2);
        let archer = defender(&mut g, "Test Archer", P2);
        let land = put(&mut g, crate::testing::MOUNTAIN, P2, ZoneId::Battlefield);
        let dead = put(&mut g, def_a("Test Bear"), P2, ZoneId::Graveyard(P2));
        let mine = attacker(&mut g, "Test Bear");
        g.state_mut().set_tapped(tapped, true);
        to_blocks(
            &mut g,
            &[
                "Test Bird attacks P2",
                "Test Paladin attacks P2",
                "Test Brute attacks P2",
                "Test Raider attacks P2",
                "Test Sentry attacks P3",
            ],
        );
        let r = |g: &Game, blocks: &[(ObjectId, ObjectId)]| g.block_refusals(P2, blocks);
        assert_eq!(r(&g, &[(bear, raider)]), []);
        assert_eq!(r(&g, &[(archer, bird)]), []);
        assert_eq!(r(&g, &[(bear, bird)]), [BlockRefusal::Flying]);
        assert_eq!(r(&g, &[(ogre, paladin)]), [BlockRefusal::Protection]);
        assert_eq!(r(&g, &[(bear, paladin)]), []);
        assert_eq!(r(&g, &[(bear, brute)]), [BlockRefusal::Menace]);
        assert_eq!(r(&g, &[(bear, brute), (ogre, brute)]), []);
        assert_eq!(r(&g, &[(tapped, raider)]), [BlockRefusal::Tapped]);
        assert_eq!(r(&g, &[(bear, elsewhere)]), [BlockRefusal::NotAttackingYou]);
        assert_eq!(r(&g, &[(mine, raider)]), [BlockRefusal::NotYours]);
        assert_eq!(r(&g, &[(land, raider)]), [BlockRefusal::NotACreature]);
        // CR 509.1a: a creature card in a graveyard is no blocker.
        assert_eq!(r(&g, &[(dead, raider)]), [BlockRefusal::NotACreature]);
        // CR 509.1a: one creature blocks one creature, so two pairs of it
        // are one refusal (the second).
        assert_eq!(
            r(&g, &[(bear, raider), (bear, bird)]),
            [BlockRefusal::Flying, BlockRefusal::BlocksTwice]
        );
        assert_eq!(
            r(&g, &[(bear, raider), (bear, raider)]),
            [BlockRefusal::BlocksTwice]
        );
        // The whole declaration: every block is judged, then the menace.
        assert_eq!(
            r(&g, &[(bear, bird), (ogre, paladin), (archer, brute)]),
            [
                BlockRefusal::Flying,
                BlockRefusal::Protection,
                BlockRefusal::Menace
            ]
        );
        assert_eq!(r(&g, &[]), []);
    }

    #[test] // CR 509.1h, CR 509.1g, CR 506.4
    fn a_blocker_that_leaves_keeps_the_attacker_blocked() {
        let mut g = game(2);
        let raider = attacker(&mut g, "Test Raider");
        let bear = defender(&mut g, "Test Bear", P2);
        to_blocks(&mut g, &["Test Raider attacks P2"]);
        choose(&mut g, "Test Bear blocks Test Raider (P1)");
        g.move_object(MoveRequest::new(bear, ZoneId::Graveyard(P2)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        let at = combat.attacker(raider).unwrap_or_else(|| panic!("gone"));
        assert!(at.blocked());
        assert_eq!(at.blockers(), []);
        // CR 506.4: the leaving blocker's pair goes. When an attacker leaves
        // instead, its blockers stay blocking creatures (CR 509.1g; kiln
        // drops them, KD-7 in Task 8; tested in damage.rs).
        assert_eq!(combat.blocking(bear), None);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1 attacks P2 (Raider) and P3 (Sentry); P2 has a Bear and an Ogre,
    /// P3 a Wall and a Bear.
    fn pod() -> (Game, ObjectId, ObjectId, [ObjectId; 4]) {
        let mut g = game(3);
        let raider = attacker(&mut g, "Test Raider");
        let sentry = attacker(&mut g, "Test Sentry");
        let bear2 = defender(&mut g, "Test Bear", P2);
        let ogre2 = defender(&mut g, "Test Ogre", P2);
        let wall3 = defender(&mut g, "Test Wall", P3);
        let bear3 = defender(&mut g, "Test Bear", P3);
        to_blocks(
            &mut g,
            &["Test Raider attacks P2", "Test Sentry attacks P3"],
        );
        (g, raider, sentry, [bear2, ogre2, wall3, bear3])
    }

    fn pending_is(g: &Game) -> Option<(PlayerId, &'static str)> {
        g.pending().map(|d| (d.player, d.kind.tag()))
    }

    #[test] // CR 800.4a, CR 509.1a: the deciding defender concedes
    fn a_defender_who_concedes_declares_nothing_and_the_others_still_do() {
        let (mut g, raider, sentry, [bear2, _, wall3, _]) = pod();
        choose(&mut g, "Test Bear blocks Test Raider (P1)");
        assert_eq!(pending_is(&g), Some((P2, "DeclareBlocker")));
        let from = g.events().len();
        assert!(g.concede(P2));
        // P3 is asked about their creatures, in battlefield order.
        assert_eq!(pending_is(&g), Some((P3, "DeclareBlocker")));
        assert_eq!(
            g.option_labels(),
            [
                "Test Wall doesn't block",
                "Test Wall blocks Test Sentry (P1)"
            ]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Test Wall blocks Test Sentry (P1)");
        choose(&mut g, "Test Bear doesn't block");
        // P2's Bear block was never declared: no event, no record.
        assert_eq!(declared(&g, from), [(wall3, sentry)]);
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        assert!(combat.attacker(raider).is_some_and(|a| !a.blocked()));
        assert!(
            combat
                .attacker(sentry)
                .is_some_and(crate::state::Attacker::blocked)
        );
        assert_eq!(combat.blocking(bear2), None);
        assert_eq!(pending_is(&g), Some((P1, "Priority")));
        assert_eq!(g.state().turn().step(), Step::DeclareBlockers);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, CR 509.1a: a defender yet to decide concedes
    fn a_defender_who_concedes_before_their_turn_is_not_asked() {
        let (mut g, raider, _, [bear2, ..]) = pod();
        choose(&mut g, "Test Bear blocks Test Raider (P1)");
        assert_eq!(g.option_labels()[0], "Test Ogre doesn't block");
        let from = g.events().len();
        assert!(g.concede(P3));
        // P2 goes on with the Ogre.
        assert_eq!(pending_is(&g), Some((P2, "DeclareBlocker")));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Test Ogre doesn't block");
        // Nothing is asked of P3; P2's block is declared.
        assert_eq!(declared(&g, from), [(bear2, raider)]);
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        assert_eq!(combat.blocking(bear2), Some(raider));
        assert!(
            combat
                .attacker(raider)
                .is_some_and(crate::state::Attacker::blocked)
        );
        assert_eq!(pending_is(&g), Some((P1, "Priority")));
        assert_eq!(g.state().turn().step(), Step::DeclareBlockers);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, CR 800.4j: the attacking player concedes
    fn blocks_naming_a_conceding_attackers_creatures_are_not_declared() {
        let (mut g, ..) = pod();
        choose(&mut g, "Test Bear blocks Test Raider (P1)");
        let from = g.events().len();
        assert!(g.concede(P1));
        // Right away: their attackers are gone, so no blocker is asked.
        assert!(!asks_blocker(&g));
        assert_eq!(declared(&g, from), []);
        assert_eq!(pending_is(&g), Some((P2, "Priority")));
        assert_eq!(g.state().turn().step(), Step::DeclareBlockers);
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        assert!(combat.attackers().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// The read mettle-parity's KD-6 takes before a concession (plan E4b's
    /// Task 9): who is still to be asked about a block after a defender.
    #[test] // CR 802.4, CR 509.1a, CR 702.9b, CR 800.4a
    fn defenders_after_names_the_defenders_still_to_be_asked() {
        const P4: PlayerId = PlayerId(3);
        let mut g = game(4);
        attacker(&mut g, "Test Raider");
        attacker(&mut g, "Test Bird");
        attacker(&mut g, "Test Sentry");
        defender(&mut g, "Test Bear", P2);
        // P3's Bear can't block the flying Bird (CR 702.9b): P3 is not asked.
        defender(&mut g, "Test Bear", P3);
        defender(&mut g, "Test Wall", P4);
        // No declaration is running yet.
        assert_eq!(g.defenders_after(P2), []);
        to_blocks(
            &mut g,
            &[
                "Test Raider attacks P2",
                "Test Bird attacks P3",
                "Test Sentry attacks P4",
            ],
        );
        assert_eq!(pending_is(&g), Some((P2, "DeclareBlocker")));
        assert_eq!(g.defenders_after(P2), [P4]);
        assert_eq!(g.defenders_after(P3), [P4]);
        assert_eq!(g.defenders_after(P4), []);
        // The attacking player is no defender.
        assert_eq!(g.defenders_after(P1), []);
        // Reading changes nothing.
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        // P2 concedes: the one asked next is the first the read named.
        assert!(g.concede(P2));
        assert_eq!(pending_is(&g), Some((P4, "DeclareBlocker")));
        assert_eq!(g.defenders_after(P4), []);
        choose(&mut g, "Test Wall doesn't block");
        assert_eq!(pending_is(&g), Some((P1, "Priority")));
        assert_eq!(g.defenders_after(P4), []);
    }

    /// When nobody after the defender can block, the declaration ends with
    /// them: the read is empty, though those players are attacked.
    #[test] // CR 802.4, CR 509.1a, CR 800.4a
    fn defenders_after_is_empty_when_nobody_after_can_block() {
        let (mut g, _, _, [_, _, wall3, bear3]) = pod();
        // P3's creatures are tapped: they can't block (CR 509.1a).
        g.state_mut().set_tapped(wall3, true);
        g.state_mut().set_tapped(bear3, true);
        assert_eq!(pending_is(&g), Some((P2, "DeclareBlocker")));
        assert_eq!(g.defenders_after(P2), []);
        assert!(g.concede(P2));
        assert_eq!(pending_is(&g), Some((P1, "Priority")));
    }

    #[test] // CR 802.4, CR 509.1h, CR 506.4: a defender who finished keeps their blocks
    fn a_defender_who_finished_and_then_leaves_keeps_the_attacker_blocked() {
        let (mut g, raider, sentry, [bear2, _, wall3, bear3]) = pod();
        choose(&mut g, "Test Bear blocks Test Raider (P1)");
        choose(&mut g, "Test Ogre doesn't block");
        assert_eq!(pending_is(&g), Some((P3, "DeclareBlocker")));
        let from = g.events().len();
        assert!(g.concede(P2));
        assert_eq!(pending_is(&g), Some((P3, "DeclareBlocker")));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Test Wall doesn't block");
        choose(&mut g, "Test Bear blocks Test Sentry (P1)");
        // P2's block was declared before P2 left, and is logged first.
        assert_eq!(declared(&g, from), [(bear2, raider), (bear3, sentry)]);
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        // The attacker stays blocked (CR 509.1h); its blocker is gone.
        let at = combat.attacker(raider).unwrap_or_else(|| panic!("gone"));
        assert!(at.blocked());
        assert_eq!(at.blockers(), []);
        assert_eq!(combat.blocking(bear2), None);
        let at = combat.attacker(sentry).unwrap_or_else(|| panic!("gone"));
        assert!(at.blocked());
        assert_eq!(at.blockers(), [bear3]);
        assert_eq!(combat.blocking(bear3), Some(sentry));
        let _ = wall3;
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 509.1g, CR 510.4, CR 800.4j: the attacker leaves after its blocker's defender finished
    fn a_blocker_stays_a_blocking_creature_when_its_attacker_leaves_before_the_declaration_ends() {
        let mut g = game(3);
        let raider = attacker(&mut g, "Test Raider");
        attacker(&mut g, "Test Sentry");
        let knight = defender(&mut g, "Test Knight", P2);
        defender(&mut g, "Test Wall", P3);
        to_blocks(
            &mut g,
            &["Test Raider attacks P2", "Test Sentry attacks P3"],
        );
        choose(&mut g, "Test Knight blocks Test Raider (P1)");
        assert_eq!(pending_is(&g), Some((P3, "DeclareBlocker")));
        assert!(g.concede(P1));
        // P3 has nothing left to block, so the declaration ends.
        assert!(!asks_blocker(&g));
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        assert!(combat.attacker(raider).is_none());
        assert_eq!(combat.blocking(knight), None);
        assert!(combat.blocking_creatures().contains(&knight));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // The Knight strikes first, so the first strike damage step comes next.
        pass_until(&mut g, |g| g.state().turn().step() != Step::DeclareBlockers);
        assert_eq!(g.state().turn().step(), Step::FirstStrikeDamage);
    }
}
