//! KD-5 to KD-7, the known differences of creatures and combat: each is
//! recognised as exactly its shape and nothing else, and an E4a game
//! reproduces it against the old engine (spec §5.9). Every input of those
//! games comes from a [`Plan`] played on the old engine alone ([`steered`]),
//! a concession added for KD-6, found by [`find_e4a_kd_scripts`]. Split from
//! `known.rs` (plan E4b, decided 20).

mod common;

use common::{
    Plan, creature, decision, divergence, e3_spec, obj, permanent, priority, script_of, steered,
    summary,
};
use mettle_parity::cards::card_sets_e4a;
use mettle_parity::known::explain;
use mettle_parity::run::{DeckKind, Divergence, DivergenceKind, GameSpec, Input, run_game};
use mettle_parity::snapshot::{DecisionDetail, DecisionSnapshot, PermanentSummary, PublicSummary};

/// `s` with its step named `step`.
fn at_step(mut s: PublicSummary, step: &str) -> PublicSummary {
    s.step = step.to_owned();
    s
}

/// P1's turn after its attack: lands and P2's Test Bear on the battlefield,
/// no creature attacking (P1's Test Raider died in the graveyard).
fn after_attack() -> PublicSummary {
    let mut s = summary(5, 0, [true, true, false]);
    s.battlefield = vec![
        permanent("Test Mountain", 0),
        permanent("Test Forest", 1),
        creature("Test Bear", 1, 2, 2),
    ];
    s.players[0].graveyard = vec!["Test Raider".into(), "Test Bolt".into()];
    s
}

/// KD-5's shape: P1's only attacker left in the declare attackers step,
/// every player passed, and the old engine went on to the end of combat
/// while mettle-core goes on to the declare blockers step.
fn attackers_removed() -> Divergence {
    let before = at_step(after_attack(), "DeclareAttackers");
    let mut d = divergence(
        DivergenceKind::Summary,
        at_step(after_attack(), "EndCombat"),
        at_step(after_attack(), "DeclareBlockers"),
    );
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(40, 1));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(41, 0));
    d.new_decision = Some(priority(41, 0));
    d.new_declared_attackers = true;
    d
}

#[test] // CR 508.8
fn kd5_does_not_cover_other_step_differences() {
    assert_eq!(explain(&attackers_removed()), Some("KD-5"));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = attackers_removed();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    let both = |d: &mut Divergence, f: &dyn Fn(&mut PublicSummary)| {
        if let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) {
            f(old);
            f(new);
        }
    };
    // Nothing was declared as an attacker in mettle-core: CR 508.8 then
    // skips the step, so mettle-core must not be in it (a regression, not KD-5).
    refused(&|d| d.new_declared_attackers = false);
    // An attacking permanent is still there (on either side).
    refused(&|d| both(d, &|s| s.battlefield[2].attacking = Some(1)));
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[2].attacking = Some(1);
        }
    });
    // Something besides the step differs.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[1].life = 17;
        }
    });
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[0].tapped = true;
        }
    });
    // The last decision was not a priority in the declare attackers step.
    refused(&|d| d.previous_summary = Some(at_step(after_attack(), "PrecombatMain")));
    refused(&|d| d.previous_summary = Some(at_step(after_attack(), "DeclareBlockers")));
    refused(&|d| d.previous_summary = None);
    refused(&|d| {
        d.previous = Some(decision(
            40,
            "DeclareAttacker",
            0,
            DecisionDetail::DeclareAttacker {
                creature: obj("Test Raider", "Battlefield", 1),
                targets: vec![None, Some(1)],
            },
        ));
    });
    refused(&|d| d.previous = None);
    // Other steps on either side.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.step = "CombatDamage".into();
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.step = "EndCombat".into();
        }
    });
    // The decisions differ too: not a state divergence.
    refused(&|d| d.kind = DivergenceKind::Decision);
}

/// The event text of a block, as both engines log it.
fn block_event(blocker: u32, attacker: u32) -> String {
    format!(
        "BlockerDeclared {{ blocker: ObjectId {{ index: {blocker}, generation: 0 }}, attacker: ObjectId {{ index: {attacker}, generation: 0 }} }}"
    )
}

/// Events a game logs before and while a player concedes.
fn conceding_events() -> Vec<String> {
    [
        "StepBegan { step: DeclareBlockers }",
        "PlayerLost { player: PlayerId(2), reason: Conceded }",
        "ZoneChange { card: DefId(59), owner: PlayerId(2), from: Battlefield, to: Exile, old: ObjectId { index: 9, generation: 0 }, new: ObjectId { index: 30, generation: 0 } }",
        "PlayerLeft { player: PlayerId(2) }",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// P1's Test Raider attacks P2 and its Test Ogre attacks P3; P2 has a Test
/// Bear, P3 had a Test Wall.
fn blocking_board(in_game: [bool; 3]) -> PublicSummary {
    let mut s = at_step(summary(6, 0, in_game), "DeclareBlockers");
    s.battlefield = vec![
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Raider", 0, 2, 1)
        },
        PermanentSummary {
            attacking: Some(2),
            tapped: true,
            ..creature("Test Ogre", 0, 3, 2)
        },
        creature("Test Bear", 1, 2, 2),
    ];
    if in_game[2] {
        s.battlefield.push(creature("Test Wall", 2, 0, 4));
    }
    s
}

/// P2 is asked whether its Test Bear blocks P1's Test Raider.
fn bear_blocks(id: u64) -> DecisionSnapshot {
    decision(
        id,
        "DeclareBlocker",
        1,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Bear", "Battlefield", 2),
            attackers: vec![None, Some(obj("Test Raider", "Battlefield", 0))],
        },
    )
}

