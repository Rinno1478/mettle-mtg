//! Priority (CR 117): the actions a player may take, the one judge of
//! whether they may take one now, and the answer.

use crate::card::{AbilityZone, StaticKinds};
use crate::cr;
use crate::decision::{Action, DecisionKind, PendingDecision};
use crate::engine::{PutTriggersTask, SbaTask, Task};
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::cast::CastWhen;
use crate::procs::{MoveOutcome, MoveRequest};
use crate::state::ZoneId;

/// Why a player may not take an action now (design §5.4). An action is
/// legal when [`Game::check_action`] finds no refusal: the priority action
/// list and castability are both "no refusal", so one judge serves both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// CR 117.1: only the player with priority may take an action.
    NoPriority,
    /// CR 601.3, CR 305.1: a rule must allow the play; cards are played and
    /// cast from the player's own hand (CR 302.1, CR 304.1, CR 307.1), or
    /// from exile with a permission to (CR 607.2a), or cast from their
    /// graveyard with a permission to this turn (decided 7 of plan E4h).
    /// The name is the hand's.
    NotInHand,
    /// CR 117.1a, CR 307.1, CR 305.1: a noninstant spell, or a land, needs a
    /// main phase of the player's own turn with the stack empty.
    SorceryTiming,
    /// CR 305.2: the player has already played a land this turn.
    NoLandPlayLeft,
    /// CR 305.1: only a land card is played as a land.
    NotALand,
    /// CR 305.1, CR 305.9: a land is played, never cast.
    IsALand,
    /// CR 712.11: a spell is cast front face up (another face comes with
    /// multi-face layouts, after the switch).
    Face,
    /// CR 601.2c: target slot `slot` has no legal target.
    NoLegalTarget { slot: u8 },
    /// CR 700.2a: fewer usable modes than the minimum. A mode is usable when
    /// each of its target slots has a legal target (H13); a modal spell's
    /// slots are judged only through its modes.
    NotEnoughModes,
    /// CR 202.1b, CR 118.6: a card with no mana cost has an unpayable cost.
    NoManaCost,
    /// CR 601.2h, CR 118.3: the mana pool and the mana sources can't pay the cost.
    CannotPay,
    /// CR 602.2: only a permanent's controller activates its abilities;
    /// an ability that works from a hand is activated only from its owner's
    /// hand (CR 113.6b, 113.6m).
    NotYourPermanent,
    /// CR 605.1a: the permanent has no such mana ability (the cost of one it
    /// has that can't be paid is `CannotPay`).
    CannotActivate,
    /// CR 602.5b: an ability that may be activated only once each turn has
    /// been this turn.
    OncePerTurn,
    /// CR 602.1b: "activate only if [condition]" and the condition is false.
    ConditionFalse,
    /// CR 702.61a: a spell with split second is on the stack, so no spell is
    /// cast and no ability but a mana ability is activated.
    SplitSecond,
    /// CR 602.2: the permanent has no activated ability of that name (not a
    /// mana ability, which `ActivateMana` names).
    NoSuchAbility,
    /// CR 302.6: a creature's {T} or {Q} ability, and it has not been under
    /// its controller's control since their turn began (and has no haste,
    /// CR 702.10c).
    SummoningSick,
    /// CR 101.2, CR 601.3: a static ability of `source` says the player
    /// can't cast this spell.
    CantCast { source: ObjectId },
    /// CR 101.2: a static ability of `source` says the player can't
    /// activate abilities of this permanent.
    CantActivate { source: ObjectId },
}

