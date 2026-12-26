//! Replacement effects and how permanents enter (CR 614), through the public
//! API.

mod common;

use common::{P1, PLAINS, choose_label, labels, setup, spell_card, spells_with};
use mettle_cards::ir::{self, Ability};
use mettle_core::{DefId, Event, Game, GameLimits, ObjectId, ZoneId};

/// Test Fetcher: "Search your library for a land card, put it onto the
/// battlefield tapped, then shuffle."
fn fetcher() -> mettle_core::CardInput {
    let effect = ir::Effect::Search {
        who: ir::PlayerRef::You,
        filter: ir::ObjectFilter {
            types: vec!["land".into()],
            ..ir::ObjectFilter::default()
        },
        count: ir::Quantity::Fixed(1),
        to: ir::Destination::BattlefieldTapped,
        reveal: false,
        max_mana_value: None,
        graveyard: false,
        rest_to: None,
        remember: None,
        up_to: false,
        different_names: false,
        split: None,
    };
    spell_card(
        "Test Fetcher",
        "{W}",
        "Sorcery",
        None,
        vec![Ability::Spell(ir::SpellAbility {
            targets: Vec::new(),
            effect,
            alternative_costs: Vec::new(),
            additional_costs: Vec::new(),
            per_extra_target: Vec::new(),
            cost_reduction: None,
        })],
    )
}

fn battlefield(g: &Game) -> Vec<ObjectId> {
    g.state().zone(ZoneId::Battlefield).to_vec()
}

#[test] // CR 614.1c, decided 11 of plan E4f
fn battlefield_tapped_puts_a_land_in_tapped() {
    // Test Fetcher is DefId 9; P1 plays lands until it can be cast.
    const FETCHER: DefId = DefId(9);
    let mut deck = vec![PLAINS; 12];
    deck.extend(vec![FETCHER; 12]);
    let s = setup(vec![deck.clone(), deck], Some(P1), GameLimits::default());
    let mut g = Game::new(spells_with(vec![fetcher()]), &s).unwrap_or_else(|e| panic!("{e}"));
    while g.pending().is_some() && !labels(&g).iter().any(|l| l == "Cast Test Fetcher") {
        let play = labels(&g).iter().position(|l| l.starts_with("Play "));
        let option = play.map_or(0, |i| u32::try_from(i).unwrap_or(0));
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
    let before = battlefield(&g);
    let from = g.events().len();
    choose_label(&mut g, "Cast Test Fetcher");
    while g.pending().is_some() && battlefield(&g).len() == before.len() {
        let found = labels(&g).iter().position(|l| l == "Find Test Plains");
        let option = found.map_or(0, |i| u32::try_from(i).unwrap_or(0));
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
    }
    let after = battlefield(&g);
    let new: Vec<ObjectId> = after
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect();
    let [land] = new.as_slice() else {
        panic!("one land entered: {new:?}");
    };
    assert!(
        g.state()
            .object(*land)
            .is_some_and(mettle_core::GameObject::tapped)
    );
    let events = &g.events()[from..];
    assert!(events.iter().any(|e| matches!(
        e,
        Event::ZoneChange { new, to: ZoneId::Battlefield, .. } if new == land
    )));
    // It never was untapped there: nothing tapped it.
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Tapped { object } if object == land))
    );
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}
