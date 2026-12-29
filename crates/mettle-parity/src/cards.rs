//! The cards for both engines. E2: the old engine's synthetic definitions,
//! compiled once more by mettle-core. E3a: those, then made-up IR cards from
//! the synthetic YAML, built by each engine from the same YAML. E4a: the old
//! test set's creatures join the cards taken from the old definitions, and
//! each pool adds the tokens its cards create. E4b: more made-up cards with
//! triggered abilities, and Parity Bloom (`cards/bloom.yaml`). E4c: made-up
//! cards with replacement effects and rule-modifying static abilities. E4d:
//! made-up cards with continuous effects (layers), attachments and copies.
//! E4e: made-up cards with player rules and remembered exile.
//! E4f: made-up commanders, Test Tower and Test Guardianship. E4g: made-up
//! cards with the mana and land mechanisms of the verified decks
//! (`tests/fixtures/synthetic-mana-cards.yaml`). E4h: made-up cards with the
//! commander and combat mechanisms of the verified decks
//! (`tests/fixtures/synthetic-combat-cards.yaml`).

use std::sync::Arc;

use mettle_cards::defs::{SyntheticCard, parse_synthetic};
use mettle_cards::ir::Ability;
use mettle_core::{CardInput, FaceInput, Layout};
use mettle_types::CardType;

use crate::real::RealDeck;

/// The E2 cards (decision 1); new DefId i is E2_CARDS[i]. Six lands, Test Wall
/// (a defender never offered as an attacker, CR 702.3b) and six spells, all
/// from the old engine's `CardPool::test_set()`.
pub const E2_CARDS: [&str; 13] = [
    "Test Plains",
    "Test Island",
    "Test Swamp",
    "Test Mountain",
    "Test Forest",
    "Test Wastes",
    "Test Wall",
    "Test Bolt",
    "Test Blast",
    "Test Murder",
    "Test Insight",
    "Test Study",
    "Test Renewal",
];

/// Both engines' card pools.
#[derive(Debug, Clone)]
pub struct CardSets {
    pub old: Arc<kiln_engine::CardPool>,
    pub new: Arc<mettle_core::CardPool>,
    /// The old DefId of new DefId i.
    pub old_ids: Vec<kiln_engine::DefId>,
    /// The verified decks of the real card sets
    /// ([`crate::real::real_cards`]); empty for synthetic sets.
    pub decks: Vec<RealDeck>,
}

/// Both pools; the new one is built from the old test set's definitions
/// (characteristics and IR) of E2_CARDS, so both run the same cards.
pub fn card_sets() -> Result<CardSets, String> {
    let old = kiln_engine::CardPool::test_set();
    let mut old_ids = Vec::with_capacity(E2_CARDS.len());
    let mut inputs = Vec::with_capacity(E2_CARDS.len());
    for name in E2_CARDS {
        let id = old
            .by_name(name)
            .ok_or_else(|| format!("the old test set has no {name:?}"))?;
        old_ids.push(id);
        inputs.push(new_input(old.get(id))?);
    }
    let new = mettle_core::CardPool::from_inputs(&inputs).map_err(|e| e.to_string())?;
    Ok(CardSets {
        old: Arc::new(old),
        new: Arc::new(new),
        old_ids,
        decks: Vec::new(),
    })
}

/// The E3a cards (plan E3a, decided 2); new and old DefId i is E3_CARDS[i]:
/// the E2 cards (0 to 12), 29 cards of `tests/fixtures/synthetic-ir-cards.yaml`
/// in the file's order (13 to 41), and the two cards only parity uses, from
/// `cards/escapes.yaml` (42 and 43).
pub const E3_CARDS: [&str; 44] = [
    "Test Plains",
    "Test Island",
    "Test Swamp",
    "Test Mountain",
    "Test Forest",
    "Test Wastes",
    "Test Wall",
    "Test Bolt",
    "Test Blast",
    "Test Murder",
    "Test Insight",
    "Test Study",
    "Test Renewal",
    "Test Tutor",
    "Test Land Seeker",
    "Test Seal",
    "Test Scry",
    "Test Ponder",
    "Test Brainstorm",
    "Test Windfall",
    "Test Exile",
    "Test Ritual",
    "Test Prism",
    "Test Tax",
    "Test Consult",
    "Test Gamble",
    "Test Purge",
    "Test Mind Rot",
    "Test Ascension",
    "Test Reckoning",
    "Test Bounce",
    "Test Bargain",
    "Test Seer",
    "Test Sign",
    "Test Charm",
    "Test Command",
    "Test Counterspell",
    "Test Pierce",
    "Test Enchantment",
    "Test Blade",
    "Test Reversal",
    "Test Tuck",
    "Parity Doomsday",
    "Parity Pact",
];

/// The E3b cards (plan E3b, decided 2); new and old DefId i is E3B_CARDS[i]:
/// the E3a cards (0 to 43), then 15 cards of
/// `tests/fixtures/synthetic-ir-cards.yaml` in the file's order (44 to 58).
pub const E3B_CARDS: [&str; 59] = [
    "Test Plains",
    "Test Island",
    "Test Swamp",
    "Test Mountain",
    "Test Forest",
    "Test Wastes",
    "Test Wall",
    "Test Bolt",
    "Test Blast",
    "Test Murder",
    "Test Insight",
    "Test Study",
    "Test Renewal",
    "Test Tutor",
    "Test Land Seeker",
    "Test Seal",
    "Test Scry",
    "Test Ponder",
    "Test Brainstorm",
    "Test Windfall",
    "Test Exile",
    "Test Ritual",
    "Test Prism",
    "Test Tax",
    "Test Consult",
    "Test Gamble",
    "Test Purge",
    "Test Mind Rot",
    "Test Ascension",
    "Test Reckoning",
    "Test Bounce",
    "Test Bargain",
    "Test Seer",
    "Test Sign",
    "Test Charm",
    "Test Command",
    "Test Counterspell",
    "Test Pierce",
    "Test Enchantment",
    "Test Blade",
    "Test Reversal",
    "Test Tuck",
    "Parity Doomsday",
    "Parity Pact",
    "Test Will",
    "Test Probe",
    "Test Flare",
    "Test Fireball",
    "Test Offering",
    "Test Volley",
    "Test Rock",
    "Test Petal",
    "Test Tomb",
    "Test Confluence",
    "Test Signet",
    "Test Fetch",
    "Test Totem",
    "Test Kicker Bolt",
    "Test Split Second",
];

/// The E4a cards after the E3b ones (plan E4a, decided 2): the 17 creatures
/// of the old engine's `CardPool::test_set()` the E3b pool lacks, in its
/// order (59 to 75), then 13 cards of `tests/fixtures/synthetic-ir-cards.yaml`
/// in the file's order (76 to 88).
const E4A_ADDED: [&str; 30] = [
    "Test Bear",
    "Test Ogre",
    "Test Bird",
    "Test Archer",
    "Test Knight",
    "Test Duelist",
    "Test Assassin",
    "Test Vampire",
    "Test Rhino",
    "Test Sentry",
    "Test Raider",
    "Test Brute",
    "Test Wurm",
    "Test Drake",
    "Test Golem",
    "Test Elf",
    "Test Champion",
    "Test Hexproof Bear",
    "Test Shroud Bear",
    "Test Flash Bear",
    "Test Guardian",
    "Test Prism Bird",
    "Test Pinger",
    "Test Treasure Maker",
    "Test Clue Maker",
    "Test Beast Gift",
    "Test Growth Counter",
    "Test Wither",
    "Test Battery",
    "Test Paladin",
];

