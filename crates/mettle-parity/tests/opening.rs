//! Setup and opening hands (F1, F2) against the old engine.

use mettle_parity::cards::card_sets;
use mettle_parity::decks::land_deck;
use mettle_types::PlayerId;

#[test]
fn starting_player_libraries_and_opening_hands_match_old_engine() {
    let sets = card_sets().unwrap_or_else(|e| panic!("{e}"));
    for players in 2..=5usize {
        for seed in 0..40u64 {
            let decks: Vec<Vec<u32>> = (0..players).map(|seat| land_deck(seed, seat, 40)).collect();
            let old = kiln_engine::Game::new(
                sets.old.clone(),
                &kiln_engine::GameSetup {
                    rules: kiln_engine::GameRules {
                        starting_life: 20,
                        starting_hand_size: 7,
                        max_hand_size: 7,
                        turn_limit: Some(10),
                        log_events: false,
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
                sets.new.clone(),
                &mettle_core::GameSetup {
                    rules: mettle_core::GameRules {
                        starting_life: 20,
                        starting_hand_size: 7,
                        max_hand_size: 7,
                    },
                    options: mettle_core::GameOptions {
                        log_events: false,
                        limits: mettle_core::GameLimits {
                            max_turns: Some(10),
                            ..mettle_core::GameLimits::default()
                        },
                    },
                    decks: decks
                        .iter()
                        .map(|d| d.iter().map(|i| mettle_core::DefId(*i)).collect())
                        .collect(),
                    seed,
                    first_player: None,
                    commanders: Vec::new(),
                },
            )
            .unwrap_or_else(|e| panic!("{e}"));

            let at = format!("{players} players, seed {seed}");
            assert_eq!(
                old.starting_player(),
                new.state().turn().starting_player(),
                "{at}"
            );
            for seat in 0..players {
                let p = PlayerId(u8::try_from(seat).unwrap_or_else(|e| panic!("{e}")));
                let old_names = |zone| -> Vec<String> {
                    old.objects_in(zone)
                        .iter()
                        .map(|id| old.object_name(*id).unwrap_or("?").to_owned())
                        .collect()
                };
                let new_names = |zone| -> Vec<String> {
                    new.state()
                        .zone(zone)
                        .iter()
                        .filter_map(|id| new.state().object(*id))
                        .map(|o| new.pool().card_name(o.card()).to_owned())
                        .collect()
                };
                assert_eq!(
                    old_names(kiln_engine::ZoneId::Hand(p)),
                    new_names(mettle_core::ZoneId::Hand(p)),
                    "{at}, hand of {p}"
                );
                // Libraries bottom first (the top is the last element in both).
                assert_eq!(
                    old_names(kiln_engine::ZoneId::Library(p)),
                    new_names(mettle_core::ZoneId::Library(p)),
                    "{at}, library of {p}"
                );
            }
        }
    }
}
