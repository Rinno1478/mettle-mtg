//! Damage (CR 120), life (CR 119) and destruction (CR 701.8): the procedures
//! E2's spell effects and state-based actions use, in the old engine's order
//! of events (G6).

use mettle_types::CardType;

use crate::card::Keywords;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::procs::creatures::Quality;
use crate::procs::effect::Known;
use crate::state::{GameObject, PlayerRule, Target, ZoneId};

impl Game {
    /// K10: `source` deals `amount` damage to `target`; `combat` marks combat
    /// damage (CR 510.2). A player in the game loses that much life (CR
    /// 120.3a), unless they have protection from everything, which prevents
    /// the damage before anything else is done with it (CR 702.16e, CR
    /// 702.16j). A permanent with protection from the source has the damage
    /// prevented (CR 702.16e, one judge with targeting, decided 19). A
    /// creature on the battlefield has it marked on it (CR 120.3e), and a
    /// source with deathtouch marks it too (CR 702.2b). Nothing happens for 0
    /// damage, a player who left or an object that is no creature on the
    /// battlefield (damage to planeswalkers and battles, CR 120.3c and CR
    /// 120.3h, comes with them). Last, damage actually dealt by a source with
    /// lifelink makes its controller gain that much life (CR 702.15b). The
    /// source's keywords, controller and protection qualities are read as the
    /// damage is dealt, from the source as it is now, or, once it is gone,
    /// from `lki`, what it last was (CR 113.7a, CR 608.2h); with neither it
    /// is no source.
    pub(crate) fn deal_damage(
        &mut self,
        source: ObjectId,
        lki: Option<&Known>,
        target: Target,
        amount: u32,
        combat: bool,
    ) {
        if amount == 0 {
            return;
        }
        // The source's controller and what protection judges it by.
        let (keywords, judged) = match (self.state().object(source), lki) {
            (Some(o), _) => (
                self.chars(source).map(|c| c.keywords()),
                Some((Quality::Object(source), o.controller())),
            ),
            (None, Some(k)) => (Some(k.keywords), Some((Quality::Known(*k), k.controller))),
            (None, None) => (None, None),
        };
        let has = |k: Keywords| keywords.is_some_and(|kw| kw.has(k));
        let (deathtouch, lifelink) = (has(Keywords::DEATHTOUCH), has(Keywords::LIFELINK));
        match target {
            Target::Player(p) => {
                if !self.in_game(p) {
                    return;
                }
                if self.player_rule(p, PlayerRule::ProtectionFromEverything) {
                    self.log(Event::DamagePrevented {
                        source,
                        target,
                        amount,
                    });
                    return;
                }
                // CR 510.2: the turn's record of the players dealt combat
                // damage, whatever the source (decided 6 of plan E4h, S4);
                // and CR 903.10a: combat damage from a commander is tallied,
                // whether or not it costs life; prevented damage is neither.
                if combat {
                    self.state_mut().turn_mut().mark_combat_damaged(p);
                    self.state_mut()
                        .commanders_mut()
                        .record_damage(source, p, amount);
                }
                self.log(Event::Damage {
                    source,
                    target,
                    amount,
                    combat,
                });
                self.lose_life(p, amount);
            }
            Target::Object(id) => {
                // CR 702.16e: protection reads the source's characteristics
                // after the layers and its controller.
                if let Some((quality, controller)) = judged
                    && self.protected_from(id, quality, controller)
                {
                    self.log(Event::DamagePrevented {
                        source,
                        target,
                        amount,
                    });
                    return;
                }
                let creature = self.state().zone_of(id) == Some(ZoneId::Battlefield)
                    && self
                        .chars(id)
                        .is_some_and(|c| c.has_type(CardType::Creature));
                if !creature {
                    return;
                }
                self.state_mut().add_damage(id, amount);
                if deathtouch {
                    self.state_mut().mark_deathtouch(id);
                }
                self.log(Event::Damage {
                    source,
                    target,
                    amount,
                    combat,
                });
            }
        }
        if lifelink && let Some((_, controller)) = judged {
            self.gain_life(controller, amount);
        }
    }