/// KD-6 (i), first form: P2 concedes while asked about its Test Bear; the
/// old engine drops the whole declaration and gives P1 priority, mettle-core
/// asks P3 about its Test Wall.
fn deciding_defender_concedes() -> Divergence {
    let before = blocking_board([true; 3]);
    let mut after = blocking_board([true, false, true]);
    after.battlefield.remove(2);
    let mut d = divergence(DivergenceKind::Decision, after.clone(), after);
    d.last_input = Some(Input::Concede);
    d.previous = Some(bear_blocks(50));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(51, 0));
    d.new_decision = Some(decision(
        51,
        "DeclareBlocker",
        2,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Wall", "Battlefield", 2),
            attackers: vec![None, Some(obj("Test Ogre", "Battlefield", 1))],
        },
    ));
    d.old_events = conceding_events();
    d.new_events = conceding_events();
    // Just before the concession, mettle-core had P3 to ask next.
    d.new_next_defender = Some(2);
    d
}

/// KD-6 (i), second form: P2 blocked the Raider with its Bear and finished;
/// P3, the last defender, concedes while asked about its Wall. The old
/// engine asks P3 again (one decision more) and drops every block;
/// mettle-core declares P2's: the Bear blocks the Raider, and the block is
/// logged. Both give P1 priority.
fn last_defender_concedes() -> Divergence {
    let before = blocking_board([true; 3]);
    let old = blocking_board([true, true, false]);
    let mut new = old.clone();
    new.battlefield[2].blocking = Some(obj("Test Raider", "Battlefield", 0));
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.last_input = Some(Input::ConcedeSeat(2));
    d.previous = Some(decision(
        52,
        "DeclareBlocker",
        2,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Wall", "Battlefield", 3),
            attackers: vec![None, Some(obj("Test Ogre", "Battlefield", 1))],
        },
    ));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(54, 0));
    d.new_decision = Some(priority(53, 0));
    let events = conceding_events();
    d.old_events = events.clone();
    d.new_events = events;
    d.new_events.push(block_event(7, 3));
    d
}

/// KD-6 (i), second form with no block chosen before: P3 concedes while
/// asked about its Wall, and the old engine's priority is only one decision
/// later.
fn nothing_chosen_before() -> Divergence {
    let mut d = last_defender_concedes();
    if let Some(new) = &mut d.new_summary {
        new.battlefield[2].blocking = None;
    }
    d.new_events.pop();
    d
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_covers_a_deciding_defender_who_concedes() {
    assert_eq!(explain(&deciding_defender_concedes()), Some("KD-6"));
    assert_eq!(explain(&last_defender_concedes()), Some("KD-6"));
    assert_eq!(explain(&nothing_chosen_before()), Some("KD-6"));
    // The window of events: the old engine's first event has gone out of
    // the new one's, which ends with the block.
    let mut d = last_defender_concedes();
    d.old_events.insert(
        0,
        "Untapped { object: ObjectId { index: 1, generation: 0 } }".into(),
    );
    assert_eq!(explain(&d), Some("KD-6"), "{d:?}");
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_needs_the_decider_to_concede_at_a_block() {
    for fixture in [
        deciding_defender_concedes,
        last_defender_concedes,
        nothing_chosen_before,
    ] {
        let refused = |change: &dyn Fn(&mut Divergence)| {
            let mut d = fixture();
            change(&mut d);
            assert_eq!(explain(&d), None, "{d:?}");
        };
        // Another seat conceded, or nobody did.
        refused(&|d| {
            d.last_input = Some(Input::ConcedeSeat(
                if d.previous.as_ref().is_some_and(|p| p.player == 1) {
                    2
                } else {
                    1
                },
            ));
        });
        refused(&|d| d.last_input = Some(Input::Choose(0)));
        refused(&|d| d.last_input = None);
        // The concession was not given at a block.
        refused(&|d| d.previous = Some(priority(50, 1)));
        refused(&|d| d.previous = None);
        // Not the declare blockers step.
        refused(&|d| {
            if let Some(new) = &mut d.new_summary {
                new.step = "FirstStrikeDamage".into();
            }
        });
        refused(&|d| {
            if let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) {
                old.step = "DeclareAttackers".into();
                new.step = "DeclareAttackers".into();
            }
        });
        // The states differ in more than blocks.
        refused(&|d| {
            if let Some(new) = &mut d.new_summary {
                new.players[0].life = 18;
            }
        });
        refused(&|d| {
            if let Some(old) = &mut d.old_summary {
                old.battlefield[0].tapped = false;
            }
        });
        // The old engine does not give priority.
        refused(&|d| d.old_decision = Some(bear_blocks(51)));
    }
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_first_form_is_another_defender_asked() {
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = deciding_defender_concedes();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // mettle-core asks the one who left, or gives priority.
    refused(&|d| d.new_decision = Some(bear_blocks(51)));
    refused(&|d| d.new_decision = Some(priority(51, 0)));
    refused(&|d| d.new_decision = None);
    // Before the concession, mettle-core had nobody after the one who left
    // to ask, or another player than the one it asks (decided 20).
    refused(&|d| d.new_next_defender = None);
    refused(&|d| d.new_next_defender = Some(1));
    refused(&|d| d.new_next_defender = Some(0));
    // A block shows on one side.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[2].blocking = Some(obj("Test Ogre", "Battlefield", 1));
        }
    });
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_second_form_is_only_the_blocks_the_old_engine_dropped() {
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = last_defender_concedes();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // mettle-core logged no block, or something else as well.
    refused(&|d| {
        d.new_events.pop();
    });
    refused(&|d| {
        d.new_events
            .push("Tapped { object: ObjectId { index: 7, generation: 0 } }".into());
    });
    refused(&|d| {
        d.new_events.insert(
            2,
            "Destroyed { object: ObjectId { index: 4, generation: 0 } }".into(),
        );
        d.new_events.remove(0);
    });
    // The old engine logged a block too.
    refused(&|d| d.old_events.push(block_event(7, 3)));
    // More blocks shown than logged, or fewer.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[1].blocking = Some(obj("Test Raider", "Battlefield", 0));
        }
    });
    refused(&|d| d.new_events.push(block_event(1, 3)));
    // The old engine shows a block, or neither does.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[2].blocking = Some(obj("Test Raider", "Battlefield", 0));
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[2].blocking = None;
        }
    });
    // The priorities differ in more than the old engine's one decision
    // more: the same number, two more, another player's, other options.
    refused(&|d| d.old_decision = Some(priority(53, 0)));
    refused(&|d| d.old_decision = Some(priority(55, 0)));
    refused(&|d| d.old_decision = Some(priority(54, 1)));
    refused(&|d| {
        if let Some(o) = &mut d.old_decision {
            o.labels.push("Pass".into());
        }
    });
    // Only the states differ: not this divergence.
    refused(&|d| d.kind = DivergenceKind::Summary);
    // Before the concession, mettle-core still had a defender to ask after
    // the one who left (decided 20).
    refused(&|d| d.new_next_defender = Some(1));
    refused(&|d| d.new_next_defender = Some(0));
    // With no block chosen before, only the decision number may differ.
    let refused_bare = |change: &dyn Fn(&mut Divergence)| {
        let mut d = nothing_chosen_before();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    refused_bare(&|d| d.old_decision = Some(priority(53, 0)));
    refused_bare(&|d| d.new_next_defender = Some(1));
    refused_bare(&|d| d.old_events.push(block_event(7, 3)));
    refused_bare(&|d| {
        d.new_events
            .push("Tapped { object: ObjectId { index: 7, generation: 0 } }".into());
    });
}

