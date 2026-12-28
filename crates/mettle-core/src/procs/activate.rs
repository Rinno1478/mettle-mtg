//! Activated abilities that use the stack (CR 602): whether a player may
//! activate one now (J10, the old engine's `can_activate`, `cast.rs:576`) and
//! split second (J9, CR 702.61a), and the start of the activation procedure
//! (J10, `begin_activate`): the ability goes on the stack at once and the
//! casting procedure's stages choose and pay (CR 602.2a, CR 602.2b).

use crate::card::{AbilityRef, AbilityZone, ActivatedDef, Keywords, TriggeredDef};
use crate::engine::{CastStage, CastTask, Task};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::EffectCtx;
use crate::procs::priority::Refusal;
use crate::state::{GameObject, StackItem, ZoneId};

impl Game {
    /// J10: why `p` may not activate `source`'s ability `ability` now, in
    /// the old engine's order, all the independent reasons together. A
    /// permanent that isn't `p`'s, or has no such ability, is refused for
    /// that reason alone; whether the cost can be paid is the costly check,
    /// made only when nothing else refused.
    pub(crate) fn activate_refusals(
        &self,
        p: PlayerId,
        source: ObjectId,
        ability: AbilityRef,
        refusals: &mut Vec<Refusal>,
    ) {
        // CR 602.2: only the controller activates, where the ability works
        // (CR 113.6b, 113.6m; decided 3 of plan E4g).
        let def = self
            .chars(source)
            .and_then(|c| c.activated_ability(ability));
        let zone = def.map_or(AbilityZone::Battlefield, |d| d.zone);
        if !self.works_from_here(p, source, zone) {
            refusals.push(Refusal::NotYourPermanent);
            return;
        }
        let Some(def) = def else {
            refusals.push(Refusal::NoSuchAbility);
            return;
        };
        // CR 101.2: a static ability says its permanent's abilities can't be
        // activated; a card in a hand is no permanent (CR 109.2).
        if let Some(blocker) = self.activation_blocker(p, source) {
            refusals.push(Refusal::CantActivate { source: blocker });
        }
        // CR 702.61a
        if self.split_second_on_stack() {
            refusals.push(Refusal::SplitSecond);
        }
        // CR 602.5d: the timing of a sorcery.
        if def.sorcery && !self.sorcery_timing(p) {
            refusals.push(Refusal::SorceryTiming);
        }
        // CR 602.5b
        if def.once_per_turn
            && self
                .state()
                .turn()
                .activated_this_turn(source, ability.slot)
        {
            refusals.push(Refusal::OncePerTurn);
        }
        // CR 302.6, CR 702.10c: a creature that is summoning sick can't use
        // an ability with {T} or {Q} in its cost.
        if def.cost.taps_source() && self.tap_sick(source) {
            refusals.push(Refusal::SummoningSick);
        }
        // CR 601.2c via CR 602.2b.
        for (slot, spec) in def.targets.iter().enumerate() {
            if !self.slot_ok(spec, p, None, ability.card) {
                let slot = u8::try_from(slot).unwrap_or(u8::MAX);
                refusals.push(Refusal::NoLegalTarget { slot });
            }
        }
        // CR 602.1b: "activate only if".
        if let Some(cond) = &def.condition
            && !self.condition(&EffectCtx::new(source, p, ability), cond)
        {
            refusals.push(Refusal::ConditionFalse);
        }
        // CR 601.2h via CR 602.2b, with X = 0 and the open symbols chosen
        // freely; the source's own {T} or {Q} keeps it from paying mana, and
        // no restricted mana pays for an ability (CR 106.6).
        if refusals.is_empty()
            && !self
                .ability_shape(ability, source)
                .is_some_and(|shape| self.shape_payable(p, source, None, &shape, 0, &[]))
        {
            refusals.push(Refusal::CannotPay);
        }
    }

    /// CR 113.6b, 113.6m, CR 602.2: whether `source` is where an ability of
    /// it that works from `zone` can be activated by `p`: a permanent `p`
    /// controls, phased in (CR 702.26b), or a card in `p`'s hand (decided 3
    /// of plan E4g).
    pub(crate) fn works_from_here(&self, p: PlayerId, source: ObjectId, zone: AbilityZone) -> bool {
        match zone {
            AbilityZone::Battlefield => {
                self.on_battlefield(source)
                    && self.state().object(source).map(GameObject::controller) == Some(p)
            }
            AbilityZone::Hand => self.state().zone_of(source) == Some(ZoneId::Hand(p)),
        }
    }