    /// CR 119.3: `p` loses `amount` life (nothing for 0, or while their
    /// life total can't change, CR 119.8).
    pub(crate) fn lose_life(&mut self, p: PlayerId, amount: u32) {
        if amount == 0 || self.player_rule(p, PlayerRule::LifeCantChange) {
            return;
        }
        self.state_mut().player_mut(p).add_life(-i64::from(amount));
        self.log(Event::LifeLost { player: p, amount });
    }

    /// CR 119.3: `p` gains `amount` life (nothing for 0, for a player who
    /// left the game, or while their life total can't change, CR 119.7).
    pub(crate) fn gain_life(&mut self, p: PlayerId, amount: u32) {
        if amount == 0 || !self.in_game(p) || self.player_rule(p, PlayerRule::LifeCantChange) {
            return;
        }
        self.state_mut().player_mut(p).add_life(i64::from(amount));
        self.log(Event::LifeGained { player: p, amount });
    }

    /// CR 701.8a: a permanent is destroyed: it moves from the battlefield to
    /// its owner's graveyard. Nothing happens, and nothing is logged, to an
    /// object that is not on the battlefield, or that is indestructible
    /// (CR 702.12b).
    pub(crate) fn destroy(&mut self, id: ObjectId) {
        if self.state().zone_of(id) != Some(ZoneId::Battlefield)
            || self
                .chars(id)
                .is_some_and(|c| c.keywords().has(Keywords::INDESTRUCTIBLE))
        {
            return;
        }
        let Some(owner) = self.state().object(id).map(GameObject::owner) else {
            return;
        };
        self.log(Event::Destroyed { object: id });
        self.move_object(MoveRequest::new(id, ZoneId::Graveyard(owner)));
    }
}

