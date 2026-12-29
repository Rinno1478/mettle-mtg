//! The stable state hash: FNV-1a 64-bit, little-endian for every integer
//! width, the same bytes as the old engine's `state.rs` (ADR-0005).

use std::hash::{Hash, Hasher};

/// Bumped whenever the hashed byte layout changes.
pub const STATE_HASH_VERSION: u32 = 13;

/// FNV-1a 64-bit hasher, identical across platforms and Rust versions.
#[derive(Debug, Clone, Copy)]
pub struct StableHasher(u64);

impl Default for StableHasher {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for StableHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn write_u8(&mut self, i: u8) {
        self.write(&[i]);
    }
    fn write_u16(&mut self, i: u16) {
        self.write(&i.to_le_bytes());
    }
    fn write_u32(&mut self, i: u32) {
        self.write(&i.to_le_bytes());
    }
    fn write_u64(&mut self, i: u64) {
        self.write(&i.to_le_bytes());
    }
    fn write_u128(&mut self, i: u128) {
        self.write(&i.to_le_bytes());
    }
    /// As eight bytes on every platform.
    fn write_usize(&mut self, i: usize) {
        self.write(&(i as u64).to_le_bytes());
    }
    fn write_i32(&mut self, i: i32) {
        self.write(&i.to_le_bytes());
    }
    fn write_i64(&mut self, i: i64) {
        self.write(&i.to_le_bytes());
    }
    fn write_i128(&mut self, i: i128) {
        self.write(&i.to_le_bytes());
    }
    // `write_i8`, `write_i16` and `write_isize` default to the unsigned
    // writes above, so they are little-endian too.
}

/// Hashes `value` with [`StableHasher`].
pub fn stable_hash<T: Hash + ?Sized>(value: &T) -> u64 {
    let mut h = StableHasher::default();
    value.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] // plan E4h's 13 (decided 14) keeps the extra combat phases still to come this turn (CR 500.8), the players dealt combat damage this turn (CR 510.2), the permissions to cast a card from a graveyard this turn (CR 601.3) and whether a spell was cast by one; plan E4g's 12 (decided 14) kept the count of commanders moved unasked (CR 903.9b), the object an effect moved its source to (CR 400.7j: any move of `place_as`, `sacrifice_all` or `discard_all`, a mana ability's cost among them), a pool's restricted-mana marks (CR 106.6), an uncounterable stack item (CR 101.2), the opening-hand task `Task::Pregame` (CR 103.6) and whether a source that left was tapped (CR 608.2h); plan E4f's 11 (decided 14) kept the commander table (CR 903); a spell cast from exile keeps its card's exile id (CR 733.1); plan E4e's 9 (decided 13) kept player rules, phased-out permanents, links, this turn's spells, copies of cards and a source's last known information (plan E4d's 8 kept the continuous effects, attachments and spell copies)
    fn the_state_hash_version_is_thirteen() {
        assert_eq!(STATE_HASH_VERSION, 13);
    }

    #[test]
    fn stable_hash_is_the_old_fnv1a() {
        assert_eq!(stable_hash(&0u8), 0xaf63_bd4c_8601_b7df);
    }

    /// FNV-1a over exactly these bytes.
    fn of_bytes(bytes: &[u8]) -> u64 {
        let mut h = StableHasher::default();
        h.write(bytes);
        h.finish()
    }

    #[test]
    fn every_integer_width_hashes_its_little_endian_bytes() {
        let x: u128 = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;
        assert_eq!(stable_hash(&(x as u8)), of_bytes(&(x as u8).to_le_bytes()));
        assert_eq!(
            stable_hash(&(x as u16)),
            of_bytes(&(x as u16).to_le_bytes())
        );
        assert_eq!(
            stable_hash(&(x as u32)),
            of_bytes(&(x as u32).to_le_bytes())
        );
        assert_eq!(
            stable_hash(&(x as u64)),
            of_bytes(&(x as u64).to_le_bytes())
        );
        assert_eq!(stable_hash(&x), of_bytes(&x.to_le_bytes()));
        assert_eq!(
            stable_hash(&(x as usize)),
            of_bytes(&(x as u64).to_le_bytes())
        );
        let y: i128 = -0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;
        assert_eq!(stable_hash(&(y as i8)), of_bytes(&(y as i8).to_le_bytes()));
        assert_eq!(
            stable_hash(&(y as i16)),
            of_bytes(&(y as i16).to_le_bytes())
        );
        assert_eq!(
            stable_hash(&(y as i32)),
            of_bytes(&(y as i32).to_le_bytes())
        );
        assert_eq!(
            stable_hash(&(y as i64)),
            of_bytes(&(y as i64).to_le_bytes())
        );
        assert_eq!(stable_hash(&y), of_bytes(&y.to_le_bytes()));
        assert_eq!(
            stable_hash(&(y as isize)),
            of_bytes(&(y as i64).to_le_bytes())
        );
    }
}
