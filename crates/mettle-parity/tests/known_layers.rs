//! The known differences of continuous effects and layers (plan E4d):
//! KD-12 (a kicked spell's copy), KD-13 (protection against a token copy),
//! KD-14 (a look back at what an object last was), KD-15 (a land that
//! enters under Test Moon), KD-16 (an enchantment an Opal animates entering
//! under a Frost Orb) and KD-17 (a Ballista entering under a Humbler), each
//! recognised as
//! exactly its shape and nothing else and reproduced by an E4d game against
//! the old engine (spec §5.9). The game's inputs come from a pilot played on
//! the old engine alone ([`piloted`]), with chosen decks.

mod common;

use common::{
    creature, deck, divergence, e3_spec, labelled, obj, permanent, piloted, priority, refused_from,
    script_of,
};
use mettle_parity::cards::{CardSets, card_sets_e4d, card_sets_e4h};
use mettle_parity::known::{KNOWN, explain};
use mettle_parity::run::{
    DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input, run_game_with_decks,
};
use mettle_parity::snapshot::{
    DecisionDetail, DecisionSnapshot, PermanentSummary, PublicSummary, StackSummary, TargetRef,
};

/// A 2-player game of 40-card E4d decks (40 turns), whose decks the test
/// chooses and whose inputs come from a script, a [`piloted`] game's.
fn e4d_spec(seed: u64) -> GameSpec {
    GameSpec {
        players: 2,
        deck: DeckKind::E4d { land_permille: 400 },
        ..e3_spec(seed)
    }
}

/// Plays `pilot`'s game on the old engine alone, then in lockstep with its
/// inputs as the script.
fn lockstep(
    cards: &CardSets,
    decks: &[Vec<u32>],
    seed: u64,
    pilot: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Input,
) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let spec = e4d_spec(seed);
    let trace = piloted(cards, &spec, decks, pilot);
    let r = run_game_with_decks(cards, &spec, decks, &script_of(&trace));
    (trace, r)
}

/// How many untapped permanents named `name` `player` controls in `s`.
fn untapped(s: &PublicSummary, player: u8, name: &str) -> usize {
    s.battlefield
        .iter()
        .filter(|p| p.controller == player && p.name == name && !p.tapped)
        .count()
}

/// How many permanents named `name` `player` controls in `s`.
fn controlled(s: &PublicSummary, player: u8, name: &str) -> usize {
    s.battlefield
        .iter()
        .filter(|p| p.controller == player && p.name == name)
        .count()
}

fn own_main(d: &DecisionSnapshot, s: &PublicSummary) -> bool {
    d.tag == "Priority" && s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty()
}

/// P1 (seat 0) casts a Test Kicker Bolt (with the kicker paid if `kick`) at P2, and
/// with it on the stack a Test Echo Mage, whose entering trigger copies the
/// Bolt (CR 707.10): mettle-core's copy is kicked too, and deals 4 damage
/// (CR 707.2); the old engine's is not, and deals 2.
fn bolt_game(seed: u64, kick: bool) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        deck(
            &cards,
            &[
                "Test Mountain",
                "Test Mountain",
                "Test Kicker Bolt",
                "Test Mountain",
                "Test Mountain",
                "Test Mountain",
                "Test Echo Mage",
            ],
        ),
        deck(&cards, &["Test Mountain"]),
    ];
    lockstep(&cards, &decks, seed, |d, s| {
        let choice = match &d.detail {
            DecisionDetail::Priority { .. }
                if d.player == 0
                    && s.stack.len() == 1
                    && controlled(s, 0, "Test Echo Mage") == 0 =>
            {
                labelled(d, "Cast Test Echo Mage")
            }
            DecisionDetail::Priority { .. } if own_main(d, s) && d.player == 0 => {
                labelled(d, "Play ").or_else(|| {
                    (untapped(s, 0, "Test Mountain") >= if kick { 6 } else { 4 })
                        .then(|| labelled(d, "Cast Test Kicker Bolt"))
                        .flatten()
                })
            }
            DecisionDetail::Optional { .. } if kick && d.labels.iter().any(|l| l == "Kick") => {
                labelled(d, "Kick")
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Kicker Bolt" => {
                labelled(d, "Target P2")
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Echo Mage" => {
                labelled(d, "Target Test Kicker Bolt")
            }
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    })
}

/// [`bolt_game`] with the kicker paid.
fn kicked_game(seed: u64) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    bolt_game(seed, true)
}

/// [`bolt_game`] with the kicker not paid.
fn unkicked_game(seed: u64) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    bolt_game(seed, false)
}

/// The divergence of `r`, with the kind and explanation asserted.
fn first_divergence(r: GameReport, kind: DivergenceKind, id: &str) -> Divergence {
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!((d.kind, d.explained), (kind, Some(id)), "{d:?}");
    d
}

#[test] // CR 707.2, CR 707.10, CR 702.33d, spec §5.9: a test that reproduces it
fn kd_12_a_kicked_copy_is_explained() {
    let (trace, r) = kicked_game(7);
    // The game went as steered: the Echo Mage's copy of the kicked Bolt is
    // what the last decision before the divergence shows on the stack.
    let at = trace
        .iter()
        .find(|(d, _, _)| d.tag == "ChangeTarget")
        .map(|(_, s, _)| s)
        .unwrap_or_else(|| panic!("no copy was made"));
    assert_eq!(at.stack.len(), 3, "{at:?}");
    let d = first_divergence(r, DivergenceKind::Summary, "KD-12");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    // The copy dealt 2 damage in the old engine and 4 in mettle-core.
    assert_eq!((old.players[1].life, new.players[1].life), (18, 16));
    assert_eq!(d.new_kicked_copies_resolved, 1);
}

/// KD-12's shape: P1's Test Echo Mage copied its kicked Test Kicker Bolt at
/// P2, and the copy resolved: 2 damage in the old engine, 4 in mettle-core.
fn kicked_copy_resolved() -> Divergence {
    let mut old = common::summary(7, 0, [true, true, false]);
    old.step = "PrecombatMain".to_owned();
    old.battlefield = vec![
        creature("Test Echo Mage", 0, 2, 2),
        creature("Test Bear", 1, 2, 2),
    ];
    old.stack = vec![StackSummary {
        name: "Test Kicker Bolt".into(),
        controller: 0,
        targets: vec![TargetRef::Player(1)],
        ability: None,
        triggered: false,
        modes: Vec::new(),
    }];
    old.players[1].life = 18;
    let mut new = old.clone();
    new.players[1].life = 16;
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.new_kicked_copies_resolved = 1;
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(40, 0));
    d.previous_summary = d.old_summary.clone();
    d
}

/// Changes mettle-core's state now.
fn new_now(d: &mut Divergence, f: impl Fn(&mut PublicSummary)) {
    if let Some(s) = &mut d.new_summary {
        f(s);
    }
}