impl Game {
    /// Every reason `p` may not take `action` now; empty when they may
    /// (design §5.4), so the result alone says whether the action is legal.
    /// All the independent reasons are returned together. A card that is not
    /// in the hand, is a land or has no mana cost is refused for that reason
    /// alone. Whether a cast can be paid is the costly check, made only when
    /// nothing else refused it.
    pub(crate) fn check_action(&self, p: PlayerId, action: &Action) -> Vec<Refusal> {
        let mut refusals = Vec::new();
        if self.state().turn().priority() != Some(p) {
            refusals.push(Refusal::NoPriority);
        }
        match *action {
            Action::Pass => {}
            Action::PlayLand(id) => {
                if !self.may_play_from_here(p, id) {
                    refusals.push(Refusal::NotInHand);
                    return refusals;
                }
                if !self.chars(id).is_some_and(|c| c.is_land()) {
                    refusals.push(Refusal::NotALand);
                }
                if !self.sorcery_timing(p) {
                    refusals.push(Refusal::SorceryTiming);
                }
                if self.state().player(p).is_none_or(|s| s.lands_played() >= 1) {
                    refusals.push(Refusal::NoLandPlayLeft);
                }
            }
            Action::Cast { card, face } => {
                // CR 702.61a: no spell is cast under split second.
                if self.split_second_on_stack() {
                    refusals.push(Refusal::SplitSecond);
                }
                self.cast_refusals(p, card, face, CastWhen::Priority, &mut refusals);
            }
            Action::Activate { source, ability } => {
                self.activate_refusals(p, source, ability, &mut refusals);
            }
            Action::ActivateMana { source, ability } => {
                // CR 113.6b, 113.6m: where the ability works; a phased-out
                // permanent is no one's to tap (CR 702.26b).
                let zone = self
                    .chars(source)
                    .and_then(|c| c.mana_ability(ability))
                    .map_or(AbilityZone::Battlefield, |m| m.zone);
                if !self.works_from_here(p, source, zone) {
                    refusals.push(Refusal::NotYourPermanent);
                    return refusals;
                }
                // Decided 3 of plan E4g: a mana ability that works from a
                // hand is not activated under split second, as in the old
                // engine (CR 702.61b allows it; plan E4i).
                if zone == AbilityZone::Hand && self.split_second_on_stack() {
                    refusals.push(Refusal::SplitSecond);
                }
                if let Some(why) = self.mana_refusal(source, ability) {
                    refusals.push(why);
                }
            }
        }
        refusals
    }

    /// Whether `card` is where `p` may play it from: their hand, or exile
    /// with a permission to (CR 601.3, CR 607.2a).
    pub(crate) fn may_play_from_here(&self, p: PlayerId, card: ObjectId) -> bool {
        self.state().zone_of(card) == Some(ZoneId::Hand(p))
            || self.exile_permission(card).is_some_and(|(who, _)| who == p)
    }

    /// CR 117.1a, CR 307.1: `p`'s main phase with the stack empty.
    pub(crate) fn sorcery_timing(&self, p: PlayerId) -> bool {
        let turn = self.state().turn();
        turn.active() == p && turn.step().is_main() && self.state().stack_is_empty()
    }

    /// A player receives priority (CR 117.1).
    pub(crate) fn priority(&mut self, checked: bool) {
        if !checked {
            // CR 117.5, CR 704.3: state-based actions are performed before a
            // player would receive priority, then the triggered abilities
            // waiting are put on the stack (CR 603.3b; decided 8). Pushed in
            // reverse: the last runs first.
            self.push_task(Task::Priority { checked: true });
            self.push_task(Task::PutTriggers(PutTriggersTask::default()));
            self.push_task(Task::Sba(SbaTask::default()));
            return;
        }
        let turn = self.state().turn();
        let active = turn.active();
        let holder = match turn.priority() {
            Some(p) if self.in_game(p) => p,
            Some(p) => self.next_in_game(p),
            // CR 117.3a: the active player, or the next player in turn order
            // if the active player left the game (CR 800.4j).
            None if self.in_game(active) => active,
            None => self.next_in_game(active),
        };
        self.state_mut().turn_mut().set_priority(Some(holder));
        // CR 732, L13: a state that repeats is a loop; its shortcut comes
        // first, then this priority again.
        if let Some(t) = self.loop_check(holder) {
            self.push_task(Task::Priority { checked: true });
            self.shortcut_step(t);
            return;
        }
        // CR 903.9b: an answer no move used is forgotten.
        if self.state().commanders().has_answers() {
            self.state_mut().commanders_mut().clear_answers();
        }
        let actions = self.priority_actions(holder);
        self.decide(
            holder,
            DecisionKind::Priority { actions },
            cr::PRIORITY,
            Task::Priority { checked: true },
        );
    }