/// KD-6 (ii): P2 chose to block P1's Raider with its Bear and is asked about
/// its Test Ogre; P1 concedes. The old engine still declares the Bear's
/// block of the Raider, which is gone, and logs it; mettle-core does not.
fn attacker_left_before_its_blocks() -> Divergence {
    let mut before = blocking_board([true; 3]);
    before.battlefield.push(creature("Test Ogre", 1, 3, 2));
    let mut new = at_step(summary(6, 0, [false, true, true]), "DeclareBlockers");
    new.battlefield = vec![
        creature("Test Bear", 1, 2, 2),
        creature("Test Wall", 2, 0, 4),
        creature("Test Ogre", 1, 3, 2),
    ];
    let mut old = new.clone();
    old.battlefield[0].blocking = Some(obj("?", "gone", 0));
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::ConcedeSeat(0));
    d.previous = Some(decision(
        54,
        "DeclareBlocker",
        1,
        DecisionDetail::DeclareBlocker {
            creature: obj("Test Ogre", "Battlefield", 4),
            attackers: vec![None, Some(obj("Test Raider", "Battlefield", 0))],
        },
    ));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(55, 1));
    d.new_decision = Some(priority(55, 1));
    let events = conceding_events();
    d.new_events = events.clone();
    d.old_events = events;
    d.old_events.push(block_event(8, 3));
    d
}

#[test] // CR 800.4a, 509.1a, 802.4
fn kd6_covers_blocks_of_an_attacker_that_left() {
    assert_eq!(explain(&attacker_left_before_its_blocks()), Some("KD-6"));
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = attacker_left_before_its_blocks();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // The block names an object still on the battlefield.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[0].blocking = Some(obj("Test Wall", "Battlefield", 1));
        }
    });
    // Declared before its attacker left: both engines logged the block,
    // and only the old engine shows it.
    let mut declared_before = attacker_left_before_its_blocks();
    declared_before.new_events.push(block_event(8, 3));
    assert_eq!(explain(&declared_before), Some("KD-6"));
    // The old engine logged two blocks more for one shown, or mettle-core
    // one more than the old engine.
    refused(&|d| d.old_events.push(block_event(9, 4)));
    refused(&|d| {
        d.old_events.pop();
        d.new_events.push(block_event(8, 3));
    });
    // Something besides blocks differs, in the state or the events.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.battlefield[2].damage = 1;
        }
    });
    refused(&|d| {
        d.old_events.insert(
            1,
            "Tapped { object: ObjectId { index: 2, generation: 0 } }".into(),
        );
    });
    // Not the declare blockers step.
    refused(&|d| {
        if let (Some(old), Some(new)) = (&mut d.old_summary, &mut d.new_summary) {
            old.step = "CombatDamage".into();
            new.step = "CombatDamage".into();
        }
    });
    // No concession by another seat at a block.
    refused(&|d| d.last_input = Some(Input::Choose(1)));
    refused(&|d| d.last_input = Some(Input::Concede));
    refused(&|d| d.previous = Some(priority(54, 1)));
    // The decisions differ.
    refused(&|d| d.kind = DivergenceKind::Decision);
}

