//! The decision snapshot carries the decision's id and payload, not only what
//! its labels show: two decisions with the same labels can still differ.

use std::sync::Arc;

use mettle_parity::cards::{CardSets, land_sets};
use mettle_parity::decks::land_deck;
use mettle_parity::snapshot::{ActionSnapshot, DecisionDetail, DecisionSnapshot};

/// A two-player game of 40-card land decks in both engines, seed `seed`.
fn games(cards: &CardSets, seed: u64) -> (kiln_engine::Game, mettle_core::Game) {
    let decks: Vec<Vec<u32>> = (0..2).map(|seat| land_deck(seed, seat, 40)).collect();
    let old = kiln_engine::Game::new(
        Arc::clone(&cards.old),
        &kiln_engine::GameSetup {
            rules: kiln_engine::GameRules {
                starting_life: 20,
                starting_hand_size: 7,
                max_hand_size: 7,
                turn_limit: Some(30),
                log_events: true,
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| kiln_engine::DefId(*i)).collect())
                .collect(),
            seed,
            first_player: None,
            commanders: Vec::new(),
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let new = mettle_core::Game::new(
        Arc::clone(&cards.new),
        &mettle_core::GameSetup {
            rules: mettle_core::GameRules::default(),
            options: mettle_core::GameOptions {
                log_events: true,
                limits: mettle_core::GameLimits {
                    max_turns: Some(30),
                    ..mettle_core::GameLimits::default()
                },
            },
            decks: decks
                .iter()
                .map(|d| d.iter().map(|i| mettle_core::DefId(*i)).collect())
                .collect(),
            seed,
            first_player: None,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    (old, new)
}

/// Both engines' snapshots, which must agree.
fn snapshot(old: &kiln_engine::Game, new: &mettle_core::Game) -> DecisionSnapshot {
    let n = DecisionSnapshot::of_new(new).unwrap_or_else(|| panic!("no decision"));
    assert_eq!(DecisionSnapshot::of_old(old).as_ref(), Some(&n));
    n
}

fn apply(old: &mut kiln_engine::Game, new: &mut mettle_core::Game, option: u32) {
    old.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    new.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
}

/// The names of the cards in a player's hand in the new engine, in order.
fn hand(new: &mettle_core::Game, p: mettle_core::PlayerId) -> Vec<String> {
    let s = new.state();
    s.zone(mettle_core::ZoneId::Hand(p))
        .iter()
        .filter_map(|id| s.object(*id))
        .map(|o| new.pool().card_name(o.card()).to_owned())
        .collect()
}

#[test]
fn snapshots_carry_the_decision_id_and_payload() {
    let cards = land_sets().unwrap_or_else(|e| panic!("{e}"));
    let (mut old, mut new) = games(&cards, 7);

    // Both engines number decisions from 0 (CR 103.5: the first is a mulligan).
    let first = snapshot(&old, &new);
    assert_eq!(first.id, 0);
    assert_eq!(
        first.detail,
        DecisionDetail::Mulligan { mulligans_taken: 0 }
    );
    let starting = mettle_core::PlayerId(first.player);

    // The starting player mulligans and the other keeps; in a two-player
    // game the first mulligan costs a card (CR 103.5): one BottomCard
    // naming the hand's cards in order.
    apply(&mut old, &mut new, 1);
    assert_eq!(snapshot(&old, &new).id, 1);
    apply(&mut old, &mut new, 0);
    let bottom = snapshot(&old, &new);
    assert_eq!(bottom.id, 2);
    assert_eq!(
        bottom.detail,
        DecisionDetail::BottomCard {
            remaining: 1,
            cards: hand(&new, starting),
        }
    );

    // The starting player declares again: the same kind, player and labels
    // as the first decision, but another id and one mulligan taken, so the
    // snapshots differ.
    apply(&mut old, &mut new, 0);
    let again = snapshot(&old, &new);
    assert_eq!(
        (&again.tag, again.player, &again.labels),
        (&first.tag, first.player, &first.labels)
    );
    assert_eq!(again.id, 3);
    assert_eq!(
        again.detail,
        DecisionDetail::Mulligan { mulligans_taken: 1 }
    );
    assert_ne!(again, first);

    // Keep, then pass to the starting player's first main phase: Pass, then
    // each land in hand, by name (CR 305.1).
    apply(&mut old, &mut new, 0);
    let mut main = snapshot(&old, &new);
    while !(main.tag == "Priority" && new.state().turn().step() == mettle_core::Step::PrecombatMain)
    {
        apply(&mut old, &mut new, 0);
        main = snapshot(&old, &new);
    }
    let mut want = vec![ActionSnapshot::Pass];
    want.extend(
        hand(&new, starting)
            .into_iter()
            .map(ActionSnapshot::PlayLand),
    );
    assert_eq!(main.detail, DecisionDetail::Priority { actions: want });

    // Play the first land: now its mana ability is offered, by source name
    // and ability index (CR 605.3a).
    apply(&mut old, &mut new, 1);
    let tap = snapshot(&old, &new);
    let DecisionDetail::Priority { actions } = &tap.detail else {
        panic!("{tap:?}");
    };
    assert!(
        matches!(
            actions.as_slice(),
            [
                ActionSnapshot::Pass,
                ActionSnapshot::ActivateMana { ability: 0, .. }
            ]
        ),
        "{actions:?}"
    );
}