    /// CR 702.61a: a spell with split second is on the stack. Only spells
    /// count (J9): an ability's item names its source, which may have the
    /// keyword itself.
    pub(crate) fn split_second_on_stack(&self) -> bool {
        self.state()
            .stack()
            .iter()
            .filter(|i| i.is_spell())
            .any(|item| {
                self.chars(item.object())
                    .is_some_and(|c| c.keywords().has(Keywords::SPLIT_SECOND))
            })
    }

    /// The activated ability `ability` names, from the pool: it is there
    /// whether or not its source still is.
    pub(crate) fn activated_def(&self, ability: AbilityRef) -> Option<&ActivatedDef> {
        self.pool()
            .get(ability.card)
            .faces()
            .get(usize::from(ability.face))?
            .activated
            .iter()
            .find(|a| a.slot == ability.slot)
    }

    /// The triggered ability `ability` names, from the pool: it is there
    /// whether or not its source still is (CR 113.7a).
    pub(crate) fn triggered_def(&self, ability: AbilityRef) -> Option<&TriggeredDef> {
        self.pool().triggered_ability(ability)
    }

    /// J10, CR 602.2a: `p` activates `ability` of `source`: priority stays
    /// with them (CR 117.3c), the ability goes on top of the stack at once
    /// and the stages of the casting procedure begin; the cost and kicker
    /// stages are skipped (CR 602.2b).
    pub(crate) fn begin_activate(&mut self, p: PlayerId, source: ObjectId, ability: AbilityRef) {
        debug_assert!(self.activated_def(ability).is_some(), "an offered ability");
        self.state_mut().turn_mut().set_priority(Some(p));
        let from = self.state().zone_of(source).unwrap_or(ZoneId::Battlefield);
        self.state_mut()
            .push_ability_item(StackItem::new_ability(source, p, ability, from));
        self.push_task(Task::Cast(CastTask {
            spell: source,
            caster: p,
            stage: CastStage::Modes,
        }));
    }
}