#[cfg(test)]
mod tests {
    use crate::card::filter::{Rel, TargetKind, TargetSpec};
    use crate::counters::CounterKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{GameObject, PlayerRule, PlayerState, RuleEnd, Target, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, PLAINS, SWAMP, cast, choose, def_a, def_e4e, e4a, e4e, e4e_with,
        main_phase_in, pass_until_resolved, put, ready, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn game() -> Game {
        main_phase_in(e4a(), 2, vec![def_a("Test Beast Gift"); 20])
    }

    fn on_battlefield(g: &mut Game, name: &str, p: PlayerId) -> ObjectId {
        put(g, def_a(name), p, ZoneId::Battlefield)
    }

    /// One check of state-based actions now (CR 117.5).
    fn run_sba(g: &mut Game) {
        g.ask_again();
    }

    fn deathtouched(g: &Game, id: ObjectId) -> bool {
        g.state().object(id).is_some_and(GameObject::deathtouched)
    }

    #[test] // CR 702.12b, CR 701.8a
    fn indestructible_survives_destroy_and_lethal_damage() {
        let mut g = game();
        let guardian = on_battlefield(&mut g, "Test Guardian", P2);
        for land in [SWAMP, SWAMP, PLAINS, MOUNTAIN, MOUNTAIN, MOUNTAIN] {
            put(&mut g, land, P1, ZoneId::Battlefield);
        }
        put(&mut g, def_a("Test Murder"), P1, ZoneId::Hand(P1));
        put(&mut g, def_a("Test Blast"), P1, ZoneId::Hand(P1));
        let from = g.events().len();
        cast(&mut g, "Test Murder", &["Target Test Guardian (P2)"]);
        pass_until_resolved(&mut g);
        // Not destroyed, and no event says it was.
        assert_eq!(g.state().zone_of(guardian), Some(ZoneId::Battlefield));
        assert!(g.events()[from..].iter().all(|e| !matches!(
            e,
            Event::Destroyed { .. }
                | Event::ZoneChange {
                    from: ZoneId::Battlefield,
                    ..
                }
        )));
        // CR 704.5g: 5 damage is lethal to a 1/1, but it stays, damaged.
        cast(&mut g, "Test Blast", &["Target Test Guardian (P2)"]);
        pass_until_resolved(&mut g);
        assert_eq!(g.state().zone_of(guardian), Some(ZoneId::Battlefield));
        assert_eq!(g.state().object(guardian).map(GameObject::damage), Some(5));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5f, CR 702.12b: toughness 0 puts even an indestructible creature away
    fn indestructible_does_not_stop_zero_toughness() {
        let mut g = game();
        let guardian = on_battlefield(&mut g, "Test Guardian", P2);
        g.put_counters(guardian, CounterKind::MINUS_ONE, 1);
        run_sba(&mut g);
        assert_ne!(g.state().zone_of(guardian), Some(ZoneId::Battlefield));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Guardian"]);
    }

    #[test] // CR 702.2b, CR 704.5h
    fn deathtouch_damage_destroys() {
        let mut g = game();
        let assassin = on_battlefield(&mut g, "Test Assassin", P1);
        let wurm = on_battlefield(&mut g, "Test Wurm", P2);
        let guardian = on_battlefield(&mut g, "Test Guardian", P2);
        for target in [wurm, guardian] {
            g.deal_damage(assassin, None, Target::Object(target), 1, false);
            assert!(deathtouched(&g, target));
        }
        let from = g.events().len();
        run_sba(&mut g);
        // 1 damage on a 6/6 is not lethal, but the deathtouch is: destroyed.
        assert_ne!(g.state().zone_of(wurm), Some(ZoneId::Battlefield));
        assert!(
            g.events()[from..]
                .iter()
                .any(|e| matches!(e, Event::Destroyed { object } if *object == wurm))
        );
        // CR 702.12b: the indestructible one lives, and its mark is gone.
        assert_eq!(g.state().zone_of(guardian), Some(ZoneId::Battlefield));
        assert!(!deathtouched(&g, guardian));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Wurm"]);
    }

    #[test] // CR 702.2b: only damage that was dealt marks
    fn a_source_without_deathtouch_leaves_no_mark() {
        let mut g = game();
        let bear = on_battlefield(&mut g, "Test Bear", P1);
        let wurm = on_battlefield(&mut g, "Test Wurm", P2);
        g.deal_damage(bear, None, Target::Object(wurm), 2, false);
        assert!(!deathtouched(&g, wurm));
        // Nor does 0 damage, or damage to a player, from a deathtouch source.
        let assassin = on_battlefield(&mut g, "Test Assassin", P1);
        g.deal_damage(assassin, None, Target::Object(wurm), 0, false);
        g.deal_damage(assassin, None, Target::Player(P2), 1, false);
        assert!(!deathtouched(&g, wurm));
    }

    #[test] // CR 702.15b
    fn lifelink_gains_its_controller_life() {
        let mut g = game();
        let vampire = on_battlefield(&mut g, "Test Vampire", P1);
        let life = |g: &Game, p| {
            g.state()
                .player(p)
                .map_or(0, crate::state::PlayerState::life)
        };
        let (l1, l2) = (life(&g, P1), life(&g, P2));
        let from = g.events().len();
        g.deal_damage(vampire, None, Target::Player(P2), 2, false);
        assert_eq!((life(&g, P1), life(&g, P2)), (l1 + 2, l2 - 2));
        assert_eq!(
            g.events()[from..],
            [
                Event::Damage {
                    source: vampire,
                    target: Target::Player(P2),
                    amount: 2,
                    combat: false
                },
                Event::LifeLost {
                    player: P2,
                    amount: 2
                },
                Event::LifeGained {
                    player: P1,
                    amount: 2
                },
            ]
        );
    }

    #[test] // CR 702.15b: lifelink needs damage actually dealt
    fn lifelink_gains_nothing_when_no_damage_is_dealt() {
        let mut g = game();
        let vampire = on_battlefield(&mut g, "Test Vampire", P1);
        let life = g
            .state()
            .player(P1)
            .map_or(0, crate::state::PlayerState::life);
        let from = g.events().len();
        // A permanent that is gone takes nothing, nor does 0 damage.
        let gone = on_battlefield(&mut g, "Test Bear", P2);
        g.remove_object(gone);
        g.deal_damage(vampire, None, Target::Object(gone), 2, false);
        g.deal_damage(vampire, None, Target::Player(P2), 0, false);
        assert_eq!(g.events().len(), from);
        assert_eq!(
            g.state()
                .player(P1)
                .map_or(0, crate::state::PlayerState::life),
            life
        );
    }

    #[test] // CR 702.16e
    fn protection_prevents_damage() {
        let mut g = game();
        let paladin = on_battlefield(&mut g, "Test Paladin", P1);
        let ogre = on_battlefield(&mut g, "Test Ogre", P2);
        let bear = on_battlefield(&mut g, "Test Bear", P2);
        let from = g.events().len();
        g.deal_damage(ogre, None, Target::Object(paladin), 3, false);
        assert_eq!(
            g.events()[from..],
            [Event::DamagePrevented {
                source: ogre,
                target: Target::Object(paladin),
                amount: 3
            }]
        );
        assert_eq!(g.state().object(paladin).map(GameObject::damage), Some(0));
        g.deal_damage(bear, None, Target::Object(paladin), 1, true);
        assert_eq!(g.state().object(paladin).map(GameObject::damage), Some(1));
        assert_eq!(
            g.events().last(),
            Some(&Event::Damage {
                source: bear,
                target: Target::Object(paladin),
                amount: 1,
                combat: true
            })
        );
    }

    fn life(g: &Game, p: PlayerId) -> i64 {
        g.state().player(p).map_or(0, PlayerState::life)
    }

    /// P1's main phase with a Vampire of P2 and P1 under `rule`.
    fn ruled(rule: PlayerRule) -> (Game, ObjectId) {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        let vampire = put(&mut g, def_e4e("Test Vampire"), P2, ZoneId::Battlefield);
        g.state_mut()
            .player_mut(P1)
            .add_rule(rule, RuleEnd::EndOfTurn);
        (g, vampire)
    }

    #[test] // CR 119.7, CR 119.8, CR 120.3a
    fn life_cannot_change_but_damage_is_dealt() {
        let (mut g, vampire) = ruled(PlayerRule::LifeCantChange);
        let (l1, l2) = (life(&g, P1), life(&g, P2));
        let from = g.events().len();
        g.deal_damage(vampire, None, Target::Player(P1), 3, false);
        // CR 702.15b: the damage was dealt, so lifelink still gains.
        assert_eq!(
            g.events()[from..],
            [
                Event::Damage {
                    source: vampire,
                    target: Target::Player(P1),
                    amount: 3,
                    combat: false
                },
                Event::LifeGained {
                    player: P2,
                    amount: 3
                },
            ]
        );
        let from = g.events().len();
        g.lose_life(P1, 2);
        g.gain_life(P1, 2);
        assert_eq!(g.events().len(), from);
        assert_eq!((life(&g, P1), life(&g, P2)), (l1, l2 + 3));
    }

    #[test] // CR 702.16b, CR 702.16e, CR 702.16j
    fn protection_from_everything_prevents_damage_and_targeting() {
        let (mut g, vampire) = ruled(PlayerRule::ProtectionFromEverything);
        for kind in [TargetKind::Any, TargetKind::Player(Rel::Opponent)] {
            let spec = TargetSpec { kind, up_to: None };
            let targets = g.legal_targets(&spec, P2, None, BOLT);
            assert!(!targets.contains(&Target::Player(P1)), "{targets:?}");
        }
        let any = TargetSpec {
            kind: TargetKind::Any,
            up_to: None,
        };
        assert!(
            g.legal_targets(&any, P1, None, BOLT)
                .contains(&Target::Player(P2))
        );
        let (l1, l2) = (life(&g, P1), life(&g, P2));
        let from = g.events().len();
        g.deal_damage(vampire, None, Target::Player(P1), 3, true);
        assert_eq!(
            g.events()[from..],
            [Event::DamagePrevented {
                source: vampire,
                target: Target::Player(P1),
                amount: 3
            }]
        );
        assert_eq!((life(&g, P1), life(&g, P2)), (l1, l2));
    }

    #[test] // CR 608.2b, CR 702.16b
    fn a_bolt_aimed_before_the_shelter_does_not_resolve() {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        put(&mut g, def_e4e("Test Shelter"), P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P2, ZoneId::Battlefield);
        put(&mut g, BOLT, P2, ZoneId::Hand(P2));
        let before = life(&g, P1);
        choose(&mut g, "Pass");
        cast(&mut g, "Test Bolt", &["Target P1"]);
        choose(&mut g, "Pass");
        cast(&mut g, "Test Shelter", &[]);
        pass_until_resolved(&mut g);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::DidNotResolve { card, .. } if *card == BOLT))
        );
        assert_eq!(life(&g, P1), before);
    }

    /// A red creature with deathtouch and lifelink that pings by sacrificing
    /// itself.
    const VIPER: &str = r#"
