//! Mana abilities (CR 605). In E1 only the lands' `{T}: Add` abilities exist;
//! E3 replaces `activate_mana` with the IR interpreter.

use crate::events::Event;
use crate::game::Game;
use crate::ids::ObjectId;
use crate::state::GameObject;

impl Game {
    /// Whether the mana ability can be activated now. A `{T}` cost needs an
    /// untapped permanent (a land is no creature, so CR 302.6 is not in play).
    pub(crate) fn can_activate_mana(&self, source: ObjectId, ability: u8) -> bool {
        let Some(m) = self
            .printed_face(source)
            .and_then(|f| f.mana_abilities().get(usize::from(ability)))
        else {
            return false;
        };
        let tapped = self.state().object(source).is_some_and(GameObject::tapped);
        !(m.tap_only && tapped)
    }

    /// CR 605.3b: pays the cost ({T}) and adds the mana to its controller's
    /// pool; no stack.
    pub(crate) fn activate_mana(&mut self, source: ObjectId, ability: u8) {
        let Some(controller) = self.state().object(source).map(GameObject::controller) else {
            return;
        };
        let Some((tap_only, bag)) = self
            .printed_face(source)
            .and_then(|f| f.mana_abilities().get(usize::from(ability)))
            .and_then(|m| m.bags.first().map(|b| (m.tap_only, *b)))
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
