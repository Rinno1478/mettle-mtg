//! Activated abilities that use the stack (CR 602): whether a player may
//! activate one now (J10, the old engine's `can_activate`, `cast.rs:576`) and
//! split second (J9, CR 702.61a). The activation procedure itself comes with
//! plan E3b task 7.

use crate::card::{AbilityRef, Keywords};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::EffectCtx;
use crate::procs::priority::Refusal;
use crate::state::{GameObject, ZoneId};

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
        // CR 602.2: only the controller activates; the abilities E3b runs
        // work from the battlefield (CR 113.6b).
        let yours = self.state().zone_of(source) == Some(ZoneId::Battlefield)
            && self.state().object(source).map(GameObject::controller) == Some(p);
        if !yours {
            refusals.push(Refusal::NotYourPermanent);
            return;
        }
        let Some(def) = self
            .chars(source)
            .and_then(|c| c.activated_ability(ability))
        else {
            refusals.push(Refusal::NoSuchAbility);
            return;
        };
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
        // CR 601.2c via CR 602.2b.
        for (slot, spec) in def.targets.iter().enumerate() {
            if !self.slot_ok(spec, p, None) {
                let slot = u8::try_from(slot).unwrap_or(u8::MAX);
                refusals.push(Refusal::NoLegalTarget { slot });
            }
        }
        // CR 602.5b: "activate only if".
        if let Some(cond) = &def.condition
            && !self.condition(&EffectCtx::new(source, p, ability), cond)
        {
            refusals.push(Refusal::ConditionFalse);
        }
        // CR 601.2h via CR 602.2b, with X = 0 and the open symbols chosen
        // freely; the source's own {T} or {Q} keeps it from paying mana.
        if refusals.is_empty()
            && !self
                .ability_shape(ability)
                .is_some_and(|shape| self.shape_payable(p, source, &shape, 0, &[]))
        {
            refusals.push(Refusal::CannotPay);
        }
    }

    /// CR 702.61a: a spell with split second is on the stack.
    pub(crate) fn split_second_on_stack(&self) -> bool {
        self.state().stack().iter().any(|item| {
            self.chars(item.object())
                .is_some_and(|c| c.keywords().has(Keywords::SPLIT_SECOND))
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::card::AbilitySlot;
    use crate::decision::Action;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::priority::Refusal;
    use crate::state::{Step, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, PLAINS, RENEWAL, cast, extra, extra_def, main_phase_in, pass_until,
        pass_until_resolved, put, zone_names,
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
}