- name: Test Viper
  cost: "{R}"
  types: Creature — Snake
  pt: [1, 1]
  abilities:
    - keyword: deathtouch
    - keyword: lifelink
    - activated:
        cost: [tap, { sacrifice: { one: this } }]
        targets: [{ what: { object: { types: [creature] } } }]
        effect: { deal_damage: { to: { target: 0 }, amount: 1 } }
"#;

    /// P1's ready Viper and P2's `other`, in P1's first main phase.
    fn viper_game(other: &str) -> (Game, ObjectId, ObjectId) {
        let pool = e4e_with(VIPER);
        let def = |name: &str| pool.by_name(name).unwrap_or_else(|| panic!("no {name:?}"));
        let (viper, other) = (def("Test Viper"), def(other));
        let mut g = main_phase_in(pool, 2, vec![MURDER; 20]);
        let viper = put(&mut g, viper, P1, ZoneId::Battlefield);
        let other = put(&mut g, other, P2, ZoneId::Battlefield);
        ready(&mut g, viper);
        g.ask_again();
        (g, viper, other)
    }

    #[test] // CR 608.2h, CR 702.2b, CR 702.15b
    fn damage_from_a_departed_source_uses_its_last_known_information() {
        let (mut g, viper, wurm) = viper_game("Test Wurm");
        let life = |g: &Game| g.state().player(P1).map(PlayerState::life);
        let before = life(&g).map(|l| l + 1);
        let label = g
            .option_labels()
            .into_iter()
            .find(|l| l.starts_with("Activate Test Viper"))
            .unwrap_or_else(|| panic!("{:?}", g.option_labels()));
        choose(&mut g, &label);
        choose(&mut g, "Target Test Wurm (P2)");
        pass_until_resolved(&mut g);
        assert_eq!(g.state().zone_of(viper), None);
        assert_eq!(g.state().zone_of(wurm), None);
        assert_eq!(life(&g), before);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 702.16e, CR 608.2h
    fn protection_judges_a_departed_source_by_its_last_known_information() {
        let (mut g, viper, paladin) = viper_game("Test Paladin");
        let lki = g.known_of(viper);
        g.destroy(viper);
        let from = g.events().len();
        g.deal_damage(viper, lki.as_ref(), Target::Object(paladin), 1, false);
        assert!(matches!(
            g.events()[from..],
            [Event::DamagePrevented { .. }]
        ));
        assert_eq!(g.state().object(paladin).map(GameObject::damage), Some(0));
        assert!(!deathtouched(&g, paladin));
    }
}
