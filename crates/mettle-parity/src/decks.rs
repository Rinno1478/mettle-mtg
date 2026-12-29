//! Generated decks for comparison games, in new DefIds (see
//! [`crate::cards::E2_CARDS`], [`crate::cards::E3_CARDS`],
//! [`crate::cards::E4A_CARDS`], [`crate::cards::E4B_CARDS`],
//! [`crate::cards::E4C_CARDS`], [`crate::cards::E4D_CARDS`],
//! [`crate::cards::E4E_CARDS`], [`crate::cards::E4F_CARDS`],
//! [`crate::cards::E4G_CARDS`] and [`crate::cards::E4H_CARDS`]; the old
//! engine gets [`crate::cards::CardSets::old_ids`]).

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

/// The nine lands of the E3b pool (new DefIds): the six E2 lands, Test Tomb
/// (52), Test Confluence (53) and Test Fetch (55).
pub const E3B_LANDS: [u32; 9] = [0, 1, 2, 3, 4, 5, 52, 53, 55];

/// The 50 other cards of the E3b pool, ascending: DefIds 6 to 58 without the
/// lands.
fn e3b_spells() -> Vec<u32> {
    (6..59).filter(|i| !E3B_LANDS.contains(i)).collect()
}

/// `size` cards of the E3b pool ([`crate::cards::E3B_CARDS`]). Per card:
/// below(1000) < land_permille picks `E3B_LANDS[index(9)]`, else one of the 50
/// others, ascending, by index(50). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE3B_0000 + seat)). New DefIds.
pub fn e3b_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE3B_0000 + seat as u64)));
    let spells = e3b_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E3B_LANDS[rng.index(E3B_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The 80 other cards of the E4a pool, ascending: DefIds 6 to 88 without the
/// lands.
fn e4a_spells() -> Vec<u32> {
    (6..89).filter(|i| !E3B_LANDS.contains(i)).collect()
}

/// Lands with `land_permille` from E3B_LANDS; spells from the other 80 cards.
/// `size` cards of the E4a pool ([`crate::cards::E4A_CARDS`]). Per card:
/// below(1000) < land_permille picks `E3B_LANDS[index(9)]`, else one of the
/// 80 others, ascending, by index(80). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE4A_0000 + seat)). New DefIds; no token.
pub fn e4a_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE4A_0000 + seat as u64)));
    let spells = e4a_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E3B_LANDS[rng.index(E3B_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The 98 other cards of the E4b pool, ascending: DefIds 6 to 106 without
/// the lands.
fn e4b_spells() -> Vec<u32> {
    (6..107).filter(|i| !E3B_LANDS.contains(i)).collect()
}

/// `size` cards of the E4b pool ([`crate::cards::E4B_CARDS`]): lands from
/// E3B_LANDS, spells from the other 98 cards. Per card: below(1000) <
/// land_permille picks `E3B_LANDS[index(9)]`, else one of the 98 others,
/// ascending, by index(98). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE4B_0000 + seat)). New DefIds; no token.
pub fn e4b_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE4B_0000 + seat as u64)));
    let spells = e4b_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E3B_LANDS[rng.index(E3B_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The ten lands of the E4c pool (new DefIds): E3b's nine and Test Tapland
/// (108).
pub const E4C_LANDS: [u32; 10] = [0, 1, 2, 3, 4, 5, 52, 53, 55, 108];

/// The 109 other cards of the E4c pool, ascending: DefIds 6 to 118 without
/// the lands.
fn e4c_spells() -> Vec<u32> {
    (6..119).filter(|i| !E4C_LANDS.contains(i)).collect()
}

/// `size` cards of the E4c pool ([`crate::cards::E4C_CARDS`]): lands from
/// E4C_LANDS, spells from the other 109 cards. Per card: below(1000) <
/// land_permille picks `E4C_LANDS[index(10)]`, else one of the 109 others,
/// ascending, by index(109). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE4C_0000 + seat)). New DefIds; no token.
pub fn e4c_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE4C_0000 + seat as u64)));
    let spells = e4c_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E4C_LANDS[rng.index(E4C_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The eleven lands of the E4d pool (new DefIds): E4c's ten and Test Crypt
/// (121).
pub const E4D_LANDS: [u32; 11] = [0, 1, 2, 3, 4, 5, 52, 53, 55, 108, 121];

/// The 120 other cards of the E4d pool, ascending: DefIds 6 to 130 without
/// the lands.
fn e4d_spells() -> Vec<u32> {
    (6..131).filter(|i| !E4D_LANDS.contains(i)).collect()
}

/// `size` cards of the E4d pool ([`crate::cards::E4D_CARDS`]): lands from
/// E4D_LANDS, spells from the other 120 cards. Per card: below(1000) <
/// land_permille picks `E4D_LANDS[index(11)]`, else one of the 120 others,
/// ascending, by index(120). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE4D_0000 + seat)). New DefIds; no token.
pub fn e4d_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE4D_0000 + seat as u64)));
    let spells = e4d_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E4D_LANDS[rng.index(E4D_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The 125 other cards of the E4e pool, ascending: DefIds 6 to 135 without
/// the lands, which are E4d's (no E4e card is a land).
fn e4e_spells() -> Vec<u32> {
    (6..136).filter(|i| !E4D_LANDS.contains(i)).collect()
}

/// `size` cards of the E4e pool ([`crate::cards::E4E_CARDS`]): lands from
/// E4D_LANDS, spells from the other 125 cards. Per card: below(1000) <
/// land_permille picks `E4D_LANDS[index(11)]`, else one of the 125 others,
/// ascending, by index(125). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE4E_0000 + seat)). New DefIds; no token.
pub fn e4e_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE4E_0000 + seat as u64)));
    let spells = e4e_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E4D_LANDS[rng.index(E4D_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// [`e3b_deck`] for the pool with Test Rod (DefId 59): of its spells, every
/// third is Test Rod and the next Test Wall, the target of its ability.
#[doc(hidden)]
pub fn e3b_rod_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    e3b_deck(game_seed, seat, size, land_permille)
        .into_iter()
        .enumerate()
        .map(|(i, card)| match (E3B_LANDS.contains(&card), i % 3) {
            (false, 0) => 59,
            (false, 1) => 6,
            _ => card,
        })
        .collect()
}

/// The seed of seat `seat`'s AI in game `game_seed`, apart from the game's
/// stream: the old harness's formula (`mettle_sim::runner::policy_seed`, F1).
pub fn policy_seed(game_seed: u64, seat: usize) -> u64 {
    splitmix64(game_seed ^ splitmix64(0x00B0_11C1 + seat as u64))
}

/// The twelve lands of the E4f pool (new DefIds): E4d's eleven and Test Tower
/// (140).
pub const E4F_LANDS: [u32; 12] = [0, 1, 2, 3, 4, 5, 52, 53, 55, 108, 121, 140];

/// The 126 other cards of the E4f decks, ascending: the 125 of E4e and Test
/// Guardianship (141). The four commander creatures (136 to 139) are in no
/// deck.
fn e4f_spells() -> Vec<u32> {
    let mut spells = e4e_spells();
    spells.push(141);
    spells
}

/// `size` cards of the E4f pool ([`crate::cards::E4F_CARDS`]): lands from
/// E4F_LANDS, spells from the other 126 cards. Per card: below(1000) <
/// land_permille picks `E4F_LANDS[index(12)]`, else one of the 126 others,
/// ascending, by index(126). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE4F_0000 + seat)). New DefIds; no token.
pub fn e4f_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE4F_0000 + seat as u64)));
    let spells = e4f_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E4F_LANDS[rng.index(E4F_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The eighteen lands of the E4g pool (new DefIds): E4f's twelve, then Test
/// Orchard (142), Test Cradle (143), Test Channel Grove (147), Test Channel
/// Shoal (148), Test Caverns (153) and Test Brass (154).
pub const E4G_LANDS: [u32; 18] = [
    0, 1, 2, 3, 4, 5, 52, 53, 55, 108, 121, 140, 142, 143, 147, 148, 153, 154,
];

/// The 134 other cards of the E4g decks, ascending: the 126 of E4f, then
/// the eight E4g cards that are no lands (144, 145, 146, 149, 150, 151, 152
/// and 155). The four commander creatures (136 to 139) are in no deck.
fn e4g_spells() -> Vec<u32> {
    let mut spells = e4f_spells();
    spells.extend((142..156).filter(|i| !E4G_LANDS.contains(i)));
    spells
}

/// `size` cards of the E4g pool ([`crate::cards::E4G_CARDS`]): lands from
/// E4G_LANDS, spells from the other 134 cards. Per card: below(1000) <
/// land_permille picks `E4G_LANDS[index(18)]`, else one of the 134 others,
/// ascending, by index(134). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE47_0000 + seat)). New DefIds; no token.
pub fn e4g_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE47_0000 + seat as u64)));
    let spells = e4g_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E4G_LANDS[rng.index(E4G_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The nineteen lands of the E4h pool (new DefIds): E4g's eighteen, then
/// Test Shock Grave (163).
pub const E4H_LANDS: [u32; 19] = [
    0, 1, 2, 3, 4, 5, 52, 53, 55, 108, 121, 140, 142, 143, 147, 148, 153, 154, 163,
];

/// The 144 other cards of the E4h decks, ascending: the 134 of E4g, then the
/// ten E4h cards that are no lands (156 to 162 and 164 to 166). The E4f
/// commander creatures (136 to 139) are in no deck; the E4h commanders
/// (plan E4h, decided 15) are.
fn e4h_spells() -> Vec<u32> {
    let mut spells = e4g_spells();
    spells.extend((156..167).filter(|i| !E4H_LANDS.contains(i)));
    spells
}

/// `size` cards of the E4h pool ([`crate::cards::E4H_CARDS`]): lands from
/// E4H_LANDS, spells from the other 144 cards. Per card: below(1000) <
/// land_permille picks `E4H_LANDS[index(19)]`, else one of the 144 others,
/// ascending, by index(144). Its own stream per seat:
/// splitmix64(game_seed ^ (0xDE48_0000 + seat)). New DefIds; no token.
pub fn e4h_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xDE48_0000 + seat as u64)));
    let spells = e4h_spells();
    (0..size)
        .map(|_| {
            if rng.below(1000) < land_permille {
                E4H_LANDS[rng.index(E4H_LANDS.len())]
            } else {
                spells[rng.index(spells.len())]
            }
        })
        .collect()
}

