//! Combat damage (CR 510): each attacking creature assigns its combat damage
//! (one point at a time when it has a choice), each blocking creature assigns
//! its damage to the creature it blocks, and then all of it is dealt at once
//! (CR 510.2). The first strike damage step (CR 510.4) is added at the end of
//! the declare blockers step when a combatant has first or double strike.
//! Nothing is dealt until everything is assigned, so asking again changes
//! nothing (the assignment is the task's).

use crate::card::Keywords;
use crate::decision::{DecisionKind, PendingDecision};
use crate::engine::{DamageTask, Task};
use crate::game::Game;
use crate::ids::ObjectId;
use crate::state::{Attacker, Combat, GameObject, Target, ZoneId};

impl Game {
    fn keywords_of(&self, id: ObjectId) -> Keywords {
        self.chars(id)
            .map_or_else(Keywords::default, |c| c.keywords())
    }

    /// Whether `id` has first strike or double strike, the creatures that
    /// make a combat have a first strike damage step (CR 702.7b, 702.4b).
    /// Public for reading only.
    pub fn strikes_first(&self, id: ObjectId) -> bool {
        let k = self.keywords_of(id);
        k.has(Keywords::FIRST_STRIKE) || k.has(Keywords::DOUBLE_STRIKE)
    }

    fn here(&self, id: ObjectId) -> bool {
        self.state().zone_of(id) == Some(ZoneId::Battlefield)
    }

    /// The attackers in the order declared, then the blocking creatures in
    /// the order recorded (CR 509.1g, decided R6: also those whose attacker
    /// has left; the old engine drops them, KD-7).
    fn combatants(&self) -> Vec<ObjectId> {
        let Some(c) = self.state().combat() else {
            return Vec::new();
        };
        let mut v: Vec<ObjectId> = c.attackers().iter().map(Attacker::object).collect();
        v.extend(c.blocking_creatures().iter().copied());
        v
    }

    /// CR 510.4: whether a creature in combat has first strike or double
    /// strike, so that a first strike damage step takes place (K1).
    pub(crate) fn any_first_striker(&self) -> bool {
        self.combatants()
            .into_iter()
            .any(|id| self.strikes_first(id))
    }

    /// The assignment of the damage step now beginning (`first_strike`: the
    /// first strike damage step). CR 510.4, CR 702.4b: the first strike step
    /// is for the creatures with first strike or double strike, which are
    /// recorded; the second is for the others and the double strikers. With
    /// no first strike step, everyone assigns damage in the one step.
    pub(crate) fn damage_task(&mut self, first_strike: bool) -> DamageTask {
        let all = self.combatants();
        let participants = if first_strike {
            let strikers: Vec<ObjectId> = all
                .into_iter()
                .filter(|id| self.strikes_first(*id))
                .collect();
            self.state_mut().begin_first_strike_step(strikers.clone());
            strikers
        } else if self
            .state()
            .combat()
            .is_some_and(Combat::had_first_strike_step)
        {
            let struck: Vec<ObjectId> = self
                .state()
                .combat()
                .map(|c| c.first_strikers().to_vec())
                .unwrap_or_default();
            all.into_iter()
                .filter(|id| {
                    !struck.contains(id) || self.keywords_of(*id).has(Keywords::DOUBLE_STRIKE)
                })
                .collect()
        } else {
            all
        };
        DamageTask {
            participants,
            ..DamageTask::default()
        }
    }

    /// The damage `t` has assigned to blocker `b` so far, from every source.
    fn assigned_to(t: &DamageTask, b: ObjectId) -> u32 {
        t.assignments
            .iter()
            .filter(|(_, r, _)| *r == Target::Object(b))
            .map(|(_, _, n)| n)
            .sum()
    }

