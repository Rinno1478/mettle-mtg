//! Generated decks for comparison games, in new DefIds (see
//! [`crate::cards::E2_CARDS`] and [`crate::cards::E3_CARDS`]; the old engine
//! gets [`crate::cards::CardSets::old_ids`]).

use kiln_engine::rng::{GameRng, splitmix64};

/// A deck of `size` cards drawn from the six lands (new DefId 0 to 5) with a
/// stream of its own for seat `seat` of game `game_seed`.
pub fn land_deck(game_seed: u64, seat: usize, size: usize) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDEC0_0000 + seat as u64)));
    (0..size)
        .map(|_| u32::try_from(rng.index(6)).unwrap_or(0))
        .collect()
}

/// `size` cards: per card, below(1000) < land_permille picks one of the six
/// lands (index(6)), else one of the seven others (6 + index(7)). Its own
/// stream per seat: splitmix64(game_seed ^ (0xDEC1_0000 + seat)). New DefIds.
pub fn spell_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDEC1_0000 + seat as u64)));
    (0..size)
        .map(|_| {
            let i = if rng.below(1000) < land_permille {
                rng.index(6)
            } else {
                6 + rng.index(7)
            };
            u32::try_from(i).unwrap_or(0)
        })
        .collect()
}

/// `size` cards of the E3a pool ([`crate::cards::E3_CARDS`]). Per card:
/// below(1000) < land_permille picks index(6), else 6 + index(38). Its own
/// stream per seat: splitmix64(game_seed ^ (0xDEC3_0000 + seat)). New DefIds.
pub fn e3_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDEC3_0000 + seat as u64)));
    (0..size)
        .map(|_| {
            let i = if rng.below(1000) < land_permille {
                rng.index(6)
            } else {
                6 + rng.index(38)
            };
            u32::try_from(i).unwrap_or(0)
        })
        .collect()
}

/// The seed of seat `seat`'s AI in game `game_seed`, apart from the game's
/// stream: the old harness's formula (`mettle_sim::runner::policy_seed`, F1).
pub fn policy_seed(game_seed: u64, seat: usize) -> u64 {
    splitmix64(game_seed ^ splitmix64(0x00B0_11C1 + seat as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_decks_are_reproducible_per_seat() {
        let a = land_deck(3, 0, 40);
        assert_eq!(a, land_deck(3, 0, 40));
        assert_ne!(a, land_deck(3, 1, 40));
        assert_eq!(a.len(), 40);
        assert!(a.iter().all(|i| *i < 6));
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDEC0_0000));
        assert_eq!(u32::try_from(rng.index(6)).ok(), a.first().copied());
    }

    #[test]
    fn spell_decks_mix_lands_and_spells_per_seat() {
        let a = spell_deck(3, 1, 40, 450);
        assert_eq!(a, spell_deck(3, 1, 40, 450));
        assert_ne!(a, spell_deck(3, 0, 40, 450));
        assert_eq!(a.len(), 40);
        assert!(a.iter().all(|i| *i < 13));
        assert!(a.iter().any(|i| *i < 6) && a.iter().any(|i| *i >= 6));
        // The first card follows the formula.
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDEC1_0001));
        let first = if rng.below(1000) < 450 {
            rng.index(6)
        } else {
            6 + rng.index(7)
        };
        assert_eq!(u32::try_from(first).ok(), a.first().copied());
        // The two ends: all lands, no lands.
        assert!(spell_deck(3, 0, 40, 1000).iter().all(|i| *i < 6));
        assert!(spell_deck(3, 0, 40, 0).iter().all(|i| *i >= 6));
    }

    #[test]
    fn e3_decks_mix_lands_and_spells_per_seat() {
        let a = e3_deck(3, 1, 40, 450);
        assert_eq!(a, e3_deck(3, 1, 40, 450));
        assert_ne!(a, e3_deck(3, 0, 40, 450));
        assert_eq!(a.len(), 40);
        assert!(a.iter().all(|i| *i < 44));
        assert!(a.iter().any(|i| *i < 6) && a.iter().any(|i| *i >= 6));
        // The first card follows the formula.
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDEC3_0001));
        let first = if rng.below(1000) < 450 {
            rng.index(6)
        } else {
            6 + rng.index(38)
        };
        assert_eq!(u32::try_from(first).ok(), a.first().copied());
        // The two ends: all lands, no lands.
        assert!(e3_deck(3, 0, 40, 1000).iter().all(|i| *i < 6));
        let spells = e3_deck(3, 0, 400, 0);
        assert!(spells.iter().all(|i| (6..44).contains(i)));
        // Both ends of the spell range come up: Test Wall and Parity Pact.
        assert!(spells.contains(&6) && spells.contains(&43));
    }

    #[test]
    fn policy_seeds_follow_the_old_harness() {
        assert_eq!(policy_seed(5, 1), splitmix64(5 ^ splitmix64(0x00B0_11C2)));
        assert_ne!(policy_seed(5, 0), policy_seed(5, 1));
    }
}
