use mettle_parity::cards::{LANDS, land_sets};

#[test]
fn land_sets_share_ids_names_and_mana() {
    let sets = land_sets().unwrap_or_else(|e| panic!("{e}"));
    for (i, (name, _)) in LANDS.iter().enumerate() {
        let i = u32::try_from(i).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(sets.old.by_name(name), Some(kiln_engine::DefId(i)));
        assert_eq!(sets.new.by_name(name), Some(mettle_core::DefId(i)));
        let old: Vec<(Vec<[u8; 6]>, bool)> = sets
            .old
            .get(kiln_engine::DefId(i))
            .mana_abilities
            .iter()
            .map(|m| (m.bags.to_vec(), m.tap_only))
            .collect();
        let new: Vec<(Vec<[u8; 6]>, bool)> = sets
            .new
            .get(mettle_core::DefId(i))
            .front()
            .mana_abilities()
            .iter()
            .map(|m| (m.bags.to_vec(), m.tap_only))
            .collect();
        assert_eq!(old, new, "{name}");
    }
}
