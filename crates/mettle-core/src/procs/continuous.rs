//! The effects that make continuous effects (CR 611, plan E4d decided 6, 8
//! and 9): pump, keywords gained, control gained, and the end of those that
//! last until end of turn.

use smallvec::SmallVec;

use crate::card::Keywords;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{Duration, GameObject, LayerEffect};

impl Game {
    /// CR 611.2c: the objects of `set` that are on the battlefield now, in
    /// the set's order; not a phased-out one, which is treated as though it
    /// does not exist (CR 702.26b), as in the old engine.
    fn on_battlefield_now(&self, set: SmallVec<[ObjectId; 1]>) -> SmallVec<[ObjectId; 1]> {
        set.into_iter()
            .filter(|&id| self.on_battlefield(id))
            .collect()
    }

    /// CR 611.2c: the battlefield objects of `set` now, in its order, get
    /// +`power`/+`toughness` until end of turn (layer 7c, CR 613.4c). Nothing
    /// is made if none is left (N9).
    pub(crate) fn pump(&mut self, set: SmallVec<[ObjectId; 1]>, power: i32, toughness: i32) {
        let affected = self.on_battlefield_now(set);
        if !affected.is_empty() {
            self.state_mut().add_effect(
                affected,
                LayerEffect::ModifyPt { power, toughness },
                Duration::EndOfTurn,
            );
        }
    }

    /// CR 611.2c: the battlefield objects of `set` now gain `k` until end of
    /// turn (layer 6, CR 613.1f).
    pub(crate) fn grant_keywords(&mut self, set: SmallVec<[ObjectId; 1]>, k: Keywords) {
        let affected = self.on_battlefield_now(set);
        if !affected.is_empty() {
            self.state_mut().add_effect(
                affected,
                LayerEffect::GrantKeywords(k),
                Duration::EndOfTurn,
            );
        }
    }

    /// CR 613.1b: `to` gains control of `id`: the effect remembers who
    /// controlled it, to revert (decided 9). No event (N10). Nothing for an
    /// object that is not on the battlefield, or is phased out (CR 702.26b),
    /// as in the old engine.
    pub(crate) fn gain_control(&mut self, id: ObjectId, to: PlayerId, duration: Duration) {
        if !self.on_battlefield(id) {
            return;
        }
        let Some(from) = self.state().object(id).map(GameObject::controller) else {
            return;
        };
        let turn = self.state().turn().number();
        let state = self.state_mut();
        state.add_effect(
            SmallVec::from_elem(id, 1),
            LayerEffect::Control { to, from },
            duration,
        );
        state.set_controller(id, to, turn);
    }

    /// CR 514.2: the effects that last until end of turn end, all at once,
    /// and control reverts (CR 613.1b, decided 9).
    pub(crate) fn end_turn_effects(&mut self) {
        let turn = self.state().turn().number();
        self.state_mut()
            .end_effects(|e| e.duration == Duration::EndOfTurn, turn);
    }