/// The commanders of seat `seat` in an E4h game (new DefIds; plan E4h,
/// decided 15): none, Test Blossom (156), the partners Test Triton and Test
/// Weaver (159 and 157) or the partners Test Seeker and Test Partner Red
/// (158 and 138), by index(4) of the stream splitmix64(game_seed ^
/// (0xC480_0000 + seat)).
pub fn e4h_commanders(game_seed: u64, seat: usize) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xC480_0000 + seat as u64)));
    match rng.index(4) {
        0 => Vec::new(),
        1 => vec![156],
        2 => vec![159, 157],
        _ => vec![158, 138],
    }
}

/// The commanders of seat `seat` in an E4f game (new DefIds): none, Test
/// Commander (136), Test Titan (137) or the partners (138 and 139), by
/// index(4) of the stream splitmix64(game_seed ^ (0xC4F0_0000 + seat)).
pub fn e4f_commanders(game_seed: u64, seat: usize) -> Vec<u32> {
    let mut rng = GameRng::new(splitmix64(game_seed ^ (0xC4F0_0000 + seat as u64)));
    match rng.index(4) {
        0 => Vec::new(),
        1 => vec![136],
        2 => vec![137],
        _ => vec![138, 139],
    }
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
    fn e3b_decks_draw_lands_and_spells_from_the_e3b_pool() {
        let a = e3b_deck(3, 1, 400, 450);
        assert_eq!(a, e3b_deck(3, 1, 400, 450));
        assert_ne!(a, e3b_deck(3, 0, 400, 450));
        assert_eq!(a.len(), 400);
        assert!(a.iter().all(|i| *i < 59));
        // Lands are the nine of the pool, and each of them comes up.
        let lands: Vec<u32> = a
            .iter()
            .copied()
            .filter(|i| E3B_LANDS.contains(i))
            .collect();
        assert!(E3B_LANDS.iter().all(|l| lands.contains(l)));
        assert!(a.iter().any(|i| !E3B_LANDS.contains(i)));
        // The first card follows the formula (the seed of seat 1).
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE3B_0001));
        let first = if rng.below(1000) < 450 {
            E3B_LANDS[rng.index(9)]
        } else {
            e3b_spells()[rng.index(50)]
        };
        assert_eq!(Some(first), a.first().copied());
        // The two ends: all lands, no lands.
        assert!(
            e3b_deck(3, 0, 40, 1000)
                .iter()
                .all(|i| E3B_LANDS.contains(i))
        );
        let spells = e3b_deck(3, 0, 800, 0);
        assert!(
            spells
                .iter()
                .all(|i| (6..59).contains(i) && !E3B_LANDS.contains(i))
        );
        // The ends of the spell range and the new cards come up: Test Wall,
        // Test Split Second, Test Will, Test Signet.
        assert!([6, 58, 44, 54].iter().all(|i| spells.contains(i)));
        assert_eq!(e3b_spells().len(), 50);
    }

    #[test] // decided 2
    fn e4a_decks_draw_lands_and_spells_from_the_e4a_pool() {
        let a = e4a_deck(3, 1, 800, 450);
        assert_eq!(a, e4a_deck(3, 1, 800, 450));
        assert_ne!(a, e4a_deck(3, 0, 800, 450));
        assert_eq!(a.len(), 800);
        assert!(a.iter().all(|i| *i < 89));
        // Lands are the nine of E3b's, and each of them comes up.
        let lands: Vec<u32> = a
            .iter()
            .copied()
            .filter(|i| E3B_LANDS.contains(i))
            .collect();
        assert!(E3B_LANDS.iter().all(|l| lands.contains(l)));
        // The first card follows the formula (the seed of seat 1).
        let spells: Vec<u32> = (6..89).filter(|i| !E3B_LANDS.contains(i)).collect();
        assert_eq!(spells.len(), 80);
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE4A_0001));
        let first = if rng.below(1000) < 450 {
            E3B_LANDS[rng.index(9)]
        } else {
            spells[rng.index(80)]
        };
        assert_eq!(Some(first), a.first().copied());
        // The two ends: all lands, no lands.
        assert!(
            e4a_deck(3, 0, 40, 1000)
                .iter()
                .all(|i| E3B_LANDS.contains(i))
        );
        let drawn = e4a_deck(3, 0, 2000, 0);
        assert!(drawn.iter().all(|i| spells.contains(i)));
        // The ends of the spell range and the new cards come up: Test Wall,
        // Test Split Second, Test Bear, Test Champion, Test Hexproof Bear,
        // Test Paladin.
        assert!([6, 58, 59, 75, 76, 88].iter().all(|i| drawn.contains(i)));
        // Not the E3b decks' stream.
        assert_ne!(e4a_deck(3, 1, 40, 450), e3b_deck(3, 1, 40, 450));
    }

    #[test] // plan E4b, decided 2
    fn e4b_decks_draw_lands_and_spells_from_the_e4b_pool() {
        let a = e4b_deck(3, 1, 800, 450);
        assert_eq!(a, e4b_deck(3, 1, 800, 450));
        assert_ne!(a, e4b_deck(3, 0, 800, 450));
        assert_eq!(a.len(), 800);
        assert!(a.iter().all(|i| *i < 107));
        // Lands are the nine of E3b's, and each of them comes up.
        let lands: Vec<u32> = a
            .iter()
            .copied()
            .filter(|i| E3B_LANDS.contains(i))
            .collect();
        assert!(E3B_LANDS.iter().all(|l| lands.contains(l)));
        // The first card follows the formula (the seed of seat 1).
        let spells: Vec<u32> = (6..107).filter(|i| !E3B_LANDS.contains(i)).collect();
        assert_eq!(spells.len(), 98);
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE4B_0001));
        let first = if rng.below(1000) < 450 {
            E3B_LANDS[rng.index(9)]
        } else {
            spells[rng.index(98)]
        };
        assert_eq!(Some(first), a.first().copied());
        // The two ends: all lands, no lands.
        assert!(
            e4b_deck(3, 0, 40, 1000)
                .iter()
                .all(|i| E3B_LANDS.contains(i))
        );
        let drawn = e4b_deck(3, 0, 2000, 0);
        assert!(drawn.iter().all(|i| spells.contains(i)));
        // The ends of the spell range and the new cards come up: Test Wall,
        // Test Paladin, Test Watcher, Test Muster, Test Blood, Parity Bloom.
        assert!([6, 88, 89, 101, 105, 106].iter().all(|i| drawn.contains(i)));
        // Not the E4a decks' stream.
        assert_ne!(e4b_deck(3, 1, 40, 450), e4a_deck(3, 1, 40, 450));
    }

    #[test] // plan E4c, decided 2
    fn e4c_decks_are_deterministic_and_use_the_new_cards() {
        let a = e4c_deck(3, 1, 800, 450);
        assert_eq!(a, e4c_deck(3, 1, 800, 450));
        assert_ne!(a, e4c_deck(3, 0, 800, 450));
        assert_eq!(a.len(), 800);
        assert!(a.iter().all(|i| *i < 119));
        // The lands are E3b's nine and Test Tapland (108).
        assert_eq!(E4C_LANDS, [0, 1, 2, 3, 4, 5, 52, 53, 55, 108]);
        let spells: Vec<u32> = (6..119).filter(|i| !E4C_LANDS.contains(i)).collect();
        assert_eq!(spells.len(), 109);
        assert_eq!(e4c_spells(), spells);
        // The first card follows the formula (the seed of seat 1).
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE4C_0001));
        let first = if rng.below(1000) < 450 {
            E4C_LANDS[rng.index(10)]
        } else {
            spells[rng.index(109)]
        };
        assert_eq!(Some(first), a.first().copied());
        // The two ends: all lands, no lands.
        let lands = e4c_deck(3, 0, 400, 1000);
        assert!(lands.iter().all(|i| E4C_LANDS.contains(i)));
        assert!(E4C_LANDS.iter().all(|l| lands.contains(l)));
        assert!(e4c_deck(3, 0, 400, 0).iter().all(|i| spells.contains(i)));
        // In the decks of 1,000 seeds, each of the 12 E4c cards (107 to 118)
        // comes up at least once.
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..1000 {
            seen.extend(e4c_deck(seed, 0, 40, 400).into_iter().filter(|i| *i >= 107));
        }
        assert_eq!(seen, (107..119).collect());
        // Not the E4b decks' stream.
        assert_ne!(e4c_deck(3, 1, 40, 450), e4b_deck(3, 1, 40, 450));
    }

    #[test] // plan E4d, decided 2
    fn e4d_decks_are_deterministic_and_use_the_new_cards() {
        let a = e4d_deck(3, 1, 800, 450);
        assert_eq!(a, e4d_deck(3, 1, 800, 450));
        assert_ne!(a, e4d_deck(3, 0, 800, 450));
        assert_eq!(a.len(), 800);
        assert!(a.iter().all(|i| *i < 131));
        // The lands are E4c's ten and Test Crypt (121).
        assert_eq!(E4D_LANDS, [0, 1, 2, 3, 4, 5, 52, 53, 55, 108, 121]);
        let spells: Vec<u32> = (6..131).filter(|i| !E4D_LANDS.contains(i)).collect();
        assert_eq!(spells.len(), 120);
        assert_eq!(e4d_spells(), spells);
        // The first card follows the formula (the seed of seat 1).
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE4D_0001));
        let first = if rng.below(1000) < 450 {
            E4D_LANDS[rng.index(11)]
        } else {
            spells[rng.index(120)]
        };
        assert_eq!(Some(first), a.first().copied());
        // The two ends: all lands, no lands.
        let lands = e4d_deck(3, 0, 400, 1000);
        assert!(lands.iter().all(|i| E4D_LANDS.contains(i)));
        assert!(E4D_LANDS.iter().all(|l| lands.contains(l)));
        assert!(e4d_deck(3, 0, 400, 0).iter().all(|i| spells.contains(i)));
        // In the decks of 1,000 seeds, each of the 12 E4d cards (119 to 130)
        // comes up at least once, Test Crypt (121) as a land.
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..1000 {
            seen.extend(e4d_deck(seed, 0, 40, 400).into_iter().filter(|i| *i >= 119));
        }
        assert_eq!(seen, (119..131).collect());
        // Not the E4c decks' stream.
        assert_ne!(e4d_deck(3, 1, 40, 450), e4c_deck(3, 1, 40, 450));
    }

    #[test]
    fn rod_decks_hold_the_rod_and_the_wall() {
        let a = e3b_rod_deck(5, 0, 400, 400);
        assert_eq!(a, e3b_rod_deck(5, 0, 400, 400));
        assert_eq!(a.len(), 400);
        assert!(a.iter().all(|i| *i < 60));
        assert!(a.contains(&59) && a.contains(&6));
        // Lands stay as `e3b_deck` drew them.
        let plain = e3b_deck(5, 0, 400, 400);
        for (x, y) in a.iter().zip(&plain) {
            if E3B_LANDS.contains(y) {
                assert_eq!(x, y);
            }
        }
    }

    #[test]
    fn policy_seeds_follow_the_old_harness() {
        assert_eq!(policy_seed(5, 1), splitmix64(5 ^ splitmix64(0x00B0_11C2)));
        assert_ne!(policy_seed(5, 0), policy_seed(5, 1));
    }

    #[test] // plan E4e, decided 2
    fn e4e_decks_are_deterministic_and_use_the_new_cards() {
        let a = e4e_deck(3, 1, 800, 450);
        assert_eq!(a, e4e_deck(3, 1, 800, 450));
        assert_ne!(a, e4e_deck(3, 0, 800, 450));
        assert_ne!(e4e_deck(3, 1, 40, 450), e4d_deck(3, 1, 40, 450));
        // The first card follows the formula (the seed of seat 1).
        let spells: Vec<u32> = (6..136).filter(|i| !E4D_LANDS.contains(i)).collect();
        assert_eq!(e4e_spells(), spells);
        assert_eq!(spells.len(), 125);
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE4E_0001));
        let first = if rng.below(1000) < 450 {
            E4D_LANDS[rng.index(11)]
        } else {
            spells[rng.index(125)]
        };
        assert_eq!(Some(first), a.first().copied());
        assert!(
            e4e_deck(3, 0, 400, 1000)
                .iter()
                .all(|i| E4D_LANDS.contains(i))
        );
        assert!(e4e_deck(3, 0, 400, 0).iter().all(|i| spells.contains(i)));
        // In the decks of 1,000 seeds, each of the 5 E4e cards (131 to 135)
        // comes up.
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..1000 {
            seen.extend(e4e_deck(seed, 0, 40, 400).into_iter().filter(|i| *i >= 131));
        }
        assert_eq!(
            seen.into_iter().collect::<Vec<_>>(),
            [131, 132, 133, 134, 135]
        );
    }

    #[test] // plan E4f, decided 2
    fn e4f_decks_are_deterministic_and_use_the_new_cards() {
        let a = e4f_deck(3, 1, 800, 450);
        assert_eq!(a, e4f_deck(3, 1, 800, 450));
        assert_ne!(a, e4f_deck(3, 0, 800, 450));
        assert_ne!(e4f_deck(3, 1, 40, 450), e4e_deck(3, 1, 40, 450));
        assert_eq!(E4F_LANDS, [0, 1, 2, 3, 4, 5, 52, 53, 55, 108, 121, 140]);
        // E4e's 125 other cards and Test Guardianship (141).
        let mut spells: Vec<u32> = (6..136).filter(|i| !E4D_LANDS.contains(i)).collect();
        spells.push(141);
        assert_eq!(e4f_spells(), spells);
        assert_eq!(spells.len(), 126);
        // The first card follows the formula (the seed of seat 1).
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE4F_0001));
        let first = if rng.below(1000) < 450 {
            E4F_LANDS[rng.index(12)]
        } else {
            spells[rng.index(126)]
        };
        assert_eq!(Some(first), a.first().copied());
        assert!(
            e4f_deck(3, 0, 400, 1000)
                .iter()
                .all(|i| E4F_LANDS.contains(i))
        );
        assert!(e4f_deck(3, 0, 400, 0).iter().all(|i| spells.contains(i)));
        // The commander creatures (136 to 139) are never in a deck; Test
        // Tower and Test Guardianship come up.
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..1000 {
            seen.extend(e4f_deck(seed, 0, 40, 400).into_iter().filter(|i| *i >= 136));
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [140, 141]);
    }

    #[test] // plan E4g, decided 2
    fn e4g_decks_are_deterministic_and_use_the_new_cards() {
        let a = e4g_deck(3, 1, 800, 450);
        assert_eq!(a, e4g_deck(3, 1, 800, 450));
        assert_ne!(a, e4g_deck(3, 0, 800, 450));
        assert_ne!(e4g_deck(3, 1, 40, 450), e4f_deck(3, 1, 40, 450));
        // E4f's twelve lands and the six E4g lands.
        assert_eq!(
            E4G_LANDS,
            [
                0, 1, 2, 3, 4, 5, 52, 53, 55, 108, 121, 140, 142, 143, 147, 148, 153, 154
            ]
        );
        // E4f's 126 other cards and the eight E4g cards that are no lands.
        let mut spells: Vec<u32> = (6..136).filter(|i| !E4D_LANDS.contains(i)).collect();
        spells.extend([141, 144, 145, 146, 149, 150, 151, 152, 155]);
        assert_eq!(e4g_spells(), spells);
        assert_eq!(spells.len(), 134);
        // The first card follows the formula (the seed of seat 1).
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE47_0001));
        let first = if rng.below(1000) < 450 {
            E4G_LANDS[rng.index(18)]
        } else {
            spells[rng.index(134)]
        };
        assert_eq!(Some(first), a.first().copied());
        let lands = e4g_deck(3, 0, 400, 1000);
        assert!(lands.iter().all(|i| E4G_LANDS.contains(i)));
        assert!(E4G_LANDS.iter().all(|l| lands.contains(l)));
        assert!(e4g_deck(3, 0, 400, 0).iter().all(|i| spells.contains(i)));
        // The commander creatures (136 to 139) are never in a deck; every
        // E4g card comes up.
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..1000 {
            seen.extend(e4g_deck(seed, 0, 40, 400).into_iter().filter(|i| *i >= 136));
        }
        let mut expected: Vec<u32> = vec![140, 141];
        expected.extend(142..156);
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), expected);
    }

    #[test] // plan E4h, decided 15
    fn e4h_decks_are_deterministic_and_use_the_new_cards() {
        let a = e4h_deck(3, 1, 800, 450);
        assert_eq!(a, e4h_deck(3, 1, 800, 450));
        assert_ne!(a, e4h_deck(3, 0, 800, 450));
        assert_ne!(e4h_deck(3, 1, 40, 450), e4g_deck(3, 1, 40, 450));
        // E4g's eighteen lands and Test Shock Grave (163).
        let mut lands = E4G_LANDS.to_vec();
        lands.push(163);
        assert_eq!(E4H_LANDS[..], lands[..]);
        // E4g's 134 other cards and the ten E4h cards that are no lands.
        let mut spells = e4g_spells();
        spells.extend([156, 157, 158, 159, 160, 161, 162, 164, 165, 166]);
        assert_eq!(e4h_spells(), spells);
        assert_eq!(spells.len(), 144);
        // The first card follows the formula (the seed of seat 1).
        let mut rng = GameRng::new(splitmix64(3 ^ 0xDE48_0001));
        let first = if rng.below(1000) < 450 {
            E4H_LANDS[rng.index(19)]
        } else {
            spells[rng.index(144)]
        };
        assert_eq!(Some(first), a.first().copied());
        let all_lands = e4h_deck(3, 0, 400, 1000);
        assert!(all_lands.iter().all(|i| E4H_LANDS.contains(i)));
        assert!(E4H_LANDS.iter().all(|l| all_lands.contains(l)));
        assert!(e4h_deck(3, 0, 400, 0).iter().all(|i| spells.contains(i)));
        // The E4f commander creatures (136 to 139) are never in a deck;
        // every E4h card comes up.
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..1000 {
            seen.extend(e4h_deck(seed, 0, 40, 400).into_iter().filter(|i| *i >= 136));
        }
        let mut expected: Vec<u32> = vec![140, 141];
        expected.extend(142..167);
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), expected);
    }

    #[test] // plan E4h, decided 15
    fn e4h_commanders_cover_the_four_shapes() {
        let shapes: [&[u32]; 4] = [&[], &[156], &[159, 157], &[158, 138]];
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..100 {
            for seat in 0..4 {
                let mut rng = GameRng::new(splitmix64(seed ^ (0xC480_0000 + seat as u64)));
                let shape = rng.index(4);
                assert_eq!(e4h_commanders(seed, seat), shapes[shape]);
                seen.insert(shape);
            }
        }
        assert_eq!(seen.len(), 4);
    }

    #[test] // plan E4f, decided 2
    fn e4f_commanders_follow_the_formula() {
        let shapes: [&[u32]; 4] = [&[], &[136], &[137], &[138, 139]];
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..100 {
            for seat in 0..4 {
                let mut rng = GameRng::new(splitmix64(seed ^ (0xC4F0_0000 + seat as u64)));
                let shape = rng.index(4);
                assert_eq!(e4f_commanders(seed, seat), shapes[shape]);
                seen.insert(shape);
            }
        }
        assert_eq!(seen.len(), 4);
    }
}
