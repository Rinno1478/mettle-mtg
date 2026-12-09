//! Generated decks for comparison games.

use kiln_engine::rng::{GameRng, splitmix64};

/// A deck of `size` cards drawn from the six lands of [`crate::cards::LANDS`]
/// (DefId 0 to 5) with a stream of its own for seat `seat` of game
/// `game_seed`. Both engines take the same indices.
pub fn land_deck(game_seed: u64, seat: usize, size: usize) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDEC0_0000 + seat as u64)));
    (0..size)
        .map(|_| u32::try_from(rng.index(6)).unwrap_or(0))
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
    fn policy_seeds_follow_the_old_harness() {
        assert_eq!(policy_seed(5, 1), splitmix64(5 ^ splitmix64(0x00B0_11C2)));
        assert_ne!(policy_seed(5, 0), policy_seed(5, 1));
    }
}
