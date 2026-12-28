//! Targets (CR 115): who and what may be chosen, and whether a chosen
//! target is still legal (CR 608.2b). One judge for both.

use mettle_types::CardType;
use smallvec::SmallVec;

use crate::card::Keywords;
use crate::card::filter::{FilterZone, TargetKind, TargetSpec};
use crate::card::type_bit;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::creatures::Quality;
use crate::state::{PlayerRule, StackItem, Target, ZoneId};

/// Whether a slot targets a card in a graveyard (CR 115.1; decided 7 of
/// plan E4h): the one zone outside the battlefield a target slot may name.
fn in_graveyard(spec: &TargetSpec) -> bool {
    matches!(&spec.kind, TargetKind::Object(f) if f.zone == Some(FilterZone::Graveyard))
}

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
    /// for `you` (`casting` as in [`Game::legal_targets`], `source` the
    /// definition of the spell or ability). Empty unless the spell is modal.
    pub(crate) fn usable_modes(
        &self,
        targets: &[TargetSpec],
        mode_masks: &[u32],
        you: PlayerId,
        casting: Option<ObjectId>,
        source: DefId,
    ) -> Vec<u8> {
        let has_target: SmallVec<[bool; 2]> = targets
            .iter()
            .map(|spec| self.slot_ok(spec, you, casting, source))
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
        source: DefId,
    ) -> bool {
        spec.up_to.is_some() || !self.legal_targets(spec, you, casting, source).is_empty()
    }

    /// The candidates for one target slot (CR 601.2c). G11: players in the
    /// game in seat order, then permanents in battlefield order. A spell
    /// slot takes the spells on the stack from the top (H14), but not
    /// `casting`, the spell being cast: it can't target itself (CR 115.5).
    /// A slot for a card in a graveyard takes each player's graveyard in
    /// seat order, each oldest first (decided 7 of plan E4h, S5).
    pub(crate) fn legal_targets(
        &self,
        spec: &TargetSpec,
        you: PlayerId,
        casting: Option<ObjectId>,
        source: DefId,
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
                .filter(|t| self.target_ok(spec, *t, you, source))
                .collect();
        }
        if in_graveyard(spec) {
            return self
                .state()
                .seats()
                .flat_map(|p| self.state().zone(ZoneId::Graveyard(p)).iter().copied())
                .map(Target::Object)
                .filter(|t| self.target_ok(spec, *t, you, source))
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
            .filter(|t| self.target_ok(spec, *t, you, source))
            .collect()
    }

    /// The one judge of a target, used when choosing and when resolving
    /// (CR 608.2b). A player must be in the game, without protection from
    /// everything (CR 702.16b, CR 702.16j), and stand in the slot's
    /// relation to `you`, the spell's controller (CR 109.5); an object must
    /// be the same object (CR 400.7), on the battlefield and not phased out
    /// (CR 702.26b; a spell: on the stack, H14), and match the slot's filter
    /// by the one filter judge (decided 19). A permanent must also be targetable by `you`, the
    /// controller of the spell or ability whose definition is `source`
    /// (K6): no shroud (CR 702.18a), no protection from the source (CR
    /// 702.16b), and hexproof only against its controller's opponents (CR
    /// 702.11b). A spell on the stack, being no permanent, is not judged so,
    /// nor is a card in a graveyard (CR 115.1, decided 7 of plan E4h, S5):
    /// it must still be in a graveyard and match the filter, which judges
    /// its owner as its controller.
    pub(crate) fn target_ok(
        &self,
        spec: &TargetSpec,
        target: Target,
        you: PlayerId,
        source: DefId,
    ) -> bool {
        match (&spec.kind, target) {
            (TargetKind::Any, Target::Player(p)) => self.player_targetable(p),
            (TargetKind::Player(rel), Target::Player(p)) => {
                self.player_targetable(p) && rel.holds(you, p)
            }
            // CR 115.4: a creature, planeswalker or battle.
            (TargetKind::Any, Target::Object(id)) => {
                self.permanent_with_type(
                    id,
                    type_bit(CardType::Creature)
                        | type_bit(CardType::Planeswalker)
                        | type_bit(CardType::Battle),
                ) && self.targetable_by(id, you, source)
            }
            (TargetKind::Object(f), Target::Object(id)) if in_graveyard(spec) => {
                matches!(self.state().zone_of(id), Some(ZoneId::Graveyard(_)))
                    && self.matches(f, id, you, None)
            }
            (TargetKind::Object(f), Target::Object(id)) => {
                self.on_battlefield(id)
                    && self.matches(f, id, you, None)
                    && self.targetable_by(id, you, source)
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

    /// Whether player `p` may be a target at all.
    fn player_targetable(&self, p: PlayerId) -> bool {
        self.in_game(p) && !self.player_rule(p, PlayerRule::ProtectionFromEverything)
    }

    /// CR 702.18a, CR 702.16b, CR 702.11b (K6): whether a spell or ability
    /// of `you` from `source` may target permanent `id`.
    fn targetable_by(&self, id: ObjectId, you: PlayerId, source: DefId) -> bool {
        let Some(kw) = self.chars(id).map(|c| c.keywords()) else {
            return false;
        };
        if kw.has(Keywords::SHROUD) || self.protected_from(id, Quality::Def(source), you) {
            return false;
        }
        let opponent = self
            .state()
            .object(id)
            .is_some_and(|o| o.controller() != you);
        !(kw.has(Keywords::HEXPROOF) && opponent)
    }

    /// `id` is on the battlefield with one of the card types in `types`.
    fn permanent_with_type(&self, id: ObjectId, types: u16) -> bool {
        self.on_battlefield(id)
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
            g.legal_targets(&any, P1, None, MURDER),
            vec![Player(P1), Player(P2), Object(w2), Object(w1)]
        );
        assert_eq!(
            g.legal_targets(&creature(), P1, None, MURDER),
            vec![Object(w2), Object(w1)]
        );
        assert!(!g.target_ok(&any, Player(P3), P1, MURDER));
        let gone = g.move_object(MoveRequest::new(w2, ZoneId::Graveyard(P2)));
        assert!(gone.moved().is_some() && !g.target_ok(&creature(), Object(w2), P1, MURDER));
    }

    #[test] // CR 109.5, CR 115.1
    fn a_player_slot_takes_the_players_in_its_relation() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        use Target::Player;
        let players = |rel| g.legal_targets(&spec(TargetKind::Player(rel)), P2, None, MURDER);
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
            g.legal_targets(&opponents, P1, None, MURDER),
            vec![Target::Object(theirs)]
        );
        let lands = spec(TargetKind::Object(Filter {
            types: type_bit(CardType::Land),
            ..Filter::default()
        }));
        assert!(g.legal_targets(&lands, P1, None, MURDER).is_empty());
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
            g.legal_targets(&any_spell, P1, None, MURDER),
            vec![Object(insight), Object(wall), Object(bolt)]
        );
        assert_eq!(
            g.legal_targets(&any_spell, P1, Some(insight), MURDER),
            vec![Object(wall), Object(bolt)]
        );
        // The filter is judged on the spell, by the one judge.
        let noncreature = spec(TargetKind::Spell(Filter {
            not_types: type_bit(CardType::Creature),
            ..Filter::default()
        }));
        assert_eq!(
            g.legal_targets(&noncreature, P1, Some(insight), MURDER),
            vec![Object(bolt)]
        );
        // Only a spell on the stack, never a player or a permanent.
        assert!(!g.target_ok(&any_spell, Player(P1), P1, MURDER));
        assert!(!g.target_ok(&any_spell, Object(mountain), P1, MURDER));
        let gone = g.move_object(MoveRequest::new(bolt, ZoneId::Graveyard(P2)));
        assert!(gone.moved().is_some() && !g.target_ok(&any_spell, Object(bolt), P1, MURDER));
    }

    #[test] // CR 702.11b, CR 702.18a, CR 702.16b, CR 608.2b (K6)
    fn hexproof_shroud_and_protection_limit_targets() {
        use crate::testing::{def_a, e4a, main_phase_in};
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let bear =
            |g: &mut crate::game::Game, name: &str, p| put(g, def_a(name), p, ZoneId::Battlefield);
        let mine = bear(&mut g, "Test Hexproof Bear", P1);
        let theirs = bear(&mut g, "Test Hexproof Bear", P2);
        let shroud_mine = bear(&mut g, "Test Shroud Bear", P1);
        let shroud_theirs = bear(&mut g, "Test Shroud Bear", P2);
        let paladin = bear(&mut g, "Test Paladin", P2);
        let plain = bear(&mut g, "Test Bear", P2);
        use Target::Object;
        let objects = |g: &crate::game::Game, spec: &TargetSpec, source| -> Vec<Target> {
            g.legal_targets(spec, P1, None, source)
                .into_iter()
                .filter(|t| matches!(t, Object(_)))
                .collect()
        };
        // Test Bolt is red: hexproof stops only the opponent's source, shroud
        // everyone's, protection from red the red source.
        let any = spec(TargetKind::Any);
        assert_eq!(objects(&g, &any, BOLT), vec![Object(mine), Object(plain)]);
        // Test Murder is black: the Paladin can be targeted.
        assert_eq!(
            objects(&g, &creature(), MURDER),
            vec![Object(mine), Object(paladin), Object(plain)]
        );
        // CR 608.2b: the same judge as it resolves.
        assert!(!g.target_ok(&any, Object(paladin), P1, BOLT));
        assert!(g.target_ok(&any, Object(paladin), P1, MURDER));
        assert!(!g.target_ok(&any, Object(theirs), P1, BOLT));
        assert!(g.target_ok(&any, Object(theirs), P2, BOLT));
        assert!(!g.target_ok(&any, Object(shroud_mine), P1, BOLT));
        assert!(!g.target_ok(&any, Object(shroud_theirs), P2, BOLT));
        // A spell that targeted a Bear that then had protection from red
        // does not resolve.
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let target = bear(&mut g, "Test Bear", P2);
        let other = bear(&mut g, "Test Paladin", P2);
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        crate::testing::cast(&mut g, "Test Bolt", &["Target Test Bear (P2)"]);
        g.state_mut().swap_cards(target, other);
        crate::testing::pass_until_resolved(&mut g);
        assert!(g.events().iter().any(
            |e| matches!(e, crate::events::Event::DidNotResolve { card, .. } if *card == BOLT)
        ));
    }
}