#[test] // CR 707.10, CR 702.33d
fn kd_12_is_only_damage_from_a_kicked_copy() {
    assert_eq!(explain(&kicked_copy_resolved()), Some("KD-12"));
    // A permanent's damage, with the same life: the copy hit a creature.
    let mut hit = kicked_copy_resolved();
    for s in [&mut hit.old_summary, &mut hit.new_summary]
        .into_iter()
        .flatten()
    {
        s.players[1].life = 20;
    }
    if let Some(s) = &mut hit.old_summary {
        s.battlefield[1].damage = 2;
    }
    if let Some(s) = &mut hit.new_summary {
        s.battlefield[1].damage = 4;
    }
    assert_eq!(explain(&hit), Some("KD-12"), "{hit:?}");
    // A creature that 4 damage destroyed: it is last in its owner's
    // graveyard in mettle-core and on its battlefield in the old engine.
    let mut dead = hit;
    new_now(&mut dead, |s| {
        s.battlefield.remove(1);
        s.players[1].graveyard.push("Test Bear".into());
    });
    assert_eq!(explain(&dead), Some("KD-12"), "{dead:?}");
}

#[test] // CR 707.10, CR 702.33d
fn kd_12_not_for_an_unkicked_copy() {
    // The same difference, with no kicked copy resolved since the last
    // decision both engines agreed on.
    refused_from(&kicked_copy_resolved(), |d| {
        d.new_kicked_copies_resolved = 0;
    });
    // An unkicked copy (the pilot does not pay the kicker): both engines'
    // copies deal 2 damage and the game goes on alike (a game with no
    // divergence at all).
    let (trace, r) = unkicked_game(7);
    assert!(
        trace.iter().any(|(d, _, _)| d.tag == "ChangeTarget"),
        "no copy was made"
    );
    assert_eq!(r.divergence, None);
}

#[test] // CR 707.10
fn kd_12_not_with_other_differences() {
    // Something besides damage differs: a hand, the stack, a player's mana,
    // a permanent's name or tapped state, or mettle-core has more life.
    refused_from(&kicked_copy_resolved(), |d| {
        new_now(d, |s| s.players[0].hand.push("Test Bolt".into()));
    });
    refused_from(&kicked_copy_resolved(), |d| {
        new_now(d, |s| s.stack.clear());
    });
    refused_from(&kicked_copy_resolved(), |d| {
        new_now(d, |s| s.players[0].mana_pool[3] = 1);
    });
    refused_from(&kicked_copy_resolved(), |d| {
        new_now(d, |s| s.battlefield[1].tapped = true);
    });
    refused_from(&kicked_copy_resolved(), |d| {
        new_now(d, |s| s.players[1].life = 19);
    });
    // More damage than the kicker adds: 4 more than the old engine's for one
    // copy (a kicked Bolt deals 4 where an unkicked one deals 2, and the old
    // engine's copy dealt 2 too), but allowed for two copies.
    refused_from(&kicked_copy_resolved(), |d| {
        new_now(d, |s| s.players[1].life = 14);
    });
    let mut two = kicked_copy_resolved();
    two.new_kicked_copies_resolved = 2;
    new_now(&mut two, |s| s.players[1].life = 14);
    assert_eq!(explain(&two), Some("KD-12"));
    refused_from(&two, |d| new_now(d, |s| s.players[1].life = 13));
    // A creature's damage on top of the player's, for one copy: two targets.
    refused_from(&kicked_copy_resolved(), |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield[1].damage = 0;
        }
        new_now(d, |s| s.battlefield[1].damage = 2);
    });
    // The life is equal: nothing differs.
    refused_from(&kicked_copy_resolved(), |d| {
        new_now(d, |s| s.players[1].life = 18);
    });
    // Not a state divergence.
    refused_from(&kicked_copy_resolved(), |d| {
        d.kind = DivergenceKind::Decision;
    });
}

/// Whether the object at `index` on the battlefield of `s` is a token.
fn token_at(s: &PublicSummary, index: usize) -> bool {
    s.battlefield.get(index).is_some_and(|p| p.token)
}

/// P1 (seat 0) casts a Test Pinger (a red 1/1 creature) and a Test
/// Reflection at it: the token copy is red (CR 707.2). P2 casts a Test
/// Paladin (protection from red, CR 702.16). With `blocked`, P2's Paladin
/// attacks and P1's creatures are asked whether they block it: the token
/// copy can't (CR 702.16e), and in the old engine, where the token copy is
/// colorless (N7), it can. Without it, P1's token copy attacks and P2's
/// Paladin blocks it: the Paladin takes no damage from it in mettle-core
/// (CR 702.16e) and takes 1 in the old engine.
fn paladin_game(
    seed: u64,
    paladin_attacks: bool,
) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        deck(
            &cards,
            &[
                "Test Mountain",
                "Test Mountain",
                "Test Pinger",
                "Test Mountain",
                "Test Mountain",
                "Test Reflection",
            ],
        ),
        deck(
            &cards,
            &["Test Plains", "Test Plains", "Test Paladin", "Test Plains"],
        ),
    ];
    lockstep(&cards, &decks, seed, |d, s| {
        let choice = match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) => {
                labelled(d, "Play ").or_else(|| match d.player {
                    0 if controlled(s, 0, "Test Pinger") == 0 => labelled(d, "Cast Test Pinger"),
                    0 if controlled(s, 0, "Test Pinger") == 1 => {
                        labelled(d, "Cast Test Reflection")
                    }
                    1 if controlled(s, 1, "Test Paladin") == 0 => labelled(d, "Cast Test Paladin"),
                    _ => None,
                })
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Reflection" => {
                labelled(d, "Target Test Pinger")
            }
            // Only the token copy of the Pinger attacks, and only Paladins.
            DecisionDetail::DeclareAttacker { creature, targets }
                if (d.player == 0 && !paladin_attacks && token_at(s, creature.index))
                    || (d.player == 1 && paladin_attacks) =>
            {
                targets
                    .iter()
                    .position(Option::is_some)
                    .and_then(|i| u32::try_from(i).ok())
            }
            // Paladin blocks the token copy of the Pinger; nobody else blocks.
            DecisionDetail::DeclareBlocker {
                creature,
                attackers,
            } if !paladin_attacks && creature.name == "Test Paladin" => attackers
                .iter()
                .position(|a| a.as_ref().is_some_and(|a| token_at(s, a.index)))
                .and_then(|i| u32::try_from(i).ok()),
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    })
}

#[test] // CR 702.16e, CR 707.2, spec §5.9: a test that reproduces it
fn kd_13_a_red_token_copy_blocking_the_paladin_is_explained() {
    let (_, r) = paladin_game(7, true);
    let d = first_divergence(r, DivergenceKind::Decision, "KD-13");
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    // The old engine asks whether the token copy of the Pinger blocks the
    // Paladin; mettle-core, where it can't, asks the next decision, P2's
    // priority.
    let DecisionDetail::DeclareBlocker {
        creature,
        attackers,
    } = &o.detail
    else {
        panic!("{o:?}")
    };
    let old = d.old_summary.as_ref().unwrap_or_else(|| panic!("{d:?}"));
    assert_eq!(creature.name, "Test Pinger");
    assert!(token_at(old, creature.index));
    assert_eq!(attackers.len(), 2, "{attackers:?}");
    assert_eq!(n.tag, "Priority");
}

#[test] // CR 702.16e, CR 702.16f, CR 707.2, spec §5.9: a test that reproduces it
fn kd_13_damage_from_a_red_token_copy_is_explained() {
    let (_, r) = paladin_game(7, false);
    let d = first_divergence(r, DivergenceKind::Summary, "KD-13");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    let damage = |s: &PublicSummary| {
        s.battlefield
            .iter()
            .find(|p| p.name == "Test Paladin")
            .map(|p| p.damage)
    };
    assert_eq!((damage(old), damage(new)), (Some(1), Some(0)));
}