/// P1's Test Bear was blocked by P2's Test Knight and is gone; P1's priority
/// in the declare blockers step.
fn knight_left_blocking() -> PublicSummary {
    let mut s = at_step(summary(7, 0, [true, true, false]), "DeclareBlockers");
    s.battlefield = vec![
        permanent("Test Mountain", 0),
        creature("Test Knight", 1, 2, 2),
    ];
    s.players[0].graveyard = vec!["Test Bear".into(), "Test Bolt".into()];
    s
}

/// KD-7's shape: every player passed in the declare blockers step. The old
/// engine went on to the combat damage step, mettle-core to the first
/// strike damage step, where nothing was dealt; mettle-core's Knight is a
/// blocking creature with first strike that blocks no creature (the
/// diagnostic is 1).
fn first_strike_step_kept() -> Divergence {
    let mut d = divergence(
        DivergenceKind::Summary,
        at_step(knight_left_blocking(), "CombatDamage"),
        at_step(knight_left_blocking(), "FirstStrikeDamage"),
    );
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(60, 1));
    d.previous_summary = Some(knight_left_blocking());
    d.old_decision = Some(priority(61, 0));
    d.new_decision = Some(priority(61, 0));
    d.new_unpaired_first_strikers = 1;
    d
}

/// KD-7 where the old engine's combat damage step dealt damage, as it can:
/// P2's Test Sentry blocked P1's Test Raider, dealing 2 and taking 2, P1's
/// unblocked Test Ogre dealt 3 to P2, and P2's Test Wall blocked P1's Test
/// Wurm, dealing 1 and taking 6. The Raider died, so the old engine dropped
/// its block: the Sentry blocks nothing, and the permanents after the
/// Raider, the Wurm the Wall blocks among them, are one place lower.
fn regular_damage_dealt() -> Divergence {
    let mut before = knight_left_blocking();
    before.battlefield.extend([
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Raider", 0, 2, 1)
        },
        PermanentSummary {
            blocking: Some(obj("Test Raider", "Battlefield", 2)),
            ..creature("Test Sentry", 1, 2, 3)
        },
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Ogre", 0, 3, 2)
        },
        PermanentSummary {
            attacking: Some(1),
            tapped: true,
            ..creature("Test Wurm", 0, 6, 6)
        },
        PermanentSummary {
            blocking: Some(obj("Test Wurm", "Battlefield", 5)),
            ..creature("Test Wall", 1, 1, 8)
        },
    ]);
    let mut old = at_step(before.clone(), "CombatDamage");
    old.players[1].life -= 3;
    old.battlefield[3].damage = 2;
    old.battlefield[3].blocking = None;
    old.battlefield[5].damage = 1;
    old.battlefield[6].damage = 6;
    old.battlefield[6].blocking = Some(obj("Test Wurm", "Battlefield", 4));
    old.battlefield.remove(2);
    old.players[0].graveyard.push("Test Raider".into());
    let mut d = first_strike_step_kept();
    d.old_summary = Some(old);
    d.new_summary = Some(at_step(before.clone(), "FirstStrikeDamage"));
    d.previous_summary = Some(before);
    d
}

/// KD-7 where P2 had made mana in the declare blockers step: it empties as
/// the step ends (CR 500.5).
fn mana_emptied() -> Divergence {
    let mut d = first_strike_step_kept();
    if let Some(before) = &mut d.previous_summary {
        before.players[1].mana_pool = [0, 0, 0, 0, 1, 0];
    }
    d
}

#[test] // CR 509.1g, 510.4, 510.1d, 500.5
fn kd7_is_only_a_first_strike_step_where_nothing_was_dealt() {
    assert_eq!(explain(&first_strike_step_kept()), Some("KD-7"));
    assert_eq!(explain(&regular_damage_dealt()), Some("KD-7"));
    assert_eq!(explain(&mana_emptied()), Some("KD-7"));
    for fixture in [first_strike_step_kept, regular_damage_dealt, mana_emptied] {
        // No blocking creature of mettle-core's strikes first and blocks no
        // creature: its first strike step has no reason (CR 510.4).
        let mut spurious = fixture();
        spurious.new_unpaired_first_strikers = 0;
        assert_eq!(explain(&spurious), None, "{spurious:?}");
        // The old engine is on another turn, or another player's.
        let mut later = fixture();
        if let Some(old) = &mut later.old_summary {
            old.turn += 1;
        }
        assert_eq!(explain(&later), None, "{later:?}");
        let mut other = fixture();
        if let Some(old) = &mut other.old_summary {
            old.active = 1;
        }
        assert_eq!(explain(&other), None, "{other:?}");
    }
    // The mana stayed: not the end of the step.
    let mut kept = mana_emptied();
    if let Some(new) = &mut kept.new_summary {
        new.players[1].mana_pool = [0, 0, 0, 0, 1, 0];
    }
    assert_eq!(explain(&kept), None, "{kept:?}");
    let refused = |change: &dyn Fn(&mut Divergence)| {
        let mut d = first_strike_step_kept();
        change(&mut d);
        assert_eq!(explain(&d), None, "{d:?}");
    };
    // mettle-core's state differs from the one before in more than the
    // step: damage dealt in its first strike step, to a player or a
    // creature, or anything else.
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[0].life = 18;
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[1].damage = 2;
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.battlefield[0].tapped = true;
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.players[1].hand.push("Test Bolt".into());
        }
    });
    // The last decision was in another step, or not a priority.
    refused(&|d| d.previous_summary = Some(at_step(knight_left_blocking(), "DeclareAttackers")));
    refused(&|d| d.previous_summary = Some(at_step(knight_left_blocking(), "FirstStrikeDamage")));
    refused(&|d| d.previous = Some(bear_blocks(60)));
    refused(&|d| d.previous = None);
    // Other steps.
    refused(&|d| {
        if let Some(old) = &mut d.old_summary {
            old.step = "EndCombat".into();
        }
    });
    refused(&|d| {
        if let Some(new) = &mut d.new_summary {
            new.step = "CombatDamage".into();
        }
    });
    // The decisions differ.
    refused(&|d| d.kind = DivergenceKind::Decision);
}