/// Decided 2: new DefId i is E4A_CARDS[i] (E3B_CARDS, the 17 test-set creatures, the 13 synthetic cards).
/// The token definitions the cards create follow them in each pool, so the
/// old DefIds of the cards after the first token maker differ
/// ([`CardSets::old_ids`]).
pub const E4A_CARDS: [&str; 89] = {
    let mut cards = [""; 89];
    let mut i = 0;
    while i < E3B_CARDS.len() {
        cards[i] = E3B_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4A_ADDED.len() {
        cards[E3B_CARDS.len() + j] = E4A_ADDED[j];
        j += 1;
    }
    cards
};

/// The E4b cards after the E4a ones (plan E4b, decided 2): 17 cards of
/// `tests/fixtures/synthetic-ir-cards.yaml` (89 to 105), then Parity Bloom
/// of `cards/bloom.yaml` (106).
const E4B_ADDED: [&str; 18] = [
    "Test Watcher",
    "Test Leech",
    "Test Herald",
    "Test Breaker",
    "Test Martyr",
    "Test Mourner",
    "Test Tactician",
    "Test Archer Lord",
    "Test Pact",
    "Test Drain",
    "Test Bonder",
    "Test Hoarder",
    "Test Muster",
    "Test Warden",
    "Test Mirror",
    "Test Bond",
    "Test Blood",
    "Parity Bloom",
];

/// Decided 2: new DefId i is E4B_CARDS[i] (E4A_CARDS, 17 synthetic cards, Parity Bloom).
/// The token definitions follow them in each pool, as in [`E4A_CARDS`]: the
/// old pool puts Zombie Army Token right after Test Muster.
pub const E4B_CARDS: [&str; 107] = {
    let mut cards = [""; 107];
    let mut i = 0;
    while i < E4A_CARDS.len() {
        cards[i] = E4A_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4B_ADDED.len() {
        cards[E4A_CARDS.len() + j] = E4B_ADDED[j];
        j += 1;
    }
    cards
};

/// The E4c cards after the E4b ones (plan E4c, decided 2): 12 cards of
/// `tests/fixtures/synthetic-ir-cards.yaml` in the file's order (107 to 118),
/// with replacement effects and rule-modifying static abilities. None of
/// them creates a token.
const E4C_ADDED: [&str; 12] = [
    "Test Decay",
    "Test Tapland",
    "Test Frost Orb",
    "Test Thief",
    "Test Maniac",
    "Test Abstainer",
    "Test Vault",
    "Test Diamond",
    "Test Hoard Seer",
    "Test Orb",
    "Test Abolisher",
    "Test Ballista",
];

/// Decided 2: new DefId i is E4C_CARDS[i] (E4B_CARDS, then 12 synthetic cards).
/// The token definitions follow them in each pool, as in [`E4B_CARDS`]: the
/// old pool's are where E4b's are, so the old DefId of each of the 12 E4c
/// cards is four past its index.
pub const E4C_CARDS: [&str; 119] = {
    let mut cards = [""; 119];
    let mut i = 0;
    while i < E4B_CARDS.len() {
        cards[i] = E4B_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4C_ADDED.len() {
        cards[E4B_CARDS.len() + j] = E4C_ADDED[j];
        j += 1;
    }
    cards
};

/// The E4d cards after the E4c ones (plan E4d, decided 2): 12 cards of
/// `tests/fixtures/synthetic-ir-cards.yaml` in the file's order (119 to 130),
/// with continuous effects, layers, attachments and copies. Test Reflection
/// is the one that makes a token, a copy of a creature (the shared "Copy
/// token" definition, decided 2).
const E4D_ADDED: [&str; 12] = [
    "Test Growth",
    "Test Moon",
    "Test Crypt",
    "Test Humbler",
    "Test Opal",
    "Test Anthem",
    "Test Reflection",
    "Test Echo Mage",
    "Test Usurper",
    "Test Blessing",
    "Test Sword",
    "Test Rally",
];

/// Decided 2: new DefId i is E4D_CARDS[i] (E4C_CARDS, then 12 synthetic
/// cards). The token definitions follow them in each pool: mettle-core's
/// Treasure, Clue, Beast Token, Zombie Army Token and Copy token after the
/// 131 cards, the old engine's each right after the first card that makes
/// it (K8, N14), the Copy token after Test Reflection.
pub const E4D_CARDS: [&str; 131] = {
    let mut cards = [""; 131];
    let mut i = 0;
    while i < E4C_CARDS.len() {
        cards[i] = E4C_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4D_ADDED.len() {
        cards[E4C_CARDS.len() + j] = E4D_ADDED[j];
        j += 1;
    }
    cards
};

/// The E4e cards after the E4d ones (plan E4e, decided 2): 5 cards of
/// `tests/fixtures/synthetic-ir-cards.yaml` in the file's order (131 to 135),
/// with player rules, phasing, remembered exile and card copies, controlled
/// searches and entering as a copy. None makes a token.
const E4E_ADDED: [&str; 5] = [
    "Test Sentinel",
    "Test Scepter",
    "Test Mimic",
    "Test Overseer",
    "Test Shelter",
];

/// Decided 2 (plan E4e): new DefId i is E4E_CARDS[i] (E4D_CARDS, then 5
/// synthetic cards). The token definitions follow them in each pool as in
/// [`E4D_CARDS`]'s.
pub const E4E_CARDS: [&str; 136] = {
    let mut cards = [""; 136];
    let mut i = 0;
    while i < E4D_CARDS.len() {
        cards[i] = E4D_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4E_ADDED.len() {
        cards[E4D_CARDS.len() + j] = E4E_ADDED[j];
        j += 1;
    }
    cards
};

/// The E4f cards after the E4e ones (plan E4f, decided 2): the 6 commander
/// cards of `tests/fixtures/synthetic-ir-cards.yaml` in the file's order
/// (136 to 141). None makes a token.
const E4F_ADDED: [&str; 6] = [
    "Test Commander",
    "Test Titan",
    "Test Partner Red",
    "Test Partner Blue",
    "Test Tower",
    "Test Guardianship",
];

/// Decided 2 (plan E4f): new DefId i is E4F_CARDS[i] (E4E_CARDS, then 6
/// synthetic cards). The token definitions follow them in each pool as in
/// [`E4D_CARDS`]'s.
pub const E4F_CARDS: [&str; 142] = {
    let mut cards = [""; 142];
    let mut i = 0;
    while i < E4E_CARDS.len() {
        cards[i] = E4E_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4F_ADDED.len() {
        cards[E4E_CARDS.len() + j] = E4F_ADDED[j];
        j += 1;
    }
    cards
};

/// The E4g cards after the E4f ones (plan E4g, decided 2): the 14 cards of
/// `tests/fixtures/synthetic-mana-cards.yaml` in the file's order (142 to
/// 155). None makes a token.
const E4G_ADDED: [&str; 14] = [
    "Test Orchard",
    "Test Cradle",
    "Test Chrome",
    "Test Amber",
    "Test Carpet",
    "Test Channel Grove",
    "Test Channel Shoal",
    "Test Spirit Guide",
    "Test Metal Mox",
    "Test Lens",
    "Test Burrower",
    "Test Caverns",
    "Test Brass",
    "Test Strongbox",
];

/// Decided 2 (plan E4g): new DefId i is E4G_CARDS[i] (E4F_CARDS, then the
/// 14 cards of the mana YAML). The token definitions follow them in each
/// pool as in [`E4D_CARDS`]'s.
pub const E4G_CARDS: [&str; 156] = {
    let mut cards = [""; 156];
    let mut i = 0;
    while i < E4F_CARDS.len() {
        cards[i] = E4F_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4G_ADDED.len() {
        cards[E4F_CARDS.len() + j] = E4G_ADDED[j];
        j += 1;
    }
    cards
};

/// The E4h cards after the E4g ones (plan E4h, decided 2): the 11 cards of
/// `tests/fixtures/synthetic-combat-cards.yaml` in the file's order (156 to
/// 166). Test Blossom makes a Warrior token, and Test Mirror Breaker and
/// Test Shimmer token copies (the Copy token).
const E4H_ADDED: [&str; 11] = [
    "Test Blossom",
    "Test Weaver",
    "Test Seeker",
    "Test Triton",
    "Test Pester",
    "Test Exarch",
    "Test Kitten",
    "Test Shock Grave",
    "Test Mirror Breaker",
    "Test Shimmer",
    "Test Mastermind",
];

/// Decided 2 (plan E4h): new DefId i is E4H_CARDS[i] (E4G_CARDS, then the
/// 11 cards of the combat YAML). The token definitions follow them in each
/// pool as in [`E4D_CARDS`]'s.
pub const E4H_CARDS: [&str; 167] = {
    let mut cards = [""; 167];
    let mut i = 0;
    while i < E4G_CARDS.len() {
        cards[i] = E4G_CARDS[i];
        i += 1;
    }
    let mut j = 0;
    while j < E4H_ADDED.len() {
        cards[E4G_CARDS.len() + j] = E4H_ADDED[j];
        j += 1;
    }
    cards
};

/// [`E3B_CARDS`] and Test Rod (DefId 59), the one card only a parity test
/// uses ([`card_sets_e3b_with_rod`]).
const E3B_CARDS_WITH_ROD: [&str; 60] = {
    let mut cards = [""; 60];
    let mut i = 0;
    while i < E3B_CARDS.len() {
        cards[i] = E3B_CARDS[i];
        i += 1;
    }
    cards[59] = "Test Rod";
    cards
};

/// Both E3a pools. The old one starts empty and gets E3_CARDS in order: the
/// E2 cards as copies of the old test set's definitions, the others built by
/// the old engine from the YAML (`card::synthetic`, `CardDef::new`). The new
/// one gets the E2 cards from those same old definitions and the others from
/// the YAML (`mettle_library::from_synthetic`). The E2 suites keep
/// [`card_sets`].
pub fn card_sets_e3() -> Result<CardSets, String> {
    sets_of(&E3_CARDS)
}

/// Both E3b pools (decided 2): [`card_sets_e3`]'s 44 cards, then the 15 of
/// E3b, built the same way.
pub fn card_sets_e3b() -> Result<CardSets, String> {
    sets_of(&E3B_CARDS)
}

/// [`card_sets_e3b`] and Test Rod after its 59 cards (DefId 59), for the
/// test of an activation with a target (KD-2). No suite uses it.
#[doc(hidden)]
pub fn card_sets_e3b_with_rod() -> Result<CardSets, String> {
    sets_of(&E3B_CARDS_WITH_ROD)
}

/// Decided 2: the E3b sets, the 17 test-set creatures, then 13 synthetic cards.
/// Built as [`card_sets_e3`] is (decided 3): a card of the old test set from
/// its old definition, the others from the YAML. Each pool then has the
/// tokens its cards create (Treasure, Clue and Beast Token): mettle-core's
/// after the 89 cards, the old engine's each right after the first card
/// that creates it (K8).
pub fn card_sets_e4a() -> Result<CardSets, String> {
    sets_of(&E4A_CARDS)
}

/// Decided 2: the E4a sets, 17 synthetic cards, then Parity Bloom, built as
/// [`card_sets_e4a`] is. Each pool then has the four tokens its cards create
/// (Treasure, Clue, Beast Token and Zombie Army Token): mettle-core's after
/// the 107 cards, the old engine's each right after the first card that
/// creates it (K8).
pub fn card_sets_e4b() -> Result<CardSets, String> {
    sets_of(&E4B_CARDS)
}

/// Decided 2: the E4b sets, then 12 synthetic cards, built as
/// [`card_sets_e4b`] is. Each pool then has the same four tokens (the E4c
/// cards create none): mettle-core's after the 119 cards, the old engine's
/// each right after the first card that creates it (K8).
pub fn card_sets_e4c() -> Result<CardSets, String> {
    sets_of(&E4C_CARDS)
}

/// Decided 2: the E4c sets, then 12 synthetic cards, built as
/// [`card_sets_e4c`] is. Each pool then has the five tokens its cards make
/// (Treasure, Clue, Beast Token, Zombie Army Token and the Copy token):
/// mettle-core's after the 131 cards, the old engine's each right after the
/// first card that makes it (K8, N14).
pub fn card_sets_e4d() -> Result<CardSets, String> {
    sets_of(&E4D_CARDS)
}

/// Decided 2 (plan E4e): the E4d sets, then 5 synthetic cards, built as
/// [`card_sets_e4d`] is. Each pool then has the same five tokens:
/// mettle-core's after the 136 cards, the old engine's each right after the
/// first card that makes it (K8, N14).
pub fn card_sets_e4e() -> Result<CardSets, String> {
    sets_of(&E4E_CARDS)
}

/// Decided 2 (plan E4f): the E4e sets, then 6 synthetic cards, built as
/// [`card_sets_e4e`] is. Each pool then has the same five tokens:
/// mettle-core's after the 142 cards, the old engine's each right after the
/// first card that makes it (K8, N14).
pub fn card_sets_e4f() -> Result<CardSets, String> {
    sets_of(&E4F_CARDS)
}

/// Decided 2 (plan E4g): the E4f sets, then the 14 cards of the mana YAML,
/// built as [`card_sets_e4f`] is. Each pool then has the same five tokens:
/// mettle-core's after the 156 cards, the old engine's each right after the
/// first card that makes it (K8, N14).
pub fn card_sets_e4g() -> Result<CardSets, String> {
    sets_of(&E4G_CARDS)
}

/// Decided 2 (plan E4h): the E4g sets, then the 11 cards of the combat
/// YAML, built as [`card_sets_e4g`] is. Each pool then has the tokens its
/// cards make, the Warrior token of Test Blossom joining the five:
/// mettle-core's after the 167 cards, the old engine's each right after the
/// first card that makes it (K8, N14).
pub fn card_sets_e4h() -> Result<CardSets, String> {
    sets_of(&E4H_CARDS)
}

/// Both pools of `names`; new DefId i is `names[i]`, and its old DefId is
/// `old_ids[i]`.
fn sets_of(names: &[&str]) -> Result<CardSets, String> {
    let (old, old_ids, inputs) = inputs_of(names)?;
    let new = mettle_core::CardPool::from_inputs(&inputs).map_err(|e| e.to_string())?;
    Ok(CardSets {
        old: Arc::new(old),
        new: Arc::new(new),
        old_ids,
        decks: Vec::new(),
    })
}

/// The old pool of `names`, the old DefId of each name, and mettle-core's
/// input for each (decided 3). A name of the old test set (`CardPool::
/// test_set()`) gives both engines that definition: the old one as it is,
/// mettle-core's built from its characteristics and IR. Any other name is a
/// made-up card of the YAML, which each engine builds by itself. The old
/// pool adds the tokens a card creates right after it (K8), so an old DefId
/// can be past its index.
fn inputs_of(
    names: &[&str],
) -> Result<
    (
        kiln_engine::CardPool,
        Vec<kiln_engine::DefId>,
        Vec<CardInput>,
    ),
    String,
> {
    let test_set = kiln_engine::CardPool::test_set();
    let mut old = kiln_engine::CardPool::new();
    let mut old_ids = Vec::with_capacity(names.len());
    let mut inputs = Vec::with_capacity(names.len());
    let made_up: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| test_set.by_name(name).is_none())
        .collect();
    let mut made_up = synthetic_cards(&made_up)?.into_iter();
    for name in names {
        if let Some(id) = test_set.by_name(name) {
            let def = test_set.get(id);
            inputs.push(new_input(def)?);
            old_ids.push(old.try_add(def.clone()).map_err(|e| e.to_string())?);
            continue;
        }
        let card = made_up
            .next()
            .ok_or_else(|| format!("no made-up card named {name:?}"))?;
        let ch = kiln_engine::card::synthetic(
            &card.name,
            card.cost.as_deref(),
            &card.types,
            card.pt.map(|[p, t]| (p, t)),
        );
        let def =
            kiln_engine::CardDef::new(ch, card.abilities.clone()).map_err(|e| e.to_string())?;
        old_ids.push(old.try_add(def).map_err(|e| e.to_string())?);
        inputs.push(mettle_library::from_synthetic(&card));
    }
    Ok((old, old_ids, inputs))
}

/// The made-up cards named `names`, in that order: from the synthetic YAML,
/// the E4g mana YAML (plan E4g, decided 2), the E4h combat YAML (plan E4h,
/// decided 2) and the parity-only `cards/escapes.yaml`, `cards/rod.yaml` and
/// `cards/bloom.yaml`.
fn synthetic_cards(names: &[&str]) -> Result<Vec<SyntheticCard>, String> {
    let read = |text: &str, file: &str| parse_synthetic(text, file).map_err(|e| e.to_string());
    let mut cards = read(
        include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml"),
        "synthetic-ir-cards.yaml",
    )?;
    cards.extend(read(
        include_str!("../../../tests/fixtures/synthetic-mana-cards.yaml"),
        "synthetic-mana-cards.yaml",
    )?);
    cards.extend(read(
        include_str!("../../../tests/fixtures/synthetic-combat-cards.yaml"),
        "synthetic-combat-cards.yaml",
    )?);
    cards.extend(read(include_str!("../cards/escapes.yaml"), "escapes.yaml")?);
    cards.extend(read(include_str!("../cards/rod.yaml"), "rod.yaml")?);
    cards.extend(read(include_str!("../cards/bloom.yaml"), "bloom.yaml")?);
    names
        .iter()
        .map(|name| {
            cards
                .iter()
                .find(|c| c.name == *name)
                .cloned()
                .ok_or_else(|| format!("no made-up card named {name:?}"))
        })
        .collect()
}

/// The made-up cards of E3_CARDS after the E2 ones (13 to 43), in that order.
#[cfg(test)]
fn e3_synthetic_cards() -> Result<Vec<SyntheticCard>, String> {
    synthetic_cards(&E3_CARDS[E2_CARDS.len()..])
}

/// The new engine's input for an old definition.
fn new_input(def: &kiln_engine::CardDef) -> Result<CardInput, String> {
    Ok(CardInput {
        oracle_id: def.oracle_id,
        layout: Layout::Normal,
        color_identity: def.color_identity,
        faces: vec![FaceInput {
            name: def.name.clone(),
            mana_cost: def.mana_cost.clone(),
            type_line: def.type_line.clone(),
            colors: def.colors,
            power: def.power,
            toughness: def.toughness,
            loyalty: def.loyalty,
            abilities: printed_abilities(def)?,
        }],
    })
}

/// An old definition's abilities without the intrinsic mana abilities of its
/// basic land types, which the old definition appends after the printed ones
/// and mettle-core adds by itself (CR 305.6).
pub(crate) fn printed_abilities(def: &kiln_engine::CardDef) -> Result<Vec<Ability>, String> {
    let intrinsic: Vec<Ability> = if def.type_line.has_type(CardType::Land) {
        def.type_line
            .basic_land_types()
            .map(|(_, color)| kiln_engine::card::tap_for(kiln_engine::ManaType::of_color(color)))
            .collect()
    } else {
        Vec::new()
    };
    let printed = def.abilities.len().checked_sub(intrinsic.len());
    match printed {
        Some(n) if def.abilities[n..] == intrinsic[..] => Ok(def.abilities[..n].to_vec()),
        _ => Err(format!(
            "{}: the old definition does not end with its basic land types' mana abilities",
            def.name
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def_id(i: usize) -> u32 {
        u32::try_from(i).expect("44 cards fit in a u32")
    }

    #[test] // decided 2
    fn e3_card_sets_match_in_order() {
        let c = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E3_CARDS[..13], &E2_CARDS[..]);
        assert_eq!(&E3_CARDS[42..], &["Parity Doomsday", "Parity Pact"]);
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (44, 44, 44));
        for (i, name) in E3_CARDS.iter().enumerate() {
            assert_eq!(c.new.card_name(mettle_core::DefId(def_id(i))), *name);
            // The same DefId in the old pool: no hidden definition or token
            // was added before it.
            assert_eq!(c.old_ids[i], kiln_engine::DefId(def_id(i)), "{name}");
            assert_eq!(&c.old.get(c.old_ids[i]).name, name);
        }
    }

    /// The old `CardDef::new` appends abilities for some keywords (storm,
    /// equip, ward, cumulative upkeep) and a basic land type's mana ability
    /// (CR 305.6); mettle-core gets the YAML's abilities as they are, so the
    /// old definitions of the YAML cards must add nothing (Q55).
    #[test]
    fn old_definitions_add_nothing_to_the_yaml_abilities() {
        let c = card_sets_e3().unwrap_or_else(|e| panic!("{e}"));
        let yaml = e3_synthetic_cards().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(yaml.len(), 31);
        for (i, card) in yaml.iter().enumerate() {
            assert_eq!(card.name, E3_CARDS[13 + i]);
            let old = c.old.get(c.old_ids[13 + i]);
            assert_eq!(old.abilities, card.abilities, "{}", card.name);
            assert_eq!(old.hidden_from, None, "{}", card.name);
        }
    }

    #[test] // decided 2
    fn e3b_sets_line_up_59_cards() {
        let c = card_sets_e3b().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E3B_CARDS[..44], &E3_CARDS[..]);
        assert_eq!(
            &E3B_CARDS[44..],
            &[
                "Test Will",
                "Test Probe",
                "Test Flare",
                "Test Fireball",
                "Test Offering",
                "Test Volley",
                "Test Rock",
                "Test Petal",
                "Test Tomb",
                "Test Confluence",
                "Test Signet",
                "Test Fetch",
                "Test Totem",
                "Test Kicker Bolt",
                "Test Split Second",
            ]
        );
        // Building the new pool lowered every card (`CardPool::from_inputs`).
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (59, 59, 59));
        for (i, name) in E3B_CARDS.iter().enumerate() {
            assert_eq!(c.new.card_name(mettle_core::DefId(def_id(i))), *name);
            assert_eq!(c.old_ids[i], kiln_engine::DefId(def_id(i)), "{name}");
            assert_eq!(&c.old.get(c.old_ids[i]).name, name);
        }
        // The old definitions add no ability to the YAML's, and the guard
        // that strips a basic land type's mana abilities finds the same
        // printed abilities as the new core is given (Q55).
        let yaml = synthetic_cards(&E3B_CARDS[13..]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(yaml.len(), 46);
        for (i, card) in yaml.iter().enumerate() {
            assert_eq!(card.name, E3B_CARDS[13 + i]);
            let old = c.old.get(c.old_ids[13 + i]);
            assert_eq!(old.abilities, card.abilities, "{}", card.name);
            assert_eq!(old.hidden_from, None, "{}", card.name);
            assert_eq!(
                printed_abilities(old).unwrap_or_else(|e| panic!("{e}")),
                card.abilities,
                "{}",
                card.name
            );
        }
    }

    /// The old DefId of E4a card `i`: the old pool puts Treasure (83), Clue
    /// (85) and Beast Token (87) right after the cards that create them.
    fn e4a_old_id(i: usize) -> u32 {
        let shift = match i {
            0..=82 => 0,
            83 => 1,
            84 => 2,
            _ => 3,
        };
        def_id(i + shift)
    }

    #[test] // decided 2, decided 3
    fn e4a_sets_line_up_89_cards() {
        let c = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E4A_CARDS[..59], &E3B_CARDS[..]);
        assert_eq!(
            &E4A_CARDS[59..],
            &[
                "Test Bear",
                "Test Ogre",
                "Test Bird",
                "Test Archer",
                "Test Knight",
                "Test Duelist",
                "Test Assassin",
                "Test Vampire",
                "Test Rhino",
                "Test Sentry",
                "Test Raider",
                "Test Brute",
                "Test Wurm",
                "Test Drake",
                "Test Golem",
                "Test Elf",
                "Test Champion",
                "Test Hexproof Bear",
                "Test Shroud Bear",
                "Test Flash Bear",
                "Test Guardian",
                "Test Prism Bird",
                "Test Pinger",
                "Test Treasure Maker",
                "Test Clue Maker",
                "Test Beast Gift",
                "Test Growth Counter",
                "Test Wither",
                "Test Battery",
                "Test Paladin",
            ]
        );
        // 89 cards in each pool, then their three tokens; building the new
        // pool lowered every card and token (`CardPool::from_inputs`).
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (92, 92, 89));
        let new_cards = (0..92)
            .filter(|i| !c.new.get(mettle_core::DefId(*i)).is_token())
            .count();
        let old_cards = (0..92)
            .filter(|i| !c.old.get(kiln_engine::DefId(*i)).token)
            .count();
        assert_eq!((new_cards, old_cards), (89, 89));
        for (i, name) in E4A_CARDS.iter().enumerate() {
            let new = c.new.get(mettle_core::DefId(def_id(i)));
            assert!(!new.is_token(), "{name}");
            assert_eq!(c.new.card_name(mettle_core::DefId(def_id(i))), *name);
            // The old DefIds move past each token definition (K8).
            assert_eq!(c.old_ids[i], kiln_engine::DefId(e4a_old_id(i)), "{name}");
            let old = c.old.get(c.old_ids[i]);
            assert_eq!(&old.name, name);
            assert!(!old.token, "{name}");
            // The same lowered mana abilities and land-ness.
            let old_mana: Vec<(Vec<[u8; 6]>, bool)> = old
                .mana_abilities
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            let new_mana: Vec<(Vec<[u8; 6]>, bool)> = new
                .front()
                .mana_abilities()
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            assert_eq!(old_mana, new_mana, "{name}");
            assert_eq!(
                old.type_line.has_type(CardType::Land),
                new.front().is_land(),
                "{name}"
            );
        }
        for (old, token) in [(83, "Treasure"), (85, "Clue"), (87, "Beast Token")] {
            let def = c.old.get(kiln_engine::DefId(old));
            assert_eq!((def.name.as_str(), def.token), (token, true));
        }
        // What mettle-core is given is the old definition's characteristics
        // and printed abilities, in order: the test set's 13 E2 cards and 17
        // creatures by construction, the YAML's cards as each engine reads
        // them.
        let (old, old_ids, inputs) = inputs_of(&E4A_CARDS).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((old_ids.len(), inputs.len()), (89, 89));
        for (i, input) in inputs.iter().enumerate() {
            let def = old.get(old_ids[i]);
            let [face] = input.faces.as_slice() else {
                panic!("{}: one face", def.name)
            };
            assert_eq!(
                (
                    &face.name,
                    &face.mana_cost,
                    &face.type_line,
                    face.colors,
                    face.power,
                    face.toughness,
                    face.loyalty
                ),
                (
                    &def.name,
                    &def.mana_cost,
                    &def.type_line,
                    def.colors,
                    def.power,
                    def.toughness,
                    def.loyalty
                ),
                "{}",
                def.name
            );
            assert_eq!(
                printed_abilities(def).unwrap_or_else(|e| panic!("{e}")),
                face.abilities,
                "{}",
                def.name
            );
            assert_eq!(def.hidden_from, None, "{}", def.name);
        }
        // Test Pinger is in the YAML twice, alike: the first is taken.
        let pinger = inputs
            .iter()
            .find(|i| i.faces[0].name == "Test Pinger")
            .unwrap_or_else(|| panic!("no Test Pinger"));
        let yaml = synthetic_cards(&["Test Pinger"]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pinger.faces[0].abilities, yaml[0].abilities);
    }

    /// The three token definitions, matched by name (K8, decided 7): the
    /// same name, type line, power and toughness, and abilities. mettle-core
    /// shows a definition's characteristics only as it lowered them, so the
    /// old definition is lowered beside it, in one pool (whose name and
    /// subtype tables they then share), and the two faces are compared.
    #[test] // CR 111.4, CR 111.10a, CR 111.10f, decided 7
    fn e4a_token_defs_match_by_name() {
        let c = card_sets_e4a().unwrap_or_else(|e| panic!("{e}"));
        let mut new_tokens: Vec<&str> = (0..92)
            .map(mettle_core::DefId)
            .filter(|d| c.new.get(*d).is_token())
            .map(|d| c.new.card_name(d))
            .collect();
        let old_tokens: Vec<&kiln_engine::CardDef> = (0..92)
            .map(|i| c.old.get(kiln_engine::DefId(i)))
            .filter(|d| d.token)
            .collect();
        let mut old_names: Vec<&str> = old_tokens.iter().map(|d| d.name.as_str()).collect();
        new_tokens.sort_unstable();
        old_names.sort_unstable();
        assert_eq!(new_tokens, ["Beast Token", "Clue", "Treasure"]);
        assert_eq!(old_names, new_tokens);
        // The E4a inputs, then each old token definition as a card.
        let (_, _, mut inputs) = inputs_of(&E4A_CARDS).unwrap_or_else(|e| panic!("{e}"));
        for def in &old_tokens {
            inputs.push(new_input(def).unwrap_or_else(|e| panic!("{e}")));
        }
        let both = mettle_core::CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(both.len(), 92 + 3);
        for (j, def) in old_tokens.iter().enumerate() {
            let as_card = mettle_core::DefId(def_id(89 + j));
            assert_eq!(both.card_name(as_card), def.name);
            let token = (92..95)
                .map(mettle_core::DefId)
                .find(|d| both.get(*d).is_token() && both.card_name(*d) == def.name)
                .unwrap_or_else(|| panic!("no token {:?}", def.name));
            assert_eq!(
                both.get(token).faces(),
                both.get(as_card).faces(),
                "{}",
                def.name
            );
        }
    }

    /// The old DefId of E4b card `i`: as [`e4a_old_id`] up to Test Muster
    /// (101), then one more for Zombie Army Token, which the old pool puts
    /// right after it (K8).
    fn e4b_old_id(i: usize) -> u32 {
        let shift = match i {
            0..=82 => 0,
            83 => 1,
            84 => 2,
            85..=101 => 3,
            _ => 4,
        };
        def_id(i + shift)
    }

    #[test] // plan E4b, decided 2, decided 3
    fn e4b_sets_line_up_107_cards() {
        let c = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E4B_CARDS[..89], &E4A_CARDS[..]);
        assert_eq!(
            &E4B_CARDS[89..],
            &[
                "Test Watcher",
                "Test Leech",
                "Test Herald",
                "Test Breaker",
                "Test Martyr",
                "Test Mourner",
                "Test Tactician",
                "Test Archer Lord",
                "Test Pact",
                "Test Drain",
                "Test Bonder",
                "Test Hoarder",
                "Test Muster",
                "Test Warden",
                "Test Mirror",
                "Test Bond",
                "Test Blood",
                "Parity Bloom",
            ]
        );
        // 107 cards in each pool, then their four tokens; building the new
        // pool lowered every card and token (`CardPool::from_inputs`), and
        // the old engine loaded every card, Parity Bloom included.
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (111, 111, 107));
        let new_cards = (0..111)
            .filter(|i| !c.new.get(mettle_core::DefId(*i)).is_token())
            .count();
        let old_cards = (0..111)
            .filter(|i| !c.old.get(kiln_engine::DefId(*i)).token)
            .count();
        assert_eq!((new_cards, old_cards), (107, 107));
        for (i, name) in E4B_CARDS.iter().enumerate() {
            let new = c.new.get(mettle_core::DefId(def_id(i)));
            assert!(!new.is_token(), "{name}");
            assert_eq!(c.new.card_name(mettle_core::DefId(def_id(i))), *name);
            assert_eq!(c.old_ids[i], kiln_engine::DefId(e4b_old_id(i)), "{name}");
            let old = c.old.get(c.old_ids[i]);
            assert_eq!(&old.name, name);
            assert!(!old.token, "{name}");
            let old_mana: Vec<(Vec<[u8; 6]>, bool)> = old
                .mana_abilities
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            let new_mana: Vec<(Vec<[u8; 6]>, bool)> = new
                .front()
                .mana_abilities()
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            assert_eq!(old_mana, new_mana, "{name}");
        }
        for (old, token) in [
            (83, "Treasure"),
            (85, "Clue"),
            (87, "Beast Token"),
            (105, "Zombie Army Token"),
        ] {
            let def = c.old.get(kiln_engine::DefId(old));
            assert_eq!((def.name.as_str(), def.token), (token, true));
        }
        // What mettle-core is given is the old definition's characteristics
        // and printed abilities, in order. The old `CardDef::new` appends the
        // triggered abilities of cumulative upkeep (Test Hoarder, CR 702.24a)
        // and ward (Test Warden, CR 702.21a) after the printed ones, which
        // mettle-core makes from the keyword by itself: the printed ones
        // come first and are the same.
        let (old, old_ids, inputs) = inputs_of(&E4B_CARDS).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((old_ids.len(), inputs.len()), (107, 107));
        let mut appended = Vec::new();
        for (i, input) in inputs.iter().enumerate() {
            let def = old.get(old_ids[i]);
            let [face] = input.faces.as_slice() else {
                panic!("{}: one face", def.name)
            };
            assert_eq!(
                (
                    &face.name,
                    &face.mana_cost,
                    &face.type_line,
                    face.colors,
                    face.power,
                    face.toughness,
                    face.loyalty
                ),
                (
                    &def.name,
                    &def.mana_cost,
                    &def.type_line,
                    def.colors,
                    def.power,
                    def.toughness,
                    def.loyalty
                ),
                "{}",
                def.name
            );
            let printed = printed_abilities(def).unwrap_or_else(|e| panic!("{e}"));
            assert!(printed.len() >= face.abilities.len(), "{}", def.name);
            assert_eq!(
                printed[..face.abilities.len()],
                face.abilities,
                "{}",
                def.name
            );
            if printed.len() > face.abilities.len() {
                appended.push((def.name.as_str(), printed.len() - face.abilities.len()));
            }
            assert_eq!(def.hidden_from, None, "{}", def.name);
        }
        assert_eq!(appended, [("Test Hoarder", 1), ("Test Warden", 1)]);
    }

    /// The four token definitions, matched by name as in
    /// [`e4a_token_defs_match_by_name`]: Zombie Army Token joins them.
    #[test] // CR 111.4, CR 111.10a, CR 701.47a, decided 7
    fn e4b_token_defs_match_by_name() {
        let c = card_sets_e4b().unwrap_or_else(|e| panic!("{e}"));
        let mut new_tokens: Vec<&str> = (0..111)
            .map(mettle_core::DefId)
            .filter(|d| c.new.get(*d).is_token())
            .map(|d| c.new.card_name(d))
            .collect();
        let old_tokens: Vec<&kiln_engine::CardDef> = (0..111)
            .map(|i| c.old.get(kiln_engine::DefId(i)))
            .filter(|d| d.token)
            .collect();
        let mut old_names: Vec<&str> = old_tokens.iter().map(|d| d.name.as_str()).collect();
        new_tokens.sort_unstable();
        old_names.sort_unstable();
        assert_eq!(
            new_tokens,
            ["Beast Token", "Clue", "Treasure", "Zombie Army Token"]
        );
        assert_eq!(old_names, new_tokens);
        let (_, _, mut inputs) = inputs_of(&E4B_CARDS).unwrap_or_else(|e| panic!("{e}"));
        for def in &old_tokens {
            inputs.push(new_input(def).unwrap_or_else(|e| panic!("{e}")));
        }
        let both = mettle_core::CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(both.len(), 111 + 4);
        for (j, def) in old_tokens.iter().enumerate() {
            let as_card = mettle_core::DefId(def_id(107 + j));
            assert_eq!(both.card_name(as_card), def.name);
            let token = (111..115)
                .map(mettle_core::DefId)
                .find(|d| both.get(*d).is_token() && both.card_name(*d) == def.name)
                .unwrap_or_else(|| panic!("no token {:?}", def.name));
            assert_eq!(
                both.get(token).faces(),
                both.get(as_card).faces(),
                "{}",
                def.name
            );
        }
    }

    #[test] // plan E4c, decided 2
    fn e4c_cards_extend_e4b() {
        assert_eq!(&E4C_CARDS[..107], &E4B_CARDS[..]);
        assert_eq!(
            &E4C_CARDS[107..],
            &[
                "Test Decay",
                "Test Tapland",
                "Test Frost Orb",
                "Test Thief",
                "Test Maniac",
                "Test Abstainer",
                "Test Vault",
                "Test Diamond",
                "Test Hoard Seer",
                "Test Orb",
                "Test Abolisher",
                "Test Ballista",
            ]
        );
        // The 12 are in the synthetic YAML's order.
        let yaml = parse_synthetic(
            include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml"),
            "synthetic-ir-cards.yaml",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let at = |name: &str| {
            yaml.iter()
                .position(|c| c.name == name)
                .unwrap_or_else(|| panic!("no {name:?} in the YAML"))
        };
        let places: Vec<usize> = E4C_CARDS[107..].iter().map(|n| at(n)).collect();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");
    }

    /// The E4c pools line up as [`e4b_sets_line_up_107_cards`]'s do: the 12
    /// E4c cards create no token, so each old DefId is [`e4b_old_id`]'s,
    /// four past its index, and mettle-core's tokens follow the 119 cards
    /// in E4b's order (decided 2).
    #[test] // plan E4c, decided 2, plan E4b decided 3
    fn e4c_pools_line_up() {
        let c = card_sets_e4c().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (123, 123, 119));
        let new_cards = (0..123)
            .filter(|i| !c.new.get(mettle_core::DefId(*i)).is_token())
            .count();
        let old_cards = (0..123)
            .filter(|i| !c.old.get(kiln_engine::DefId(*i)).token)
            .count();
        assert_eq!((new_cards, old_cards), (119, 119));
        for (i, name) in E4C_CARDS.iter().enumerate() {
            let new = c.new.get(mettle_core::DefId(def_id(i)));
            assert!(!new.is_token(), "{name}");
            assert_eq!(c.new.card_name(mettle_core::DefId(def_id(i))), *name);
            assert_eq!(c.old_ids[i], kiln_engine::DefId(e4b_old_id(i)), "{name}");
            let old = c.old.get(c.old_ids[i]);
            assert_eq!(&old.name, name);
            assert!(!old.token, "{name}");
            let old_mana: Vec<(Vec<[u8; 6]>, bool)> = old
                .mana_abilities
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            let new_mana: Vec<(Vec<[u8; 6]>, bool)> = new
                .front()
                .mana_abilities()
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            assert_eq!(old_mana, new_mana, "{name}");
            assert_eq!(
                old.type_line.has_type(CardType::Land),
                new.front().is_land(),
                "{name}"
            );
        }
        let new_tokens: Vec<&str> = (119..123)
            .map(|i| c.new.card_name(mettle_core::DefId(i)))
            .collect();
        assert_eq!(
            new_tokens,
            ["Treasure", "Clue", "Beast Token", "Zombie Army Token"]
        );
        for (old, token) in [
            (83, "Treasure"),
            (85, "Clue"),
            (87, "Beast Token"),
            (105, "Zombie Army Token"),
        ] {
            let def = c.old.get(kiln_engine::DefId(old));
            assert_eq!((def.name.as_str(), def.token), (token, true));
        }
        // mettle-core is given each old definition's characteristics and
        // printed abilities, the 12 E4c cards' replacement effects and
        // static abilities included; the old engine appends abilities only
        // to E4b's Test Hoarder and Test Warden.
        let (old, old_ids, inputs) = inputs_of(&E4C_CARDS).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((old_ids.len(), inputs.len()), (119, 119));
        let mut appended = Vec::new();
        for (i, input) in inputs.iter().enumerate() {
            let def = old.get(old_ids[i]);
            let [face] = input.faces.as_slice() else {
                panic!("{}: one face", def.name)
            };
            assert_eq!(
                (
                    &face.name,
                    &face.mana_cost,
                    &face.type_line,
                    face.colors,
                    face.power,
                    face.toughness,
                    face.loyalty
                ),
                (
                    &def.name,
                    &def.mana_cost,
                    &def.type_line,
                    def.colors,
                    def.power,
                    def.toughness,
                    def.loyalty
                ),
                "{}",
                def.name
            );
            let printed = printed_abilities(def).unwrap_or_else(|e| panic!("{e}"));
            assert!(printed.len() >= face.abilities.len(), "{}", def.name);
            assert_eq!(
                printed[..face.abilities.len()],
                face.abilities,
                "{}",
                def.name
            );
            if printed.len() > face.abilities.len() {
                appended.push((def.name.as_str(), printed.len() - face.abilities.len()));
            }
            assert_eq!(def.hidden_from, None, "{}", def.name);
        }
        assert_eq!(appended, [("Test Hoarder", 1), ("Test Warden", 1)]);
    }

    #[test] // plan E4d, decided 2
    fn e4d_cards_extend_e4c() {
        assert_eq!(&E4D_CARDS[..119], &E4C_CARDS[..]);
        assert_eq!(
            &E4D_CARDS[119..],
            &[
                "Test Growth",
                "Test Moon",
                "Test Crypt",
                "Test Humbler",
                "Test Opal",
                "Test Anthem",
                "Test Reflection",
                "Test Echo Mage",
                "Test Usurper",
                "Test Blessing",
                "Test Sword",
                "Test Rally",
            ]
        );
        // The 12 are in the synthetic YAML's order.
        let yaml = parse_synthetic(
            include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml"),
            "synthetic-ir-cards.yaml",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let at = |name: &str| {
            yaml.iter()
                .position(|c| c.name == name)
                .unwrap_or_else(|| panic!("no {name:?} in the YAML"))
        };
        let places: Vec<usize> = E4D_CARDS[119..].iter().map(|n| at(n)).collect();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");
    }

    /// The E4d pools line up by name: the old pool has the 131 cards in
    /// order and, besides, its tokens (the Copy token right after Test
    /// Reflection, N14) and the hidden definitions of the basic land types a
    /// card gives (CR 305.6); mettle-core's tokens follow the 131 cards in
    /// decided 2's order, the Copy token last.
    #[test] // plan E4d, decided 2, N14
    fn e4d_pools_line_up() {
        let c = card_sets_e4d().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((c.new.len(), c.old_ids.len()), (136, 131));
        for (i, name) in E4D_CARDS.iter().enumerate() {
            let new = mettle_core::DefId(def_id(i));
            assert!(!c.new.get(new).is_token(), "{name}");
            assert_eq!(c.new.card_name(new), *name);
            let old = c.old.get(c.old_ids[i]);
            assert_eq!((&old.name, old.token), (&name.to_string(), false));
        }
        let new_tokens: Vec<&str> = (131..136)
            .map(|i| c.new.card_name(mettle_core::DefId(i)))
            .collect();
        assert_eq!(
            new_tokens,
            [
                "Treasure",
                "Clue",
                "Beast Token",
                "Zombie Army Token",
                "Copy token"
            ]
        );
        assert!((131..136).all(|i| c.new.get(mettle_core::DefId(i)).is_token()));
        assert_eq!(c.new.card_name(mettle_core::DefId(135)), "Copy token");
        // The old pool: the same 131 names in order, the tokens, and two
        // definitions the engine adds itself for Test Moon and Test Crypt.
        let old_names: Vec<&str> = (0..c.old.len())
            .map(|i| c.old.get(kiln_engine::DefId(i as u32)))
            .filter(|d| !d.token && !d.name.ends_with("(intrinsic)"))
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(old_names, E4D_CARDS);
        let old_tokens: Vec<&str> = (0..c.old.len())
            .map(|i| c.old.get(kiln_engine::DefId(i as u32)))
            .filter(|d| d.token)
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(
            old_tokens,
            [
                "Treasure",
                "Clue",
                "Beast Token",
                "Zombie Army Token",
                "Copy token"
            ]
        );
        let reflection = c.old_ids[125];
        let copy = c.old.get(kiln_engine::DefId(reflection.0 + 1));
        assert_eq!((copy.name.as_str(), copy.token), ("Copy token", true));
    }

    #[test] // plan E4e, decided 2
    fn e4e_cards_extend_e4d() {
        assert_eq!(&E4E_CARDS[..131], &E4D_CARDS[..]);
        assert_eq!(
            &E4E_CARDS[131..],
            &[
                "Test Sentinel",
                "Test Scepter",
                "Test Mimic",
                "Test Overseer",
                "Test Shelter",
            ]
        );
        // The 5 are in the synthetic YAML's order.
        let yaml = parse_synthetic(
            include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml"),
            "synthetic-ir-cards.yaml",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let at = |name: &str| {
            yaml.iter()
                .position(|c| c.name == name)
                .unwrap_or_else(|| panic!("no {name:?} in the YAML"))
        };
        let places: Vec<usize> = E4E_CARDS[131..].iter().map(|n| at(n)).collect();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");
    }

    /// The E4e pools line up by name as the E4d ones do: the old pool has the
    /// 136 cards in order apart from its tokens and hidden definitions;
    /// mettle-core's five tokens follow the 136 cards (decided 2).
    #[test] // plan E4e, decided 2
    fn e4e_pools_line_up() {
        let c = card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((c.new.len(), c.old_ids.len()), (141, 136));
        for (i, name) in E4E_CARDS.iter().enumerate() {
            let new = mettle_core::DefId(def_id(i));
            assert!(!c.new.get(new).is_token(), "{name}");
            assert_eq!(c.new.card_name(new), *name);
            let old = c.old.get(c.old_ids[i]);
            assert_eq!((&old.name, old.token), (&name.to_string(), false));
        }
        assert!((136..141).all(|i| c.new.get(mettle_core::DefId(i)).is_token()));
        let old_names: Vec<&str> = (0..c.old.len())
            .map(|i| c.old.get(kiln_engine::DefId(i as u32)))
            .filter(|d| !d.token && !d.name.ends_with("(intrinsic)"))
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(old_names, E4E_CARDS);
        let tokens = [
            "Treasure",
            "Clue",
            "Beast Token",
            "Zombie Army Token",
            "Copy token",
        ];
        let new_tokens: Vec<&str> = (136..141)
            .map(|i| c.new.card_name(mettle_core::DefId(i)))
            .collect();
        assert_eq!(new_tokens, tokens);
        let old_tokens: Vec<&str> = (0..c.old.len())
            .map(|i| c.old.get(kiln_engine::DefId(i as u32)))
            .filter(|d| d.token)
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(old_tokens, tokens);
        let reflection = c.old_ids[125];
        assert_eq!(
            c.new.card_name(mettle_core::DefId(def_id(125))),
            "Test Reflection"
        );
        let copy = c.old.get(kiln_engine::DefId(reflection.0 + 1));
        assert_eq!((copy.name.as_str(), copy.token), ("Copy token", true));
    }

    #[test] // task 9: the one parity-only card after the 59
    fn the_rod_pool_adds_one_card_after_the_59() {
        let c = card_sets_e3b_with_rod().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((c.new.len(), c.old.len(), c.old_ids.len()), (60, 60, 60));
        assert_eq!(c.new.card_name(mettle_core::DefId(59)), "Test Rod");
        assert_eq!(c.old.get(c.old_ids[59]).name, "Test Rod");
        assert_eq!(card_sets_e3b().map(|c| c.new.len()), Ok(59));
    }

    #[test] // plan E4f, decided 2
    fn e4f_sets_line_up_142_cards() {
        let c = card_sets_e4f().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E4F_CARDS[..136], &E4E_CARDS[..]);
        assert_eq!(
            &E4F_CARDS[136..],
            &[
                "Test Commander",
                "Test Titan",
                "Test Partner Red",
                "Test Partner Blue",
                "Test Tower",
                "Test Guardianship",
            ]
        );
        // The 6 are in the synthetic YAML's order.
        let yaml = parse_synthetic(
            include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml"),
            "synthetic-ir-cards.yaml",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let at = |name: &str| {
            yaml.iter()
                .position(|c| c.name == name)
                .unwrap_or_else(|| panic!("no {name:?} in the YAML"))
        };
        let places: Vec<usize> = E4F_CARDS[136..].iter().map(|n| at(n)).collect();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");

        assert_eq!((c.new.len(), c.old_ids.len()), (147, 142));
        assert!((142..147).all(|i| c.new.get(mettle_core::DefId(i)).is_token()));
        assert_eq!(assert_lines_up(&c, &E4F_CARDS).len(), 142);
    }

    /// Each of `names` has the same name and color identity (CR 903.4) in
    /// both pools, and mettle-core is given the old definition's
    /// characteristics and printed abilities (the old engine appends
    /// abilities for some keywords, but none to the commander cards and
    /// those after them, from place 136; there it keeps only the abilities a
    /// copy effect grants after the printed ones, hidden, CR 707.9a: Test
    /// Mirror Breaker's and Test Shimmer's haste). Returns mettle-core's
    /// inputs.
    fn assert_lines_up(c: &CardSets, names: &[&str]) -> Vec<CardInput> {
        let (old, old_ids, inputs) = inputs_of(names).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((old_ids.len(), inputs.len()), (names.len(), names.len()));
        assert_eq!(old_ids, c.old_ids);
        for (i, name) in names.iter().enumerate() {
            let new = mettle_core::DefId(def_id(i));
            assert!(!c.new.get(new).is_token(), "{name}");
            assert_eq!(c.new.card_name(new), *name);
            let def = c.old.get(c.old_ids[i]);
            assert_eq!((def.name.as_str(), def.token), (*name, false));
            // CR 903.4: the same color identity in both pools.
            assert_eq!(
                def.color_identity,
                c.new.get(new).color_identity(),
                "{name}"
            );
            let def = old.get(old_ids[i]);
            let [face] = inputs[i].faces.as_slice() else {
                panic!("{name}: one face")
            };
            assert_eq!(
                (
                    &face.name,
                    &face.mana_cost,
                    &face.type_line,
                    face.colors,
                    face.power,
                    face.toughness,
                    face.loyalty
                ),
                (
                    &def.name,
                    &def.mana_cost,
                    &def.type_line,
                    def.colors,
                    def.power,
                    def.toughness,
                    def.loyalty
                ),
                "{name}"
            );
            let printed = printed_abilities(def).unwrap_or_else(|e| panic!("{e}"));
            if i >= 136 {
                let shown = def.hidden_from.map_or(printed.len(), usize::from);
                assert_eq!(printed[..shown], face.abilities, "{name}");
            } else {
                assert!(printed.starts_with(&face.abilities), "{name}");
            }
        }
        inputs
    }

    #[test] // plan E4g, decided 2
    fn e4g_sets_line_up_156_cards() {
        let c = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E4G_CARDS[..142], &E4F_CARDS[..]);
        assert_eq!(
            &E4G_CARDS[142..],
            &[
                "Test Orchard",
                "Test Cradle",
                "Test Chrome",
                "Test Amber",
                "Test Carpet",
                "Test Channel Grove",
                "Test Channel Shoal",
                "Test Spirit Guide",
                "Test Metal Mox",
                "Test Lens",
                "Test Burrower",
                "Test Caverns",
                "Test Brass",
                "Test Strongbox",
            ]
        );
        // The 14 are the whole mana YAML, in its order.
        let yaml = parse_synthetic(
            include_str!("../../../tests/fixtures/synthetic-mana-cards.yaml"),
            "synthetic-mana-cards.yaml",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let names: Vec<&str> = yaml.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, &E4G_CARDS[142..]);

        // 156 cards in each pool, then mettle-core's five tokens (the E4g
        // cards make none).
        assert_eq!((c.new.len(), c.old_ids.len()), (161, 156));
        assert!((156..161).all(|i| c.new.get(mettle_core::DefId(i)).is_token()));
        let old_names: Vec<&str> = (0..c.old.len())
            .map(|i| c.old.get(kiln_engine::DefId(i as u32)))
            .filter(|d| !d.token && !d.name.ends_with("(intrinsic)"))
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(old_names, E4G_CARDS);
        let inputs = assert_lines_up(&c, &E4G_CARDS);
        // The same land-ness, and the same mana abilities: their outcomes
        // where they are known before the game (a dynamic one's are the
        // game's to work out, which mettle-core's empty bags say and the old
        // engine's flag), and which ones pay costs.
        for (i, name) in E4G_CARDS.iter().enumerate() {
            let new = mettle_core::DefId(def_id(i));
            let def = c.old.get(c.old_ids[i]);
            assert_eq!(
                def.type_line.has_type(CardType::Land),
                c.new.get(new).front().is_land(),
                "{name}"
            );
            let old_mana: Vec<(Vec<[u8; 6]>, bool)> = def
                .mana_abilities
                .iter()
                .map(|m| {
                    let bags = if m.dynamic {
                        Vec::new()
                    } else {
                        m.bags.to_vec()
                    };
                    (bags, m.tap_only)
                })
                .collect();
            let new_mana: Vec<(Vec<[u8; 6]>, bool)> = c
                .new
                .get(new)
                .front()
                .mana_abilities()
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            assert_eq!(old_mana, new_mana, "{name}");
        }
        // The E4g cards' abilities are the YAML's, as both engines read them.
        for (i, card) in yaml.iter().enumerate() {
            assert_eq!(inputs[142 + i].faces[0].abilities, card.abilities);
        }
    }

    #[test] // plan E4h, decided 2
    fn e4h_sets_line_up_167_cards() {
        let c = card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(&E4H_CARDS[..156], &E4G_CARDS[..]);
        assert_eq!(
            &E4H_CARDS[156..],
            &[
                "Test Blossom",
                "Test Weaver",
                "Test Seeker",
                "Test Triton",
                "Test Pester",
                "Test Exarch",
                "Test Kitten",
                "Test Shock Grave",
                "Test Mirror Breaker",
                "Test Shimmer",
                "Test Mastermind",
            ]
        );
        // The 11 are the whole combat YAML, in its order.
        let yaml = parse_synthetic(
            include_str!("../../../tests/fixtures/synthetic-combat-cards.yaml"),
            "synthetic-combat-cards.yaml",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let names: Vec<&str> = yaml.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, &E4H_CARDS[156..]);

        // 167 cards in each pool, then mettle-core's six tokens: the five of
        // E4g and Test Blossom's Warrior.
        assert_eq!((c.new.len(), c.old_ids.len()), (173, 167));
        assert!((167..173).all(|i| c.new.get(mettle_core::DefId(i)).is_token()));
        let new_tokens: std::collections::BTreeSet<&str> = (167..173)
            .map(|i| c.new.card_name(mettle_core::DefId(i)))
            .collect();
        let old_tokens: std::collections::BTreeSet<&str> = (0..c.old.len())
            .map(|i| c.old.get(kiln_engine::DefId(i as u32)))
            .filter(|d| d.token)
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(new_tokens, old_tokens);
        let old_names: Vec<&str> = (0..c.old.len())
            .map(|i| c.old.get(kiln_engine::DefId(i as u32)))
            .filter(|d| !d.token && !d.name.ends_with("(intrinsic)"))
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(old_names, E4H_CARDS);
        let inputs = assert_lines_up(&c, &E4H_CARDS);
        // The same land-ness and mana abilities (Test Shock Grave's are its
        // land types', CR 305.6).
        for (i, name) in E4H_CARDS.iter().enumerate().skip(156) {
            let new = mettle_core::DefId(def_id(i));
            let def = c.old.get(c.old_ids[i]);
            assert_eq!(
                def.type_line.has_type(CardType::Land),
                c.new.get(new).front().is_land(),
                "{name}"
            );
            let old_mana: Vec<(Vec<[u8; 6]>, bool)> = def
                .mana_abilities
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            let new_mana: Vec<(Vec<[u8; 6]>, bool)> = c
                .new
                .get(new)
                .front()
                .mana_abilities()
                .iter()
                .map(|m| (m.bags.to_vec(), m.tap_only))
                .collect();
            assert_eq!(old_mana, new_mana, "{name}");
        }
        // The E4h cards' abilities are the YAML's, as both engines read them.
        for (i, card) in yaml.iter().enumerate() {
            assert_eq!(inputs[156 + i].faces[0].abilities, card.abilities);
        }
    }
}
