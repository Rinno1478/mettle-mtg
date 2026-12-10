use mettle_parity::cards::{E2_CARDS, card_sets};

#[test]
fn both_pools_hold_the_e2_cards_in_order() {
    let c = card_sets().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.new.len(), 13);
    for (i, name) in E2_CARDS.iter().enumerate() {
        assert_eq!(
            c.new
                .card_name(mettle_core::DefId(u32::try_from(i).unwrap_or(0))),
            *name
        );
        assert_eq!(&c.old.get(c.old_ids[i]).name, name);
    }
    assert_eq!(
        &E2_CARDS[..6],
        &[
            "Test Plains",
            "Test Island",
            "Test Swamp",
            "Test Mountain",
            "Test Forest",
            "Test Wastes"
        ]
    );
}

/// The new definitions come from the old ones: the same mana abilities (a
/// basic land's intrinsic one once, CR 305.6) and the same lands.
#[test]
fn both_pools_share_mana_abilities() {
    let c = card_sets().unwrap_or_else(|e| panic!("{e}"));
    for (i, name) in E2_CARDS.iter().enumerate() {
        let old = c.old.get(c.old_ids[i]);
        let new = c
            .new
            .get(mettle_core::DefId(u32::try_from(i).unwrap_or(0)))
            .front();
        let old_mana: Vec<(Vec<[u8; 6]>, bool)> = old
            .mana_abilities
            .iter()
            .map(|m| (m.bags.to_vec(), m.tap_only))
            .collect();
        let new_mana: Vec<(Vec<[u8; 6]>, bool)> = new
            .mana_abilities()
            .iter()
            .map(|m| (m.bags.to_vec(), m.tap_only))
            .collect();
        assert_eq!(old_mana, new_mana, "{name}");
        assert_eq!(
            old.type_line.has_type(mettle_types::CardType::Land),
            new.is_land(),
            "{name}"
        );
    }
}