    /// CR 702.19b with CR 702.2c: lethal damage has been assigned to blocker
    /// `b` for `source`: the damage marked and assigned reaches its
    /// toughness, or `source` has deathtouch and has assigned it any.
    fn lethal_assigned(&self, t: &DamageTask, source: ObjectId, b: ObjectId) -> bool {
        let marked = self.state().object(b).map_or(0, GameObject::damage);
        let toughness = self.chars(b).and_then(|c| c.toughness()).unwrap_or(0);
        let left = i64::from(toughness) - i64::from(marked) - i64::from(Self::assigned_to(t, b));
        if left <= 0 {
            return true;
        }
        self.keywords_of(source).has(Keywords::DEATHTOUCH)
            && t.assignments
                .iter()
                .any(|(s, r, n)| *s == source && *r == Target::Object(b) && *n > 0)
    }

    /// Adds `n` points from `source` to `r`, merged with what it assigned
    /// there before (CR 510.2); the first assignment fixes the order.
    fn add_assignment(t: &mut DamageTask, source: ObjectId, r: Target, n: u32) {
        if n == 0 {
            return;
        }
        if let Some(e) = t
            .assignments
            .iter_mut()
            .find(|(s, x, _)| *s == source && *x == r)
        {
            e.2 += n;
        } else {
            t.assignments.push((source, r, n));
        }
    }

    /// The participants that are attacking now, in order.
    fn attacking_participants(&self, t: &DamageTask) -> Vec<ObjectId> {
        t.participants
            .iter()
            .copied()
            .filter(|id| {
                self.state()
                    .combat()
                    .is_some_and(|c| c.attacker(*id).is_some())
            })
            .collect()
    }

    /// Assigns the attackers' damage in turn, asking where one has a choice
    /// (CR 510.1c); once they are done, the blockers assign theirs (CR
    /// 510.1d) and all of it is dealt (CR 510.2).
    pub(crate) fn damage_step(&mut self, mut t: DamageTask) {
        let attacking = self.attacking_participants(&t);
        while let Some(&a) = attacking.get(t.idx) {
            let Some(att) = self.state().combat().and_then(|c| c.attacker(a)).cloned() else {
                t.idx += 1;
                continue;
            };
            let power = u32::try_from(self.chars(a).and_then(|c| c.power()).unwrap_or(0).max(0))
                .unwrap_or(0);
            let remaining = t.remaining.unwrap_or(power);
            // CR 510.1a: creatures assigning 0 or less assign no combat damage.
            if remaining == 0 || !self.here(a) {
                t.idx += 1;
                t.remaining = None;
                continue;
            }
            let trample = self.keywords_of(a).has(Keywords::TRAMPLE);
            let player = Target::Player(att.defending());
            // CR 800.4e: no combat damage is assigned to a player who has left.
            let player_ok = self.in_game(att.defending());
            let blockers: Vec<ObjectId> = att
                .blockers()
                .iter()
                .copied()
                .filter(|b| self.here(*b))
                .collect();
            if !att.blocked() || (blockers.is_empty() && trample) {
                // CR 510.1b; CR 702.19d: a blocked trampler with no blockers
                // left assigns to the player.
                if player_ok {
                    Self::add_assignment(&mut t, a, player, remaining);
                }
                t.idx += 1;
                t.remaining = None;
                continue;
            }
            if blockers.is_empty() {
                // CR 510.1c: blocked, no blockers remain, no trample: no damage.
                t.idx += 1;
                t.remaining = None;
                continue;
            }
            if blockers.len() == 1 && !trample {
                Self::add_assignment(&mut t, a, Target::Object(blockers[0]), remaining);
                t.idx += 1;
                t.remaining = None;
                continue;
            }
            // Point by point (CR 510.1c, CR 702.19b).
            let all_lethal = blockers.iter().all(|b| self.lethal_assigned(&t, a, *b));
            let mut recipients: Vec<Target> = blockers.iter().map(|b| Target::Object(*b)).collect();
            if trample && all_lethal && player_ok {
                recipients.push(player);
            }
            if recipients.len() == 1 {
                Self::add_assignment(&mut t, a, recipients[0], 1);
                t.remaining = Some(remaining - 1);
                if remaining == 1 {
                    t.idx += 1;
                    t.remaining = None;
                }
                continue;
            }
            t.remaining = Some(remaining);
            let controller = self
                .state()
                .object(a)
                .map_or(self.state().turn().active(), GameObject::controller);
            self.decide(
                controller,
                DecisionKind::AssignDamage {
                    source: a,
                    remaining,
                    recipients,
                },
                crate::cr::ASSIGN_DAMAGE,
                Task::CombatDamage(t),
            );
            return;
        }
        // CR 510.1d: each blocker assigns its damage to the attacker it blocks.
        let blocks: Vec<(ObjectId, ObjectId)> = self
            .state()
            .combat()
            .map(|c| c.blocks().to_vec())
            .unwrap_or_default();
        for (b, a) in blocks {
            if !t.participants.contains(&b) || !self.here(a) {
                continue;
            }
            let power = u32::try_from(self.chars(b).and_then(|c| c.power()).unwrap_or(0).max(0))
                .unwrap_or(0);
            Self::add_assignment(&mut t, b, Target::Object(a), power);
        }
        // CR 510.2: all assigned combat damage is dealt simultaneously (K4:
        // in the order assigned, one after another).
        for (source, target, n) in std::mem::take(&mut t.assignments) {
            self.deal_damage(source, None, target, n, true);
        }
    }

