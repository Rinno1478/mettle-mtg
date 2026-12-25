//! Ward (CR 702.21a): a triggered ability the keyword makes, as the old
//! engine makes it (L10, decided 14): "Whenever this permanent becomes the
//! target of a spell or ability an opponent controls, counter that spell
//! or ability unless that player pays [cost]." The card lowering makes the
//! ability (`card::lower`); `BecameTarget` is logged as a spell becomes
//! cast, an ability activated or a trigger put on the stack (CR 115.1,
//! `procs::cast`); "unless" is the effect `Eff::Unless` (CR 118.12a); and
//! countering an ability takes it off the stack (CR 701.6a,
//! `procs::effect::objects`).

#[cfg(test)]
mod tests {
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::decision::{DecisionKind, OptionalKind};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{GameObject, StackItemKind, Step, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, PLAINS, cast, choose, def_e4b, e4b, main_phase_in, put, ready, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    /// P1's first main phase in a 2-player E4b game of decks of Plains,
    /// with a Test Warden of P1's on the battlefield.
    fn game() -> (Game, ObjectId) {
        let mut g = main_phase_in(e4b(), 2, vec![PLAINS; 20]);
        let warden = put(&mut g, def_e4b("Test Warden"), P1, ZoneId::Battlefield);
        (g, warden)
    }

    /// The invariants hold, and asking the pending decision again changes
    /// nothing.
    fn checked(g: &Game) {
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
    }

    /// Option 0 until `stop` holds, checking every decision on the way;
    /// returns the tags of the decisions answered.
    fn pass_checked(g: &mut Game, stop: impl Fn(&Game) -> bool) -> Vec<&'static str> {
        let mut tags = Vec::new();
        while !stop(g) {
            let Some(d) = g.pending() else {
                break;
            };
            tags.push(d.kind.tag());
            checked(g);
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        checked(g);
        tags
    }

    /// The pending decision's player and tag.
    fn asked(g: &Game) -> Option<(PlayerId, &'static str)> {
        g.pending().map(|d| (d.player, d.kind.tag()))
    }

    /// The ward ability the keyword makes (L1): the Warden has one printed
    /// ability, the keyword, so it is the old engine's ability 1.
    fn ward() -> AbilityRef {
        AbilityRef {
            card: def_e4b("Test Warden"),
            face: 0,
            slot: AbilitySlot::Keyword(1),
        }
    }

    /// The stack, bottom first: each item's object, controller and kind.
    fn stack(g: &Game) -> Vec<(ObjectId, PlayerId, StackItemKind)> {
        g.state()
            .stack()
            .iter()
            .map(|i| (i.object(), i.controller(), i.kind()))
            .collect()
    }

    fn position(g: &Game, e: &Event) -> usize {
        g.events()
            .iter()
            .position(|x| x == e)
            .unwrap_or_else(|| panic!("no {e:?} in {:?}", g.events()))
    }

    fn triggered_events(g: &Game) -> usize {
        g.events()
            .iter()
            .filter(|e| matches!(e, Event::Triggered { .. }))
            .count()
    }

    /// The spell on top of the stack zone.
    fn top_spell(g: &Game) -> ObjectId {
        *g.state()
            .zone(ZoneId::Stack)
            .last()
            .unwrap_or_else(|| panic!("no spell"))
    }

    /// P1 passes, and P2, with three Mountains, casts a Test Bolt at the
    /// Warden: the ward ability triggers and goes on the stack above it.
    fn bolt_at_warden() -> (Game, ObjectId, ObjectId) {
        let (mut g, warden) = game();
        for _ in 0..3 {
            put(&mut g, MOUNTAIN, P2, ZoneId::Battlefield);
        }
        put(&mut g, BOLT, P2, ZoneId::Hand(P2));
        choose(&mut g, "Pass");
        assert_eq!(asked(&g), Some((P2, "Priority")));
        cast(&mut g, "Test Bolt", &["Target Test Warden (P1)"]);
        checked(&g);
        let bolt = top_spell(&g);
        // CR 702.21a: it triggers as the Bolt becomes cast; the trigger is
        // logged before the event that triggered it (L2).
        let cast = position(
            &g,
            &Event::SpellCast {
                player: P2,
                object: bolt,
                card: BOLT,
            },
        );
        let triggered = position(
            &g,
            &Event::Triggered {
                source: warden,
                ability: ward(),
                controller: P1,
            },
        );
        let became = position(
            &g,
            &Event::BecameTarget {
                target: warden,
                source: bolt,
                ability: None,
                controller: P2,
            },
        );
        assert!(
            cast < triggered && triggered + 1 == became,
            "{:?}",
            g.events()
        );
        // CR 603.3: P1's trigger goes on the stack before P2 receives
        // priority (CR 117.3c), above the Bolt.
        assert_eq!(
            stack(&g),
            [
                (bolt, P2, StackItemKind::Spell),
                (warden, P1, StackItemKind::Triggered { ability: ward() }),
            ]
        );
        assert_eq!(asked(&g), Some((P2, "Priority")));
        (g, warden, bolt)
    }

    #[test] // CR 702.21a, CR 118.12a, CR 608.2d, CR 701.6a, L10
    fn ward_counters_a_spell_unless_its_controller_pays() {
        for pays in [false, true] {
            let (mut g, warden, bolt) = bolt_at_warden();
            // Both pass: the ward ability resolves, and P2 can pay {2} with
            // the two untapped Mountains, so P2 is asked.
            pass_checked(&mut g, |g| asked(g) == Some((P2, "Optional")));
            let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            assert_eq!(d.cr.to_string(), "608.2d");
            assert_eq!(
                d.kind,
                DecisionKind::Optional {
                    source: warden,
                    kind: OptionalKind::PayUnless,
                }
            );
            assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
            if pays {
                choose(&mut g, "Pay");
                assert_eq!(asked(&g), Some((P2, "PayMana")));
                g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
                checked(&g);
                // The Bolt stays, and resolves: the Warden dies.
                assert_eq!(stack(&g), [(bolt, P2, StackItemKind::Spell)]);
                assert!(!g.events().contains(&Event::Countered { object: bolt }));
                pass_checked(&mut g, |g| g.state().stack().is_empty());
                assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Warden"]);
                assert_eq!(g.state().zone_of(warden), None);
            } else {
                choose(&mut g, "Don't pay");
                checked(&g);
                // Countered, the Bolt goes to P2's graveyard; the Warden
                // stays, undamaged.
                assert!(g.events().contains(&Event::Countered { object: bolt }));
                assert!(g.state().stack().is_empty());
                assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Bolt"]);
                assert_eq!(g.state().object(warden).map(GameObject::damage), Some(0));
            }
        }
    }

    #[test] // CR 702.21a, CR 118.12a, CR 701.6a, L10
    fn ward_counters_an_activated_ability() {
        let (mut g, warden) = game();
        let pinger = put(&mut g, def_e4b("Test Pinger"), P2, ZoneId::Battlefield);
        ready(&mut g, pinger);
        // P2's first turn (K5: a creature of P2's is sick before it).
        let main = |g: &Game| {
            g.state().turn().number() == 2
                && g.state().turn().step() == Step::PrecombatMain
                && asked(g) == Some((P2, "Priority"))
        };
        pass_checked(&mut g, main);
        let before = triggered_events(&g);
        choose(&mut g, "Activate Test Pinger ability 1");
        choose(&mut g, "Target Test Warden (P1)");
        checked(&g);
        let pinged = AbilityRef {
            card: def_e4b("Test Pinger"),
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        assert!(g.events().contains(&Event::BecameTarget {
            target: warden,
            source: pinger,
            ability: Some(pinged),
            controller: P2,
        }));
        assert_eq!(triggered_events(&g), before + 1);
        assert_eq!(
            stack(&g),
            [
                (pinger, P2, StackItemKind::Ability { ability: pinged }),
                (warden, P1, StackItemKind::Triggered { ability: ward() }),
            ]
        );
        // P2 has no mana to pay {2}: nothing is asked, and the ability
        // leaves the stack.
        let tags = pass_checked(&mut g, |g| g.state().stack().is_empty());
        assert!(tags.iter().all(|t| *t == "Priority"), "{tags:?}");
        assert!(g.events().contains(&Event::Countered { object: pinger }));
        assert_eq!(g.state().object(warden).map(GameObject::damage), Some(0));
        assert_eq!(g.state().zone_of(pinger), Some(ZoneId::Battlefield));
        assert!(g.state().object(pinger).is_some_and(GameObject::tapped));
    }

    #[test] // CR 702.21a: only a spell or ability an opponent controls
    fn ward_ignores_its_controllers_own_spells() {
        let (mut g, warden) = game();
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Bolt", &["Target Test Warden (P1)"]);
        checked(&g);
        let bolt = top_spell(&g);
        // It became a target, and nothing triggered.
        assert!(g.events().contains(&Event::BecameTarget {
            target: warden,
            source: bolt,
            ability: None,
            controller: P1,
        }));
        assert_eq!(triggered_events(&g), 0);
        assert_eq!(stack(&g), [(bolt, P1, StackItemKind::Spell)]);
        // The Bolt resolves: the Warden dies.
        pass_checked(&mut g, |g| g.state().stack().is_empty());
        assert_eq!(g.state().zone_of(warden), None);
        assert!(zone_names(&g, ZoneId::Graveyard(P1)).contains(&"Test Warden".to_owned()));
    }

    #[test] // CR 702.21a, CR 115.1: a player is no permanent (L5)
    fn ward_does_not_trigger_when_a_player_is_targeted() {
        let (mut g, _) = game();
        put(&mut g, MOUNTAIN, P2, ZoneId::Battlefield);
        put(&mut g, BOLT, P2, ZoneId::Hand(P2));
        choose(&mut g, "Pass");
        cast(&mut g, "Test Bolt", &["Target P1"]);
        checked(&g);
        let bolt = top_spell(&g);
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::BecameTarget { .. }))
        );
        assert_eq!(triggered_events(&g), 0);
        assert_eq!(stack(&g), [(bolt, P2, StackItemKind::Spell)]);
    }
}