    /// The actions `p` may take, those [`Game::check_action`] does not
    /// refuse, in the old engine's order (G1): Pass; then the hand in hand
    /// order, a land as `PlayLand` and any other card as `Cast`, each card
    /// followed by its abilities that work from a hand (CR 113.6b, 113.6m;
    /// its mana abilities, then its other activated abilities, in definition
    /// order; decided 3 of plan E4g); then their
    /// commanders in the command zone, in its order (CR 903.8); then the
    /// cards in their graveyard they may cast this turn, as `Cast`
    /// (graveyard order; CR 601.3, decided 7 of plan E4h); then the
    /// cards in exile they may play (exile order; P12), alike; then each
    /// permanent `p` controls (battlefield order) with each of its mana
    /// abilities (definition order), then its other activated abilities
    /// (definition order; J10). Under split second (CR 702.61a, J9) only Pass
    /// and the battlefield's mana abilities remain: a hand's mana abilities
    /// are refused there, as the old engine refuses them, although CR
    /// 702.61b allows them (Q55, plan E4i).
    fn priority_actions(&self, p: PlayerId) -> Vec<Action> {
        let mut actions = vec![Action::Pass];
        let split_second = self.split_second_on_stack();
        let mut offer = |action: Action| {
            if self.check_action(p, &action).is_empty() {
                actions.push(action);
            }
        };
        let hand = if split_second {
            &[][..]
        } else {
            self.state().zone(ZoneId::Hand(p))
        };
        // Exile is searched only if some card here can permit a play from it.
        let permits = self
            .runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::PLAY_EXILED);
        let exile = if split_second || !permits {
            &[][..]
        } else {
            self.state().zone(ZoneId::Exile)
        };
        let command = if split_second {
            &[][..]
        } else {
            self.state().zone(ZoneId::Command)
        };
        let commanders = command
            .iter()
            .filter(|&&id| self.is_own_commander_in_command_zone(p, id));
        // Their graveyard is searched only if some card may be cast.
        let graveyard = if split_second || self.state().turn().cast_permissions().is_empty() {
            &[][..]
        } else {
            self.state().zone(ZoneId::Graveyard(p))
        };
        let castable = graveyard
            .iter()
            .filter(|&&id| self.may_cast_this_turn(id, p));
        let permitted = exile.iter().filter(|&&id| self.may_play_from_here(p, id));
        let play = |id: ObjectId, offer: &mut dyn FnMut(Action)| {
            if self.chars(id).is_some_and(|c| c.is_land()) {
                offer(Action::PlayLand(id));
            } else {
                offer(Action::Cast { card: id, face: 0 });
            }
        };
        for &id in hand {
            play(id, &mut offer);
            // CR 113.6b, 113.6m: the abilities that work from a hand come
            // right after their card (decided 3 of plan E4g).
            let Some(o) = self.state().object(id) else {
                continue;
            };
            if !self.pool().get(o.card()).has_hand_abilities() {
                continue;
            }
            let Some(c) = self.chars(id) else {
                continue;
            };
            for m in c.mana_abilities().filter(|m| m.zone == AbilityZone::Hand) {
                offer(Action::ActivateMana {
                    source: id,
                    ability: c.ability(m.slot),
                });
            }
            for a in c.activated().iter().filter(|a| a.zone == AbilityZone::Hand) {
                offer(Action::Activate {
                    source: id,
                    ability: c.ability(a.slot),
                });
            }
        }
        for &id in commanders {
            play(id, &mut offer);
        }
        // A land is never cast (CR 305.9): `check_action` refuses it.
        for &id in castable {
            offer(Action::Cast { card: id, face: 0 });
        }
        for &id in permitted {
            play(id, &mut offer);
        }
        for &id in self.state().zone(ZoneId::Battlefield) {
            if self.state().object(id).is_none_or(|o| o.controller() != p) {
                continue;
            }
            let Some(c) = self.chars(id) else {
                continue;
            };
            for m in c.mana_abilities() {
                offer(Action::ActivateMana {
                    source: id,
                    ability: c.ability(m.slot),
                });
            }
            if split_second {
                continue;
            }
            for a in c.activated() {
                offer(Action::Activate {
                    source: id,
                    ability: c.ability(a.slot),
                });
            }
        }
        actions
    }

    /// The holder's answer.
    pub(crate) fn priority_answer(&mut self, decision: PendingDecision, option: usize) {
        let DecisionKind::Priority { actions } = decision.kind else {
            unreachable!("priority asked {:?}", decision.kind);
        };
        let p = decision.player;
        match actions[option] {
            Action::Pass => {
                self.state_mut().turn_mut().add_pass();
                let passes = self.state().turn().passes() as usize;
                if passes >= self.players_in_game() {
                    // CR 117.4: all players passed in succession.
                    self.state_mut().turn_mut().reset_passes();
                    if self.state().stack_is_empty() {
                        // CR 500.2: with the stack empty the step ends.
                        self.push_task(Task::EndStep);
                    } else {
                        // CR 405.5: the top item resolves; then priority
                        // (CR 117.3b), state-based actions first (CR 117.5).
                        self.push_task(Task::Priority { checked: false });
                        self.push_task(Task::Resolve);
                    }
                } else {
                    // CR 117.3d: the next player in turn order receives priority.
                    let next = self.next_in_game(p);
                    self.state_mut().turn_mut().set_priority(Some(next));
                    self.push_task(Task::Priority { checked: false });
                }
            }
            Action::PlayLand(id) => {
                // CR 116.2a: a special action, no stack; CR 117.3c: the
                // player keeps priority.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.state_mut().player_mut(p).play_land();
                // CR 305.1: the player who plays it controls it.
                // CR 614.1c: a land's own "instead" (a shock land) replaces
                // the move; it was still played, and is logged as the card
                // it was in hand (decided 11 of plan E4f).
                let object = match self
                    .move_object(MoveRequest::new(id, ZoneId::Battlefield).controller(p))
                {
                    MoveOutcome::Moved(new) => Some(new),
                    MoveOutcome::Replaced => Some(id),
                    MoveOutcome::Gone | MoveOutcome::Refused => None,
                };
                if let Some(object) = object {
                    self.log(Event::LandPlayed { player: p, object });
                }
            }
            Action::Cast { card, face } => {
                // CR 117.3c: the caster receives priority after casting.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.begin_cast(p, card, face);
            }
            Action::ActivateMana { source, ability } => {
                // CR 605.3b: a mana ability uses no stack; CR 117.3c.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.activate_mana(source, ability, None);
            }
            Action::Activate { source, ability } => {
                // CR 602.2a: the ability goes on the stack; CR 117.3c: its
                // controller receives priority after.
                self.state_mut().turn_mut().reset_passes();
                self.push_task(Task::Priority { checked: false });
                self.begin_activate(p, source, ability);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{GameObject, LossReason, PlayerState, PlayerStatus, Step, ZoneId};
    use crate::testing::{
        ISLAND, MURDER, SWAMP, cast, choose, def_e4e, e4e, e4e_with, lands, main_phase_in, mixed,
        pass_until, pass_until_resolved, put, setup, stack_library, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 800.4j, CR 117.4
    fn priority_skips_players_who_left_and_their_passes_are_not_awaited() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        let mut seen = Vec::new();
        for _ in 0..3 {
            let d = g.pending().unwrap_or_else(|| panic!("over"));
            seen.push((d.player, g.state().turn().step()));
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            seen,
            vec![(P1, Step::Upkeep), (P3, Step::Upkeep), (P1, Step::Draw)]
        );
        assert_eq!(g.decisions_applied(), 3);
    }

    #[test] // CR 117.3a, CR 800.4j
    fn with_the_active_player_gone_the_next_player_gets_priority() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(12); 3], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(crate::engine::Task::BeginTurn);
        g.run();
        g.state_mut()
            .player_mut(P1)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        // P1 (holding priority as it left) and P2 pass: two passes end the
        // step, and the draw step's first priority skips P1.
        for _ in 0..2 {
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.player, g.state().turn().step()), (P2, Step::Draw));
    }

    /// P2 has cast Test Tutor twice on their turn, and P1's Overseer exiled
    /// their Test Bolt, then their Test Wastes; now P1's next main phase, with
    /// an Island in hand and one in play. The Overseer's id.
    fn found() -> (Game, ObjectId) {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        let main_of = |p: PlayerId| {
            move |g: &Game| {
                g.state().turn().active() == p
                    && g.state().turn().step() == Step::PrecombatMain
                    && g.pending()
                        .is_some_and(|d| d.player == p && d.kind.tag() == "Priority")
            }
        };
        pass_until(&mut g, main_of(P2));
        let overseer = put(&mut g, def_e4e("Test Overseer"), P1, ZoneId::Battlefield);
        stack_library(&mut g, P2, &["Test Bolt", "Test Wastes"]);
        for _ in 0..4 {
            put(&mut g, SWAMP, P2, ZoneId::Battlefield);
        }
        for find in ["Find Test Bolt", "Find Test Wastes"] {
            put(&mut g, def_e4e("Test Tutor"), P2, ZoneId::Hand(P2));
            cast(&mut g, "Test Tutor", &[]);
            pass_until(&mut g, |g| {
                g.pending().is_some_and(|d| d.kind.tag() == "ChooseCard")
            });
            choose(&mut g, find);
        }
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Bolt", "Test Wastes"]);
        pass_until(&mut g, main_of(P1));
        put(&mut g, ISLAND, P1, ZoneId::Hand(P1));
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        (g, overseer)
    }

    fn offers(g: &Game, label: &str) -> bool {
        g.option_labels().iter().any(|l| l == label)
    }

    #[test] // CR 607.2a, CR 609.4b, CR 305.1
    fn found_cards_are_playable_with_any_mana() {
        let (mut g, _) = found();
        let labels = g.option_labels();
        assert_eq!(
            labels[..4],
            [
                "Pass",
                "Play Test Island",
                "Cast Test Bolt",
                "Play Test Wastes"
            ],
            "{labels:?}"
        );
        assert!(labels.len() > 4, "the permanents' abilities: {labels:?}");

        // The Island's {U} pays {R}.
        cast(&mut g, "Test Bolt", &["Target P2"]);
        let bolt = g.state().zone(ZoneId::Stack)[0];
        let item = g
            .state()
            .stack_item(bolt)
            .unwrap_or_else(|| panic!("no item"));
        assert!(item.cast().any_color());
        assert_eq!(item.controller(), P1);
        assert_eq!(g.state().object(bolt).map(GameObject::owner), Some(P2));
        // No land is played with a spell on the stack (CR 305.1).
        assert!(!offers(&g, "Play Test Wastes"), "{:?}", g.option_labels());
        pass_until_resolved(&mut g);
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P2))
                .last()
                .map(String::as_str),
            Some("Test Bolt")
        );

        choose(&mut g, "Play Test Wastes");
        let wastes = g
            .state()
            .zone(ZoneId::Battlefield)
            .last()
            .copied()
            .unwrap_or_else(|| panic!("no permanent"));
        assert_eq!(
            g.state().object(wastes).map(GameObject::controller),
            Some(P1)
        );
        assert_eq!(g.state().player(P1).map(PlayerState::lands_played), Some(1));
        assert!(!offers(&g, "Play Test Island"), "{:?}", g.option_labels());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 609.4b, CR 702.33a
    fn any_mana_pays_a_found_spells_kicker_too() {
        let pool = e4e_with(
            "- name: Test Green Kick\n  cost: \"{R}\"\n  types: Instant\n  abilities:\n    - keyword: { kicker: [{ mana: \"{G}\" }] }\n    - spell: { effect: { draw: { who: you, amount: 1 } } }\n",
        );
        let card = pool
            .by_name("Test Green Kick")
            .unwrap_or_else(|| panic!("no card"));
        let mut g = main_phase_in(pool, 2, vec![MURDER; 20]);
        let overseer = put(&mut g, def_e4e("Test Overseer"), P1, ZoneId::Battlefield);
        let found = put(&mut g, card, P2, ZoneId::Exile);
        let name = g
            .chars(overseer)
            .and_then(|c| c.search_exile())
            .unwrap_or_else(|| panic!("no search_exile"));
        g.state_mut().links_mut().extend(overseer, name, &[found]);
        // Two {U} pay {R} and the kicker's {G}.
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        put(&mut g, ISLAND, P1, ZoneId::Battlefield);
        g.ask_again();
        choose(&mut g, "Cast Test Green Kick");
        choose(&mut g, "Kick");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        let spell = g.state().zone(ZoneId::Stack)[0];
        assert!(
            g.state()
                .stack_item(spell)
                .is_some_and(|i| i.cast().kicked() && i.cast().any_color())
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 305.2
    fn a_found_land_needs_a_land_play() {
        let (mut g, _) = found();
        choose(&mut g, "Play Test Island");
        assert!(offers(&g, "Cast Test Bolt"), "{:?}", g.option_labels());
        assert!(!offers(&g, "Play Test Wastes"), "{:?}", g.option_labels());
    }

    #[test] // CR 400.7, CR 607.2a
    fn found_cards_are_not_playable_once_the_overseer_leaves() {
        let (mut g, overseer) = found();
        g.move_object(MoveRequest::new(overseer, ZoneId::Graveyard(P1)));
        g.ask_again();
        for label in ["Cast Test Bolt", "Play Test Wastes"] {
            assert!(!offers(&g, label), "{label}: {:?}", g.option_labels());
        }
        // One that returns is a new object, which remembers nothing.
        put(&mut g, def_e4e("Test Overseer"), P1, ZoneId::Battlefield);
        for label in ["Cast Test Bolt", "Play Test Wastes"] {
            assert!(!offers(&g, label), "{label}: {:?}", g.option_labels());
        }
    }
}