/// A 2- or 3-player game of E4a decks (40 cards, 400 lands per mille, 40
/// turns) whose inputs come from a script, a [`steered`] game's.
fn e4a_spec(seed: u64, players: usize) -> GameSpec {
    GameSpec {
        players,
        deck: DeckKind::E4a { land_permille: 400 },
        ..e3_spec(seed)
    }
}

/// KD-5's plan: Test Raider is cast and attacks, and Test Bolt is cast at it
/// while it attacks in the declare attackers step.
fn raider_plan() -> Plan<'static> {
    Plan {
        casts: &["Test Raider"],
        attacks: |_, name| name == "Test Raider",
        blocks: |_, _, _| false,
        bolt_when: |s| {
            s.step == "DeclareAttackers"
                && s.battlefield
                    .iter()
                    .any(|p| p.name == "Test Raider" && p.attacking.is_some())
        },
        bolt_at: "Test Raider",
    }
}

/// KD-7's plan: Test Bear attacks, Test Knight blocks it, and Test Bolt is
/// cast at the Bear in the declare blockers step.
fn knight_plan() -> Plan<'static> {
    Plan {
        casts: &["Test Knight", "Test Bear"],
        attacks: |_, name| name == "Test Bear",
        blocks: |_, blocker, attacker| blocker == "Test Knight" && attacker == "Test Bear",
        bolt_when: |s| {
            s.step == "DeclareBlockers"
                && s.battlefield.iter().any(|p| {
                    p.name == "Test Knight"
                        && p.blocking.as_ref().is_some_and(|a| a.name == "Test Bear")
                })
        },
        bolt_at: "Test Bear",
    }
}

/// The creatures among the E4a cards.
const E4A_CREATURES: [&str; 25] = [
    "Test Bear",
    "Test Ogre",
    "Test Bird",
    "Test Archer",
    "Test Knight",
    "Test Duelist",
    "Test Assassin",
    "Test Vampire",
    "Test Rhino",
    "Test Sentry",
    "Test Raider",
    "Test Brute",
    "Test Wurm",
    "Test Drake",
    "Test Golem",
    "Test Elf",
    "Test Champion",
    "Test Wall",
    "Test Hexproof Bear",
    "Test Shroud Bear",
    "Test Flash Bear",
    "Test Guardian",
    "Test Prism Bird",
    "Test Pinger",
    "Test Paladin",
];

/// Whether every player in the game but the active one controls an
/// untapped creature.
fn every_defender_can_block(s: &PublicSummary) -> bool {
    (0..s.players.len())
        .filter_map(|p| u8::try_from(p).ok())
        .filter(|p| *p != s.active && s.players[usize::from(*p)].in_game)
        .all(|p| {
            s.battlefield
                .iter()
                .any(|c| c.controller == p && c.power.is_some() && !c.tapped)
        })
}

/// KD-6's plan: every creature is cast; P1's attack, and the defenders block
/// only while each of them can.
fn melee_plan() -> Plan<'static> {
    Plan {
        casts: &E4A_CREATURES,
        attacks: |seat, _| seat == 0,
        blocks: |s, _, _| every_defender_can_block(s),
        bolt_when: |_| false,
        bolt_at: "",
    }
}

/// One line about a divergence for the search tools.
fn line(d: &Divergence) -> String {
    let step = |s: &Option<PublicSummary>| s.as_ref().map_or("-".to_owned(), |s| s.step.clone());
    let asked = |x: &Option<DecisionSnapshot>| {
        x.as_ref().map_or("-".to_owned(), |x| {
            format!("{} of P{}", x.tag, x.player + 1)
        })
    };
    let blocks = |s: &Option<PublicSummary>| {
        s.as_ref().map_or(0, |s| {
            s.battlefield
                .iter()
                .filter(|p| p.blocking.is_some())
                .count()
        })
    };
    format!(
        "{:?} {:?} decision {} turn {}: old {} {} new {} {}, previous {} in {}, last {:?}, blocks old {} new {}",
        d.kind,
        d.explained,
        d.decision,
        d.turn,
        step(&d.old_summary),
        asked(&d.old_decision),
        step(&d.new_summary),
        asked(&d.new_decision),
        asked(&d.previous),
        step(&d.previous_summary),
        d.last_input,
        blocks(&d.old_summary),
        blocks(&d.new_summary),
    )
}

