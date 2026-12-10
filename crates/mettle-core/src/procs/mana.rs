//! Mana abilities (CR 605). In E1 only the lands' `{T}: Add` abilities exist;
//! E3 replaces `activate_mana` with the IR interpreter.

use crate::card::{AbilityRef, ManaBag};
use crate::events::Event;
use crate::game::Game;
use crate::ids::ObjectId;
use crate::state::GameObject;

impl Game {
    /// Whether the mana ability can be activated now. A `{T}` cost needs an
    /// untapped permanent (a land is no creature, so CR 302.6 is not in play).
    pub(crate) fn can_activate_mana(&self, source: ObjectId, ability: AbilityRef) -> bool {
        let Some(m) = self.chars(source).and_then(|c| c.mana_ability(ability)) else {
            return false;
        };
        let tapped = self.state().object(source).is_some_and(GameObject::tapped);
        !(m.tap_only && tapped)
    }

    /// CR 605.3b: pays the cost ({T}) and adds the mana to its controller's
    /// pool; no stack. `bag`: the outcome a payment fixed, which must be one
    /// of the ability's outcomes (otherwise nothing happens); `None` takes
    /// the ability's only outcome.
    pub(crate) fn activate_mana(
        &mut self,
        source: ObjectId,
        ability: AbilityRef,
        bag: Option<ManaBag>,
    ) {
        let Some(controller) = self.state().object(source).map(GameObject::controller) else {
            return;
        };
        let Some((tap_only, bag)) = self
            .chars(source)
            .and_then(|c| c.mana_ability(ability))
            .and_then(|m| {
                let bag = match bag {
                    Some(b) => m.bags.contains(&b).then_some(b),
                    None => m.bags.first().copied(),
                };
                bag.map(|b| (m.tap_only, b))
            })
        else {
            return;
        };
        if tap_only {
            self.state_mut().set_tapped(source, true);
            self.log(Event::Tapped { object: source });
        }
        // CR 106.4: the mana goes to the controller's pool.
        self.state_mut().player_mut(controller).add_mana(bag);
        self.log(Event::ManaAdded {
            player: controller,
            mana: bag,
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::PlayerId;
    use crate::state::{GameObject, ZoneId};
    use crate::testing::{MOUNTAIN, MURDER, main_phase, put};

    const P1: PlayerId = PlayerId(0);

    #[test] // CR 605.3b, CR 106.4: a fixed outcome must be one the ability makes
    fn activating_with_an_outcome_the_ability_cannot_make_does_nothing() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let m = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let ability = g
            .chars(m)
            .map(|c| c.ability(c.mana_abilities()[0].slot))
            .unwrap_or_else(|| panic!("no chars"));
        let (state, events) = (g.state().clone(), g.events().len());
        g.activate_mana(m, ability, Some([0, 0, 0, 0, 1, 0]));
        assert_eq!((g.state(), g.events().len()), (&state, events));
        g.activate_mana(m, ability, Some([0, 0, 0, 1, 0, 0]));
        assert!(g.state().object(m).is_some_and(GameObject::tapped));
        assert_eq!(
            g.state().player(P1).map(|p| p.mana_pool().0),
            Some([0, 0, 0, 1, 0, 0])
        );
    }
}