/// KD-13's block shape: P1's token copy of a Test Pinger is asked to block
/// P2's attacking Test Paladin, which only the old engine offers.
fn token_copy_may_block_the_paladin() -> Divergence {
    let mut s = common::summary(9, 1, [true, true, false]);
    s.step = "DeclareAttackers".to_owned();
    let pinger = PermanentSummary {
        token: true,
        ..creature("Test Pinger", 0, 1, 1)
    };
    let paladin = PermanentSummary {
        attacking: Some(0),
        ..creature("Test Paladin", 1, 2, 2)
    };
    s.battlefield = vec![creature("Test Pinger", 0, 1, 1), pinger, paladin];
    let blocker = obj("Test Pinger", "Battlefield", 1);
    let paladin = obj("Test Paladin", "Battlefield", 2);
    let ask = |attackers| {
        common::decision(
            60,
            "DeclareBlocker",
            0,
            DecisionDetail::DeclareBlocker {
                creature: blocker.clone(),
                attackers,
            },
        )
    };
    let mut d = divergence(DivergenceKind::Decision, s.clone(), s);
    d.old_decision = Some(ask(vec![None, Some(paladin)]));
    d.new_decision = Some(ask(vec![None]));
    d
}

#[test] // CR 702.16e, CR 707.2
fn kd_13_is_only_a_red_token_copy_and_a_protected_attacker() {
    assert_eq!(explain(&token_copy_may_block_the_paladin()), Some("KD-13"));
    // mettle-core, with no attacker to offer, asks no decision of the token
    // copy: its next decision is another's (a Priority here).
    let mut nothing = token_copy_may_block_the_paladin();
    nothing.new_decision = Some(priority(60, 1));
    assert_eq!(explain(&nothing), Some("KD-13"), "{nothing:?}");
    // That next decision is no other kind (a mulligan, say).
    refused_from(&nothing, |d| {
        d.new_decision = Some(common::decision(
            60,
            "Mulligan",
            1,
            DecisionDetail::Mulligan { mulligans_taken: 0 },
        ));
    });
}

#[test] // CR 702.16e, CR 707.2
fn kd_13_not_for_a_nontoken_blocker() {
    let shape = token_copy_may_block_the_paladin;
    // The blocker is the red creature card, not its token copy.
    refused_from(&shape(), |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[1].token = false;
        }
    });
    // A token copy of a creature that is not red.
    refused_from(&shape(), |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[1].name = "Test Bear".into();
        }
    });
    // The Copy token's own name (a token that copies nothing).
    refused_from(&shape(), |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[1].name = "Copy token".into();
        }
    });
}

#[test] // CR 702.16e
fn kd_13_not_without_protection() {
    let shape = token_copy_may_block_the_paladin;
    // The attacker only the old engine offers has no protection from red.
    refused_from(&shape(), |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[2].name = "Test Bear".into();
        }
    });
    // The new engine offers an attacker the old one does not.
    refused_from(&shape(), |d| {
        std::mem::swap(&mut d.old_decision, &mut d.new_decision);
    });
    // Both offer the same.
    refused_from(&shape(), |d| d.new_decision = d.old_decision.clone());
    // The states differ.
    refused_from(&shape(), |d| new_now(d, |s| s.battlefield[0].tapped = true));
}

/// KD-13's damage shape: P1's token copy of a Test Pinger attacked P2 and
/// P2's Test Paladin blocked it; the Paladin has 1 damage in the old engine.
fn paladin_took_damage() -> Divergence {
    let mut before = common::summary(9, 0, [true, true, false]);
    before.step = "DeclareBlockers".to_owned();
    let pinger = PermanentSummary {
        token: true,
        attacking: Some(1),
        ..creature("Test Pinger", 0, 1, 1)
    };
    let paladin = PermanentSummary {
        blocking: Some(obj("Test Pinger", "Battlefield", 0)),
        ..creature("Test Paladin", 1, 2, 2)
    };
    before.battlefield = vec![pinger, paladin];
    let mut new = before.clone();
    new.step = "CombatDamage".to_owned();
    new.battlefield.remove(0);
    new.battlefield[0].blocking = None;
    let mut old = new.clone();
    old.battlefield[0].damage = 1;
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(70, 0));
    d.previous_summary = Some(before);
    d
}

#[test] // CR 702.16e, CR 702.16f, CR 707.2
fn kd_13_damage_is_only_the_protected_creatures_in_combat() {
    // The Paladin is still blocking in both states, as combat goes on.
    let shape = || {
        let mut d = paladin_took_damage();
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[0].blocking = Some(obj("Test Pinger", "Battlefield", 0));
            s.battlefield.insert(
                0,
                PermanentSummary {
                    token: true,
                    attacking: Some(1),
                    ..creature("Test Pinger", 0, 1, 1)
                },
            );
        }
        d
    };
    assert_eq!(explain(&shape()), Some("KD-13"));
    // Not with no red token copy in combat then, or no combat.
    refused_from(&shape(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[0].attacking = None;
        }
    });
    refused_from(&shape(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[0].token = false;
        }
    });
    // Not for a creature that is no protected one, or less damage in the old
    // engine, or other differences.
    refused_from(&shape(), |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[1].name = "Test Bear".into();
        }
    });
    refused_from(&shape(), |d| {
        std::mem::swap(&mut d.old_summary, &mut d.new_summary);
    });
    refused_from(&shape(), |d| new_now(d, |s| s.players[0].life = 19));
    refused_from(&shape(), |d| new_now(d, |s| s.battlefield[0].damage = 1));
    refused_from(&shape(), |d| d.kind = DivergenceKind::Decision);
}

/// The red creature cards of the E4h pool are the ones KD-13 names, Test
/// Paladin has the pool's only protection from red, and the cards that
/// enter as a copy of a creature are the ones KD-13 names, none of them red
/// (ruling R-7a of plan E4h).
#[test] // CR 702.16e, CR 707.2
fn kd_13_names_match_the_pool() {
    use mettle_cards::ir::{Ability, Keyword};
    /// Whether `v` holds an "enters as a copy" effect.
    fn copies(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(m) => {
                m.contains_key("enter_as_copy") || m.values().any(copies)
            }
            serde_json::Value::Array(xs) => xs.iter().any(copies),
            _ => false,
        }
    }
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let mut red: Vec<&str> = Vec::new();
    let mut protected: Vec<&str> = Vec::new();
    let mut enterers: Vec<&str> = Vec::new();
    for id in &cards.old_ids {
        let def = cards.old.get(*id);
        let is_red = def.colors.contains(mettle_types::Color::Red);
        if def.is(mettle_types::CardType::Creature) && is_red {
            red.push(def.name.as_str());
        }
        if def
            .abilities
            .iter()
            .any(|a| matches!(a, Ability::Keyword(Keyword::Protection(_))))
        {
            protected.push(def.name.as_str());
        }
        if def
            .abilities
            .iter()
            .any(|a| serde_json::to_value(a).is_ok_and(|v| copies(&v)))
        {
            assert!(!is_red, "{}", def.name);
            enterers.push(def.name.as_str());
        }
    }
    red.sort_unstable();
    let mut listed = mettle_parity::known::RED_CREATURES.to_vec();
    listed.sort_unstable();
    assert_eq!(red, listed);
    assert_eq!(protected, mettle_parity::known::PROTECTED_FROM_RED);
    assert_eq!(enterers, mettle_parity::known::COPY_ENTERERS);
}

