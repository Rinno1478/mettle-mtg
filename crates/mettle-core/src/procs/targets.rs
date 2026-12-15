//! Targets (CR 115): who and what may be chosen, and whether a chosen
//! target is still legal (CR 608.2b). One judge for both.

use mettle_types::CardType;
use smallvec::SmallVec;

use crate::card::filter::{TargetKind, TargetSpec};
use crate::card::type_bit;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{StackItem, Target, ZoneId};

/// Whether a mode with target mask `mask` (`SpellDef::mode_masks`) uses
/// target slot `slot`.
pub(crate) fn uses_slot(mask: u32, slot: usize) -> bool {
    u32::try_from(slot)
        .ok()
        .and_then(|s| 1u32.checked_shl(s))
        .is_some_and(|bit| mask & bit != 0)
}

impl Game {
    /// H13, CR 700.2a: the modes of a spell or ability with these target
    /// slots and per-mode slot masks that can be chosen, ascending.
    /// A mode is usable when each target slot it uses has a legal target
    /// for `you` (`casting` as in [`Game::legal_targets`]). Empty unless the
    /// spell is modal.
    pub(crate) fn usable_modes(
        &self,
        targets: &[TargetSpec],
        mode_masks: &[u32],
        you: PlayerId,
        casting: Option<ObjectId>,
    ) -> Vec<u8> {
        let has_target: SmallVec<[bool; 2]> = targets
            .iter()
            .map(|spec| self.slot_ok(spec, you, casting))
            .collect();
        mode_masks
            .iter()
            .enumerate()
            .filter(|&(_, &mask)| {
                has_target
                    .iter()
                    .enumerate()
                    .all(|(slot, &ok)| ok || !uses_slot(mask, slot))
            })
            .filter_map(|(m, _)| u8::try_from(m).ok())
            .collect()
    }

    /// Whether a target slot can be satisfied (J8): a slot that takes up to
    /// N targets always can (CR 601.2c: it may take none); one that takes
    /// exactly one needs a legal target.
    pub(crate) fn slot_ok(
        &self,
        spec: &TargetSpec,
        you: PlayerId,
        casting: Option<ObjectId>,
    ) -> bool {
        spec.up_to.is_some() || !self.legal_targets(spec, you, casting).is_empty()
    }

    /// The candidates for one target slot (CR 601.2c). G11: players in the
    /// game in seat order, then permanents in battlefield order. A spell
    /// slot takes the spells on the stack from the top (H14), but not
    /// `casting`, the spell being cast: it can't target itself (CR 115.5).
    pub(crate) fn legal_targets(
        &self,
        spec: &TargetSpec,
        you: PlayerId,
        casting: Option<ObjectId>,
    ) -> Vec<Target> {
        if matches!(spec.kind, TargetKind::Spell(_)) {
            return self
                .state()
                .stack()
                .iter()
                .rev()
                .filter(|i| i.is_spell())
                .map(StackItem::object)
                .filter(|id| Some(*id) != casting)
                .map(Target::Object)
                .filter(|t| self.target_ok(spec, *t, you))
                .collect();
        }
        let players = self.state().seats().map(Target::Player);
        let permanents = self
            .state()
            .zone(ZoneId::Battlefield)
            .iter()
            .copied()
            .map(Target::Object);
        players
            .chain(permanents)
            .filter(|t| self.target_ok(spec, *t, you))
            .collect()
    }

    /// The one judge of a target, used when choosing and when resolving
    /// (CR 608.2b). A player must be in the game and stand in the slot's
    /// relation to `you`, the spell's controller (CR 109.5); an object must
    /// be the same object (CR 400.7), on the battlefield (a spell: on the
    /// stack, H14), and match the slot's filter by the one filter judge
    /// (decided 19). Hexproof (CR 702.11b) is plan E4.
    pub(crate) fn target_ok(&self, spec: &TargetSpec, target: Target, you: PlayerId) -> bool {
        match (&spec.kind, target) {
            (TargetKind::Any, Target::Player(p)) => self.in_game(p),
            (TargetKind::Player(rel), Target::Player(p)) => self.in_game(p) && rel.holds(you, p),
            // CR 115.4: a creature, planeswalker or battle.
            (TargetKind::Any, Target::Object(id)) => self.permanent_with_type(
                id,
                type_bit(CardType::Creature)
                    | type_bit(CardType::Planeswalker)
                    | type_bit(CardType::Battle),
            ),
            (TargetKind::Object(f), Target::Object(id)) => {
                self.state().zone_of(id) == Some(ZoneId::Battlefield)
                    && self.matches(f, id, you, None)
            }
            // CR 115.1: a spell; its filter names no zone (lowering drops it).
            (TargetKind::Spell(f), Target::Object(id)) => {
                self.state().zone_of(id) == Some(ZoneId::Stack) && self.matches(f, id, you, None)
            }
            (TargetKind::Spell(_), Target::Player(_))
            | (TargetKind::Player(_), Target::Object(_))
            | (TargetKind::Object(_), Target::Player(_)) => false,
        }
    }