    /// CR 800.4a: the effects that gave `p` control of something end, for
    /// whatever time they were to last; what they controlled goes back.
    pub(crate) fn end_control_of(&mut self, p: PlayerId) {
        let turn = self.state().turn().number();
        self.state_mut().end_effects(
            |e| matches!(e.effect, LayerEffect::Control { to, .. } if to == p),
            turn,
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::card::Keywords;
    use crate::counters::CounterKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{Duration, GameObject, LayerEffect, Step, ZoneId};
    use crate::testing::{
        FOREST, MOUNTAIN, MURDER, cast, choose, def_e4d, e4d, e4d_with, main_phase_in, pass_until,
        pass_until_resolved, put,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);
    const P4: PlayerId = PlayerId(3);
    const BF: ZoneId = ZoneId::Battlefield;

    fn game(players: usize) -> Game {
        main_phase_in(e4d(), players, vec![MURDER; 20])
    }

    fn bear(g: &mut Game, owner: PlayerId) -> ObjectId {
        put(g, def_e4d("Test Bear"), owner, BF)
    }

    fn pt(g: &Game, id: ObjectId) -> (Option<i32>, Option<i32>) {
        let c = g.chars(id).unwrap_or_else(|| panic!("no chars"));
        (c.power(), c.toughness())
    }

    fn has_haste(g: &Game, id: ObjectId) -> bool {
        g.chars(id)
            .unwrap_or_else(|| panic!("no chars"))
            .keywords()
            .has(Keywords::HASTE)
    }

    fn controller(g: &Game, id: ObjectId) -> Option<PlayerId> {
        g.state().object(id).map(GameObject::controller)
    }

    /// P1 casts Test Usurper (5 mana) and chooses `target` for its trigger;
    /// the trigger resolves.
    fn usurp(g: &mut Game, target: &str) {
        put(g, def_e4d("Test Usurper"), P1, ZoneId::Hand(P1));
        put(g, MOUNTAIN, P1, BF);
        for _ in 0..4 {
            put(g, FOREST, P1, BF);
        }
        cast(g, "Test Usurper", &[]);
        pass_until_resolved(g);
        choose(g, target);
        pass_until_resolved(g);
    }

    #[test] // CR 514.2, CR 611.2a: Review Focus, the cache after an effect ends
    fn growth_ends_in_cleanup() {
        let mut g = game(2);
        let bear = bear(&mut g, P1);
        put(&mut g, def_e4d("Test Growth"), P1, ZoneId::Hand(P1));
        put(&mut g, FOREST, P1, BF);
        cast(&mut g, "Test Growth", &["Target Test Bear (P1)"]);
        pass_until_resolved(&mut g);
        assert_eq!(pt(&g, bear), (Some(5), Some(5)));
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(pt(&g, bear), (Some(2), Some(2)));
        assert!(g.state().continuous().effects().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 611.2c: the set is the creatures there when it resolves
    fn rally_hastens_the_creatures_there_at_resolution() {
        let mut g = game(2);
        let (mine, theirs) = (bear(&mut g, P1), bear(&mut g, P2));
        put(&mut g, def_e4d("Test Rally"), P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, BF);
        cast(&mut g, "Test Rally", &[]);
        pass_until_resolved(&mut g);
        assert!(has_haste(&g, mine));
        assert!(!has_haste(&g, theirs));
        let later = bear(&mut g, P1);
        assert!(!has_haste(&g, later));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 613.1b, CR 302.6, CR 702.10, CR 514.2
    fn usurper_steals_untaps_and_hastens() {
        let mut g = game(2);
        let stolen = bear(&mut g, P2);
        g.state_mut().set_tapped(stolen, true);
        usurp(&mut g, "Target Test Bear (P2)");
        assert_eq!(controller(&g, stolen), Some(P1));
        assert!(!g.state().object(stolen).is_some_and(GameObject::tapped));
        assert!(has_haste(&g, stolen));
        // It can attack although it came under P1's control this turn.
        pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareAttacker")
        });
        assert!(
            g.option_labels()
                .contains(&"Test Bear attacks P2".to_owned()),
            "{:?}",
            g.option_labels()
        );
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        // CR 514.2: the effect ended in the cleanup step of turn 1.
        assert_eq!(controller(&g, stolen), Some(P2));
        assert_eq!(
            g.state().object(stolen).map(GameObject::control_since),
            Some(1)
        );
        assert!(!has_haste(&g, stolen));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a: Review Focus, a thief's concession
    fn a_thiefs_concession_returns_control_at_once() {
        let mut g = game(3);
        let stolen = bear(&mut g, P2);
        usurp(&mut g, "Target Test Bear (P2)");
        let usurper = *g
            .state()
            .zone(BF)
            .iter()
            .find(|&&id| {
                g.state()
                    .object(id)
                    .is_some_and(|o| o.owner() == P1 && id != stolen)
            })
            .unwrap_or_else(|| panic!("no Usurper"));
        assert_eq!(controller(&g, stolen), Some(P1));
        assert!(g.concede(P1));
        assert_eq!(controller(&g, stolen), Some(P2));
        assert_eq!(g.state().zone_of(stolen), Some(BF));
        assert!(g.state().object(usurper).is_none());
        // Its haste stays until the end of the turn; the control is gone.
        assert!(
            g.state()
                .continuous()
                .effects()
                .iter()
                .all(|e| !matches!(e.effect, LayerEffect::Control { .. }))
        );
        assert!(g.result().is_none());
        // The game goes on with P2 and P3.
        assert!(g.pending().is_some_and(|d| d.player != P1));
        assert!(!g.events().iter().any(|e| matches!(
            e,
            Event::ZoneChange {
                to: ZoneId::Exile,
                ..
            }
        )));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, CR 613.1b: a thief who stole from a thief leaves too
    fn two_thieves_leaving_in_turn_return_the_object_to_its_owner() {
        let mut g = game(4);
        let stolen = bear(&mut g, P3);
        g.gain_control(stolen, P1, Duration::Permanent);
        g.gain_control(stolen, P2, Duration::Permanent);
        assert!(g.concede(P1));
        assert_eq!(controller(&g, stolen), Some(P2));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        assert!(g.concede(P2));
        assert_eq!(controller(&g, stolen), Some(P3));
        assert_eq!(g.state().zone_of(stolen), Some(BF));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, CR 613.1b: both thieves lose at once
    fn two_thieves_losing_together_return_the_object_to_its_owner() {
        let mut g = game(4);
        let stolen = bear(&mut g, P3);
        g.gain_control(stolen, P1, Duration::Permanent);
        g.gain_control(stolen, P2, Duration::Permanent);
        g.players_lose(&[
            (P1, crate::state::LossReason::Conceded),
            (P2, crate::state::LossReason::Conceded),
        ]);
        g.ask_again();
        assert_eq!(controller(&g, stolen), Some(P3));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 613.1b, CR 611.2a: Review Focus, two steals ending together
    fn two_steals_ending_together_return_to_the_first_controller() {
        let mut g = game(3);
        let stolen = bear(&mut g, P1);
        g.gain_control(stolen, P2, Duration::EndOfTurn);
        g.gain_control(stolen, P3, Duration::EndOfTurn);
        assert_eq!(controller(&g, stolen), Some(P3));
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(controller(&g, stolen), Some(P1));
        assert!(g.state().continuous().effects().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// A made-up instant at a creature: `first`, then the creature gets
    /// +3/+3 and gains haste until end of turn, and you gain control of it.
    fn seizure(first: &str) -> String {
        format!(
            r#"
- name: Test Seizure
  cost: "{{G}}"
  types: Instant
  abilities:
    - spell:
        targets: [{{ what: {{ object: {{ types: [creature] }} }} }}]
        effect:
          seq:
{first}            - pump: {{ what: {{ one: {{ target: 0 }} }}, power: 3, toughness: 3 }}
            - gain_keyword: {{ what: {{ one: {{ target: 0 }} }}, keyword: haste }}
            - gain_control: {{ what: {{ one: {{ target: 0 }} }} }}
"#
        )
    }

    /// P1 casts Test Seizure, with `first` in it, at P2's Test Bear, and it
    /// resolves. The game and the Bear.
    fn seized(first: &str) -> (Game, ObjectId) {
        let cards = e4d_with(&seizure(first));
        let spell = cards
            .by_name("Test Seizure")
            .unwrap_or_else(|| panic!("the test's own card"));
        let mut g = main_phase_in(cards, 2, vec![MURDER; 20]);
        let theirs = bear(&mut g, P2);
        put(&mut g, spell, P1, ZoneId::Hand(P1));
        put(&mut g, FOREST, P1, BF);
        cast(&mut g, "Test Seizure", &["Target Test Bear (P2)"]);
        pass_until_resolved(&mut g);
        (g, theirs)
    }

    #[test] // CR 702.26b, CR 611.2c, CR 613.1b: Task 6c, as the old engine
    fn a_phased_out_permanent_is_not_pumped_hastened_or_taken() {
        // Without the phasing, each of the three takes hold.
        let (g, theirs) = seized("");
        assert_eq!(g.state().continuous().effects().len(), 3);
        assert_eq!(pt(&g, theirs), (Some(5), Some(5)));
        assert!(has_haste(&g, theirs));
        assert_eq!(controller(&g, theirs), Some(P1));

        // It phases out first, as the same spell resolves: its target was
        // legal, so the three effects run and find nothing.
        let (mut g, theirs) = seized("            - phase_out: { what: { one: { target: 0 } } }\n");
        assert!(g.state().continuous().effects().is_empty());
        assert_eq!(controller(&g, theirs), Some(P2));
        assert!(g.state().phased_out().iter().any(|p| p.id == theirs));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // It phases in in P2's untap step as it was, under P2's control.
        pass_until(&mut g, |g| {
            g.state().turn().number() == 2 && g.state().turn().step() == Step::Upkeep
        });
        assert!(g.state().zone(BF).contains(&theirs));
        assert_eq!(controller(&g, theirs), Some(P2));
        assert_eq!(pt(&g, theirs), (Some(2), Some(2)));
        assert!(!has_haste(&g, theirs));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 613.1b: what remains decides, not what ended
    fn a_permanent_steal_outlasts_an_ending_one() {
        let mut g = game(3);
        let stolen = bear(&mut g, P1);
        g.gain_control(stolen, P2, Duration::Permanent);
        g.gain_control(stolen, P3, Duration::EndOfTurn);
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(controller(&g, stolen), Some(P2));
        assert_eq!(g.state().continuous().effects().len(), 1);
    }

    #[test] // CR 613.1b: a permanent steal between two ending ones keeps the base
    fn a_permanent_steal_between_two_ending_ones_keeps_the_first_controller() {
        let mut g = game(4);
        let stolen = bear(&mut g, P1);
        g.gain_control(stolen, P2, Duration::EndOfTurn);
        g.gain_control(stolen, P3, Duration::Permanent);
        g.gain_control(stolen, P4, Duration::EndOfTurn);
        assert_eq!(controller(&g, stolen), Some(P4));
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        // The middle one decides, and what it saved is the owner, not P2.
        assert_eq!(controller(&g, stolen), Some(P3));
        let saved: Vec<_> = g
            .state()
            .continuous()
            .effects()
            .iter()
            .map(|e| e.effect.clone())
            .collect();
        assert_eq!(saved, [LayerEffect::Control { to: P3, from: P1 }]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1's 1/1 Zombie Army token (a 0/0 with a +1/+1 counter, so the
    /// state-based actions leave it).
    fn zombie_army(g: &mut Game, pool: &crate::card::CardPool) -> ObjectId {
        let token = pool
            .by_name("Zombie Army Token")
            .unwrap_or_else(|| panic!("no Army"));
        g.runtime_mut().add_creates(&[token]);
        let army = g.create_tokens(token, P1, 1)[0];
        g.put_counters(army, CounterKind::PLUS_ONE, 1);
        g.ask_again();
        army
    }

    const MUSTERS: &str = "
- name: Test Orc Muster
  cost: \"{B}\"
  types: Sorcery
  abilities:
    - spell: { effect: { amass: { subtype: Orc, amount: 1 } } }
";

    #[test] // CR 701.47a: an Army that isn't the subtype becomes it too
    fn amass_adds_a_missing_subtype() {
        let pool = e4d_with(MUSTERS);
        let mut g = main_phase_in(pool.clone(), 2, vec![MURDER; 20]);
        let army = zombie_army(&mut g, &pool);
        let orc = pool.subtype_id("Orc").unwrap_or_else(|| panic!("no Orc"));
        let zombie = pool
            .subtype_id("Zombie")
            .unwrap_or_else(|| panic!("no Zombie"));
        put(
            &mut g,
            pool.by_name("Test Orc Muster")
                .unwrap_or_else(|| panic!("no card")),
            P1,
            ZoneId::Hand(P1),
        );
        put(&mut g, crate::testing::SWAMP, P1, BF);
        let subtypes = |g: &Game| {
            g.chars(army)
                .unwrap_or_else(|| panic!("no chars"))
                .subtypes()
                .to_vec()
        };
        assert!(subtypes(&g).contains(&zombie) && !subtypes(&g).contains(&orc));
        cast(&mut g, "Test Orc Muster", &[]);
        pass_until_resolved(&mut g);
        assert!(subtypes(&g).contains(&orc) && subtypes(&g).contains(&zombie));
        assert_eq!(
            g.state().object(army).map(|o| o.counters().to_vec()),
            Some(vec![(CounterKind::PLUS_ONE, 2)])
        );
        let effects = g.state().continuous().effects();
        assert_eq!(effects.len(), 1);
        assert_eq!(effects[0].effect, LayerEffect::AddSubtype(orc));
        assert_eq!(effects[0].duration, Duration::Permanent);
        // It lasts past the turn.
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert!(subtypes(&g).contains(&orc));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 701.47a: one that has the subtype already gets no effect
    fn amass_adds_no_subtype_an_army_has() {
        let pool = e4d();
        let mut g = main_phase_in(pool.clone(), 2, vec![MURDER; 20]);
        let army = zombie_army(&mut g, &pool);
        put(&mut g, def_e4d("Test Muster"), P1, ZoneId::Hand(P1));
        put(&mut g, crate::testing::SWAMP, P1, BF);
        cast(&mut g, "Test Muster", &[]);
        pass_until_resolved(&mut g);
        assert_eq!(
            g.state().object(army).map(|o| o.counters().to_vec()),
            Some(vec![(CounterKind::PLUS_ONE, 3)])
        );
        assert!(g.state().continuous().effects().is_empty());
    }
}