/// P1 (seat 0) casts each of `casts` it does not control yet, in its own
/// main phases, over Plains and Swamps; once it controls all of them, P2
/// (seat 1) casts `removal` at its `victim` in a step of P1's turn that is
/// no main phase (so that the priority P1 gets after it dies offers what it
/// offered before, whatever is on the stack).
fn removal_game(
    seed: u64,
    p1: &[&str],
    casts: &[&str],
    p2: &[&str],
    removal: &str,
    victim: &str,
) -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [deck(&cards, p1), deck(&cards, p2)];
    lockstep(&cards, &decks, seed, |d, s| {
        let choice = match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) => {
                labelled(d, "Play ").or_else(|| {
                    casts
                        .iter()
                        .find(|c| controlled(s, 0, c) == 0)
                        .filter(|_| d.player == 0)
                        .and_then(|c| labelled(d, &format!("Cast {c}")))
                })
            }
            DecisionDetail::Priority { .. }
                if d.player == 1
                    && s.active == 0
                    && !s.step.ends_with("Main")
                    && s.stack.is_empty()
                    && casts.iter().all(|c| controlled(s, 0, c) > 0) =>
            {
                labelled(d, &format!("Cast {removal}"))
            }
            DecisionDetail::ChooseTarget { spell, .. } if spell.name == removal => {
                labelled(d, &format!("Target {victim}"))
            }
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    })
}

/// P2's Test Bolt kills P1's Test Martyr, a creature that loses its
/// abilities under P1's Test Humbler: no dies trigger in mettle-core, and
/// the old engine's Martyr draws a card.
fn humbler_game() -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    removal_game(
        7,
        &[
            "Test Plains",
            "Test Swamp",
            "Test Plains",
            "Test Martyr",
            "Test Plains",
            "Test Humbler",
        ],
        &["Test Martyr", "Test Humbler"],
        &["Test Mountain", "Test Bolt"],
        "Test Bolt",
        "Test Martyr",
    )
}

/// P2's Test Murder destroys P1's Test Anthem, an enchantment that is a
/// creature under P1's Test Opal, and P1's Test Mourner triggers on a
/// creature dying: in mettle-core only (the old engine sees an enchantment).
fn opal_game() -> (Vec<(DecisionSnapshot, PublicSummary, Input)>, GameReport) {
    removal_game(
        7,
        &[
            "Test Plains",
            "Test Swamp",
            "Test Plains",
            "Test Anthem",
            "Test Plains",
            "Test Opal",
            "Test Mourner",
        ],
        &["Test Anthem", "Test Opal", "Test Mourner"],
        &["Test Swamp", "Test Murder"],
        "Test Murder",
        "Test Anthem",
    )
}

#[test] // CR 603.10a, spec §5.9: a test that reproduces it
fn kd_14_a_humbled_martyr_is_explained() {
    let (trace, r) = humbler_game();
    let d = first_divergence(r, DivergenceKind::Summary, "KD-14");
    let (Some(old), Some(new), Some(before)) =
        (&d.old_summary, &d.new_summary, &d.previous_summary)
    else {
        panic!("{d:?}")
    };
    // The old engine's Martyr trigger is on its stack, with no trigger in
    // mettle-core's, the Martyr being gone from both battlefields.
    assert_eq!(
        old.stack
            .iter()
            .map(|i| (i.name.as_str(), i.triggered))
            .collect::<Vec<_>>(),
        [("Test Martyr", true)]
    );
    assert!(new.stack.is_empty(), "{new:?}");
    assert!(
        controlled(before, 0, "Test Humbler") == 1 && controlled(before, 0, "Test Martyr") == 1
    );
    assert_eq!(controlled(new, 0, "Test Martyr"), 0);
    assert!(trace.len() > 10);
}

#[test] // CR 603.10a, spec §5.9: a test that reproduces it
fn kd_14_an_animated_enchantment_dying_is_explained() {
    let (_, r) = opal_game();
    let d = first_divergence(r, DivergenceKind::Summary, "KD-14");
    let (Some(old), Some(new), Some(before)) =
        (&d.old_summary, &d.new_summary, &d.previous_summary)
    else {
        panic!("{d:?}")
    };
    // mettle-core's Mourner trigger is on its stack, none on the old engine's;
    // the Anthem, which showed no power in the state before, is gone.
    assert!(old.stack.is_empty(), "{old:?}");
    assert_eq!(
        new.stack
            .iter()
            .map(|i| (i.name.as_str(), i.triggered))
            .collect::<Vec<_>>(),
        [("Test Mourner", true)]
    );
    let anthem = before.battlefield.iter().find(|p| p.name == "Test Anthem");
    assert_eq!(anthem.map(|p| p.power), Some(None));
    assert_eq!(controlled(new, 0, "Test Anthem"), 0);
}

fn trigger(name: &str, controller: u8) -> StackSummary {
    StackSummary {
        name: name.into(),
        controller,
        targets: Vec::new(),
        ability: Some(0),
        triggered: true,
        modes: Vec::new(),
    }
}

/// KD-14's Humbler shape: P2's Bolt killed P1's Test Martyr under P1's Test
/// Humbler (the state before shows both); only the old engine has the
/// Martyr's dies trigger on its stack.
fn humbled_martyr_died() -> Divergence {
    let mut before = common::summary(7, 0, [true, true, false]);
    before.step = "BeginCombat".to_owned();
    before.battlefield = vec![
        permanent("Test Humbler", 0),
        creature("Test Martyr", 0, 1, 1),
        permanent("Test Mountain", 1),
    ];
    before.stack = vec![common::spell("Test Bolt", 1)];
    let mut new = before.clone();
    new.stack.clear();
    new.battlefield.remove(1);
    new.players[0].graveyard.push("Test Martyr".into());
    new.players[1].graveyard.push("Test Bolt".into());
    let mut old = new.clone();
    old.stack = vec![trigger("Test Martyr", 0)];
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(80, 0));
    d.previous_summary = Some(before);
    d
}

/// KD-14's Opal shape: P2's Murder destroyed P1's Test Anthem, a creature
/// under P1's Test Opal (the state before shows it with no power); only
/// mettle-core has the Test Mourner's trigger on its stack.
fn animated_enchantment_died() -> Divergence {
    let mut before = common::summary(7, 0, [true, true, false]);
    before.step = "BeginCombat".to_owned();
    before.battlefield = vec![
        permanent("Test Opal", 0),
        permanent("Test Anthem", 0),
        creature("Test Mourner", 0, 2, 2),
    ];
    before.stack = vec![common::spell("Test Murder", 1)];
    let mut old = before.clone();
    old.stack.clear();
    old.battlefield.remove(1);
    old.players[0].graveyard.push("Test Anthem".into());
    old.players[1].graveyard.push("Test Murder".into());
    let mut new = old.clone();
    new.stack = vec![trigger("Test Mourner", 0)];
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(80, 0));
    d.previous_summary = Some(before);
    d
}

