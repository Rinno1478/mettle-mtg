//! Declaring attackers (CR 508.1): one creature at a time (K2), each
//! offered only what the declaration vessel accepts (decided 10).

use crate::card::Keywords;
use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::{AttackTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::ZoneId;

impl Game {
    /// The players the active player may attack, in turn order from them
    /// (CR 802.3): those still in the game, not the active player.
    pub(crate) fn defenders_of(&self, active: PlayerId) -> Vec<PlayerId> {
        self.turn_order_from(active)
            .into_iter()
            .filter(|p| *p != active)
            .collect()
    }

    /// CR 508.1a: the creatures that can attack, found as the step starts,
    /// in battlefield order. None if the active player has left the game or
    /// has nobody to attack.
    pub(crate) fn attack_task(&self) -> AttackTask {
        let active = self.state().turn().active();
        let probe = self.defenders_of(active).first().copied();
        let candidates = match probe {
            Some(defending) if self.in_game(active) => self
                .state()
                .zone(ZoneId::Battlefield)
                .iter()
                .copied()
                .filter(|&id| self.attack_refusals(&[(id, defending)]).is_empty())
                .collect(),
            _ => Vec::new(),
        };
        AttackTask {
            candidates,
            next: 0,
            declared: Vec::new(),
        }
    }

    /// Asks about the next candidate; once the last is answered, applies
    /// the declarations in the order they were made.
    pub(crate) fn attack_step(&mut self, t: AttackTask) {
        let active = self.state().turn().active();
        if let Some(&creature) = t.candidates.get(t.next) {
            // Built for each decision from who is in the game (CR 800.4a):
            // option 0 is no attack, then each player it may attack.
            let mut targets: Vec<Option<PlayerId>> = vec![None];
            targets.extend(
                self.defenders_of(active)
                    .into_iter()
                    .filter(|p| self.attack_refusals(&[(creature, *p)]).is_empty())
                    .map(Some),
            );
            self.decide(
                active,
                DecisionKind::DeclareAttacker { creature, targets },
                crate::cr::DECLARE_ATTACKER,
                Task::DeclareAttackers(t),
            );
            return;
        }
        // CR 508.1: the declaration is whole. A defender who left since an
        // attack was declared keeps it (CR 800.4a; combat damage deals with it).
        debug_assert!(
            self.attack_refusals(
                &t.declared
                    .iter()
                    .copied()
                    .filter(|(_, p)| self.in_game(*p))
                    .collect::<Vec<_>>()
            )
            .is_empty(),
            "the declared attackers are illegal: {:?}",
            t.declared
        );
        for (id, defending) in t.declared {
            // CR 508.1f: attackers tap, except with vigilance (CR 702.20b).
            let vigilant = self
                .chars(id)
                .is_some_and(|c| c.keywords().has(Keywords::VIGILANCE));
            if !vigilant {
                self.state_mut().set_tapped(id, true);
                self.log(Event::Tapped { object: id });
            }
            self.log(Event::AttackerDeclared {
                object: id,
                defending,
            });
            self.state_mut().declare_attacker(id, defending);
        }
    }

    /// CR 508.4: `creature`, put onto the battlefield attacking, attacks
    /// `defending`, after the attackers there are (decided 4 of plan E4h,
    /// S2). Nothing outside a combat.
    pub(crate) fn enter_attacking(&mut self, creature: ObjectId, defending: PlayerId) {
        if self.state().combat().is_none() {
            return;
        }
        self.state_mut().enter_attacking(creature, defending);
        self.log(Event::EnteredAttacking {
            object: creature,
            defending,
        });
    }

    /// The answer for the creature asked about: the player it attacks, or
    /// none (option 0).
    pub(crate) fn attack_answer(
        &mut self,
        mut t: AttackTask,
        decision: PendingDecision,
        option: usize,
    ) {
        let DecisionKind::DeclareAttacker { creature, targets } = decision.kind else {
            unreachable!("the declaration of attackers asked {:?}", decision.kind);
        };
        if let Some(defending) = targets[option] {
            t.declared.push((creature, defending));
        }
        t.next += 1;
        self.push_task(Task::DeclareAttackers(t));
    }
}

#[cfg(test)]
mod tests {
    use super::super::AttackRefusal;
    use crate::decision::DecisionKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{Combat, GameObject, Step, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, cast, choose, def_a, e4a, main_phase_in, pass_until, put, ready,
        steps_began,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// A game of `players` at P1's first main phase; the deck is made of
    /// Test Beast Gift, which does nothing here.
    fn game(players: usize) -> Game {
        main_phase_in(e4a(), players, vec![def_a("Test Beast Gift"); 20])
    }

    /// A permanent of P1's; `ready` ones are not summoning sick (CR 302.6).
    fn creature(g: &mut Game, name: &str, ready_to_attack: bool) -> ObjectId {
        let id = put(g, def_a(name), P1, ZoneId::Battlefield);
        if ready_to_attack {
            ready(g, id);
        }
        id
    }

    fn asks_attacker(g: &Game) -> bool {
        g.pending()
            .is_some_and(|d| matches!(d.kind, DecisionKind::DeclareAttacker { .. }))
    }

    /// Passes priority until the first attacker is asked about.
    fn to_declaration(g: &mut Game) {
        pass_until(g, asks_attacker);
        assert!(asks_attacker(g), "no attacker was asked about");
    }

    /// Passes priority until `step`'s first priority.
    fn to_step(g: &mut Game, step: Step) {
        pass_until(g, |g| {
            g.state().turn().step() == step
                && g.pending().is_some_and(|d| d.kind.tag() == "Priority")
        });
        assert_eq!(g.state().turn().step(), step);
    }

    #[test] // CR 508.1a, K2
    fn attackers_are_asked_one_at_a_time_in_battlefield_order() {
        let mut g = game(3);
        creature(&mut g, "Test Bear", true);
        creature(&mut g, "Test Wall", true);
        creature(&mut g, "Test Raider", false);
        creature(&mut g, "Test Ogre", false);
        to_declaration(&mut g);
        let d = g
            .pending()
            .cloned()
            .unwrap_or_else(|| panic!("no decision"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "508.1a".to_owned()));
        assert_eq!(
            g.option_labels(),
            [
                "Test Bear doesn't attack",
                "Test Bear attacks P2",
                "Test Bear attacks P3"
            ]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Test Bear doesn't attack");
        // The next is the Raider (haste): the Wall has defender, the Ogre is sick.
        assert_eq!(
            g.option_labels(),
            [
                "Test Raider doesn't attack",
                "Test Raider attacks P2",
                "Test Raider attacks P3"
            ]
        );
        choose(&mut g, "Test Raider doesn't attack");
        assert!(!asks_attacker(&g));
        assert_eq!(g.state().turn().step(), Step::DeclareAttackers);
        assert!(g.state().combat().is_some_and(|c| c.attackers().is_empty()));
    }

    #[test] // CR 508.1a, K2: with one opponent it is still asked
    fn a_single_opponent_is_still_asked() {
        let mut g = game(2);
        creature(&mut g, "Test Bear", true);
        to_declaration(&mut g);
        assert_eq!(
            g.option_labels(),
            ["Test Bear doesn't attack", "Test Bear attacks P2"]
        );
    }

    #[test] // CR 508.1f, CR 702.20b
    fn attacking_taps_except_vigilance() {
        let mut g = game(3);
        let bear = creature(&mut g, "Test Bear", true);
        let sentry = creature(&mut g, "Test Sentry", true);
        to_declaration(&mut g);
        let from = g.events().len();
        choose(&mut g, "Test Bear attacks P2");
        choose(&mut g, "Test Sentry attacks P3");
        let tapped = |g: &Game, id| g.state().object(id).map(GameObject::tapped);
        assert_eq!(
            (tapped(&g, bear), tapped(&g, sentry)),
            (Some(true), Some(false))
        );
        assert_eq!(
            g.events()[from..].to_vec(),
            vec![
                Event::Tapped { object: bear },
                Event::AttackerDeclared {
                    object: bear,
                    defending: P2
                },
                Event::AttackerDeclared {
                    object: sentry,
                    defending: P3
                },
            ]
        );
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        assert!(combat.declared_attackers());
        let who: Vec<(ObjectId, PlayerId)> = combat
            .attackers()
            .iter()
            .map(|a| (a.object(), a.defending()))
            .collect();
        assert_eq!(who, [(bear, P2), (sentry, P3)]);
        // K11: the view shows whom an attacker attacks.
        let seen = g.view(P2).object(bear).map(|o| (o.attacking, o.blocking));
        assert_eq!(seen, Some((Some(P2), None)));
        assert_eq!(
            g.view(P2).object(sentry).map(|o| o.attacking),
            Some(Some(P3))
        );
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 508.8
    fn no_attackers_skips_blockers_and_damage() {
        let mut g = game(3);
        creature(&mut g, "Test Bear", true);
        to_declaration(&mut g);
        let from = g.events().len();
        choose(&mut g, "Test Bear doesn't attack");
        // Priority in the declare attackers step, then the end of combat step.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(g.state().turn().step(), Step::DeclareAttackers);
        assert!(!g.state().combat().is_some_and(Combat::declared_attackers));
        pass_until(&mut g, |g| {
            g.state().turn().step() != Step::DeclareAttackers
        });
        assert_eq!(g.state().turn().step(), Step::EndCombat);
        assert!(g.state().combat().is_some());
        assert_eq!(steps_began(&g, from), [Step::EndCombat]);
        // CR 511.3: the combat ends with the end of combat step.
        pass_until(&mut g, |g| g.state().turn().step() == Step::PostcombatMain);
        assert!(g.state().combat().is_none());
    }

    #[test] // CR 508.8, decided 11 (KD-5)
    fn killing_every_attacker_does_not_skip_the_blockers_step() {
        let mut g = game(3);
        let raider = creature(&mut g, "Test Raider", false);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        to_declaration(&mut g);
        choose(&mut g, "Test Raider attacks P2");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        cast(&mut g, "Test Bolt", &["Target Test Raider (P1)"]);
        pass_until(&mut g, |g| {
            g.state().turn().step() != Step::DeclareAttackers
        });
        // The Raider died; nobody attacks, yet a creature was declared.
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        assert!(combat.attackers().is_empty() && combat.declared_attackers());
        assert!(!g.state().zone(ZoneId::Battlefield).contains(&raider));
        // Priority in the declare blockers step, the combat damage step and the end of combat step.
        let mut stepped = vec![g.state().turn().step()];
        while g.state().turn().step() != Step::PostcombatMain {
            let step = g.state().turn().step();
            pass_until(&mut g, |g| g.state().turn().step() != step);
            stepped.push(g.state().turn().step());
        }
        assert_eq!(
            stepped,
            [
                Step::DeclareBlockers,
                Step::CombatDamage,
                Step::EndCombat,
                Step::PostcombatMain
            ]
        );
    }

    #[test] // CR 800.4a, K2
    fn a_defender_who_concedes_is_not_offered_again() {
        let mut g = game(3);
        let bear = creature(&mut g, "Test Bear", true);
        let sentry = creature(&mut g, "Test Sentry", true);
        to_declaration(&mut g);
        choose(&mut g, "Test Bear attacks P3");
        assert_eq!(
            g.option_labels(),
            [
                "Test Sentry doesn't attack",
                "Test Sentry attacks P2",
                "Test Sentry attacks P3"
            ]
        );
        assert!(g.concede(P3));
        assert_eq!(
            g.option_labels(),
            ["Test Sentry doesn't attack", "Test Sentry attacks P2"]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Test Sentry attacks P2");
        // The Bear keeps the player who left (the damage step deals with it).
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        let who: Vec<(ObjectId, PlayerId)> = combat
            .attackers()
            .iter()
            .map(|a| (a.object(), a.defending()))
            .collect();
        assert_eq!(who, [(bear, P3), (sentry, P2)]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 10, CR 508.1a, CR 302.6, CR 702.3b
    fn the_declaration_vessel_names_what_is_illegal() {
        let mut g = game(3);
        let ok = creature(&mut g, "Test Bear", true);
        let tapped = creature(&mut g, "Test Bear", true);
        g.state_mut().set_tapped(tapped, true);
        let sick = creature(&mut g, "Test Ogre", false);
        let wall = creature(&mut g, "Test Wall", true);
        let land = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let dead = put(&mut g, def_a("Test Bear"), P1, ZoneId::Graveyard(P1));
        // P2 has had no turn: only haste lets theirs attack at all.
        let theirs = put(&mut g, def_a("Test Raider"), P2, ZoneId::Battlefield);
        let r = |g: &Game, who: ObjectId, at: PlayerId| g.attack_refusals(&[(who, at)]);
        assert_eq!(r(&g, ok, P2), []);
        assert_eq!(r(&g, ok, P3), []);
        assert_eq!(r(&g, tapped, P2), [AttackRefusal::Tapped]);
        assert_eq!(r(&g, sick, P2), [AttackRefusal::SummoningSick]);
        assert_eq!(r(&g, wall, P2), [AttackRefusal::Defender]);
        assert_eq!(r(&g, ok, P1), [AttackRefusal::NotAnOpponent]);
        assert_eq!(r(&g, theirs, P3), [AttackRefusal::NotYours]);
        assert_eq!(r(&g, land, P2), [AttackRefusal::NotACreature]);
        // CR 506.3: a creature card in a graveyard is no attacker.
        assert_eq!(r(&g, dead, P2), [AttackRefusal::NotACreature]);
        // The whole declaration: every attack in it is judged.
        assert_eq!(
            g.attack_refusals(&[(ok, P2), (tapped, P3), (wall, P2)]),
            [AttackRefusal::Tapped, AttackRefusal::Defender]
        );
        assert_eq!(g.attack_refusals(&[]), []);
    }

    #[test] // CR 506.4
    fn leaving_the_battlefield_removes_an_attacker() {
        let mut g = game(3);
        let bear = creature(&mut g, "Test Bear", true);
        to_declaration(&mut g);
        choose(&mut g, "Test Bear attacks P2");
        let attackers = |g: &Game| g.state().combat().map_or(0, |c| c.attackers().len());
        assert_eq!(attackers(&g), 1);
        g.move_object(MoveRequest::new(bear, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(attackers(&g), 0);
        // CR 508.8 counts the declaration, not who still attacks.
        assert!(g.state().combat().is_some_and(Combat::declared_attackers));
    }

    #[test] // CR 701.15a, decided 9
    fn goad_lasts_until_the_goaders_next_turn() {
        let mut g = game(3);
        let bear = creature(&mut g, "Test Bear", true);
        g.state_mut().goad(bear, P3);
        let goaded = |g: &Game| {
            g.state()
                .object(bear)
                .map(|o| o.goaded_by().to_vec())
                .unwrap_or_default()
        };
        assert_eq!(goaded(&g), [P3]);
        // It survives the combat, and the start of P2's turn.
        to_step(&mut g, Step::PostcombatMain);
        assert_eq!(goaded(&g), [P3]);
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(g.state().turn().active(), P2);
        assert_eq!(goaded(&g), [P3]);
        // P3's turn begins: it is over.
        pass_until(&mut g, |g| g.state().turn().number() == 3);
        assert_eq!(g.state().turn().active(), P3);
        assert_eq!(goaded(&g), []);
    }

    #[test] // CR 701.15a, CR 800.4m
    fn goad_by_a_player_who_left_ends_when_their_turn_would_have_begun() {
        let mut g = game(3);
        let bear = creature(&mut g, "Test Bear", true);
        g.state_mut().goad(bear, P3);
        assert!(g.concede(P3));
        let goaded = |g: &Game| {
            g.state()
                .object(bear)
                .map(|o| o.goaded_by().to_vec())
                .unwrap_or_default()
        };
        assert_eq!(goaded(&g), [P3]);
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(g.state().turn().active(), P2);
        assert_eq!(goaded(&g), [P3]);
        // P3's turn would have come next: P1's turn is the one that begins.
        pass_until(&mut g, |g| g.state().turn().number() == 3);
        assert_eq!(g.state().turn().active(), P1);
        assert_eq!(goaded(&g), []);
    }

    #[test] // decided 9: the mark is hashed state
    fn the_goad_mark_changes_the_state_hash() {
        let build = || {
            let mut g = game(3);
            let bear = creature(&mut g, "Test Bear", true);
            (g, bear)
        };
        let ((a, _), (mut b, bear)) = (build(), build());
        assert_eq!(a.state_hash(), b.state_hash());
        b.state_mut().goad(bear, P2);
        assert_ne!(a.state_hash(), b.state_hash());
    }
}