#[cfg(test)]
mod tests {
    use crate::card::AbilityRef;
    use crate::card::AbilitySlot;
    use crate::decision::Action;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::priority::Refusal;
    use crate::state::{GameObject, PlayerState, StackItem, StackItemKind, Step, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, PLAINS, RENEWAL, WALL, cast, choose, extra, extra_def,
        main_phase_in, pass_until, pass_until_resolved, put, stack_library, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn game() -> Game {
        main_phase_in(extra(), 2, vec![MURDER; 20])
    }

    /// Ability `i` (its index on the face) of `source`, as an action.
    fn activate(g: &Game, source: ObjectId, i: u16) -> Action {
        let c = g.chars(source).unwrap_or_else(|| panic!("no such object"));
        Action::Activate {
            source,
            ability: c.ability(AbilitySlot::Printed(i)),
        }
    }

    fn ability_ref(g: &Game, source: ObjectId, i: u16) -> AbilityRef {
        match activate(g, source, i) {
            Action::Activate { ability, .. } => ability,
            other => panic!("{other:?}"),
        }
    }

    fn position(g: &Game, f: impl Fn(&Event) -> bool) -> usize {
        g.events()
            .iter()
            .position(f)
            .unwrap_or_else(|| panic!("no such event in {:?}", g.events()))
    }

    /// A game in P1's main phase with a Test Totem and `n` Mountains.
    fn with_totem(n: usize) -> (Game, ObjectId) {
        let mut g = game();
        let totem = put(&mut g, extra_def("Test Totem"), P1, ZoneId::Battlefield);
        for _ in 0..n {
            put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        }
        (g, totem)
    }

    #[test] // J10, CR 602.2, CR 605.3a
    fn totem_lists_its_abilities_by_permanent() {
        let (g, _) = with_totem(2);
        assert_eq!(
            g.option_labels(),
            [
                "Pass",
                "Activate Test Totem ability 1",
                "Activate Test Totem ability 2",
                "Tap Test Mountain for {R}",
                "Tap Test Mountain for {R}",
            ]
        );
    }

    #[test] // CR 602.5d, CR 602.5b
    fn sorcery_speed_and_once_per_turn_limit_activation() {
        let (mut g, totem) = with_totem(3);
        let (draw, gain) = (activate(&g, totem, 0), activate(&g, totem, 1));
        assert!(g.check_action(P1, &draw).is_empty());
        // The stack is not empty: ability 1 goes, ability 2 stays.
        put(&mut g, RENEWAL, P2, ZoneId::Stack);
        assert_eq!(g.check_action(P1, &draw), [Refusal::SorceryTiming]);
        assert!(g.check_action(P1, &gain).is_empty());
        assert!(
            !g.option_labels()
                .contains(&"Activate Test Totem ability 1".to_owned())
        );
        pass_until_resolved(&mut g);
        // Ability 2 was activated this turn.
        let slot = AbilitySlot::Printed(1);
        g.state_mut().turn_mut().mark_activated(totem, slot);
        g.ask_again();
        assert_eq!(g.check_action(P1, &gain), [Refusal::OncePerTurn]);
        assert!(g.check_action(P1, &draw).is_empty());
        // The opponent's turn: ability 1 is out of timing, ability 2 is back.
        pass_until(&mut g, |g| {
            g.state().turn().active() == P2
                && g.state().turn().step().is_main()
                && g.pending()
                    .is_some_and(|d| d.player == P1 && d.kind.tag() == "Priority")
        });
        assert_eq!(g.state().turn().number(), 2);
        assert_eq!(g.check_action(P1, &draw), [Refusal::SorceryTiming]);
        assert!(g.check_action(P1, &gain).is_empty());
        assert!(
            g.option_labels()
                .contains(&"Activate Test Totem ability 2".to_owned())
        );
    }

    #[test] // CR 601.2h via CR 602.2b
    fn an_ability_whose_cost_cannot_be_paid_is_not_offered() {
        let (g, totem) = with_totem(1);
        assert_eq!(
            g.check_action(P1, &activate(&g, totem, 0)),
            [Refusal::CannotPay]
        );
        assert_eq!(
            g.option_labels(),
            [
                "Pass",
                "Activate Test Totem ability 2",
                "Tap Test Mountain for {R}"
            ]
        );
    }

    #[test] // CR 702.61a
    fn split_second_leaves_only_mana_abilities() {
        let (mut g, totem) = with_totem(2);
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, extra_def("Test Split Second"), P1, ZoneId::Hand(P1));
        // Only the Plains pays {W}, so both Mountains stay.
        cast(&mut g, "Test Split Second", &[]);
        assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Split Second"]);
        assert!(g.split_second_on_stack());
        assert_eq!(
            g.option_labels(),
            [
                "Pass",
                "Tap Test Mountain for {R}",
                "Tap Test Mountain for {R}"
            ]
        );
        let cast_bolt = Action::Cast {
            card: bolt,
            face: 0,
        };
        assert_eq!(g.check_action(P1, &cast_bolt), [Refusal::SplitSecond]);
        assert_eq!(
            g.check_action(P1, &activate(&g, totem, 1)),
            [Refusal::SplitSecond]
        );
        // Resolved, everything is back.
        pass_until_resolved(&mut g);
        assert!(!g.split_second_on_stack());
        assert!(g.check_action(P1, &cast_bolt).is_empty());
        assert!(g.check_action(P1, &activate(&g, totem, 1)).is_empty());
        assert!(
            g.option_labels()
                .contains(&"Activate Test Totem ability 2".to_owned())
        );
    }