/// The `OrderTriggers` form: the old engine puts one more trigger in the
/// order to choose (the Martyr's), the states alike.
fn humbled_martyr_orders() -> Divergence {
    let mut d = humbled_martyr_died();
    let state = d.new_summary.clone();
    d.old_summary = state;
    d.kind = DivergenceKind::Decision;
    let order = |triggers: &[(&str, u16)]| {
        common::decision(
            90,
            "OrderTriggers",
            0,
            DecisionDetail::OrderTriggers {
                triggers: triggers
                    .iter()
                    .map(|(n, i)| ((*n).to_owned(), *i))
                    .collect(),
            },
        )
    };
    d.old_decision = Some(order(&[("Test Mourner", 1), ("Test Martyr", 1)]));
    d.new_decision = Some(order(&[("Test Mourner", 1)]));
    d
}

#[test] // CR 603.10a
fn kd_14_is_only_one_death_trigger_of_a_humbler_or_an_opal() {
    assert_eq!(explain(&humbled_martyr_died()), Some("KD-14"));
    assert_eq!(explain(&animated_enchantment_died()), Some("KD-14"));
    // The same difference as one more trigger in an order to choose.
    assert_eq!(explain(&humbled_martyr_orders()), Some("KD-14"));
    // The trigger can be under another one.
    let mut under = humbled_martyr_died();
    for s in [&mut under.old_summary, &mut under.new_summary]
        .into_iter()
        .flatten()
    {
        s.stack.push(trigger("Test Watcher", 1));
    }
    if let Some(s) = &mut under.old_summary {
        s.stack.swap(0, 1);
    }
    assert_eq!(explain(&under), Some("KD-14"), "{under:?}");
}

#[test] // CR 603.10a
fn kd_14_not_without_humbler_or_opal() {
    // No Humbler in the state before, or no Martyr that left it.
    refused_from(&humbled_martyr_died(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.remove(0);
        }
    });
    refused_from(&humbled_martyr_died(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[1].name = "Test Bear".into();
        }
    });
    refused_from(&humbled_martyr_orders(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.remove(0);
        }
    });
    // An Opal where the Humbler was: it is the old engine that triggers.
    refused_from(&humbled_martyr_died(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[0].name = "Test Opal".into();
        }
    });
    // No Opal, or the permanent that left prints a power (a creature card).
    refused_from(&animated_enchantment_died(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.remove(0);
        }
    });
    refused_from(&animated_enchantment_died(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[1] = creature("Test Bear", 0, 2, 2);
        }
    });
    // A Humbler where the Opal was: it is mettle-core that triggers.
    refused_from(&animated_enchantment_died(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[0].name = "Test Humbler".into();
        }
    });
    // The state before is unknown.
    refused_from(&humbled_martyr_died(), |d| d.previous_summary = None);
}

#[test] // CR 603.10a
fn kd_14_not_with_other_differences() {
    let both = |d: &mut Divergence, f: &dyn Fn(&mut PublicSummary)| {
        if let Some(s) = &mut d.new_summary {
            f(s);
        }
    };
    // Besides the trigger: a life, a hand, a graveyard, a tapped permanent.
    refused_from(&humbled_martyr_died(), |d| {
        both(d, &|s| s.players[1].life = 17);
    });
    refused_from(&humbled_martyr_died(), |d| {
        both(d, &|s| s.players[0].hand.push("Test Forest".into()));
    });
    refused_from(&humbled_martyr_died(), |d| {
        both(d, &|s| s.players[0].graveyard.clear());
    });
    refused_from(&humbled_martyr_died(), |d| {
        both(d, &|s| s.battlefield[0].tapped = true);
    });
    // Two more triggers on the old stack, or one that is no trigger (a spell).
    refused_from(&humbled_martyr_died(), |d| {
        if let Some(s) = &mut d.old_summary {
            s.stack.push(trigger("Test Martyr", 0));
        }
    });
    refused_from(&humbled_martyr_died(), |d| {
        if let Some(s) = &mut d.old_summary {
            s.stack[0] = common::spell("Test Martyr", 0);
        }
    });
    // Both engines have a trigger the other lacks.
    refused_from(&humbled_martyr_died(), |d| {
        both(d, &|s| s.stack.push(trigger("Test Mourner", 0)));
    });
    // The orders differ in more than one trigger, or in their decider.
    refused_from(&humbled_martyr_orders(), |d| {
        if let Some(n) = &mut d.new_decision {
            n.detail = DecisionDetail::OrderTriggers {
                triggers: vec![("Test Watcher".to_owned(), 1)],
            };
        }
    });
    refused_from(&humbled_martyr_orders(), |d| {
        if let Some(n) = &mut d.new_decision {
            n.player = 1;
        }
    });
    // Not a decision or state divergence.
    refused_from(&humbled_martyr_died(), |d| d.kind = DivergenceKind::Ending);
}

/// KD-14's lists are what the pool says: the cards with a dies trigger on
/// themselves or on other creatures, the non-Aura enchantments an Opal
/// animates, and the names of Humbler and Opal.
#[test] // CR 603.10a
fn kd_14_names_match_the_pool() {
    use mettle_cards::ir::{Ability, Trigger};
    let cards = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
    let (mut this, mut other, mut animated) = (Vec::new(), Vec::new(), Vec::new());
    for id in &cards.old_ids {
        let def = cards.old.get(*id);
        for a in &def.abilities {
            if let Ability::Triggered(t) = a
                && let Trigger::Dies(f) = &t.trigger
            {
                if f.this {
                    this.push(def.name.as_str());
                } else if f.other && f.types.iter().any(|t| t == "creature") {
                    other.push(def.name.as_str());
                }
            }
        }
        if def.is(mettle_types::CardType::Enchantment)
            && !def.type_line.has_subtype("Aura")
            && def.name != mettle_parity::known::OPAL
        {
            animated.push(def.name.as_str());
        }
    }
    this.dedup();
    other.dedup();
    assert_eq!(this, mettle_parity::known::DIES_THIS);
    assert_eq!(other, mettle_parity::known::DIES_OTHER_CREATURE);
    assert_eq!(animated, mettle_parity::known::OPAL_ANIMATES);
    for name in [mettle_parity::known::HUMBLER, mettle_parity::known::OPAL] {
        assert!(cards.new.by_name(name).is_some(), "{name}");
    }
    assert_eq!(mettle_parity::known::HUMBLER, "Test Humbler");
    assert_eq!(mettle_parity::known::OPAL, "Test Opal");
}

#[test] // CR 603.10a
fn kd_14_not_for_unrelated_triggers_or_departures() {
    // Opal present, a land left, an unrelated core-only trigger.
    let mut land = animated_enchantment_died();
    if let Some(b) = &mut land.previous_summary {
        b.battlefield[1] = permanent("Test Mountain", 0);
    }
    if let Some(s) = &mut land.new_summary {
        s.players[0].graveyard = vec!["Test Mountain".into()];
        s.stack = vec![trigger("Test Watcher", 0)];
    }
    if let Some(s) = &mut land.old_summary {
        s.players[0].graveyard = vec!["Test Mountain".into()];
    }
    refused_from(&land, |_| {});
    // Even with the Mourner's trigger, a land left is no Opal's creature.
    refused_from(&land, |d| {
        new_now(d, |s| s.stack = vec![trigger("Test Mourner", 0)]);
    });
    // Opal present, an Anthem left, but the core-only trigger is no dies one.
    refused_from(&animated_enchantment_died(), |d| {
        new_now(d, |s| s.stack = vec![trigger("Test Watcher", 0)]);
    });
    // Humbler present, a different creature died, an unrelated old trigger.
    refused_from(&humbled_martyr_died(), |d| {
        if let Some(s) = &mut d.old_summary {
            s.stack = vec![trigger("Test Watcher", 0)];
        }
    });
    // Humbler present, but the Martyr is still on the battlefield: nothing
    // of that name left.
    refused_from(&humbled_martyr_died(), |d| {
        new_now(d, |s| s.battlefield.push(creature("Test Martyr", 0, 1, 1)));
        if let Some(s) = &mut d.old_summary {
            s.battlefield.push(creature("Test Martyr", 0, 1, 1));
        }
    });
}