/// Finds the seeds and script lengths of the E4a reproductions: steered
/// 2-player games where Test Bolt is cast, for KD-5 ([`raider_plan`], seeds
/// below 400) and KD-7 ([`knight_plan`], seeds below 3,200: a Knight blocks
/// a Bear in about one game in a hundred, and Bolt is rarely there too);
/// 3-player games ([`melee_plan`], seeds below 400, those where two
/// defenders are asked in one declaration) where, at each block asked, the
/// decider concedes, or the active player, or the other seat. Prints each
/// divergence with what explains it, and a tally. Run in release (about
/// three minutes): `cargo test --release -p mettle-parity --test
/// known_combat -- --ignored --nocapture find_e4a_kd_scripts`.
#[test]
#[ignore = "a search tool; its finds are pinned below"]
fn find_e4a_kd_scripts() {
    const SEEDS: u64 = 400;
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let mut tally: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for seed in 0..SEEDS * 8 {
        for (what, plan) in [("raider", raider_plan()), ("knight", knight_plan())] {
            if what == "raider" && seed >= SEEDS {
                continue;
            }
            let spec = e4a_spec(seed, 2);
            let trace = steered(&cards, &spec, &plan);
            let bolted = trace.iter().any(|(d, _, _)| {
                matches!(&d.detail, DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt")
            });
            if !bolted {
                continue;
            }
            let r = run_game(&cards, &spec, &script_of(&trace));
            let outcome = r.divergence.as_ref().map_or("none".to_owned(), |x| {
                format!("{:?} {:?}", x.kind, x.explained)
            });
            *tally.entry(format!("{what}: {outcome}")).or_default() += 1;
            if let Some(x) = &r.divergence {
                println!("{what} seed {seed}: {}", line(x));
            }
        }
        if seed >= SEEDS {
            continue;
        }
        let spec = e4a_spec(seed, 3);
        let trace = steered(&cards, &spec, &melee_plan());
        let script = script_of(&trace);
        let two_defenders = trace.windows(2).any(|w| {
            matches!(w[0].0.detail, DecisionDetail::DeclareBlocker { .. })
                && matches!(w[1].0.detail, DecisionDetail::DeclareBlocker { .. })
                && w[0].0.player != w[1].0.player
        });
        if !two_defenders {
            continue;
        }
        for (k, (d, s, _)) in trace.iter().enumerate() {
            if !matches!(d.detail, DecisionDetail::DeclareBlocker { .. }) {
                continue;
            }
            let seats = (0..3u8).filter(|p| s.players[usize::from(*p)].in_game);
            for seat in seats {
                let who = if seat == d.player {
                    "decider"
                } else if seat == s.active {
                    "active"
                } else {
                    "other"
                };
                let mut conceding = script[..k].to_vec();
                conceding.push(if seat == d.player {
                    Input::Concede
                } else {
                    Input::ConcedeSeat(seat)
                });
                let r = run_game(&cards, &spec, &conceding);
                let outcome = r.divergence.as_ref().map_or("none".to_owned(), |x| {
                    let asked = x.new_decision.as_ref().map_or("-", |n| n.tag.as_str());
                    format!("{:?} {:?}, {asked} asked", x.kind, x.explained)
                });
                *tally.entry(format!("block, {who}: {outcome}")).or_default() += 1;
                if let Some(x) = &r.divergence {
                    println!("block, {who} seed {seed} len {k} seat {seat}: {}", line(x));
                }
            }
        }
    }
    for (outcome, n) in &tally {
        println!("{outcome}: {n}");
    }
}

/// The option a [`steered`] game chose at its decision `k`.
fn chosen(trace: &[(DecisionSnapshot, PublicSummary, Input)], k: usize) -> Option<usize> {
    match trace.get(k)?.2 {
        Input::Choose(o) => usize::try_from(o).ok(),
        Input::Concede | Input::ConcedeSeat(_) => None,
    }
}

/// Whether a graveyard of `s` holds a card named `name`.
fn in_a_graveyard(s: &PublicSummary, name: &str) -> bool {
    s.players
        .iter()
        .any(|p| p.graveyard.iter().any(|c| c == name))
}

#[test] // CR 508.8, spec §5.9: a test that reproduces it
fn kd5_covers_attackers_removed_before_blocks() {
    // Seed 86, two players steered by `raider_plan`: P1's Test Raider
    // attacks, and Test Bolt is cast at it in the declare attackers step.
    // Every player passes; the old engine goes on to the end of combat,
    // mettle-core to the declare blockers step (CR 508.8).
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let spec = e4a_spec(86, 2);
    let trace = steered(&cards, &spec, &raider_plan());
    let r = run_game(&cards, &spec, &script_of(&trace));
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-5"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-5")),
        "{d:?}"
    );
    let at = usize::try_from(d.decision).unwrap_or(usize::MAX);
    let step = |s: &Option<PublicSummary>| s.as_ref().map(|s| s.step.clone());
    assert_eq!(step(&d.old_summary).as_deref(), Some("EndCombat"));
    assert_eq!(step(&d.new_summary).as_deref(), Some("DeclareBlockers"));
    assert_eq!(d.new_unpaired_first_strikers, 0);
    // This combat: the Raider was declared as an attacker, then Test Bolt
    // was cast at it.
    let combat = trace[..at]
        .iter()
        .rposition(|(_, s, _)| s.step != "DeclareAttackers")
        .map_or(0, |k| k + 1);
    let attacked = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::DeclareAttacker { creature, targets }
            if creature.name == "Test Raider"
                && chosen(&trace, k).is_some_and(|o| targets.get(o).is_some_and(Option::is_some)))
    });
    let bolted = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt")
            && chosen(&trace, k).is_some_and(|o| {
                trace[k].0.labels[o].starts_with("Target Test Raider")
            })
    });
    assert!(attacked && bolted, "{:?}", &trace[combat..at]);
    // At the last priority of the step, the Raider is in a graveyard.
    let before = d.previous_summary.unwrap_or_else(|| panic!("the state"));
    assert_eq!(before.step, "DeclareAttackers");
    assert!(in_a_graveyard(&before, "Test Raider"), "{before:?}");
    assert!(!before.battlefield.iter().any(|p| p.name == "Test Raider"));
}

