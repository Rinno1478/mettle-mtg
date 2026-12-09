//! Game randomness, reproducing the old engine's `GameRng` exactly: one
//! ChaCha8 stream per game, with sampling written here rather than borrowed
//! from `rand` (ADR-0005).

use std::hash::{Hash, Hasher};

use rand_chacha::ChaCha8Rng;
use rand_core::{Rng, SeedableRng};

/// The game's random stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRng {
    inner: ChaCha8Rng,
    seed: u64,
    /// Number of 64-bit draws taken.
    draws: u64,
}

impl GameRng {
    pub fn new(seed: u64) -> GameRng {
        GameRng {
            inner: ChaCha8Rng::seed_from_u64(seed),
            seed,
            draws: 0,
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.draws += 1;
        self.inner.next_u64()
    }

    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// Uniform integer in `0..n` (Lemire's nearly-divisionless method, unbiased).
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "below(0)");
        let threshold = n.wrapping_neg() % n;
        loop {
            let m = u128::from(self.next_u64()) * u128::from(n);
            if (m as u64) >= threshold {
                return (m >> 64) as u64;
            }
        }
    }

    /// Uniform index into a slice of length `len`.
    pub fn index(&mut self, len: usize) -> usize {
        usize::try_from(self.below(len as u64)).unwrap_or(0)
    }

    /// Fisher-Yates shuffle (CR 701.24a: a random order).
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.index(i + 1);
            items.swap(i, j);
        }
    }
}

/// The seed and the number of draws fix the position in the stream.
impl Hash for GameRng {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.seed.hash(state);
        self.draws.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::stable_hash;

    #[test]
    fn rng_hash_follows_the_stream_position() {
        let a = GameRng::new(7);
        let mut b = a.clone();
        assert_eq!(stable_hash(&a), stable_hash(&b));
        b.next_u64();
        assert_ne!(stable_hash(&a), stable_hash(&b));
        assert_eq!(b.draws(), 1);
    }
}