/// KD-15's shape: P1 played a Test Tapland under a Test Moon (the state
/// before shows the Moon and no Tapland); it is tapped in the old engine and
/// untapped in mettle-core, and the next decision is P1's priority.
fn moon_tapland_entered() -> Divergence {
    let mut before = common::summary(5, 0, [true, true, false]);
    before.step = "PrecombatMain".to_owned();
    before.battlefield = vec![permanent("Test Moon", 1), permanent("Test Mountain", 0)];
    let mut new = before.clone();
    new.battlefield.push(permanent("Test Tapland", 0));
    let mut old = new.clone();
    old.battlefield[2].tapped = true;
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(1));
    d.previous = Some(priority(40, 0));
    d.previous_summary = Some(before);
    d
}

/// [`moon_tapland_entered`] as the next decision's difference: the old
/// engine cannot tap the Tapland for mana.
fn moon_tapland_decision() -> Divergence {
    let mut d = moon_tapland_entered();
    d.kind = DivergenceKind::Decision;
    d.old_decision = Some(priority(41, 0));
    d.new_decision = Some(priority(41, 0));
    d
}

#[test] // CR 614.12, CR 305.7
fn kd_15_is_only_a_land_that_entered_tapped_under_a_moon() {
    assert_eq!(explain(&moon_tapland_entered()), Some("KD-15"));
    assert_eq!(explain(&moon_tapland_decision()), Some("KD-15"));
    // Any of the decisions that read whether a land is tapped.
    for tag in ["PayMana", "ChooseSymbolPay", "ChooseCost"] {
        let mut d = moon_tapland_decision();
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            x.tag = tag.to_owned();
        }
        assert_eq!(explain(&d), Some("KD-15"), "{tag}");
    }
}

#[test] // CR 614.12, CR 305.7
fn kd_15_not_without_a_moon_or_for_other_differences() {
    // No Moon on mettle-core's battlefield.
    refused_from(&moon_tapland_entered(), |d| {
        new_now(d, |s| {
            s.battlefield.remove(0);
        });
        if let Some(s) = &mut d.old_summary {
            s.battlefield.remove(0);
        }
    });
    // Another land: the difference is no Tapland's.
    refused_from(&moon_tapland_entered(), |d| {
        new_now(d, |s| s.battlefield[2].name = "Test Island".into());
        if let Some(s) = &mut d.old_summary {
            s.battlefield[2].name = "Test Island".into();
        }
    });
    // Tapped in mettle-core and untapped in the old engine: the other way.
    refused_from(&moon_tapland_entered(), |d| {
        new_now(d, |s| s.battlefield[2].tapped = true);
        if let Some(s) = &mut d.old_summary {
            s.battlefield[2].tapped = false;
        }
    });
    // A Tapland that was there before the last input.
    refused_from(&moon_tapland_entered(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.push(permanent("Test Tapland", 0));
        }
    });
    // Something else differs too: a life, a tapped Mountain.
    refused_from(&moon_tapland_entered(), |d| {
        new_now(d, |s| s.players[1].life = 17);
    });
    refused_from(&moon_tapland_entered(), |d| {
        new_now(d, |s| s.battlefield[1].tapped = true);
    });
    // A decision of another kind, another asker, or another rule.
    refused_from(&moon_tapland_decision(), |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            x.tag = "DeclareAttacker".to_owned();
        }
    });
    refused_from(&moon_tapland_decision(), |d| {
        if let Some(n) = &mut d.new_decision {
            n.player = 1;
        }
    });
    refused_from(&moon_tapland_decision(), |d| {
        if let Some(n) = &mut d.new_decision {
            n.cr = "117.1".to_owned();
        }
    });
    // The state before is unknown, or it is not a decision or state divergence.
    refused_from(&moon_tapland_entered(), |d| d.previous_summary = None);
    refused_from(&moon_tapland_entered(), |d| d.kind = DivergenceKind::Ending);
}

/// P1 casts a Test Moon, then plays a Test Tapland: mettle-core's is an
/// untapped Mountain, the old engine's enters tapped.
#[test] // CR 614.12, CR 305.7, spec §5.9: a test that reproduces it
fn kd_15_a_tapland_under_a_moon_is_explained() {
    let cards = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
    let decks = [
        deck(
            &cards,
            &[
                "Test Mountain",
                "Test Mountain",
                "Test Moon",
                "Test Mountain",
                "Test Mountain",
                "Test Tapland",
            ],
        ),
        deck(&cards, &["Test Mountain"]),
    ];
    let (_, r) = lockstep(&cards, &decks, 11, |d, s| {
        let choice = match &d.detail {
            DecisionDetail::Priority { .. } if own_main(d, s) && d.player == 0 => {
                if controlled(s, 0, "Test Moon") + controlled(s, 1, "Test Moon") > 0 {
                    labelled(d, "Play Test Tapland")
                } else if untapped(s, 0, "Test Mountain") >= 3 {
                    labelled(d, "Cast Test Moon")
                } else {
                    labelled(d, "Play Test Mountain")
                }
            }
            _ => None,
        };
        Input::Choose(choice.unwrap_or(0))
    });
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some("KD-15"), "{d:?}");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    let tapland = |s: &PublicSummary| {
        s.battlefield
            .iter()
            .find(|p| p.name == "Test Tapland")
            .map(|p| p.tapped)
    };
    assert_eq!((tapland(old), tapland(new)), (Some(true), Some(false)));
}

/// KD-14's Humbler shape, as a death that happened earlier in the
/// resolution of the spell whose last decision is the last input (a Test
/// Purge's sacrifice): the Martyr is not in the state before, and the old
/// engine's events show its trigger and its leaving the battlefield.
fn humbled_martyr_died_earlier() -> Divergence {
    let mut d = humbled_martyr_died();
    if let Some(b) = &mut d.previous_summary {
        b.battlefield.remove(1);
    }
    d.old_trigger_leavers = vec!["Test Martyr".to_owned()];
    d.old_events = vec![
        "Sacrificed { object: ObjectId { index: 160, generation: 2 } }".to_owned(),
        "Triggered { source: ObjectId { index: 160, generation: 2 }, def: DefId(96), ability: 0, controller: PlayerId(0) }".to_owned(),
        "ZoneChange { def: DefId(96), owner: PlayerId(0), controller: PlayerId(0), power: 1, toughness: 1, from: Battlefield, to: Graveyard(PlayerId(0)), old: ObjectId { index: 160, generation: 2 }, new: ObjectId { index: 160, generation: 3 } }".to_owned(),
    ];
    d
}

