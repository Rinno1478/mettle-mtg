#[test]
fn rng_streams_match_old_engine() {
    for seed in [0, 1, 42, 20_261_209, u64::MAX] {
        let mut o = kiln_engine::rng::GameRng::new(seed);
        let mut n = mettle_core::rng::GameRng::new(seed);
        for _ in 0..64 {
            assert_eq!(o.next_u64(), n.next_u64());
        }
        for len in [1usize, 2, 3, 5, 7, 100] {
            assert_eq!(o.index(len), n.index(len));
        }
        for len in [0usize, 1, 2, 40, 100] {
            let (mut a, mut b): (Vec<usize>, Vec<usize>) = ((0..len).collect(), (0..len).collect());
            o.shuffle(&mut a);
            n.shuffle(&mut b);
            assert_eq!(a, b);
        }
        assert_eq!(o.draws(), n.draws());
    }
}

#[test]
fn stable_hash_matches_old_engine() {
    for v in [0u64, 1, 42, u64::MAX] {
        assert_eq!(
            kiln_engine::state::stable_hash(&v),
            mettle_core::hash::stable_hash(&v)
        );
    }
    // The old hasher writes 128-bit integers in native order, which is the
    // same as mettle-core's little-endian on the machines both run on.
    for v in [0u128, 1, 42, u128::from(u64::MAX) + 1, u128::MAX] {
        assert_eq!(
            kiln_engine::state::stable_hash(&v),
            mettle_core::hash::stable_hash(&v)
        );
    }
    for v in [0i128, -1, 42, i128::MIN, i128::MAX] {
        assert_eq!(
            kiln_engine::state::stable_hash(&v),
            mettle_core::hash::stable_hash(&v)
        );
    }
}