    /// `id` is on the battlefield with one of the card types in `types`.
    fn permanent_with_type(&self, id: ObjectId, types: u16) -> bool {
        self.state().zone_of(id) == Some(ZoneId::Battlefield)
            && self.chars(id).is_some_and(|c| {
                CardType::ALL
                    .iter()
                    .any(|&t| types & type_bit(t) != 0 && c.has_type(t))
            })
    }
}

#[cfg(test)]
mod tests {
    use mettle_types::CardType;

    use crate::card::filter::{Filter, Rel, TargetKind, TargetSpec};
    use crate::card::type_bit;
    use crate::ids::PlayerId;
    use crate::procs::MoveRequest;
    use crate::state::{Target, ZoneId};
    use crate::testing::{BOLT, INSIGHT, MOUNTAIN, MURDER, WALL, main_phase, put};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    fn spec(kind: TargetKind) -> TargetSpec {
        TargetSpec { kind, up_to: None }
    }

    fn creature() -> TargetSpec {
        spec(TargetKind::Object(Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        }))
    }

    #[test] // CR 115.4, CR 608.2b
    fn targets_are_players_in_seat_order_then_permanents_in_battlefield_order() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        let w2 = put(&mut g, WALL, P2, ZoneId::Battlefield);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let w1 = put(&mut g, WALL, P1, ZoneId::Battlefield);
        assert!(g.concede(P3));
        use Target::{Object, Player};
        let any = spec(TargetKind::Any);
        assert_eq!(
            g.legal_targets(&any, P1, None),
            vec![Player(P1), Player(P2), Object(w2), Object(w1)]
        );
        assert_eq!(
            g.legal_targets(&creature(), P1, None),
            vec![Object(w2), Object(w1)]
        );
        assert!(!g.target_ok(&any, Player(P3), P1));
        let gone = g.move_object(MoveRequest::new(w2, ZoneId::Graveyard(P2)));
        assert!(gone.is_some() && !g.target_ok(&creature(), Object(w2), P1));
    }

    #[test] // CR 109.5, CR 115.1
    fn a_player_slot_takes_the_players_in_its_relation() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        use Target::Player;
        let players = |rel| g.legal_targets(&spec(TargetKind::Player(rel)), P2, None);
        assert_eq!(players(Rel::Any), vec![Player(P1), Player(P2), Player(P3)]);
        assert_eq!(players(Rel::You), vec![Player(P2)]);
        assert_eq!(players(Rel::Opponent), vec![Player(P1), Player(P3)]);
    }

    #[test] // decided 19, CR 109.5: the one filter judge, the whole filter
    fn an_object_slot_judges_its_whole_filter() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let theirs = put(&mut g, WALL, P2, ZoneId::Battlefield);
        put(&mut g, WALL, P1, ZoneId::Battlefield);
        let opponents = spec(TargetKind::Object(Filter {
            types: type_bit(CardType::Creature),
            controller: Some(Rel::Opponent),
            ..Filter::default()
        }));
        assert_eq!(
            g.legal_targets(&opponents, P1, None),
            vec![Target::Object(theirs)]
        );
        let lands = spec(TargetKind::Object(Filter {
            types: type_bit(CardType::Land),
            ..Filter::default()
        }));
        assert!(g.legal_targets(&lands, P1, None).is_empty());
    }

    #[test] // H14, CR 115.1, CR 115.5, CR 608.2b
    fn a_spell_slot_takes_spells_top_first_but_not_the_one_being_cast() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P2, ZoneId::Stack);
        let wall = put(&mut g, WALL, P1, ZoneId::Stack);
        let insight = put(&mut g, INSIGHT, P1, ZoneId::Stack);
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        use Target::{Object, Player};
        let any_spell = spec(TargetKind::Spell(Filter::default()));
        assert_eq!(
            g.legal_targets(&any_spell, P1, None),
            vec![Object(insight), Object(wall), Object(bolt)]
        );
        assert_eq!(
            g.legal_targets(&any_spell, P1, Some(insight)),
            vec![Object(wall), Object(bolt)]
        );
        // The filter is judged on the spell, by the one judge.
        let noncreature = spec(TargetKind::Spell(Filter {
            not_types: type_bit(CardType::Creature),
            ..Filter::default()
        }));
        assert_eq!(
            g.legal_targets(&noncreature, P1, Some(insight)),
            vec![Object(bolt)]
        );
        // Only a spell on the stack, never a player or a permanent.
        assert!(!g.target_ok(&any_spell, Player(P1), P1));
        assert!(!g.target_ok(&any_spell, Object(mountain), P1));
        let gone = g.move_object(MoveRequest::new(bolt, ZoneId::Graveyard(P2)));
        assert!(gone.is_some() && !g.target_ok(&any_spell, Object(bolt), P1));
    }
}