#[test] // CR 603.10a
fn kd_14_a_martyr_that_died_earlier_in_the_resolution() {
    assert_eq!(explain(&humbled_martyr_died_earlier()), Some("KD-14"));
    // Without the events that show a trigger's source leave.
    refused_from(&humbled_martyr_died_earlier(), |d| {
        d.old_trigger_leavers.clear();
    });
    // The trigger that left with its source is another object's, not the
    // Martyr's (the events alone cannot say so).
    refused_from(&humbled_martyr_died_earlier(), |d| {
        d.old_trigger_leavers = vec!["Test Mourner".to_owned()];
    });
    // Without a Humbler.
    refused_from(&humbled_martyr_died_earlier(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.remove(0);
        }
    });
}

/// KD-16's shape: P2's Test Abstainer (an enchantment) entered under P2's
/// Test Opal and P1's Test Frost Orb: tapped in mettle-core, untapped in the
/// old engine.
fn opal_enchantment_entered() -> Divergence {
    let mut before = common::summary(5, 1, [true, true, false]);
    before.step = "PrecombatMain".to_owned();
    before.battlefield = vec![permanent("Test Frost Orb", 0), permanent("Test Opal", 1)];
    let mut old = before.clone();
    old.battlefield.push(permanent("Test Abstainer", 1));
    let mut new = old.clone();
    new.battlefield[2].tapped = true;
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(60, 1));
    d.previous_summary = Some(before);
    d
}

#[test] // CR 614.12, CR 613.1d, CR 614.1d
fn kd_16_is_only_an_opals_enchantment_entering_tapped_under_an_orb() {
    assert_eq!(explain(&opal_enchantment_entered()), Some("KD-16"));
    // No Opal, no Orb, or an Orb of the permanent's own controller.
    refused_from(&opal_enchantment_entered(), |d| {
        new_now(d, |s| s.battlefield[1].name = "Test Anthem".into());
    });
    refused_from(&opal_enchantment_entered(), |d| {
        new_now(d, |s| s.battlefield[0].name = "Test Rock".into());
    });
    refused_from(&opal_enchantment_entered(), |d| {
        new_now(d, |s| s.battlefield[0].controller = 1);
    });
    // A card an Opal does not animate (a land), a token, an Aura-less
    // permanent that was there before, or the other way round.
    refused_from(&opal_enchantment_entered(), |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[2].name = "Test Mountain".into();
        }
    });
    // A token is not KD-16's: the old engine applies no replacement effect
    // to a token (KD-11), which the Opal makes a creature as it enters (plan
    // E4h, Task 9).
    let mut token = opal_enchantment_entered();
    for s in [&mut token.old_summary, &mut token.new_summary]
        .into_iter()
        .flatten()
    {
        s.battlefield[2].token = true;
    }
    assert_eq!(explain(&token), Some("KD-11"));
    // KD-16's own matcher refuses it, whatever explains it first.
    let kd_16 = KNOWN.iter().find(|k| k.id == "KD-16");
    assert_eq!(kd_16.map(|k| (k.matches)(&token)), Some(false));
    refused_from(&opal_enchantment_entered(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.push(permanent("Test Abstainer", 1));
        }
    });
    refused_from(&opal_enchantment_entered(), |d| {
        new_now(d, |s| s.battlefield[2].tapped = false);
        if let Some(s) = &mut d.old_summary {
            s.battlefield[2].tapped = true;
        }
    });
    // Something else differs, or it is a decision divergence.
    refused_from(&opal_enchantment_entered(), |d| {
        new_now(d, |s| s.players[0].life = 3);
    });
    refused_from(&opal_enchantment_entered(), |d| {
        d.kind = DivergenceKind::Decision;
    });
    refused_from(&opal_enchantment_entered(), |d| d.previous_summary = None);
}

/// KD-17's shape: P1's Test Ballista cast for 3 entered under P2's Test
/// Humbler with 3 counters on the old engine's, a 4/4, and none on
/// mettle-core's, a 1/1.
fn humbled_ballista_entered() -> Divergence {
    let mut before = common::summary(5, 0, [true, true, false]);
    before.step = "PrecombatMain".to_owned();
    before.battlefield = vec![permanent("Test Humbler", 1)];
    let mut new = before.clone();
    new.battlefield.push(creature("Test Ballista", 0, 1, 1));
    let mut old = new.clone();
    old.battlefield[1] = creature("Test Ballista", 0, 4, 4);
    old.battlefield[1].counters = vec![("+1/+1".to_owned(), 3)];
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(60, 0));
    d.previous_summary = Some(before);
    d
}

#[test] // CR 614.12, CR 613.1f
fn kd_17_is_only_a_ballistas_counters_under_a_humbler() {
    assert_eq!(explain(&humbled_ballista_entered()), Some("KD-17"));
    // No Humbler.
    refused_from(&humbled_ballista_entered(), |d| {
        new_now(d, |s| s.battlefield[0].name = "Test Opal".into());
    });
    // Another creature, other counters, or a different number of counters
    // from the points.
    refused_from(&humbled_ballista_entered(), |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[1].name = "Test Bear".into();
        }
    });
    refused_from(&humbled_ballista_entered(), |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield[1].counters = vec![("-1/-1".to_owned(), 3)];
        }
    });
    refused_from(&humbled_ballista_entered(), |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield[1].power = Some(5);
        }
    });
    // Counters in mettle-core too, or one that was there before.
    refused_from(&humbled_ballista_entered(), |d| {
        new_now(d, |s| {
            s.battlefield[1].counters = vec![("+1/+1".to_owned(), 1)];
        });
    });
    refused_from(&humbled_ballista_entered(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.push(creature("Test Ballista", 0, 1, 1));
        }
    });
    // Something else differs, or it is a decision divergence.
    refused_from(&humbled_ballista_entered(), |d| {
        new_now(d, |s| s.players[1].life = 3);
    });
    refused_from(&humbled_ballista_entered(), |d| {
        d.kind = DivergenceKind::Decision;
    });
}

/// KD-14 with two Mourners and one animated enchantment that died: mettle-core
/// has two Mourner triggers the old engine lacks, one for each Mourner.
#[test] // CR 603.10a
fn kd_14_has_one_trigger_for_each_mourner() {
    let mut d = animated_enchantment_died();
    if let Some(b) = &mut d.previous_summary {
        b.battlefield.push(creature("Test Mourner", 0, 2, 2));
    }
    for s in [&mut d.old_summary, &mut d.new_summary]
        .into_iter()
        .flatten()
    {
        s.battlefield.push(creature("Test Mourner", 0, 2, 2));
    }
    if let Some(s) = &mut d.new_summary {
        s.stack = vec![trigger("Test Mourner", 0), trigger("Test Mourner", 0)];
    }
    assert_eq!(explain(&d), Some("KD-14"));
    // Three would be more than a Mourner each.
    refused_from(&d, |d| {
        new_now(d, |s| s.stack.push(trigger("Test Mourner", 0)));
    });
}