    #[test] // CR 602.2a, CR 602.2b, CR 608.2n, CR 117.3c
    fn totem_draws_through_the_stack() {
        let (mut g, totem) = with_totem(2);
        let hand = g.state().zone(ZoneId::Hand(P1)).len();
        let ability = ability_ref(&g, totem, 0);
        choose(&mut g, "Activate Test Totem ability 1");
        // The cost {2}, then it is activated.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert!(g.events().contains(&Event::AbilityActivated {
            player: P1,
            source: totem,
            ability,
        }));
        let stack = g.state().stack();
        assert_eq!(stack.len(), 1);
        assert_eq!(stack[0].kind(), StackItemKind::Ability { ability });
        assert_eq!((stack[0].object(), stack[0].controller()), (totem, P1));
        // CR 113.7a: no object in the stack zone.
        assert!(g.state().zone(ZoneId::Stack).is_empty());
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
        pass_until_resolved(&mut g);
        assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), hand + 1);
        assert!(g.state().stack().is_empty());
        assert_eq!(g.state().zone_of(totem), Some(ZoneId::Battlefield));
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::Resolved { object, .. } if *object == totem))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 113.7a, CR 701.21a, CR 119.4, CR 701.23a
    fn fetch_resolves_after_sacrificing_itself() {
        let mut g = game();
        let fetch = put(&mut g, extra_def("Test Fetch"), P1, ZoneId::Battlefield);
        stack_library(&mut g, P1, &["Test Forest"]);
        choose(&mut g, "Activate Test Fetch ability 1");
        let tapped = position(
            &g,
            |e| matches!(e, Event::Tapped { object } if *object == fetch),
        );
        let life = position(&g, |e| {
            matches!(
                e,
                Event::LifeLost {
                    player: P1,
                    amount: 1
                }
            )
        });
        let sacrificed = position(
            &g,
            |e| matches!(e, Event::Sacrificed { object } if *object == fetch),
        );
        assert!(tapped < life && life < sacrificed);
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Fetch"]);
        // The ability stays on the stack, its source gone.
        assert_eq!(g.state().stack().len(), 1);
        assert_eq!(g.state().object(fetch).map(GameObject::card), None);
        // CR 113.7a: the activation is still recorded though its source paid itself.
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::AbilityActivated { source, .. } if *source == fetch))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        pass_until(&mut g, |g| {
            g.pending().is_some_and(|d| d.kind.tag() == "ChooseCard")
        });
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Find Test Forest");
        assert!(zone_names(&g, ZoneId::Battlefield).contains(&"Test Forest".to_owned()));
        assert!(g.state().stack().is_empty());
        let found = position(&g, |e| {
            matches!(
                e,
                Event::Searched {
                    player: P1,
                    found: 1
                }
            )
        });
        let shuffled = position(&g, |e| matches!(e, Event::Shuffled { player: P1 }));
        assert!(found < shuffled);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a
    fn an_activators_abilities_leave_the_stack_with_them() {
        let mut g = main_phase_in(extra(), 3, vec![MURDER; 20]);
        let theirs = put(&mut g, extra_def("Test Totem"), P2, ZoneId::Battlefield);
        put(&mut g, RENEWAL, P1, ZoneId::Stack);
        let ability = ability_ref(&g, theirs, 1);
        g.state_mut().push_ability_item(StackItem::new_ability(
            theirs,
            P2,
            ability,
            ZoneId::Battlefield,
        ));
        assert_eq!(g.state().stack().len(), 2);
        assert!(g.concede(P2));
        let stack = g.state().stack();
        assert_eq!(stack.len(), 1);
        assert!(stack[0].is_spell() && stack[0].controller() == P1);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // KD-2, CR 733.1, CR 800.4a
    fn an_activation_whose_target_left_is_rewound() {
        let mut g = main_phase_in(extra(), 3, vec![MURDER; 20]);
        let rod = put(&mut g, extra_def("Test Rod"), P1, ZoneId::Battlefield);
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        choose(&mut g, "Activate Test Rod ability 1");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        assert_eq!(g.state().stack().len(), 1);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        assert!(g.concede(P2));
        assert!(g.state().stack().is_empty());
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::CastRewound { player: P1, object } if *object == rod))
        );
        assert!(g.state().object(rod).is_some_and(|o| !o.tapped()));
        assert!(g.state().object(mountain).is_some_and(|o| !o.tapped()));
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, CR 602.2b
    fn an_activation_whose_activator_conceded_leaves_nothing_on_the_stack() {
        let mut g = main_phase_in(extra(), 3, vec![MURDER; 20]);
        put(&mut g, extra_def("Test Rod"), P1, ZoneId::Battlefield);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        choose(&mut g, "Activate Test Rod ability 1");
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("ChooseTarget", P1))
        );
        assert_eq!(g.state().stack().len(), 1);
        assert!(g.concede(P1));
        // The activation is gone with its activator, and the game goes on
        // with the two players who remain.
        assert!(g.state().stack().is_empty());
        assert!(g.result().is_none());
        assert!(!g.in_game(P1));
        assert!(
            g.pending()
                .is_some_and(|d| d.player != P1 && g.in_game(d.player))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 602.2b, CR 601.2c, CR 601.2h
    fn every_activation_decision_can_be_asked_again() {
        let mut g = game();
        put(&mut g, extra_def("Test Rod"), P1, ZoneId::Battlefield);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        choose(&mut g, "Activate Test Rod ability 1");
        for tag in ["ChooseTarget", "PayMana", "Priority"] {
            assert_eq!(g.pending().map(|d| d.kind.tag()), Some(tag));
            g.check_rerun().unwrap_or_else(|e| panic!("{tag}: {e}"));
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        // The ability is on the stack: both pass and it resolves.
        pass_until_resolved(&mut g);
        assert_eq!(
            g.state()
                .zone(ZoneId::Battlefield)
                .iter()
                .filter_map(|id| g.state().object(*id))
                .map(GameObject::damage)
                .max(),
            Some(1)
        );
    }

    #[test] // CR 702.61a, J9: only spells count
    fn an_abilitys_source_with_split_second_does_not_lock_the_stack() {
        let (mut g, totem) = with_totem(0);
        let source = put(
            &mut g,
            extra_def("Test Split Second"),
            P1,
            ZoneId::Battlefield,
        );
        let ability = ability_ref(&g, totem, 1);
        g.state_mut().push_ability_item(StackItem::new_ability(
            source,
            P1,
            ability,
            ZoneId::Battlefield,
        ));
        assert!(!g.split_second_on_stack());
    }

    #[test] // H14, CR 115.1: an ability is no spell
    fn an_ability_on_the_stack_is_not_a_spell_to_target() {
        use crate::card::filter::{Filter, TargetKind, TargetSpec};
        let (mut g, totem) = with_totem(0);
        let ability = ability_ref(&g, totem, 1);
        g.state_mut().push_ability_item(StackItem::new_ability(
            totem,
            P1,
            ability,
            ZoneId::Battlefield,
        ));
        let spec = TargetSpec {
            kind: TargetKind::Spell(Filter::default()),
            up_to: None,
        };
        assert!(g.legal_targets(&spec, P1, None, MURDER).is_empty());
    }

    #[test] // CR 602.2
    fn check_action_names_why_an_ability_is_refused() {
        let (mut g, totem) = with_totem(2);
        let theirs = put(&mut g, extra_def("Test Totem"), P2, ZoneId::Battlefield);
        assert_eq!(
            g.check_action(P1, &activate(&g, theirs, 1)),
            [Refusal::NotYourPermanent]
        );
        // No ability 8, and ability 0 of a Mountain is no activated ability.
        assert_eq!(
            g.check_action(P1, &activate(&g, totem, 7)),
            [Refusal::NoSuchAbility]
        );
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        assert_eq!(
            g.check_action(P1, &activate(&g, mountain, 0)),
            [Refusal::NoSuchAbility]
        );
        assert_eq!(
            g.check_action(P2, &activate(&g, theirs, 1)),
            [Refusal::NoPriority]
        );
        // Step has not moved.
        assert_eq!(g.state().turn().step(), Step::PrecombatMain);
    }

    #[test] // CR 702.26b
    fn a_phased_out_permanents_ability_is_refused() {
        let (mut g, totem) = with_totem(2);
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let draw = activate(&g, totem, 1);
        let c = g
            .chars(mountain)
            .unwrap_or_else(|| panic!("no such object"));
        let Some(slot) = c.mana_abilities().next().map(|m| m.slot) else {
            panic!("no mana ability");
        };
        let ability = c.ability(slot);
        let tap = Action::ActivateMana {
            source: mountain,
            ability,
        };
        assert!(g.check_action(P1, &draw).is_empty());
        assert!(g.check_action(P1, &tap).is_empty());

        g.phase_out_all(&[totem, mountain]);
        assert_eq!(g.check_action(P1, &draw), [Refusal::NotYourPermanent]);
        assert_eq!(g.check_action(P1, &tap), [Refusal::NotYourPermanent]);
        // Nothing can pay the cost of its mana ability either.
        assert_eq!(g.mana_refusal(mountain, ability), Some(Refusal::CannotPay));
    }

    #[test] // CR 302.6, CR 702.10c (K5)
    fn sick_creatures_offer_no_tap_abilities() {
        use crate::testing::{def_a, e4a, ready};
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let pinger = put(&mut g, def_a("Test Pinger"), P1, ZoneId::Battlefield);
        let label = "Activate Test Pinger ability 1".to_owned();
        assert!(!g.option_labels().contains(&label));
        assert_eq!(
            g.check_action(P1, &activate(&g, pinger, 0)),
            [Refusal::SummoningSick]
        );
        ready(&mut g, pinger);
        g.ask_again();
        assert!(g.option_labels().contains(&label));
        assert!(g.check_action(P1, &activate(&g, pinger, 0)).is_empty());
        choose(&mut g, &label);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        choose(&mut g, "Target P2");
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(19));
        assert!(g.state().object(pinger).is_some_and(GameObject::tapped));
    }

    #[test] // decided 4, CR 113.7a: an ability's definition outlives its source
    fn a_triggered_definition_is_read_from_the_pool() {
        use crate::card::TriggerWhen;
        use crate::testing::{def_e4b, e4b};
        let mut g = main_phase_in(e4b(), 2, vec![MURDER; 20]);
        let martyr = put(&mut g, def_e4b("Test Martyr"), P1, ZoneId::Battlefield);
        let c = g.chars(martyr).unwrap_or_else(|| panic!("no chars"));
        let [t] = c.triggered() else {
            panic!("Test Martyr has one triggered ability");
        };
        assert_eq!(t.slot, AbilitySlot::Printed(0));
        let ability = c.ability(t.slot);
        assert!(c.activated().is_empty());
        // Gone to the graveyard, its ability is still the pool's.
        g.move_object(crate::procs::MoveRequest::new(
            martyr,
            ZoneId::Graveyard(P1),
        ));
        assert!(g.chars(martyr).is_none());
        let def = g
            .triggered_def(ability)
            .unwrap_or_else(|| panic!("no trigger"));
        assert!(matches!(&def.when, TriggerWhen::Dies(f) if f.this));
        // It names no activated ability, and an activated ability no trigger.
        assert!(g.activated_def(ability).is_none());
        let totem = AbilityRef {
            card: def_e4b("Test Totem"),
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        assert!(g.activated_def(totem).is_some() && g.triggered_def(totem).is_none());
    }

    #[test] // K7, CR 122.1, CR 118.1, CR 602.2b
    fn battery_charges_and_spends_counters() {
        use crate::counters::CounterKind;
        use crate::testing::{def_a, e4a};
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let battery = put(&mut g, def_a("Test Battery"), P1, ZoneId::Battlefield);
        let (charge, spend) = (
            "Activate Test Battery ability 1".to_owned(),
            "Activate Test Battery ability 2".to_owned(),
        );
        let charges = |g: &Game| {
            g.state()
                .object(battery)
                .map(|o| o.counter(CounterKind::CHARGE))
        };
        // No counters: the second ability can't be paid, so it is not offered.
        assert_eq!(
            g.check_action(P1, &activate(&g, battery, 1)),
            [Refusal::CannotPay]
        );
        assert!(g.option_labels().contains(&charge) && !g.option_labels().contains(&spend));
        // {T}: a charge counter. Paying it asks nothing (K7).
        choose(&mut g, &charge);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        pass_until_resolved(&mut g);
        assert_eq!(charges(&g), Some(1));
        // Now the second ability is offered; paying removes the counter at once.
        assert!(g.check_action(P1, &activate(&g, battery, 1)).is_empty());
        choose(&mut g, &spend);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(charges(&g), Some(0));
        assert_eq!(
            g.state().object(battery).map(|o| o.counters().len()),
            Some(0)
        );
        assert_eq!(g.state().player(P1).map(PlayerState::life), Some(20));
        pass_until_resolved(&mut g);
        assert_eq!(g.state().player(P1).map(PlayerState::life), Some(22));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // Q55, CR 702.16b, CR 702.11b, CR 702.18a, CR 115.1
    fn abilities_cannot_target_protected_or_hexproof_creatures() {
        use crate::testing::{def_a, e4a, ready};
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let pinger = put(&mut g, def_a("Test Pinger"), P1, ZoneId::Battlefield);
        ready(&mut g, pinger);
        for (name, p) in [
            ("Test Paladin", P2),
            ("Test Hexproof Bear", P2),
            ("Test Shroud Bear", P2),
            ("Test Shroud Bear", P1),
            ("Test Bear", P2),
            ("Test Hexproof Bear", P1),
        ] {
            put(&mut g, def_a(name), p, ZoneId::Battlefield);
        }
        choose(&mut g, "Activate Test Pinger ability 1");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        let labels = g.option_labels();
        // The Pinger is red: the source of an ability is its permanent, so
        // protection from red stops it (CR 702.16b); hexproof stops an
        // opponent's ability (CR 702.11b), shroud every one (CR 702.18a).
        for refused in [
            "Target Test Paladin (P2)",
            "Target Test Hexproof Bear (P2)",
            "Target Test Shroud Bear (P2)",
            "Target Test Shroud Bear (P1)",
        ] {
            assert!(
                !labels.contains(&refused.to_owned()),
                "{refused} in {labels:?}"
            );
        }
        for offered in [
            "Target Test Bear (P2)",
            "Target Test Hexproof Bear (P1)",
            "Target Test Pinger (P1)",
            "Target P1",
            "Target P2",
        ] {
            assert!(
                labels.contains(&offered.to_owned()),
                "{offered} not in {labels:?}"
            );
        }
        assert_eq!(labels.len(), 5, "{labels:?}");
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