    /// The answer: one point of the attacker's damage to the recipient chosen.
    pub(crate) fn damage_answer(
        &mut self,
        mut t: DamageTask,
        decision: PendingDecision,
        option: usize,
    ) {
        let DecisionKind::AssignDamage {
            source,
            remaining,
            recipients,
        } = decision.kind
        else {
            unreachable!("the assignment of combat damage asked {:?}", decision.kind);
        };
        Self::add_assignment(&mut t, source, recipients[option], 1);
        if remaining <= 1 {
            t.idx += 1;
            t.remaining = None;
        } else {
            t.remaining = Some(remaining - 1);
        }
        self.push_task(Task::CombatDamage(t));
    }
}

#[cfg(test)]
mod tests {
    use crate::decision::DecisionKind;
    use crate::engine::DamageTask;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{GameObject, PlayerState, Step, Target, ZoneId};
    use crate::testing::{choose, def_a, e4a, main_phase_in, put, ready, zone_names};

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

    fn tag(g: &Game) -> Option<&'static str> {
        g.pending().map(|d| d.kind.tag())
    }

    /// Option 0 until `stop` holds; the game must not end first.
    fn until(g: &mut Game, stop: impl Fn(&Game) -> bool) {
        while !stop(g) {
            assert!(g.pending().is_some(), "the game ended first");
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    /// Answers each decision of attackers with the label among `attacks`
    /// that it offers, else with option 0; stops at the first other decision
    /// that is not the declaration.
    fn declare(g: &mut Game, attacks: &[&str]) {
        until(g, |g| tag(g) == Some("DeclareAttacker"));
        while tag(g) == Some("DeclareAttacker") {
            let labels = g.option_labels();
            match attacks.iter().find(|a| labels.iter().any(|l| l == **a)) {
                Some(a) => choose(g, a),
                None => g.apply_option(0).unwrap_or_else(|e| panic!("{e}")),
            }
        }
    }

    /// The same for the blockers: `blocks` are labels such as
    /// `Test Bear blocks Test Ogre (P1)`.
    fn block(g: &mut Game, blocks: &[&str]) {
        until(g, |g| tag(g) == Some("DeclareBlocker"));
        while tag(g) == Some("DeclareBlocker") {
            let labels = g.option_labels();
            match blocks.iter().find(|b| labels.iter().any(|l| l == **b)) {
                Some(b) => choose(g, b),
                None => g.apply_option(0).unwrap_or_else(|e| panic!("{e}")),
            }
        }
    }

    /// Passes until `step`'s priority (after its turn-based actions).
    fn to_step(g: &mut Game, step: Step) {
        until(g, |g| {
            g.state().turn().step() == step && tag(g) == Some("Priority")
        });
    }

    /// The combat damage dealt so far: source, target and amount.
    fn dealt(g: &Game) -> Vec<(ObjectId, Target, u32)> {
        g.events()
            .iter()
            .filter_map(|e| match e {
                Event::Damage {
                    source,
                    target,
                    amount,
                    combat: true,
                } => Some((*source, *target, *amount)),
                _ => None,
            })
            .collect()
    }

    fn life(g: &Game, p: PlayerId) -> i64 {
        g.state().player(p).map_or(0, PlayerState::life)
    }

    #[test] // CR 510.1a, CR 510.1b
    fn unblocked_attackers_hit_the_defending_player() {
        let mut g = game(2);
        let ogre = attacker(&mut g, "Test Ogre");
        let before = life(&g, P2);
        declare(&mut g, &["Test Ogre attacks P2"]);
        to_step(&mut g, Step::CombatDamage);
        assert_eq!(dealt(&g), [(ogre, Target::Player(P2), 3)]);
        assert_eq!(life(&g, P2), before - 3);
        // CR 510.4: no combatant strikes first, so there is no such step.
        assert!(!g.events().contains(&Event::StepBegan {
            step: Step::FirstStrikeDamage
        }));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 510.4, CR 702.7b
    fn first_strike_adds_a_damage_step() {
        let mut g = game(2);
        let knight = attacker(&mut g, "Test Knight");
        let bear = defender(&mut g, "Test Bear", P2);
        declare(&mut g, &["Test Knight attacks P2"]);
        block(&mut g, &["Test Bear blocks Test Knight (P1)"]);
        assert_eq!(g.state().turn().step(), Step::DeclareBlockers);
        to_step(&mut g, Step::FirstStrikeDamage);
        // The Bear died in the first strike step...
        assert_eq!(dealt(&g), [(knight, Target::Object(bear), 2)]);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Bear"]);
        // ...and deals no damage in the next one.
        to_step(&mut g, Step::CombatDamage);
        assert_eq!(dealt(&g).len(), 1);
        assert_eq!(g.state().object(knight).map(GameObject::damage), Some(0));
    }

    #[test] // CR 702.4b
    fn double_strike_deals_damage_in_both_steps() {
        let mut g = game(2);
        let duelist = attacker(&mut g, "Test Duelist");
        let before = life(&g, P2);
        declare(&mut g, &["Test Duelist attacks P2"]);
        to_step(&mut g, Step::FirstStrikeDamage);
        assert_eq!(dealt(&g), [(duelist, Target::Player(P2), 2)]);
        to_step(&mut g, Step::CombatDamage);
        assert_eq!(
            dealt(&g),
            [
                (duelist, Target::Player(P2), 2),
                (duelist, Target::Player(P2), 2)
            ]
        );
        assert_eq!(life(&g, P2), before - 4);
    }

    #[test] // CR 702.19b, CR 510.1c, K4
    fn trample_assigns_lethal_then_chooses() {
        let mut g = game(2);
        let rhino = attacker(&mut g, "Test Rhino");
        let bear = defender(&mut g, "Test Bear", P2);
        declare(&mut g, &["Test Rhino attacks P2"]);
        block(&mut g, &["Test Bear blocks Test Rhino (P1)"]);
        until(&mut g, |g| tag(g) == Some("AssignDamage"));
        // The first 2 points went to the Bear without asking.
        let d = g
            .pending()
            .cloned()
            .unwrap_or_else(|| panic!("no decision"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "510.1c".to_owned()));
        assert_eq!(
            d.kind,
            DecisionKind::AssignDamage {
                source: rhino,
                remaining: 2,
                recipients: vec![Target::Object(bear), Target::Player(P2)],
            }
        );
        assert_eq!(
            g.option_labels(),
            ["1 damage to Test Bear (P2)", "1 damage to P2"]
        );
        assert!(!d.has_decline());
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "1 damage to P2");
        assert_eq!(
            g.pending().map(|d| d.kind.clone()),
            Some(DecisionKind::AssignDamage {
                source: rhino,
                remaining: 1,
                recipients: vec![Target::Object(bear), Target::Player(P2)],
            })
        );
        choose(&mut g, "1 damage to P2");
        assert_eq!(tag(&g), Some("Priority"));
        // Dealt in the order first assigned, then the Bear's damage.
        assert_eq!(
            dealt(&g),
            [
                (rhino, Target::Object(bear), 2),
                (rhino, Target::Player(P2), 2),
                (bear, Target::Object(rhino), 2),
            ]
        );
    }

    #[test] // CR 702.2c, CR 702.19b
    fn deathtouch_makes_one_point_lethal() {
        let mut g = game(2);
        let assassin = attacker(&mut g, "Test Assassin");
        let bear = defender(&mut g, "Test Bear", P2);
        let ogre = defender(&mut g, "Test Ogre", P2);
        let none = DamageTask::default();
        // Nothing assigned: not lethal (toughness 2).
        assert!(!g.lethal_assigned(&none, assassin, ogre));
        // One point from the deathtouch source is lethal for it...
        let mut t = DamageTask::default();
        Game::add_assignment(&mut t, assassin, Target::Object(ogre), 1);
        assert!(g.lethal_assigned(&t, assassin, ogre));
        // ...but not for a source without deathtouch, or one that assigned none.
        let mut u = DamageTask::default();
        Game::add_assignment(&mut u, bear, Target::Object(ogre), 1);
        assert!(!g.lethal_assigned(&u, bear, ogre));
        assert!(!g.lethal_assigned(&u, assassin, ogre));
        // Toughness minus assigned (from every source) reaches 0: lethal.
        Game::add_assignment(&mut u, bear, Target::Object(ogre), 1);
        assert!(g.lethal_assigned(&u, assassin, ogre));
    }

    #[test] // CR 510.1c
    fn several_blockers_split_damage_point_by_point() {
        let mut g = game(2);
        let ogre = attacker(&mut g, "Test Ogre");
        let bear = defender(&mut g, "Test Bear", P2);
        let archer = defender(&mut g, "Test Archer", P2);
        declare(&mut g, &["Test Ogre attacks P2"]);
        block(
            &mut g,
            &[
                "Test Bear blocks Test Ogre (P1)",
                "Test Archer blocks Test Ogre (P1)",
            ],
        );
        for (left, answer) in [
            (3, "1 damage to Test Bear (P2)"),
            (2, "1 damage to Test Archer (P2)"),
            (1, "1 damage to Test Bear (P2)"),
        ] {
            until(&mut g, |g| tag(g) == Some("AssignDamage"));
            assert_eq!(
                g.pending().map(|d| d.kind.clone()),
                Some(DecisionKind::AssignDamage {
                    source: ogre,
                    remaining: left,
                    recipients: vec![Target::Object(bear), Target::Object(archer)],
                })
            );
            assert_eq!(
                g.option_labels(),
                ["1 damage to Test Bear (P2)", "1 damage to Test Archer (P2)"]
            );
            choose(&mut g, answer);
        }
        assert_eq!(tag(&g), Some("Priority"));
        assert_eq!(
            dealt(&g),
            [
                (ogre, Target::Object(bear), 2),
                (ogre, Target::Object(archer), 1),
                (bear, Target::Object(ogre), 2),
                (archer, Target::Object(ogre), 1),
            ]
        );
    }

    /// Kills `id` before damage, as a spell would, and asks again.
    fn kill(g: &mut Game, id: ObjectId, owner: PlayerId) {
        g.move_object(MoveRequest::new(id, ZoneId::Graveyard(owner)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.ask_again();
    }

    #[test] // CR 509.1h, CR 510.1c
    fn a_blocked_attacker_whose_blocker_left_deals_no_damage() {
        let mut g = game(2);
        let ogre = attacker(&mut g, "Test Ogre");
        let bear = defender(&mut g, "Test Bear", P2);
        declare(&mut g, &["Test Ogre attacks P2"]);
        block(&mut g, &["Test Bear blocks Test Ogre (P1)"]);
        let before = life(&g, P2);
        kill(&mut g, bear, P2);
        to_step(&mut g, Step::CombatDamage);
        assert!(dealt(&g).iter().all(|(s, _, _)| *s != ogre));
        assert_eq!(life(&g, P2), before);
    }

    #[test] // CR 702.19d
    fn trample_with_no_blocker_left_hits_the_player() {
        let mut g = game(2);
        let rhino = attacker(&mut g, "Test Rhino");
        let bear = defender(&mut g, "Test Bear", P2);
        declare(&mut g, &["Test Rhino attacks P2"]);
        block(&mut g, &["Test Bear blocks Test Rhino (P1)"]);
        kill(&mut g, bear, P2);
        to_step(&mut g, Step::CombatDamage);
        assert_eq!(dealt(&g), [(rhino, Target::Player(P2), 4)]);
    }

    #[test] // CR 800.4e
    fn an_attacker_at_a_player_who_left_deals_no_damage() {
        let mut g = game(3);
        let ogre = attacker(&mut g, "Test Ogre");
        declare(&mut g, &["Test Ogre attacks P3"]);
        to_step(&mut g, Step::DeclareBlockers);
        assert!(g.concede(P3));
        to_step(&mut g, Step::CombatDamage);
        assert!(dealt(&g).iter().all(|(s, _, _)| *s != ogre));
        assert_eq!(life(&g, P2), life(&g, P1));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, CR 510.2, K4
    fn a_concession_mid_assignment_deals_what_was_assigned() {
        let mut g = game(3);
        let rhino = attacker(&mut g, "Test Rhino");
        let bear = defender(&mut g, "Test Bear", P2);
        declare(&mut g, &["Test Rhino attacks P2"]);
        block(&mut g, &["Test Bear blocks Test Rhino (P1)"]);
        until(&mut g, |g| tag(g) == Some("AssignDamage"));
        assert_eq!(g.pending().map(|d| d.player), Some(P1));
        let before = life(&g, P2);
        assert!(g.concede(P1));
        // The Rhino's remaining points are not asked; the 2 already assigned
        // are dealt, from a source that has left (no protection, no lifelink).
        assert_ne!(tag(&g), Some("AssignDamage"));
        assert_eq!(dealt(&g), [(rhino, Target::Object(bear), 2)]);
        assert_eq!(life(&g, P2), before);
        // The Bear, marked with 2, is destroyed at the next check; the game
        // goes on with P2 and P3.
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Bear"]);
        assert!(g.result().is_none() && g.pending().is_some());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 702.15b, CR 702.2b
    fn lifelink_and_deathtouch_work_in_combat() {
        let mut g = game(2);
        attacker(&mut g, "Test Vampire");
        defender(&mut g, "Test Bear", P2);
        let before = life(&g, P1);
        declare(&mut g, &["Test Vampire attacks P2"]);
        block(&mut g, &["Test Bear blocks Test Vampire (P1)"]);
        to_step(&mut g, Step::CombatDamage);
        assert_eq!(life(&g, P1), before + 2);

        let mut g = game(2);
        attacker(&mut g, "Test Wurm");
        defender(&mut g, "Test Assassin", P2);
        declare(&mut g, &["Test Wurm attacks P2"]);
        block(&mut g, &["Test Assassin blocks Test Wurm (P1)"]);
        // The Wurm tramples over the Assassin: lethal is 1, so 5 points are asked.
        for _ in 0..5 {
            until(&mut g, |g| tag(g) == Some("AssignDamage"));
            choose(&mut g, "1 damage to P2");
        }
        assert_eq!(tag(&g), Some("Priority"));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Wurm"]);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Assassin"]);
    }

    #[test] // CR 511.3
    fn combat_ends_with_no_one_in_combat() {
        let mut g = game(2);
        attacker(&mut g, "Test Ogre");
        declare(&mut g, &["Test Ogre attacks P2"]);
        to_step(&mut g, Step::EndCombat);
        assert!(g.state().combat().is_some_and(|c| c.attackers().len() == 1));
        to_step(&mut g, Step::PostcombatMain);
        assert!(g.state().combat().is_none());
    }

    #[test] // CR 509.1g, CR 510.1d, CR 510.4, KD-7
    fn a_first_strike_blocker_whose_attacker_left_still_adds_the_step() {
        let mut g = game(2);
        let bear = attacker(&mut g, "Test Bear");
        put(&mut g, def_a("Test Mountain"), P1, ZoneId::Battlefield);
        put(&mut g, def_a("Test Bolt"), P1, ZoneId::Hand(P1));
        let knight = defender(&mut g, "Test Knight", P2);
        declare(&mut g, &["Test Bear attacks P2"]);
        block(&mut g, &["Test Knight blocks Test Bear (P1)"]);
        assert_eq!(g.state().turn().step(), Step::DeclareBlockers);
        // Bolt the Bear in the declare blockers step.
        crate::testing::cast(&mut g, "Test Bolt", &["Target Test Bear (P1)"]);
        crate::testing::pass_until_resolved(&mut g);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)).len(), 2);
        let combat = g.state().combat().unwrap_or_else(|| panic!("no combat"));
        assert!(combat.attacker(bear).is_none());
        assert_eq!(combat.blocking(knight), None);
        assert!(combat.is_blocking(knight));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // The step comes, with its priority, and the Knight deals no damage.
        to_step(&mut g, Step::FirstStrikeDamage);
        assert!(dealt(&g).is_empty());
        to_step(&mut g, Step::CombatDamage);
        assert!(dealt(&g).is_empty());
        // It is a blocking creature until combat ends.
        to_step(&mut g, Step::EndCombat);
        assert!(g.state().combat().is_some_and(|c| c.is_blocking(knight)));
        to_step(&mut g, Step::PostcombatMain);
        assert!(g.state().combat().is_none());
    }

    /// A small seeded generator (xorshift64): the same choices every run.
    struct Choices(u64);

    impl Choices {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % u64::try_from(n).unwrap_or(1)).unwrap_or(0)
        }
    }

    #[test] // CR 508 to CR 511: a whole game of creatures, played to the end
    fn a_creature_game_runs_to_the_end() {
        const CREATURES: [&str; 12] = [
            "Test Bear",
            "Test Ogre",
            "Test Knight",
            "Test Duelist",
            "Test Rhino",
            "Test Archer",
            "Test Vampire",
            "Test Assassin",
            "Test Wurm",
            "Test Brute",
            "Test Raider",
            "Test Drake",
        ];
        let deck: Vec<_> = (0..40)
            .map(|i| {
                if i % 5 < 2 {
                    crate::ids::DefId(u32::try_from(i % 6).unwrap_or(0))
                } else {
                    def_a(CREATURES[i % CREATURES.len()])
                }
            })
            .collect();
        let mut setup = crate::testing::setup(vec![deck.clone(), deck], Some(P1));
        setup.options.limits.max_turns = Some(40);
        let mut g = Game::new(e4a(), &setup).unwrap_or_else(|e| panic!("{e}"));
        let mut choices = Choices(0x9e37_79b9_7f4a_7c15);
        let mut seen = std::collections::BTreeSet::new();
        while let Some(d) = g.pending().cloned() {
            seen.insert(d.kind.tag());
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
            g.check_rerun()
                .unwrap_or_else(|e| panic!("{}: {e}", d.kind.tag()));
            let option = choices.below(d.option_count());
            g.apply_option(u32::try_from(option).unwrap_or(0))
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(g.result().is_some());
        for tag in ["DeclareAttacker", "DeclareBlocker", "AssignDamage"] {
            assert!(seen.contains(tag), "{tag} never asked: {seen:?}");
        }
    }
}