#[test] // CR 509.1g, 510.4, spec §5.9: a test that reproduces it
fn kd7_covers_a_first_strike_blocker_whose_attacker_left() {
    // Seed 2163, two players steered by `knight_plan`: a Test Bear attacks,
    // a Test Knight blocks it, and Test Bolt kills the Bear in the declare
    // blockers step. The Knight is still a blocking creature with first
    // strike (CR 509.1g), so mettle-core goes on to the first strike damage
    // step (CR 510.4); the old engine to the combat damage step.
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let spec = e4a_spec(2163, 2);
    let trace = steered(&cards, &spec, &knight_plan());
    let r = run_game(&cards, &spec, &script_of(&trace));
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must reach KD-7"));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-7")),
        "{d:?}"
    );
    let at = usize::try_from(d.decision).unwrap_or(usize::MAX);
    let step = |s: &Option<PublicSummary>| s.as_ref().map(|s| s.step.clone());
    assert_eq!(step(&d.old_summary).as_deref(), Some("CombatDamage"));
    assert_eq!(step(&d.new_summary).as_deref(), Some("FirstStrikeDamage"));
    // mettle-core's Knight is a blocking creature with first strike that
    // blocks no creature (CR 509.1g, 510.1d).
    assert!(d.new_unpaired_first_strikers >= 1, "{d:?}");
    // This combat: the Knight blocked the Bear, then Test Bolt was cast at
    // the Bear.
    let combat = trace[..at]
        .iter()
        .rposition(|(_, s, _)| s.step != "DeclareBlockers")
        .map_or(0, |k| k + 1);
    let blocked = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::DeclareBlocker { creature, attackers }
        if creature.name == "Test Knight"
            && chosen(&trace, k).is_some_and(|o| {
                attackers.get(o).is_some_and(|a| a.as_ref().is_some_and(|a| a.name == "Test Bear"))
            }))
    });
    let bolted = (combat..at).any(|k| {
        matches!(&trace[k].0.detail, DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt")
            && chosen(&trace, k)
                .is_some_and(|o| trace[k].0.labels[o].starts_with("Target Test Bear"))
    });
    assert!(blocked && bolted, "{:?}", &trace[combat..at]);
    // At the last priority of the step, the Bear is in a graveyard and the
    // Knight on the battlefield, blocking nothing.
    let before = d.previous_summary.unwrap_or_else(|| panic!("the state"));
    assert_eq!(before.step, "DeclareBlockers");
    assert!(in_a_graveyard(&before, "Test Bear"), "{before:?}");
    assert!(
        before
            .battlefield
            .iter()
            .any(|p| p.name == "Test Knight" && p.blocking.is_none())
    );
}

#[test] // CR 509.1g, 510.4, 500.5, spec §5.9: a test that reproduces it
fn kd7_covers_a_first_strike_step_after_mana_was_made() {
    // Seed 80's steered 3-player game: P3 concedes at decision 873, and the
    // AI plays on. P2's Test Duelist (double strike) blocks P1's attacker,
    // which Test Tuck puts into its owner's library in the declare blockers
    // step, and P2 taps a Test Forest for mana there. mettle-core goes on to
    // the first strike damage step, the old engine to the combat damage
    // step, both with P2's mana gone (CR 500.5).
    let (_, d) = melee_conceding(80, 873, Input::ConcedeSeat(2));
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Summary, Some("KD-7")),
        "{d:?}"
    );
    let step = |s: &Option<PublicSummary>| s.as_ref().map(|s| s.step.clone());
    assert_eq!(step(&d.old_summary).as_deref(), Some("CombatDamage"));
    assert_eq!(step(&d.new_summary).as_deref(), Some("FirstStrikeDamage"));
    // The Duelist: a blocking creature with double strike that blocks no
    // creature (CR 509.1g, 510.1d).
    assert!(d.new_unpaired_first_strikers >= 1, "{d:?}");
    let before = d.previous_summary.unwrap_or_else(|| panic!("the state"));
    assert_eq!(before.step, "DeclareBlockers");
    assert!(
        before.players.iter().any(|p| p.mana_pool != [0; 6]),
        "{before:?}"
    );
    assert!(before.battlefield.iter().any(|p| p.name == "Test Duelist"));
}