/// KD-14's Mourner shape: a Test Mourner under a Test Humbler died with a
/// Test Bear in P2's Reckoning; only the old engine has Mourner triggers
/// (two Bears died after it: two triggers to order), mettle-core going on.
fn humbled_mourner_orders() -> Divergence {
    let mut before = common::summary(7, 0, [true, true, false]);
    before.step = "PrecombatMain".to_owned();
    before.battlefield = vec![
        permanent("Test Humbler", 0),
        creature("Test Mourner", 0, 1, 1),
        creature("Test Bear", 1, 1, 1),
        creature("Test Bear", 1, 1, 1),
    ];
    before.stack = vec![common::spell("Test Reckoning", 1)];
    let mut state = before.clone();
    state.stack.clear();
    state.battlefield.truncate(1);
    let mut d = divergence(DivergenceKind::Decision, state.clone(), state);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(80, 1));
    d.previous_summary = Some(before);
    d.old_decision = Some(common::decision(
        90,
        "OrderTriggers",
        0,
        DecisionDetail::OrderTriggers {
            triggers: vec![("Test Mourner".to_owned(), 1); 2],
        },
    ));
    d.new_decision = Some(priority(90, 0));
    d
}

#[test] // CR 603.10a
fn kd_14_a_humbled_mourner_that_died_with_others() {
    assert_eq!(explain(&humbled_mourner_orders()), Some("KD-14"));
    // More triggers than the creatures that left with it can give.
    refused_from(&humbled_mourner_orders(), |d| {
        if let Some(o) = &mut d.old_decision {
            o.detail = DecisionDetail::OrderTriggers {
                triggers: vec![("Test Mourner".to_owned(), 1); 4],
            };
        }
    });
    // No Humbler, or no Mourner that left.
    refused_from(&humbled_mourner_orders(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield.remove(0);
        }
    });
    refused_from(&humbled_mourner_orders(), |d| {
        if let Some(b) = &mut d.previous_summary {
            b.battlefield[1].name = "Test Bear".into();
        }
    });
    // The states differ besides.
    refused_from(&humbled_mourner_orders(), |d| {
        new_now(d, |s| s.players[0].life = 3);
    });
    // The triggers' controller orders them and need not be the active
    // player: the other engine goes on to the active player's priority.
    let mut other = humbled_mourner_orders();
    if let Some(o) = &mut other.old_decision {
        o.player = 1;
        o.decider = 1;
    }
    assert_eq!(explain(&other), Some("KD-14"));
    // The other engine asks another kind of decision, or a player who is
    // not the active one, not the priority it goes on to with nothing to
    // order.
    refused_from(&humbled_mourner_orders(), |d| {
        if let Some(n) = &mut d.new_decision {
            n.tag = "PayMana".to_owned();
        }
    });
    refused_from(&humbled_mourner_orders(), |d| {
        if let Some(n) = &mut d.new_decision {
            n.player = 1;
            n.decider = 1;
        }
    });
}

/// KD-14 as a decision divergence of two Priority decisions whose stacks
/// differ in the triggers (mettle-core's stack holds a Mourner trigger for
/// each Mourner, so the old engine offers actions only for an empty stack).
#[test] // CR 603.10a
fn kd_14_a_priority_decision_with_the_triggers_on_a_stack() {
    let mut d = animated_enchantment_died();
    d.kind = DivergenceKind::Decision;
    d.old_decision = Some(priority(90, 0));
    d.new_decision = Some(priority(90, 0));
    assert_eq!(explain(&d), Some("KD-14"));
    // Of another kind of decision, or another asker.
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision {
            n.tag = "PayMana".to_owned();
        }
    });
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision {
            n.player = 1;
        }
    });
}

/// KD-11's decision form: the creature token that entered untapped in the old
/// engine is tapped in mettle-core, and the decision after is P1's priority
/// whose actions differ (the token can be tapped for mana).
fn kd_11_decision_base() -> Divergence {
    let mut before = common::summary(5, 0, [true, true, false]);
    before.step = "PrecombatMain".to_owned();
    before.battlefield = vec![permanent("Test Frost Orb", 1)];
    let mut old = before.clone();
    let mut token = creature("Test Elf", 0, 1, 1);
    token.token = true;
    old.battlefield.push(token);
    let mut new = old.clone();
    new.battlefield[1].tapped = true;
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.last_input = Some(Input::Choose(0));
    d.previous = Some(priority(60, 0));
    d.previous_summary = Some(before);
    d.old_decision = Some(priority(61, 0));
    d.new_decision = Some(priority(61, 0));
    d
}

#[test] // CR 111.2, CR 614.1d
fn kd_11_a_decision_that_reads_the_tapped_token() {
    let d = kd_11_decision_base();
    assert_eq!(explain(&d), Some("KD-11"));
    refused_from(&d, |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            x.tag = "DeclareBlocker".to_owned();
        }
    });
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision {
            n.player = 1;
        }
    });
}

/// The options of a decision form of KD-15 and KD-11 differ only in the
/// direction the tapped state explains: with KD-15 (tapped in the old
/// engine) mettle-core offers the old engine's options and extras; with
/// KD-11 (tapped in mettle-core) the old engine does.
fn with_labels(mut d: Divergence, old: &[&str], new: &[&str]) -> Divergence {
    let labels = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    if let Some(o) = &mut d.old_decision {
        o.labels = labels(old);
    }
    if let Some(n) = &mut d.new_decision {
        n.labels = labels(new);
    }
    d
}

#[test] // CR 614.12, CR 305.7
fn kd_15_decision_options_differ_only_by_extras_in_mettle_core() {
    let d = |old: &[&str], new: &[&str]| with_labels(moon_tapland_decision(), old, new);
    // The same, or mettle-core's with extras (the Tapland can be tapped).
    assert_eq!(explain(&d(&["Pass"], &["Pass"])), Some("KD-15"));
    assert_eq!(
        explain(&d(
            &["Pass", "Cast A"],
            &["Pass", "Tap", "Cast A", "Cast B"]
        )),
        Some("KD-15")
    );
    // The old engine offers one that mettle-core does not.
    assert_eq!(explain(&d(&["Pass", "Cast A"], &["Pass"])), None);
    // Another option in place of one, or the same in another order.
    assert_eq!(explain(&d(&["Pass", "Cast A"], &["Pass", "Cast B"])), None);
    assert_eq!(
        explain(&d(&["Pass", "Cast A"], &["Cast A", "Pass", "Tap"])),
        None
    );
}

#[test] // CR 111.2, CR 614.1d
fn kd_11_decision_options_differ_only_by_extras_in_the_old_engine() {
    let d = |old: &[&str], new: &[&str]| with_labels(kd_11_decision_base(), old, new);
    assert_eq!(explain(&d(&["Pass"], &["Pass"])), Some("KD-11"));
    assert_eq!(
        explain(&d(&["Pass", "Tap", "Cast A"], &["Pass", "Cast A"])),
        Some("KD-11")
    );
    // mettle-core offers one that the old engine does not.
    assert_eq!(explain(&d(&["Pass"], &["Pass", "Tap"])), None);
    // Another option in place of one.
    assert_eq!(explain(&d(&["Pass", "Cast A"], &["Pass", "Cast B"])), None);
}

/// KD-16 for an Opal that enters under another Opal.
#[test] // CR 614.12, CR 613.1d
fn kd_16_an_opal_under_another_opal() {
    let mut d = opal_enchantment_entered();
    for s in [&mut d.old_summary, &mut d.new_summary]
        .into_iter()
        .flatten()
    {
        s.battlefield[2].name = "Test Opal".into();
    }
    assert_eq!(explain(&d), Some("KD-16"));
    // With no other Opal it animates nothing (it does not animate itself).
    refused_from(&d, |d| {
        for s in [&mut d.old_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield[1].name = "Test Anthem".into();
        }
    });
}
