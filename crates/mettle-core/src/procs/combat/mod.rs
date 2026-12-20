//! Combat (CR 506 to 511): declaring attackers (`attack`) and the rules
//! that judge a declaration as a whole.

mod attack;

use mettle_types::CardType;

use crate::card::Keywords;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};

/// Why one attack of a declaration is illegal (decided 10, CR 508.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttackRefusal {
    /// CR 506.3: only a creature can attack.
    NotACreature,
    /// CR 508.1a: the attacker is a creature the active player controls.
    NotYours,
    /// CR 508.1a: it must be untapped.
    Tapped,
    /// CR 508.1a, CR 302.6: it needs haste or continuous control since the
    /// turn began.
    SummoningSick,
    /// CR 702.3b: a creature with defender can't attack.
    Defender,
    /// CR 802.3: it attacks a player who is an opponent in the game.
    NotAnOpponent,
}

impl Game {
    /// Decided 10: what makes a declaration of attackers illegal, for the
    /// whole of it: every attack `(creature, player it attacks)` is judged
    /// and each restriction it disobeys is named, in the order of the
    /// attacks (CR 508.1a, CR 508.1c). The attacking player is the active
    /// player. The requirements and costs of CR 508.1d to CR 508.1h wait for
    /// the cards that have them; until then none is ever violated. The one
    /// judge of attacking: a decision offers only what it accepts.
    pub(crate) fn attack_refusals(&self, attacks: &[(ObjectId, PlayerId)]) -> Vec<AttackRefusal> {
        let active = self.state().turn().active();
        let mut refusals = Vec::new();
        for &(id, defending) in attacks {
            let Some(chars) = self.chars(id) else {
                refusals.push(AttackRefusal::NotACreature);
                continue;
            };
            if !chars.has_type(CardType::Creature) {
                // Nothing else matters for what can't attack at all.
                refusals.push(AttackRefusal::NotACreature);
                continue;
            }
            let Some(o) = self.state().object(id) else {
                continue;
            };
            if o.controller() != active {
                refusals.push(AttackRefusal::NotYours);
            }
            if o.tapped() {
                refusals.push(AttackRefusal::Tapped);
            }
            let keywords = chars.keywords();
            if self.is_summoning_sick(id) && !keywords.has(Keywords::HASTE) {
                refusals.push(AttackRefusal::SummoningSick);
            }
            if keywords.has(Keywords::DEFENDER) {
                refusals.push(AttackRefusal::Defender);
            }
            if defending == active || !self.in_game(defending) {
                refusals.push(AttackRefusal::NotAnOpponent);
            }
        }
        refusals
    }
}