/// Seed `seed`'s steered 3-player game ([`melee_plan`]): P1 attacks P2 and
/// P3, who block while both can. Its first `len` inputs, then `input`, on
/// both engines (the AI plays on after them); and the old engine's decision
/// there.
fn melee_conceding(seed: u64, len: usize, input: Input) -> (DecisionSnapshot, Divergence) {
    let cards = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
    let spec = e4a_spec(seed, 3);
    let trace = steered(&cards, &spec, &melee_plan());
    let mut script = script_of(&trace[..len]);
    script.push(input);
    let r = run_game(&cards, &spec, &script);
    let d = r
        .divergence
        .unwrap_or_else(|| panic!("this game must diverge"));
    (trace[len].0.clone(), d)
}

/// How many permanents of `s` block.
fn blocking(s: &Option<PublicSummary>) -> usize {
    s.as_ref().map_or(0, |s| {
        s.battlefield
            .iter()
            .filter(|p| p.blocking.is_some())
            .count()
    })
}

#[test] // CR 800.4a, 509.1a, 802.4, spec §5.9: a test that reproduces it
fn kd6_covers_a_deciding_defender_who_concedes_in_a_game() {
    // First form: P2 is asked about a block (the old engine's decision 659)
    // and concedes. The old engine ends the declaration and gives P1
    // priority; mettle-core asks P3, the next defender (CR 802.4).
    let (asked, d) = melee_conceding(19, 659, Input::Concede);
    assert!(
        matches!(asked.detail, DecisionDetail::DeclareBlocker { .. }) && asked.player == 1,
        "{asked:?}"
    );
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-6")),
        "{d:?}"
    );
    let tag = |x: &Option<DecisionSnapshot>| x.as_ref().map(|x| (x.tag.clone(), x.player));
    assert_eq!(tag(&d.old_decision), Some(("Priority".to_owned(), 0)));
    assert_eq!(tag(&d.new_decision), Some(("DeclareBlocker".to_owned(), 2)));
    assert_eq!(d.old_summary, d.new_summary);
    // Just before P2 conceded, mettle-core named P3 the next to ask
    // (`Game::defenders_after`, decided 20).
    assert_eq!(d.new_next_defender, Some(2));

    // Second form: P2 chose its blocks and P3, the last defender, is asked
    // (decision 662) and concedes. The old engine gives P1 priority one
    // decision later, with no block; mettle-core declares P2's blocks and
    // logs them (CR 509.1a).
    let (asked, d) = melee_conceding(19, 662, Input::Concede);
    assert!(
        matches!(asked.detail, DecisionDetail::DeclareBlocker { .. }) && asked.player == 2,
        "{asked:?}"
    );
    assert_eq!(
        (d.kind, d.explained),
        (DivergenceKind::Decision, Some("KD-6")),
        "{d:?}"
    );
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert_eq!((o.tag.as_str(), o.player, o.id), ("Priority", 0, n.id + 1));
    // P3 was the last defender: nobody after them to ask.
    assert_eq!(d.new_next_defender, None);
    assert_eq!(blocking(&d.old_summary), 0);
    let shown = blocking(&d.new_summary);
    assert!(shown > 0, "{d:?}");
    let logged = d
        .new_events
        .iter()
        .rev()
        .take_while(|e| e.starts_with("BlockerDeclared"))
        .count();
    assert_eq!(logged, shown, "{:?}", d.new_events);
}

#[test] // CR 800.4a, 509.1a, 802.4, spec §5.9: a test that reproduces it
fn kd6_covers_blocks_of_an_attacker_that_left_in_a_game() {
    // P2 chose to block one of P1's attackers and is asked about another
    // creature (decision 660), or P2 has finished and P3 is asked (decisions
    // 571 and 662); P1 concedes, and its attackers leave (CR 800.4a). The
    // old engine still declares P2's block of an attacker that left, and
    // keeps it in its state; mettle-core does not keep it (CR 506.4). At
    // 660 and 571 the old engine also logs the block and mettle-core does
    // not; at 662, where P2 finished before P1 left, both log it.
    for (len, defender, logged_by_both) in [(660, 1, false), (571, 2, false), (662, 2, true)] {
        let (asked, d) = melee_conceding(19, len, Input::ConcedeSeat(0));
        assert!(
            matches!(asked.detail, DecisionDetail::DeclareBlocker { .. })
                && asked.player == defender,
            "{asked:?}"
        );
        assert_eq!(
            (d.kind, d.explained),
            (DivergenceKind::Summary, Some("KD-6")),
            "{d:?}"
        );
        let old = d.old_summary.clone().unwrap_or_else(|| panic!("the state"));
        let gone: Vec<&PermanentSummary> = old
            .battlefield
            .iter()
            .filter(|p| p.blocking.as_ref().is_some_and(|a| a.zone == "gone"))
            .collect();
        assert!(
            !gone.is_empty() && gone.iter().all(|p| p.controller != 0),
            "{old:?}"
        );
        assert_eq!(blocking(&d.new_summary), 0);
        let declared = |events: &[String]| {
            events
                .iter()
                .filter(|e| e.starts_with("BlockerDeclared"))
                .count()
        };
        assert_eq!(
            declared(&d.old_events) == declared(&d.new_events),
            logged_by_both,
            "{d:?}"
        );
    }
}
