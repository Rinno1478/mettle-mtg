//! The known differences of player rules and remembered exile (plan E4e):
//! KD-18 (a departed Test Sentinel's power), KD-19 (damage on a phased-out
//! permanent at cleanup), KD-20 (an opponent's Aura phasing in without its
//! host), KD-21 (Phyrexian life while life can't change), KD-22 (an
//! opponent's Aura phasing in with its host), KD-23 (cumulative upkeep of a
//! phased-out permanent), KD-24 (a copy's look-back) and the shapes of KD-14
//! read from the logs, each recognised as exactly its shape and nothing else
//! and reproduced by an E4e game against the old engine (spec §5.9). The
//! game's inputs come from a pilot played on the old engine alone
//! ([`piloted`]), with chosen decks, or are those of a gate game.

mod common;

use common::{
    creature, decision, deck, divergence, e3_spec, labelled, obj, permanent, piloted, priority,
    refused_from, script_of, spell, summary,
};
use kiln_engine::CardDef;
use kiln_engine::card::ManaAbility;
use mettle_cards::ir::{
    Ability, ActivatedAbility, CostPart, Effect, Keyword, ManaSpec, Quantity, StaticEffect, Timing,
    Trigger,
};
use mettle_parity::cards::{CardSets, card_sets_e4e, card_sets_e4g};
use mettle_parity::known::{
    BLUE_SOURCES, BONDER, CREATURE_MANA_SOURCES, LAND_TYPE_EFFECTS, LIFE_COST_SOURCES,
    MANA_SOURCES, PHYREXIAN_SPELLS, SORCERY_ABILITIES, SORCERY_SPEED_SPELLS, TYPELESS_LANDS,
    explain,
};
use mettle_parity::run::{
    DeckKind, Divergence, DivergenceKind, GameReport, GameSpec, Input, TriggerCause, TriggerExtra,
    run_game, run_game_with_decks,
};
use mettle_parity::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, PublicSummary, TargetRef,
};
use mettle_parity::suite::{e4e, select};
use mettle_types::CardType;

/// A 2-player game of 40-card E4e decks (40 turns).
fn e4e_spec(seed: u64) -> GameSpec {
    GameSpec {
        players: 2,
        deck: DeckKind::E4e { land_permille: 400 },
        ..e3_spec(seed)
    }
}

/// Plays `pilot`'s game with these cycles on the old engine alone, then in
/// lockstep with its inputs as the script.
fn lockstep(
    cycles: [&[&str]; 2],
    mut pilot: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Option<u32>,
) -> GameReport {
    let cards = card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
    let decks = [deck(&cards, cycles[0]), deck(&cards, cycles[1])];
    let spec = e4e_spec(7);
    let trace = piloted(&cards, &spec, &decks, |d, s| {
        Input::Choose(pilot(d, s).unwrap_or(0))
    });
    run_game_with_decks(&cards, &spec, &decks, &script_of(&trace))
}

/// How many permanents named `name` `player` controls in `s`.
fn controlled(s: &PublicSummary, player: u8, name: &str) -> usize {
    s.battlefield
        .iter()
        .filter(|p| p.controller == player && p.name == name)
        .count()
}

/// How many untapped permanents named `name` `player` controls in `s`.
fn untapped(s: &PublicSummary, player: u8, name: &str) -> usize {
    s.battlefield
        .iter()
        .filter(|p| p.controller == player && p.name == name && !p.tapped)
        .count()
}

fn own_main(d: &DecisionSnapshot, s: &PublicSummary) -> bool {
    d.tag == "Priority" && s.active == d.player && s.step.ends_with("Main") && s.stack.is_empty()
}

/// The divergence of `r`, with the kind and explanation asserted.
fn first_divergence(r: GameReport, kind: DivergenceKind, id: &str) -> Divergence {
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!((d.kind, d.explained), (kind, Some(id)), "{d:#?}");
    d
}

/// Changes mettle-core's state now.
fn new_now(d: &mut Divergence, f: impl Fn(&mut PublicSummary)) {
    if let Some(s) = &mut d.new_summary {
        f(s);
    }
}

/// P1 (seat 0) casts a Test Sentinel. P2 casts a Test Bolt at P1, which the
/// Sentinel triggers on (CR 603.2), and, with the trigger on the stack and
/// a second Test Bolt at the Sentinel (none if `spare`): the trigger resolves
/// with its source gone. mettle-core charges its last known power, 2
/// (CR 608.2h); the old engine reads 0 and asks P2. P2 casts the first Bolt
/// with `lands` untapped Mountains: with 2, the two Bolts leave nothing to pay
/// with, so mettle-core doesn't ask and P1 draws; with 4, both ask, P2
/// answers "Pay" and only mettle-core has it pay.
fn sentinel_game(spare: bool, lands: usize) -> GameReport {
    lockstep(
        [
            &["Test Plains", "Test Sentinel"],
            &["Test Mountain", "Test Bolt"],
        ],
        |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if d.player == 0 && own_main(d, s) => {
                labelled(d, "Play ").or_else(|| {
                    (controlled(s, 0, "Test Sentinel") == 0)
                        .then(|| labelled(d, "Cast Test Sentinel"))
                        .flatten()
                })
            }
            DecisionDetail::Priority { .. } if d.player == 1 => {
                let kill = !spare
                    && controlled(s, 0, "Test Sentinel") > 0
                    && s.stack.len() == 2
                    && s.stack[1].name == "Test Sentinel";
                let first = own_main(d, s)
                    && controlled(s, 0, "Test Sentinel") > 0
                    && untapped(s, 1, "Test Mountain") >= lands;
                labelled(d, "Play ").or_else(|| {
                    (kill || first)
                        .then(|| labelled(d, "Cast Test Bolt"))
                        .flatten()
                })
            }
            DecisionDetail::ChooseTarget { .. } if d.player == 1 => {
                if s.stack.len() > 1 {
                    labelled(d, "Target Test Sentinel")
                } else {
                    labelled(d, "Target P1")
                }
            }
            DecisionDetail::Optional { kind, .. } if kind == "PayUnless" => labelled(d, "Pay"),
            _ => None,
        },
    )
}

#[test] // CR 608.2h, CR 113.7a, spec §5.9: a test that reproduces it
fn kd_18_a_departed_sentinel_is_explained() {
    let d = first_divergence(sentinel_game(false, 2), DivergenceKind::Decision, "KD-18");
    assert_eq!(d.new_departed_sentinel, Some((0, 2)), "{d:#?}");
    // The shape only.
    refused_from(&d, |d| new_now(d, |s| s.players[1].life = 1));
    refused_from(&d, |d| new_now(d, |s| s.players[1].hand.clear()));
    refused_from(&d, |d| new_now(d, |s| s.battlefield.clear()));
    refused_from(&d, |d| {
        if let Some(o) = &mut d.old_decision {
            o.player = 0;
        }
    });
    // Not without the draw and the finished ability: the states alike.
    refused_from(&d, |d| d.new_summary.clone_from(&d.old_summary));
    // Nor with either one alone.
    refused_from(&d, |d| {
        let stack = d.old_summary.as_ref().map(|s| s.stack.clone());
        new_now(d, |s| s.stack = stack.clone().unwrap_or_default());
    });
    refused_from(&d, |d| {
        let players = d.old_summary.as_ref().map(|s| s.players.clone());
        new_now(d, |s| s.players = players.clone().unwrap_or_default());
    });
    // Nothing could be paid, so nothing is tapped or spent.
    refused_from(&d, |d| {
        // A Mountain of P2's tapped in mettle-core and not in the old engine.
        if let Some(s) = &mut d.old_summary
            && let Some(p) = s.battlefield.iter_mut().find(|p| p.controller == 1)
        {
            assert!(p.tapped);
            p.tapped = false;
        }
    });
    refused_from(&d, |d| new_now(d, |s| s.players[1].mana_pool[3] = 1));
}

/// P2 (seat 1) has less mana to hand than the Sentinel's last known power, 2,
/// or mettle-core should have asked (CR 118.12a, CR 608.2h).
#[test] // CR 608.2h, CR 118.12a
fn kd_18_drew_not_when_the_payer_could_pay() {
    let d = first_divergence(sentinel_game(false, 2), DivergenceKind::Decision, "KD-18");
    let add = |names: &'static [&str]| {
        move |s: &mut PublicSummary| {
            for name in names {
                s.battlefield.push(permanent(name, 1));
            }
        }
    };
    refused_from(&d, |d| {
        both_now(d, add(&["Test Mountain", "Test Mountain"]));
    });
    refused_from(&d, |d| both_now(d, add(&["Test Tomb"])));
    refused_from(&d, |d| both_now(d, |s| s.players[1].mana_pool[3] = 2));
    refused_from(&d, |d| {
        both_now(d, add(&["Test Mountain"]));
        both_now(d, |s| s.players[1].mana_pool[3] = 1);
    });
    // A Test Bonder adds one to what a source makes (CR 605.1b); a land type
    // gives a land without a mana ability one (CR 305.6).
    refused_from(&d, |d| both_now(d, add(&["Test Bonder", "Test Elf"])));
    refused_from(&d, |d| {
        both_now(d, add(&["Test Bonder", "Test Prism Bird"]));
    });
    refused_from(&d, |d| both_now(d, add(&["Test Crypt", "Test Fetch"])));
    // One mana, a tapped source or the opponent's mana can't pay 2.
    let mut other = d.clone();
    both_now(&mut other, add(&["Test Mountain", "Test Fetch"]));
    both_now(&mut other, |s| {
        let mut tapped = permanent("Test Tomb", 1);
        tapped.tapped = true;
        s.battlefield.push(tapped);
        s.battlefield.push(permanent("Test Tomb", 0));
    });
    assert_eq!(explain(&other), Some("KD-18"), "{other:#?}");
}

/// A Test Cradle adds a {G} for each creature its controller controls: with
/// two of P2's, it pays the Sentinel's last known power, 2; with one of
/// P2's and one of P1's, it does not. An enchantment a Test Opal animates
/// is a creature the summary shows no power for (Test Carpet, or a second
/// Opal), and a land type gives a Cradle with no creatures a mana ability
/// that adds one (CR 305.6, 305.7): mettle-core could pay with those too.
#[test] // CR 608.2h, CR 118.12a, CR 305.7, CR 613.1d
fn kd_18_a_cradle_counts_its_controllers_creatures() {
    let d = first_divergence(sentinel_game(false, 2), DivergenceKind::Decision, "KD-18");
    let add = |names: &'static [(&str, u8)]| {
        move |s: &mut PublicSummary| {
            for (name, controller) in names {
                s.battlefield.push(permanent(name, *controller));
            }
        }
    };
    refused_from(&d, |d| {
        both_now(d, |s| {
            s.battlefield.push(permanent("Test Cradle", 1));
            s.battlefield.push(creature("Test Bear", 1, 2, 2));
            s.battlefield.push(creature("Test Bear", 1, 2, 2));
        });
    });
    let mut one = d.clone();
    both_now(&mut one, |s| {
        s.battlefield.push(permanent("Test Cradle", 1));
        s.battlefield.push(creature("Test Bear", 1, 2, 2));
        s.battlefield.push(creature("Test Bear", 0, 2, 2));
    });
    assert_eq!(explain(&one), Some("KD-18"), "{one:#?}");
    // Under an Opal, P2's Test Carpet is P2's second creature; so is P2's
    // own Opal under P1's.
    let bear = |s: &mut PublicSummary| s.battlefield.push(creature("Test Bear", 1, 2, 2));
    refused_from(&d, |d| {
        both_now(
            d,
            add(&[("Test Opal", 0), ("Test Cradle", 1), ("Test Carpet", 1)]),
        );
        both_now(d, bear);
    });
    refused_from(&d, |d| {
        both_now(
            d,
            add(&[("Test Opal", 0), ("Test Cradle", 1), ("Test Opal", 1)]),
        );
        both_now(d, bear);
    });
    // A tapped Cradle adds no mana, however many creatures there are.
    let mut tapped = d.clone();
    both_now(&mut tapped, |s| {
        let mut cradle = permanent("Test Cradle", 1);
        cradle.tapped = true;
        s.battlefield.push(cradle);
        s.battlefield.push(creature("Test Bear", 1, 2, 2));
        s.battlefield.push(creature("Test Bear", 1, 2, 2));
    });
    assert_eq!(explain(&tapped), Some("KD-18"), "{tapped:#?}");
    // KD-21 counts the same mana under a Test Overseer, where any mana pays
    // for a card it exiled (CR 609.4b): a Cradle with a creature is mana to
    // hand, one with none is not.
    let mut overseer = first_divergence(probe_game(true), DivergenceKind::Decision, "KD-21");
    both_now(&mut overseer, |s| {
        s.battlefield.push(permanent("Test Overseer", 0));
        for p in s.battlefield.iter_mut().filter(|p| p.controller == 0) {
            p.tapped = true;
        }
        s.battlefield.push(permanent("Test Cradle", 0));
    });
    assert_eq!(explain(&overseer), Some("KD-21"), "{overseer:#?}");
    refused_from(&overseer, |d| {
        both_now(d, |s| s.battlefield.push(creature("Test Bear", 0, 2, 2)));
    });
    // A single Opal is no creature, and a Carpet is none without one.
    for names in [
        &[("Test Cradle", 1), ("Test Opal", 1)][..],
        &[("Test Cradle", 1), ("Test Carpet", 1)][..],
    ] {
        let mut alone = d.clone();
        both_now(&mut alone, |s| {
            for (name, controller) in names {
                s.battlefield.push(permanent(name, *controller));
            }
        });
        both_now(&mut alone, bear);
        assert_eq!(explain(&alone), Some("KD-18"), "{alone:#?}");
    }
    // Under a Test Crypt (every land a Swamp) or a Test Moon (nonbasic
    // lands Mountains), a Cradle with no creatures adds one, which with a
    // Test Mountain's pays 2.
    for effect in ["Test Crypt", "Test Moon"] {
        let typed = move |s: &mut PublicSummary| {
            s.battlefield.push(permanent(effect, 0));
            s.battlefield.push(permanent("Test Cradle", 1));
        };
        refused_from(&d, |d| {
            both_now(d, typed);
            both_now(d, add(&[("Test Mountain", 1)]));
        });
        // One mana alone can't pay 2.
        let mut alone = d.clone();
        both_now(&mut alone, typed);
        assert_eq!(explain(&alone), Some("KD-18"), "{alone:#?}");
    }
}

/// A parity pool's definitions on the old engine, tokens included, without the
/// hidden ones of the land types' abilities (CR 305.6).
fn pool_defs(cards: &CardSets) -> impl Iterator<Item = &CardDef> {
    cards
        .old
        .iter()
        .map(|(_, def)| def)
        .filter(|def| !def.name.ends_with("(intrinsic)"))
}

/// The mana abilities of `def` that the lists count, each with the ability
/// it is: those that work from the battlefield, tap their source, so only
/// an untapped source matters (CR 107.5), and add mana that can be spent on
/// anything. Neither engine counts the others when it judges what a player
/// can pay: an ability that works from a hand (CR 113.6m), one whose cost
/// sacrifices its source without tapping it, and one whose mana can be
/// spent only on some spells (CR 106.6). Any other mana ability without
/// {T} would have to be refused tapped too, and fails the test.
fn tap_sources(def: &CardDef) -> Vec<(&ManaAbility, &ActivatedAbility)> {
    def.mana_abilities
        .iter()
        .filter_map(|a| {
            let Ability::Activated(x) = &def.abilities[usize::from(a.ability)] else {
                panic!("{}: a mana ability that is not activated", def.name)
            };
            let sacrifices = x.cost.iter().any(|c| matches!(c, CostPart::Sacrifice(_)));
            if x.zone.is_some() || mana_specs(&x.effect).iter().any(|(_, r)| *r) {
                return None;
            }
            if x.cost.contains(&CostPart::Tap) {
                return Some((a, x));
            }
            assert!(sacrifices, "{} makes mana without {{T}}", def.name);
            None
        })
        .collect()
}

/// Each mana `effect` adds, anywhere in its tree, and whether that mana can
/// be spent only on some spells (CR 106.6).
fn mana_specs(effect: &Effect) -> Vec<(ManaSpec, bool)> {
    fn walk(v: &serde_json::Value, out: &mut Vec<(ManaSpec, bool)>) {
        match v {
            serde_json::Value::Object(o) => {
                if let Some(add) = o.get("add_mana") {
                    let mana = add.get("mana").cloned().unwrap_or_default();
                    let spec = serde_json::from_value(mana).unwrap_or_else(|e| panic!("{e}"));
                    out.push((spec, add.get("spend_only_on").is_some()));
                }
                o.values().for_each(|x| walk(x, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(
        &serde_json::to_value(effect).unwrap_or_else(|e| panic!("{e}")),
        &mut out,
    );
    out
}

/// Whether `spec` adds one {G} for each creature its controller controls.
fn per_creature(spec: &ManaSpec) -> bool {
    let creatures: Quantity =
        serde_json::from_str(r#"{"count":{"types":["creature"],"controller":"you"}}"#)
            .unwrap_or_else(|e| panic!("{e}"));
    matches!(spec, ManaSpec::Times { times, .. } if *times == creatures)
}

/// Whether `spec` can add blue mana (CR 106.1b) in some game: a fixed one
/// by its symbols, any other by the colors it may pick from.
fn can_make_blue(spec: &ManaSpec) -> bool {
    match spec {
        ManaSpec::Fixed(s) | ManaSpec::Times { mana: s, .. } => s.contains("{U}"),
        ManaSpec::OneOf(all) => all.iter().any(|s| s.contains("{U}")),
        ManaSpec::Colorless(_) => false,
        _ => true,
    }
}

/// Whether `effect`, or one of a [`StaticEffect::Multi`], gives lands a
/// basic land type (CR 305.7).
fn gives_a_land_type(effect: &StaticEffect) -> bool {
    match effect {
        StaticEffect::LandType { .. } => true,
        StaticEffect::Multi(all) => all.iter().any(gives_a_land_type),
        _ => false,
    }
}

/// Whether an `AddMana` is anywhere in `effect`'s tree, read from its
/// serialised form so that no kind of nesting is left out.
fn adds_mana(effect: &Effect) -> bool {
    fn holds(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => o.contains_key("add_mana") || o.values().any(holds),
            serde_json::Value::Array(a) => a.iter().any(holds),
            _ => false,
        }
    }
    holds(&serde_json::to_value(effect).unwrap_or_else(|e| panic!("{e}")))
}

#[test] // the walks the pool tests use
fn the_pool_walks_reach_nested_effects() {
    let land_type = StaticEffect::LandType {
        affected: Default::default(),
        land_type: "Swamp".to_owned(),
        replace: false,
    };
    assert!(gives_a_land_type(&StaticEffect::Multi(vec![land_type])));
    let add: Effect = serde_json::from_str(r#"{"add_mana":{"mana":"type_produced_by_trigger"}}"#)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(adds_mana(&Effect::May(Box::new(Effect::Seq(vec![add])))));
    assert!(!adds_mana(&Effect::May(Box::new(Effect::EntersTapped))));
    let creatures = r#"{"count":{"types":["creature"],"controller":"you"}}"#;
    let cradle: Effect = serde_json::from_str(&format!(
        r#"{{"add_mana":{{"mana":{{"times":{{"mana":"{{G}}","times":{creatures}}}}}}}}}"#
    ))
    .unwrap_or_else(|e| panic!("{e}"));
    let specs = mana_specs(&Effect::May(Box::new(Effect::Seq(vec![cradle]))));
    let [(spec, restricted)] = specs.as_slice() else {
        panic!("{specs:?}")
    };
    assert!(per_creature(spec) && !restricted, "{specs:?}");
    let fixed: Effect = serde_json::from_str(r#"{"add_mana":{"mana":{"fixed":"{G}"}}}"#)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(mana_specs(&fixed).iter().all(|(s, _)| !per_creature(s)));
}

/// The mana sources are the pool's permanents, tokens included, with a mana
/// ability the lists count ([`tap_sources`]); one that adds a {G} for each
/// creature its controller controls is a creature mana source, the others
/// are listed with the most mana one activation adds. The lands without
/// one, the cards that give lands a type, those that add mana by a trigger
/// and the sources that cost life are those listed.
#[test] // CR 605.1a, CR 605.1b, CR 305.6, CR 119.8, CR 106.6, CR 113.6m
fn mana_sources_are_the_pools() {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let (mut sources, mut typeless, mut typing) = (Vec::new(), Vec::new(), Vec::new());
    let (mut bonders, mut for_life) = (Vec::new(), Vec::new());
    let (mut resolving, mut per_creatures) = (Vec::new(), Vec::new());
    for def in pool_defs(&cards) {
        let name = def.name.as_str();
        let counted = tap_sources(def);
        let creature_source = counted.iter().any(|(_, x)| {
            mana_specs(&x.effect)
                .iter()
                .any(|(spec, _)| per_creature(spec))
        });
        if creature_source {
            assert_eq!(counted.len(), 1, "{name}: more mana abilities");
            per_creatures.push(name);
        } else if !counted.is_empty() {
            let mut most = 0;
            for (a, _) in &counted {
                // Any other dynamic ability (Test Tower's, one mana of the
                // commander color identity; Test Orchard's, one an
                // opponent's land could produce) counts as 1.
                if a.dynamic {
                    most = most.max(1);
                    continue;
                }
                let bags = a.bags.iter().map(|b| b.iter().map(|n| u32::from(*n)).sum());
                most = bags.fold(most, u32::max);
            }
            sources.push((name, most));
            let life = |(_, x): &(&ManaAbility, &ActivatedAbility)| {
                x.cost.iter().any(|p| matches!(p, CostPart::PayLife(_)))
            };
            if counted.iter().all(life) {
                for_life.push(name);
            }
        } else if def.is(CardType::Land) {
            typeless.push(name);
        }
        for ability in &def.abilities {
            match ability {
                Ability::Static(x) if gives_a_land_type(&x.effect) => typing.push(name),
                // Only a tap for mana makes the trigger a mana ability, which
                // adds its mana with the source's (CR 605.1b); the others
                // add theirs to the pool as they resolve.
                Ability::Triggered(x) if adds_mana(&x.effect) => match x.trigger {
                    Trigger::TapsForMana { .. } => bonders.push(name),
                    _ => resolving.push(name),
                },
                _ => {}
            }
        }
    }
    assert_eq!(sources, MANA_SOURCES);
    assert_eq!(per_creatures, CREATURE_MANA_SOURCES);
    assert_eq!(typeless, TYPELESS_LANDS);
    assert_eq!(typing, LAND_TYPE_EFFECTS);
    assert_eq!(bonders, [BONDER]);
    assert_eq!(resolving, ["Parity Bloom", "Test Carpet"]);
    assert_eq!(for_life, LIFE_COST_SOURCES);
}

/// The sorcery-speed abilities and spells that the priority rule of the
/// trigger differences and KD-10 reads are the pool's: a spell is every
/// card, lands aside, that is no instant and has no flash.
#[test] // CR 602.5d, CR 702.6a, CR 117.1a, CR 307.1, CR 702.8a
fn sorcery_abilities_and_sorcery_speed_spells_are_the_pools() {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let (mut abilities, mut spells) = (Vec::new(), Vec::new());
    for def in pool_defs(&cards) {
        for (i, ability) in def.abilities.iter().enumerate() {
            if matches!(ability, Ability::Activated(x) if x.timing == Timing::Sorcery) {
                let i = u8::try_from(i).unwrap_or_else(|e| panic!("{e}"));
                abilities.push((def.name.as_str(), i));
            }
        }
        let flash = def.abilities.contains(&Ability::Keyword(Keyword::Flash));
        if !def.token && !def.is(CardType::Land) && !def.is(CardType::Instant) && !flash {
            spells.push(def.name.as_str());
        }
    }
    assert_eq!(abilities, SORCERY_ABILITIES);
    assert_eq!(spells, SORCERY_SPEED_SPELLS);
}

/// Taps the first untapped permanent `player` controls.
fn tap_one(s: &mut PublicSummary, player: u8) {
    let p = s
        .battlefield
        .iter_mut()
        .find(|p| p.controller == player && !p.tapped)
        .unwrap_or_else(|| panic!("nothing untapped"));
    p.tapped = true;
}

/// The other shape: P2 can pay the last known power and does.
#[test] // CR 608.2h, CR 118.12a
fn kd_18_paying_a_departed_sentinels_power_is_explained() {
    let r = sentinel_game(false, 4);
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some("KD-18"), "{d:#?}");
    let tag = |x: &Option<DecisionSnapshot>| x.as_ref().map(|x| x.tag.clone());
    assert_eq!(tag(&d.previous), Some("Optional".to_owned()), "{d:#?}");
    // Not after "Don't pay".
    refused_from(&d, |d| d.last_input = Some(Input::Choose(0)));
    refused_from(&d, |d| new_now(d, |s| s.players[0].hand.clear()));
    // Had mettle-core paid without asking, both would ask a priority, the
    // payer's mana tapped in mettle-core only.
    let mut paid = d.clone();
    paid.old_decision = Some(priority(90, 1));
    paid.new_decision = Some(priority(90, 1));
    paid.new_summary.clone_from(&paid.old_summary);
    // With nothing tapped or spent, nothing shows that it paid.
    assert_eq!(explain(&paid), None, "{paid:#?}");
    new_now(&mut paid, |s| tap_one(s, 1));
    assert_eq!(explain(&paid), Some("KD-18"), "{paid:#?}");
}

#[test] // CR 608.2h
fn kd_18_not_while_the_sentinel_remains() {
    // The same difference at the resolution of a Sentinel that is still
    // there.
    let d = first_divergence(sentinel_game(false, 2), DivergenceKind::Decision, "KD-18");
    refused_from(&d, |d| d.new_departed_sentinel = None);
    // With the Sentinel there, both engines ask for its power and the game
    // goes on alike.
    assert_eq!(sentinel_game(true, 4).divergence, None);
}

/// P1 (seat 0) has a Test Pinger ping its own Test Bear (CR 120.3e) and then,
/// with `shelter`, casts Test Shelter: the Bear is phased out at cleanup,
/// where mettle-core removes its damage (CR 514.2) and the old engine does
/// not.
fn damaged_bear_game(shelter: bool) -> GameReport {
    lockstep(
        [
            &[
                "Test Mountain",
                "Test Mountain",
                "Test Forest",
                "Test Forest",
                "Test Plains",
                "Test Pinger",
                "Test Bear",
                "Test Shelter",
            ],
            &["Test Island"],
        ],
        |d, s| {
            let both = controlled(s, 0, "Test Pinger") > 0 && controlled(s, 0, "Test Bear") > 0;
            let hurt = s.battlefield.iter().any(|p| p.damage > 0);
            match &d.detail {
                DecisionDetail::Priority { .. } if d.player == 0 => {
                    if hurt && shelter && s.stack.is_empty() {
                        labelled(d, "Cast Test Shelter")
                    } else if own_main(d, s) {
                        labelled(d, "Play ")
                            .or_else(|| {
                                (controlled(s, 0, "Test Pinger") == 0)
                                    .then(|| labelled(d, "Cast Test Pinger"))
                                    .flatten()
                            })
                            .or_else(|| {
                                (controlled(s, 0, "Test Bear") == 0)
                                    .then(|| labelled(d, "Cast Test Bear"))
                                    .flatten()
                            })
                            .or_else(|| {
                                (both && !hurt && untapped(s, 0, "Test Plains") > 0)
                                    .then(|| labelled(d, "Activate Test Pinger ability 1"))
                                    .flatten()
                            })
                    } else {
                        None
                    }
                }
                DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Pinger" => {
                    labelled(d, "Target Test Bear")
                }
                _ => None,
            }
        },
    )
}

#[test] // CR 514.2, spec §5.9: a test that reproduces it
fn kd_19_damage_on_a_phased_out_creature_is_explained() {
    let d = first_divergence(damaged_bear_game(true), DivergenceKind::Summary, "KD-19");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    let damage = |s: &PublicSummary| -> Vec<u32> {
        s.battlefield
            .iter()
            .filter(|p| p.name == "Test Bear")
            .map(|p| p.damage)
            .collect()
    };
    assert_eq!((damage(old), damage(new)), (vec![1], vec![0]));
    // Only the damaged Bear counts: the Pinger phased in too, undamaged, so
    // its loss is not this.
    assert_eq!(d.new_cleanup_phased.len(), 1, "{d:#?}");
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield.retain(|p| p.name != "Test Pinger");
            s.players[0].graveyard.push("Test Pinger".into());
        }
    });
    // The creature the damage killed is that shape too: in the old engine's
    // graveyard and only on mettle-core's battlefield.
    let mut dead = d.clone();
    if let Some(s) = &mut dead.old_summary {
        s.battlefield.retain(|p| p.name != "Test Bear");
        s.players[0].graveyard.push("Test Bear".into());
    }
    assert_eq!(explain(&dead), Some("KD-19"), "{dead:#?}");
    // Anything else besides: not it.
    refused_from(&d, |d| new_now(d, |s| s.players[0].life = 3));
    refused_from(&d, |d| new_now(d, |s| s.battlefield[0].tapped = true));
    refused_from(&d, |d| d.kind = DivergenceKind::Decision);
}

#[test] // CR 514.2
fn kd_19_not_without_phasing() {
    // The same difference in damage on a permanent that was not phased out.
    let d = first_divergence(damaged_bear_game(true), DivergenceKind::Summary, "KD-19");
    refused_from(&d, |d| d.new_cleanup_phased.clear());
    // Without the Shelter, both engines remove the damage at cleanup.
    assert_eq!(damaged_bear_game(false).divergence, None);
}

/// P2 (seat 1) casts Test Blessing on the Test Bear of P1 (with `opponents`)
/// or on its own, and P1 casts Test Shelter; with `own`, P1 has first put a
/// Test Blessing of its own on its Bear, which phases out with it too. The old engine phases P2's Blessing
/// in at P2's untap step; mettle-core keeps it with its host (CR 702.26g).
fn blessed_bear_game(opponents: bool, own: bool) -> GameReport {
    lockstep(
        [
            &[
                "Test Forest",
                "Test Plains",
                "Test Bear",
                "Test Shelter",
                "Test Blessing",
            ],
            &["Test Plains", "Test Forest", "Test Bear", "Test Blessing"],
        ],
        move |d, s| {
            let blessed = |p: u8| controlled(s, p, "Test Blessing") > 0;
            match &d.detail {
                DecisionDetail::Priority { .. } if d.player == 0 => {
                    if own_main(d, s) {
                        labelled(d, "Play ")
                            .or_else(|| {
                                (controlled(s, 0, "Test Bear") == 0)
                                    .then(|| labelled(d, "Cast Test Bear"))
                                    .flatten()
                            })
                            .or_else(|| {
                                (own && controlled(s, 0, "Test Bear") > 0 && !blessed(0))
                                    .then(|| labelled(d, "Cast Test Blessing"))
                                    .flatten()
                            })
                            .or_else(|| {
                                (blessed(1) && (!own || blessed(0)))
                                    .then(|| labelled(d, "Cast Test Shelter"))
                                    .flatten()
                            })
                    } else {
                        None
                    }
                }
                DecisionDetail::Priority { .. } if own_main(d, s) => labelled(d, "Play ")
                    .or_else(|| {
                        (!opponents && controlled(s, 1, "Test Bear") == 0)
                            .then(|| labelled(d, "Cast Test Bear"))
                            .flatten()
                    })
                    .or_else(|| {
                        let host = u8::from(!opponents);
                        (controlled(s, host, "Test Bear") > 0 && !blessed(1))
                            .then(|| labelled(d, "Cast Test Blessing"))
                            .flatten()
                    }),
                DecisionDetail::ChooseTarget { spell, targets, .. }
                    if spell.name == "Test Blessing" =>
                {
                    let host = if d.player == 0 {
                        0
                    } else {
                        u8::from(!opponents)
                    };
                    targets
                        .iter()
                        .position(|t| {
                            matches!(t, Some(TargetRef::Object(o))
                                if s.battlefield.get(o.index).is_some_and(|p| p.controller == host))
                        })
                        .and_then(|i| u32::try_from(i).ok())
                }
                _ => None,
            }
        },
    )
}

#[test] // CR 702.26g, spec §5.9: a test that reproduces it
fn kd_20_an_opponents_aura_phasing_in_early_is_explained() {
    let d = first_divergence(
        blessed_bear_game(true, false),
        DivergenceKind::Summary,
        "KD-20",
    );
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    // At P2's turn: the old engine has P2's Blessing back without its host.
    assert_eq!(old.active, 1);
    assert_eq!(
        (
            controlled(old, 1, "Test Blessing"),
            controlled(new, 1, "Test Blessing")
        ),
        (1, 0)
    );
    assert_eq!(controlled(old, 0, "Test Bear"), 0);
    assert_eq!(d.new_held_attachments, [("Test Blessing".to_owned(), 1, 1)]);
    // Nothing else may differ.
    refused_from(&d, |d| new_now(d, |s| s.players[0].life = 3));
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield.push(creature("Test Bear", 0, 2, 2));
        }
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield.push(permanent("Test Blessing", 1));
        }
    });
}

#[test] // CR 702.26g
fn kd_20_not_with_one_controller() {
    // P1's own Blessing phased out with its Bear too: mettle-core holds it,
    // but it is no attachment of another controller, so the old engine having
    // it back would not be this.
    let d = first_divergence(
        blessed_bear_game(true, true),
        DivergenceKind::Summary,
        "KD-20",
    );
    assert_eq!(d.new_held_attachments, [("Test Blessing".to_owned(), 1, 1)]);
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield.push(permanent("Test Blessing", 0));
        }
    });
    // Without what mettle-core holds, nothing explains the Aura.
    refused_from(&d, |d| d.new_held_attachments.clear());
    // P2 enchants its own Bear, and P1's Shelter phases neither out: no
    // divergence.
    assert_eq!(blessed_bear_game(false, false).divergence, None);
}

/// The state of KD-20 on a made-up divergence: the old engine has P2's
/// Blessing back, before P1's Bear.
fn blessing_back_early(kind: DivergenceKind) -> Divergence {
    let mut new = summary(5, 1, [true, true, false]);
    new.battlefield = vec![creature("Test Bear", 0, 2, 2)];
    let mut old = new.clone();
    old.battlefield.insert(0, permanent("Test Blessing", 1));
    let mut d = divergence(kind, old, new);
    d.new_held_attachments = vec![("Test Blessing".to_owned(), 1, 1)];
    d
}

/// A decision of P2's about a card at `place` of the battlefield.
fn choose_at(purpose: &str, place: usize, labels: &[&str]) -> DecisionSnapshot {
    let detail = DecisionDetail::ChooseCard {
        source: obj("Test Bear", "Battlefield", place),
        purpose: purpose.to_owned(),
        cards: vec![Some(obj("Test Bear", "Battlefield", place))],
    };
    let mut d = decision(40, "ChooseCard", 1, detail);
    d.labels = labels.iter().map(|l| (*l).to_owned()).collect();
    d
}

#[test] // CR 702.26g
fn kd_20_an_option_for_the_held_attachment_is_explained() {
    let asks = |labels: &[&str]| {
        let mut p = priority(40, 1);
        p.labels = labels.iter().map(|l| (*l).to_owned()).collect();
        Some(p)
    };
    let mut d = blessing_back_early(DivergenceKind::Decision);
    d.old_decision = asks(&["Pass", "Target Test Blessing"]);
    d.new_decision = asks(&["Pass"]);
    assert_eq!(explain(&d), Some("KD-20"), "{d:#?}");
    // The extra option in mettle-core alone.
    refused_from(&d, |d| {
        d.old_decision = asks(&["Pass"]);
        d.new_decision = asks(&["Pass", "Target Test Blessing"]);
    });
}

#[test] // CR 702.26g
fn kd_20_not_an_option_for_another_card() {
    let asks = |labels: &[&str]| {
        let mut p = priority(40, 1);
        p.labels = labels.iter().map(|l| (*l).to_owned()).collect();
        Some(p)
    };
    let mut d = blessing_back_early(DivergenceKind::Decision);
    d.old_decision = asks(&["Pass", "Target Test Bear"]);
    d.new_decision = asks(&["Pass"]);
    assert_eq!(explain(&d), None, "{d:#?}");
}

#[test] // CR 702.26g
fn kd_20_equal_labels_at_shifted_places_are_explained() {
    let mut d = blessing_back_early(DivergenceKind::Decision);
    d.old_decision = Some(choose_at("Search", 1, &["Test Bear"]));
    d.new_decision = Some(choose_at("Search", 0, &["Test Bear"]));
    assert_eq!(explain(&d), Some("KD-20"), "{d:#?}");
    // Another decision besides the shifted places, a place that did not
    // shift, or the Blessing itself among the old engine's cards.
    refused_from(&d, |d| {
        d.new_decision = Some(choose_at("PutOnTop", 0, &["Test Bear"]));
    });
    refused_from(&d, |d| {
        d.new_decision = Some(choose_at("Search", 1, &["Test Bear"]));
    });
    refused_from(&d, |d| {
        d.old_decision = Some(choose_at("Search", 0, &["Test Bear"]));
    });
}

#[test] // CR 702.26g
fn kd_22_not_with_a_different_detail() {
    let mut old = summary(5, 0, [true, true, false]);
    old.battlefield = vec![creature("Test Bear", 0, 2, 2)];
    let mut new = old.clone();
    new.battlefield = vec![permanent("Test Sword", 1), creature("Test Bear", 0, 4, 2)];
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.new_rejoined = vec![(0, 1)];
    d.old_decision = Some(choose_at("Search", 0, &["Test Bear"]));
    d.new_decision = Some(choose_at("Search", 1, &["Test Bear"]));
    assert_eq!(explain(&d), Some("KD-22"), "{d:#?}");
    refused_from(&d, |d| {
        d.new_decision = Some(choose_at("PutOnTop", 1, &["Test Bear"]));
    });
    refused_from(&d, |d| {
        d.new_decision = Some(choose_at("Search", 0, &["Test Bear"]));
    });
    // A place after the attachment left unshifted: the old engine's cards are
    // at 1, as mettle-core's are, though its source moved down.
    refused_from(&d, |d| {
        if let Some(o) = &mut d.old_decision
            && let DecisionDetail::ChooseCard { cards, .. } = &mut o.detail
        {
            *cards = vec![Some(obj("Test Bear", "Battlefield", 1))];
        }
    });
}

/// A decision of P2's about one of `places` of the battlefield, each named,
/// its source in the graveyard.
fn choose_among(purpose: &str, places: &[(&str, usize)]) -> Option<DecisionSnapshot> {
    let at = |(name, place): &(&str, usize)| Some(obj(name, "Battlefield", *place));
    let detail = DecisionDetail::ChooseCard {
        source: obj("Test Bolt", "Graveyard(P2)", 0),
        purpose: purpose.to_owned(),
        cards: places.iter().map(at).collect(),
    };
    let mut d = decision(40, "ChooseCard", 1, detail);
    d.labels = places.iter().map(|(n, _)| (*n).to_owned()).collect();
    Some(d)
}

/// KD-20's extra options: the rest of the decision is the same.
#[test] // CR 702.26g
fn kd_20_not_an_extra_option_with_another_detail() {
    let mut d = blessing_back_early(DivergenceKind::Decision);
    d.old_decision = choose_among("Search", &[("Test Blessing", 0), ("Test Bear", 1)]);
    d.new_decision = choose_among("Search", &[("Test Bear", 0)]);
    assert_eq!(explain(&d), Some("KD-20"), "{d:#?}");
    refused_from(&d, |d| {
        d.new_decision = choose_among("PutOnTop", &[("Test Bear", 0)]);
    });
    // The option both have did not shift.
    refused_from(&d, |d| {
        d.new_decision = choose_among("Search", &[("Test Bear", 1)]);
    });
}

/// KD-22's extra options: the rest of the decision is the same.
#[test] // CR 702.26g
fn kd_22_not_an_extra_option_with_another_detail() {
    let mut old = summary(5, 0, [true, true, false]);
    old.battlefield = vec![creature("Test Bear", 0, 2, 2)];
    let mut new = old.clone();
    new.battlefield = vec![permanent("Test Sword", 1), creature("Test Bear", 0, 4, 2)];
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.new_rejoined = vec![(0, 1)];
    d.old_decision = choose_among("Search", &[("Test Bear", 0)]);
    d.new_decision = choose_among("Search", &[("Test Sword", 0), ("Test Bear", 1)]);
    assert_eq!(explain(&d), Some("KD-22"), "{d:#?}");
    refused_from(&d, |d| {
        d.old_decision = choose_among("PutOnTop", &[("Test Bear", 0)]);
    });
    refused_from(&d, |d| {
        d.old_decision = choose_among("Search", &[("Test Bear", 1)]);
    });
}

/// P1 (seat 0) casts Test Shelter (with `shelter`) holding a Test Probe
/// ({U/P}) and no blue source: under the Shelter it can't pay 2 life
/// (CR 119.8); the old engine lets it.
fn probe_game(shelter: bool) -> GameReport {
    lockstep(
        [
            &["Test Plains", "Test Shelter", "Test Probe"],
            &["Test Island"],
        ],
        move |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if d.player == 0 && own_main(d, s) => {
                labelled(d, "Play ")
                    .or_else(|| shelter.then(|| labelled(d, "Cast Test Shelter")).flatten())
            }
            _ => None,
        },
    )
}

#[test] // CR 119.8, spec §5.9: a test that reproduces it
fn kd_21_phyrexian_life_under_the_shelter_is_explained() {
    let d = first_divergence(probe_game(true), DivergenceKind::Decision, "KD-21");
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert!(o.labels.contains(&"Cast Test Probe".to_owned()), "{o:?}");
    assert!(!n.labels.contains(&"Cast Test Probe".to_owned()), "{n:?}");
    assert_eq!(d.new_life_locked, [0]);
    refused_from(&d, |d| new_now(d, |s| s.players[0].life = 3));
    refused_from(&d, |d| {
        if let Some(o) = &mut d.old_decision {
            o.labels.push("Cast Test Bear".to_owned());
        }
    });
}

/// The other shape, on a made-up divergence: P1 is asked how to pay Test
/// Probe's {U/P}, life among the ways, where mettle-core, left with mana
/// only, asks for the mana. A game reaches it only if a Probe arrives after
/// a blue source that was played under the Shelter: any earlier priority
/// with the Probe in hand already differs.
#[test] // CR 119.8, CR 107.4f
fn kd_21_the_way_to_pay_a_phyrexian_symbol_is_explained() {
    let state = summary(5, 0, [true, true, false]);
    let probe = obj("Test Probe", "Stack", 0);
    let mut d = divergence(DivergenceKind::Decision, state.clone(), state);
    d.new_life_locked = vec![0];
    d.old_decision = Some(decision(
        40,
        "ChooseSymbolPay",
        0,
        DecisionDetail::ChooseSymbolPay {
            spell: probe.clone(),
            symbol: "{U/P}".to_owned(),
            options: vec!["Mana(Blue)".to_owned(), "TwoLife".to_owned()],
        },
    ));
    d.new_decision = Some(decision(
        40,
        "PayMana",
        0,
        DecisionDetail::PayMana {
            spell: probe,
            plans: Vec::new(),
        },
    ));
    assert_eq!(explain(&d), Some("KD-21"), "{d:#?}");
    refused_from(&d, |d| d.new_life_locked.clear());
    refused_from(&d, |d| d.new_decision = Some(priority(40, 0)));
    refused_from(&d, |d| new_now(d, |s| s.players[0].life = 3));
    refused_from(&d, |d| {
        if let Some(o) = &mut d.old_decision
            && let DecisionDetail::ChooseSymbolPay { options, .. } = &mut o.detail
        {
            options.pop();
        }
    });
}

#[test] // CR 119.8
fn kd_21_not_without_the_rule() {
    // The same extra cast for a player whose life can change.
    let d = first_divergence(probe_game(true), DivergenceKind::Decision, "KD-21");
    refused_from(&d, |d| d.new_life_locked.clear());
    refused_from(&d, |d| d.new_life_locked = vec![1]);
    // Without the Shelter both engines offer the Probe.
    assert_eq!(probe_game(false).divergence, None);
}

/// Changes both engines' states now, which stay alike.
fn both_now(d: &mut Divergence, f: impl Fn(&mut PublicSummary)) {
    for s in [&mut d.old_summary, &mut d.new_summary]
        .into_iter()
        .flatten()
    {
        f(s);
    }
}

#[test] // CR 119.8, CR 107.4f
fn kd_21_not_with_an_untapped_blue_source() {
    let d = first_divergence(probe_game(true), DivergenceKind::Decision, "KD-21");
    for name in BLUE_SOURCES {
        let mut with = d.clone();
        both_now(&mut with, |s| s.battlefield.push(permanent(name, 0)));
        // A player whose life can't change can't pay the life a Confluence
        // costs (CR 119.8).
        let id = (*name == "Test Confluence").then_some("KD-21");
        assert_eq!(explain(&with), id, "{with:#?}");
    }
    // A tapped one, or an opponent's, pays nothing.
    let mut other = d.clone();
    both_now(&mut other, |s| {
        let mut tapped = permanent("Test Island", 0);
        tapped.tapped = true;
        s.battlefield.push(tapped);
        s.battlefield.push(permanent("Test Island", 1));
    });
    assert_eq!(explain(&other), Some("KD-21"), "{other:#?}");
}

#[test] // CR 119.8, CR 107.4f
fn kd_21_not_with_blue_in_the_pool() {
    let d = first_divergence(probe_game(true), DivergenceKind::Decision, "KD-21");
    refused_from(&d, |d| both_now(d, |s| s.players[0].mana_pool[1] = 1));
}

/// Test Overseer lets mana of any color pay for a card it exiled (CR 609.4b),
/// so under one any mana could pay for an exiled Probe.
#[test] // CR 119.8, CR 609.4b
fn kd_21_not_with_any_mana_under_an_overseer() {
    let d = first_divergence(probe_game(true), DivergenceKind::Decision, "KD-21");
    let mut overseer = d.clone();
    both_now(&mut overseer, |s| {
        s.battlefield.push(permanent("Test Overseer", 0));
        let mut tapped = permanent("Test Mountain", 0);
        tapped.tapped = true;
        s.battlefield.push(tapped);
        s.battlefield.push(permanent("Test Mountain", 1));
    });
    assert_eq!(explain(&overseer), Some("KD-21"), "{overseer:#?}");
    refused_from(&overseer, |d| {
        both_now(d, |s| s.battlefield.push(permanent("Test Mountain", 0)));
    });
    refused_from(&overseer, |d| {
        both_now(d, |s| s.players[0].mana_pool[3] = 1);
    });
    let mut life = overseer.clone();
    both_now(&mut life, |s| {
        s.battlefield.push(permanent("Test Confluence", 0));
    });
    assert_eq!(explain(&life), Some("KD-21"), "{life:#?}");
    // Without the Overseer a Mountain's mana can't pay {U/P}.
    let mut red = d.clone();
    both_now(&mut red, |s| {
        s.battlefield.push(permanent("Test Mountain", 0));
    });
    assert_eq!(explain(&red), Some("KD-21"), "{red:#?}");
}

/// KD-21's list of blue sources is the pool's permanents, tokens included,
/// with a mana ability the lists count ([`tap_sources`]) that can make blue
/// in some game (CR 605.1a), whatever a condition or the game's state lets
/// it make now.
#[test] // CR 605.1a, CR 106.7
fn blue_sources_are_the_pools() {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let blue: Vec<&str> = pool_defs(&cards)
        .filter(|def| {
            tap_sources(def).iter().any(|(a, x)| {
                if a.dynamic {
                    mana_specs(&x.effect)
                        .iter()
                        .any(|(spec, _)| can_make_blue(spec))
                } else {
                    a.bags.iter().any(|b| b[1] > 0)
                }
            })
        })
        .map(|def| def.name.as_str())
        .collect();
    assert_eq!(blue, BLUE_SOURCES);
}

/// The spells KD-21 is about are the E4g pool's cards with a Phyrexian mana
/// symbol (CR 107.4f).
#[test] // CR 107.4f
fn the_phyrexian_spells_are_the_pools() {
    let cards = card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
    let phyrexian: Vec<&str> = cards
        .old_ids
        .iter()
        .map(|id| cards.old.get(*id))
        .filter(|d| {
            d.mana_cost
                .as_ref()
                .is_some_and(|c| c.to_string().contains("/P}"))
        })
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(phyrexian, PHYREXIAN_SPELLS);
}

/// The E4e mechanisms the report counts, each in a game that uses it: a
/// Sentinel's trigger, a Shelter's phasing, a Mimic's choice of what to copy,
/// an Overseer's controlled search and a Scepter's copy of a card.
#[test] // CR 603.2, CR 702.26, CR 707.5, CR 723.5, CR 707.12
fn the_report_counts_the_e4e_mechanisms() {
    assert!(sentinel_game(true, 4).sentinel_triggers > 0);
    assert!(damaged_bear_game(true).phased > 0);
    let main = |d: &DecisionSnapshot, s: &PublicSummary, casts: &[&str]| {
        own_main(d, s)
            .then(|| {
                labelled(d, "Play ").or_else(|| {
                    casts
                        .iter()
                        .find(|c| controlled(s, d.player, c) == 0)
                        .and_then(|c| labelled(d, &format!("Cast {c}")))
                })
            })
            .flatten()
    };
    let r = lockstep(
        [
            &["Test Island", "Test Forest", "Test Bear", "Test Mimic"],
            &["Test Island"],
        ],
        |d, s| match &d.detail {
            DecisionDetail::ChooseCard { purpose, .. } if purpose == "Copy" => Some(1),
            _ => main(d, s, &["Test Bear", "Test Mimic"]),
        },
    );
    assert_eq!(r.divergence, None);
    assert!(r.copy_choices > 0);
    let r = lockstep(
        [
            &["Test Island", "Test Swamp", "Test Overseer"],
            &["Test Swamp", "Test Tutor", "Test Island"],
        ],
        |d, s| match &d.detail {
            DecisionDetail::ChooseCard { purpose, .. } if purpose == "Search" => Some(1),
            _ if d.player == 0 => main(d, s, &["Test Overseer"]),
            _ => main(d, s, &[]).or_else(|| {
                (controlled(s, 0, "Test Overseer") > 0)
                    .then(|| labelled(d, "Cast Test Tutor"))
                    .flatten()
            }),
        },
    );
    assert_eq!(r.divergence, None);
    assert!(r.controlled_searches > 0);
    let r = lockstep(
        [
            &[
                "Test Mountain",
                "Test Mountain",
                "Test Scepter",
                "Test Bolt",
            ],
            &["Test Island"],
        ],
        |d, s| match &d.detail {
            DecisionDetail::Optional { .. } => labelled(d, "Yes"),
            DecisionDetail::Priority { .. } if d.player == 0 && s.stack.is_empty() => {
                main(d, s, &["Test Scepter"]).or_else(|| {
                    (!s.exile.is_empty())
                        .then(|| labelled(d, "Activate Test Scepter ability"))
                        .flatten()
                })
            }
            _ => None,
        },
    );
    assert_eq!(r.divergence, None);
    assert!(r.card_copies > 0, "{r:#?}");
}

/// P2 (seat 1) casts a Test Blessing on the Test Bear of P1 (on its own Bear
/// without `opponents`), and P1 casts Test Shelter during P2's turn: P1's
/// untap step comes first, where mettle-core phases the Blessing in with the
/// Bear (CR 702.26g). The old engine waits for the Blessing controller's.
fn sheltered_in_their_turn_game(opponents: bool) -> GameReport {
    lockstep(
        [
            &["Test Forest", "Test Plains", "Test Bear", "Test Shelter"],
            &["Test Plains", "Test Forest", "Test Bear", "Test Blessing"],
        ],
        move |d, s| {
            let blessed = controlled(s, 1, "Test Blessing") > 0;
            let host = u8::from(!opponents);
            match &d.detail {
                DecisionDetail::Priority { .. } if d.player == 0 => {
                    if blessed && s.active == 1 && s.stack.is_empty() {
                        labelled(d, "Cast Test Shelter")
                    } else if own_main(d, s) {
                        labelled(d, "Play ").or_else(|| {
                            (controlled(s, 0, "Test Bear") == 0)
                                .then(|| labelled(d, "Cast Test Bear"))
                                .flatten()
                        })
                    } else {
                        None
                    }
                }
                DecisionDetail::Priority { .. } if own_main(d, s) => labelled(d, "Play ")
                    .or_else(|| {
                        (!opponents && controlled(s, 1, "Test Bear") == 0)
                            .then(|| labelled(d, "Cast Test Bear"))
                            .flatten()
                    })
                    .or_else(|| {
                        (controlled(s, host, "Test Bear") > 0 && !blessed)
                            .then(|| labelled(d, "Cast Test Blessing"))
                            .flatten()
                    }),
                DecisionDetail::ChooseTarget { spell, targets, .. }
                    if spell.name == "Test Blessing" =>
                {
                    targets
                        .iter()
                        .position(|t| {
                            matches!(t, Some(TargetRef::Object(o))
                                if s.battlefield.get(o.index).is_some_and(|p| p.controller == host))
                        })
                        .and_then(|i| u32::try_from(i).ok())
                }
                _ => None,
            }
        },
    )
}

#[test] // CR 702.26g, spec §5.9: a test that reproduces it
fn kd_22_an_opponents_aura_phasing_in_with_its_host_is_explained() {
    let r = sheltered_in_their_turn_game(true);
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some("KD-22"), "{d:#?}");
    assert_eq!(d.kind, DivergenceKind::Decision, "{d:#?}");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    // At P1's turn: only mettle-core has P2's Blessing, on the Bear.
    assert_eq!(old.active, 0);
    let both = |name: &str, p: u8| (controlled(old, p, name), controlled(new, p, name));
    assert_eq!(both("Test Blessing", 1), (0, 1));
    assert_eq!(both("Test Bear", 0), (1, 1));
    assert_eq!(d.new_rejoined.len(), 1, "{d:#?}");
    let (_, host) = d.new_rejoined[0];
    assert_eq!(new.battlefield[host].power, Some(3));
    // Nothing else may differ.
    refused_from(&d, |d| d.new_rejoined.clear());
    refused_from(&d, |d| new_now(d, |s| s.players[0].life = 3));
    refused_from(&d, |d| {
        new_now(d, |s| {
            s.battlefield[host].power = Some(4);
        });
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.battlefield.push(permanent("Test Blessing", 1));
        }
    });
    // With P2's Blessing on P2's own Bear, P1's Shelter phases neither out.
    assert_eq!(sheltered_in_their_turn_game(false).divergence, None);
}

/// KD-22's other shape, on a made-up divergence: the states differ as above,
/// and both engines ask the same priority, mettle-core with one option more,
/// which names the Test Sword that only it has.
#[test] // CR 702.26g
fn kd_22_an_option_for_the_attachment_is_explained() {
    let mut old = summary(5, 0, [true, true, false]);
    old.battlefield = vec![creature("Test Bear", 0, 2, 2)];
    let mut new = old.clone();
    new.battlefield = vec![creature("Test Bear", 0, 4, 2), permanent("Test Sword", 1)];
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.new_rejoined = vec![(1, 0)];
    let asks = |labels: &[&str]| {
        let mut p = priority(40, 0);
        p.labels = labels.iter().map(|l| (*l).to_owned()).collect();
        Some(p)
    };
    d.old_decision = asks(&["Pass"]);
    d.new_decision = asks(&["Pass", "Target Test Sword"]);
    assert_eq!(explain(&d), Some("KD-22"), "{d:#?}");
    // An extra option that names no such attachment.
    refused_from(&d, |d| d.new_decision = asks(&["Pass", "Target Test Bear"]));
    refused_from(&d, |d| {
        d.new_decision = asks(&["Pass", "Target Test Sword", "Cast Test Bolt"]);
    });
    // The extra option in the old engine alone.
    refused_from(&d, |d| {
        d.old_decision = asks(&["Pass", "Target Test Sword"]);
        d.new_decision = asks(&["Pass"]);
    });
    refused_from(&d, |d| d.new_decision = asks(&["Target Test Sword"]));
}

/// P1 (seat 0) keeps a Test Hoarder, paying its cumulative upkeep, and with
/// its trigger on the stack casts Test Shelter (with `shelter`), which phases
/// it out with P1's lands; with `float`, P1 first taps an Island, so it
/// still could pay.
fn hoarder_game(float: bool, shelter: bool) -> GameReport {
    lockstep(
        [
            &[
                "Test Island",
                "Test Plains",
                "Test Island",
                "Test Hoarder",
                "Test Shelter",
            ],
            &["Test Mountain"],
        ],
        move |d, s| {
            let upkeep = s
                .stack
                .last()
                .is_some_and(|i| i.name == "Test Hoarder" && i.triggered);
            match &d.detail {
                DecisionDetail::Optional { kind, .. } if d.player == 0 && kind == "PayUnless" => {
                    labelled(d, "Pay")
                }
                DecisionDetail::Priority { .. } if d.player == 0 && upkeep && shelter => {
                    let floating = s.players[0].mana_pool[1] > 0;
                    labelled(d, "Cast Test Shelter")
                        .filter(|_| !float || floating)
                        .or_else(|| {
                            (float && !floating && labelled(d, "Cast Test Shelter").is_some())
                                .then(|| labelled(d, "Tap Test Island for {U}"))
                                .flatten()
                        })
                }
                DecisionDetail::Priority { .. } if d.player == 0 && own_main(d, s) => {
                    // With the Shelter already in hand, so that it goes
                    // at the first upkeep, when one mana pays.
                    let ready = s.players[0].hand.iter().any(|c| c == "Test Shelter");
                    labelled(d, "Play ").or_else(|| {
                        (ready && controlled(s, 0, "Test Hoarder") == 0)
                            .then(|| labelled(d, "Cast Test Hoarder"))
                            .flatten()
                    })
                }
                _ => None,
            }
        },
    )
}

#[test] // CR 702.24a, CR 702.26b, spec §5.9: a test that reproduces it
fn kd_23_sacrificing_a_phased_out_hoarder_is_explained() {
    let d = first_divergence(hoarder_game(false, true), DivergenceKind::Summary, "KD-23");
    let (Some(old), Some(new)) = (&d.old_summary, &d.new_summary) else {
        panic!("{d:?}")
    };
    let in_gy = |s: &PublicSummary| s.players[0].graveyard.contains(&"Test Hoarder".to_owned());
    assert!(in_gy(old) && !in_gy(new), "{d:#?}");
    assert_eq!(d.new_phased_upkeep, Some(("Test Hoarder".to_owned(), 0, 0)));
    refused_from(&d, |d| d.new_phased_upkeep = None);
    refused_from(&d, |d| new_now(d, |s| s.players[0].life = 3));
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            s.players[0].graveyard.push("Test Island".into());
        }
    });
    // Without the Shelter, P1 goes on paying in both engines.
    assert_eq!(hoarder_game(false, false).divergence, None);
}

#[test] // CR 702.24a, CR 702.26b
fn kd_23_asking_to_pay_for_a_phased_out_hoarder_is_explained() {
    let d = first_divergence(hoarder_game(true, true), DivergenceKind::Decision, "KD-23");
    let (Some(o), Some(n)) = (&d.old_decision, &d.new_decision) else {
        panic!("{d:?}")
    };
    assert_eq!((o.tag.as_str(), n.tag.as_str()), ("Optional", "Priority"));
    refused_from(&d, |d| d.new_phased_upkeep = None);
    refused_from(&d, |d| new_now(d, |s| s.players[0].mana_pool[1] = 0));
    // Nor where mettle-core's priority is another player's, or decided by one.
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision {
            n.player = 1;
            n.decider = 1;
        }
    });
    refused_from(&d, |d| {
        if let Some(n) = &mut d.new_decision {
            n.decider = 1;
        }
    });
    // Nor a payment asked for another source than the trigger's.
    refused_from(&d, |d| {
        if let Some(DecisionDetail::Optional { source, .. }) =
            d.old_decision.as_mut().map(|o| &mut o.detail)
        {
            source.name = "Test Island".to_owned();
        }
    });
    refused_from(&d, |d| {
        if let Some(s) = &mut d.previous_summary {
            s.stack.clear();
        }
    });
}

/// A removed trigger counts like a resolution: the active player gets
/// priority, whatever is left on the stack (CR 117.3b).
#[test] // CR 117.3b
fn kd_23_priority_is_the_active_players_with_a_stack_below() {
    let mut d = first_divergence(hoarder_game(true, true), DivergenceKind::Decision, "KD-23");
    for s in [
        &mut d.previous_summary,
        &mut d.old_summary,
        &mut d.new_summary,
    ]
    .into_iter()
    .flatten()
    {
        s.stack.insert(0, spell("Test Bolt", 1));
        s.active = 1;
    }
    let mut theirs = d.clone();
    if let Some(n) = &mut theirs.new_decision {
        (n.player, n.decider) = (1, 1);
    }
    assert_eq!(explain(&theirs), Some("KD-23"), "{theirs:#?}");
    // Not the trigger's controller's.
    assert_eq!(explain(&d), None, "{d:#?}");
}

/// P1 (seat 0) casts a Test Mourner, a Test Mimic that copies it (with
/// `mimic`) or a second Mourner, a Test Bear, then Test Reckoning: all die at
/// once, the copy before the Bear.
fn reckoning_game(mimic: bool) -> GameReport {
    let second = if mimic { "Test Mimic" } else { "Test Mourner" };
    lockstep(
        [
            &[
                "Test Plains",
                "Test Island",
                "Test Plains",
                "Test Swamp",
                "Test Forest",
                "Test Mourner",
                second,
                "Test Bear",
                "Test Reckoning",
            ],
            &["Test Mountain"],
        ],
        move |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if d.player == 0 && own_main(d, s) => {
                let mourners = controlled(s, 0, "Test Mourner");
                let bear = controlled(s, 0, "Test Bear") > 0;
                labelled(d, "Play ")
                    .or_else(|| {
                        (mourners == 0)
                            .then(|| labelled(d, "Cast Test Mourner"))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 1)
                            .then(|| labelled(d, &format!("Cast {second}")))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 2 && !bear)
                            .then(|| labelled(d, "Cast Test Bear"))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 2 && bear)
                            .then(|| labelled(d, "Cast Test Reckoning"))
                            .flatten()
                    })
            }
            DecisionDetail::ChooseCard { .. } => d
                .labels
                .iter()
                .position(|l| l.contains("Test Mourner"))
                .and_then(|i| u32::try_from(i).ok()),
            _ => None,
        },
    )
}

#[test] // CR 603.10a, CR 707.2, spec §5.9: a test that reproduces it
fn kd_24_a_copy_that_left_first_is_explained() {
    let r = reckoning_game(true);
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some("KD-24"), "{d:#?}");
    let extra = TriggerExtra {
        old_only: false,
        watcher: "Test Mourner".to_owned(),
        controller: 0,
        cause: Some(TriggerCause::Copy),
    };
    assert_eq!(d.trigger_extras, std::slice::from_ref(&extra), "{d:#?}");
    refused_from(&d, |d| d.trigger_extras.clear());
    refused_from(&d, |d| d.trigger_extras[0].cause = None);
    refused_from(&d, |d| d.trigger_extras[0].old_only = true);
    refused_from(&d, |d| d.trigger_extras[0].controller = 1);
    // One trigger in the logs does not explain a difference of two, or none.
    refused_from(&d, |d| d.trigger_extras.push(extra.clone()));
    refused_from(&d, |d| new_now(d, |s| s.players[0].life = 3));
    // Nor a same-named trigger someone else controls: the names still add up.
    refused_from(&d, |d| {
        for x in [&mut d.old_decision, &mut d.new_decision]
            .into_iter()
            .flatten()
        {
            x.player = 1;
            x.decider = 1;
        }
    });
    // Two Mourner cards see each other and the Bear die in both engines.
    assert_eq!(reckoning_game(false).divergence, None);
}

/// P1 (seat 0) casts a Test Mourner, a Test Reflection that makes a token
/// copy of it, a Test Bear, then Test Reckoning: all die at once, the token
/// before the Bear.
fn reflected_mourner_game() -> GameReport {
    lockstep(
        [
            &[
                "Test Plains",
                "Test Island",
                "Test Mountain",
                "Test Swamp",
                "Test Forest",
                "Test Mourner",
                "Test Reflection",
                "Test Bear",
                "Test Plains",
                "Test Reckoning",
            ],
            &["Test Mountain"],
        ],
        |d, s| match &d.detail {
            DecisionDetail::Priority { .. } if d.player == 0 && own_main(d, s) => {
                let mourners = controlled(s, 0, "Test Mourner");
                let bear = controlled(s, 0, "Test Bear") > 0;
                labelled(d, "Play ")
                    .or_else(|| {
                        (mourners == 0)
                            .then(|| labelled(d, "Cast Test Mourner"))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 1)
                            .then(|| labelled(d, "Cast Test Reflection"))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 2 && !bear)
                            .then(|| labelled(d, "Cast Test Bear"))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 2 && bear)
                            .then(|| labelled(d, "Cast Test Reckoning"))
                            .flatten()
                    })
            }
            DecisionDetail::ChooseCard { .. } => d
                .labels
                .iter()
                .position(|l| l.contains("Test Mourner"))
                .and_then(|i| u32::try_from(i).ok()),
            _ => None,
        },
    )
}

#[test] // CR 603.10a, CR 707.2
fn kd_24_a_reflection_copy_of_a_mourner_is_explained() {
    let r = reflected_mourner_game();
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some("KD-24"), "{d:#?}");
    assert!(
        d.trigger_extras
            .iter()
            .all(|x| !x.old_only && x.cause == Some(TriggerCause::Copy)),
        "{d:#?}"
    );
    // The source is a token.
    assert!(
        d.previous_summary.as_ref().is_some_and(|s| s
            .battlefield
            .iter()
            .any(|p| p.token && p.name == "Test Mourner")),
        "{d:#?}"
    );
    refused_from(&d, |d| d.trigger_extras.clear());
}

/// A made-up priority divergence: mettle-core has one trigger of `watcher` more
/// on its stack than the old engine, whose stack is empty, so only the old
/// engine can offer sorcery-speed actions (CR 307.1).
fn one_trigger_more(watcher: &str, cause: TriggerCause) -> Divergence {
    let mut old = summary(5, 0, [true, true, false]);
    old.step = "PrecombatMain".to_owned();
    old.battlefield.push(permanent("Test Opal", 0));
    let mut new = old.clone();
    let mut trigger = spell(watcher, 0);
    trigger.triggered = true;
    new.stack.push(trigger);
    let mut d = divergence(DivergenceKind::Decision, old, new);
    d.old_decision = Some(actions(&["Pass"]));
    d.new_decision = Some(actions(&["Pass"]));
    d.trigger_extras = vec![TriggerExtra {
        old_only: false,
        watcher: watcher.to_owned(),
        controller: 0,
        cause: Some(cause),
    }];
    d
}

/// P1's priority with these actions: a label starting with "Cast " is a spell,
/// "Pass" passes, anything else an activation of that permanent's sorcery-speed
/// ability, or its first one if it has none.
fn actions(labels: &[&str]) -> DecisionSnapshot {
    let actions = labels
        .iter()
        .map(|l| match l.strip_prefix("Cast ") {
            Some(name) => ActionSnapshot::Cast(obj(name, "Hand", 0)),
            None if *l == "Pass" => ActionSnapshot::Pass,
            None => {
                let name = l.strip_prefix("Activate ").unwrap_or(l);
                let ability = SORCERY_ABILITIES.iter().find(|a| a.0 == name);
                ActionSnapshot::Activate {
                    source: obj(name, "Battlefield", 0),
                    ability: ability.map_or(0, |a| a.1),
                }
            }
        })
        .collect();
    let mut d = decision(40, "Priority", 0, DecisionDetail::Priority { actions });
    d.labels = labels.iter().map(|l| (*l).to_owned()).collect();
    d
}

/// What the side with an empty stack may offer more, and what it may not
/// (CR 307.1): sorcery-speed actions only, in its own main phase. `d` is
/// explained as `id` and its old engine has the empty stack.
fn only_sorcery_extras_are_explained(d: &Divergence, id: &str) {
    assert_eq!(explain(d), Some(id), "{d:#?}");
    let offers = |d: &mut Divergence, extra: &str| {
        d.old_decision = Some(actions(&[extra, "Pass"]));
    };
    for extra in [
        "Cast Test Bear",
        "Activate Test Totem",
        "Activate Test Sword",
    ] {
        let mut more = d.clone();
        offers(&mut more, extra);
        assert_eq!(explain(&more), Some(id), "{more:#?}");
        // Sorcery timing adds nothing to the side with more triggers.
        refused_from(d, |d| d.new_decision = Some(actions(&[extra, "Pass"])));
        // Nor anything outside the player's own main phase with an empty
        // stack (the previous state stays as it was).
        refused_from(&more, |d| both_now(d, |s| s.step = "Upkeep".to_owned()));
        refused_from(&more, |d| both_now(d, |s| s.active = 1));
        refused_from(&more, |d| {
            both_now(d, |s| s.stack.insert(0, spell("Test Bolt", 1)));
        });
    }
    // Nor an instant-speed action, or a card the list does not know.
    for extra in [
        "Cast Test Unknown",
        "Cast Test Bolt",
        "Cast Test Flash Bear",
        "Activate Test Bear",
    ] {
        refused_from(d, |d| offers(d, extra));
    }
    // Nor another ability of a card with a sorcery-speed one.
    refused_from(d, |d| {
        offers(d, "Activate Test Totem");
        if let Some(o) = &mut d.old_decision
            && let DecisionDetail::Priority { actions } = &mut o.detail
            && let Some(ActionSnapshot::Activate { ability, .. }) = actions.first_mut()
        {
            *ability += 1;
        }
    });
}

#[test] // CR 603.10a, CR 307.1, CR 602.5d
fn shows_only_triggers_allows_only_sorcery_speed_extras() {
    for (cause, id) in [
        (TriggerCause::Animated, "KD-14"),
        (TriggerCause::Copy, "KD-24"),
    ] {
        only_sorcery_extras_are_explained(&one_trigger_more("Test Mourner", cause), id);
    }
}

/// The same rule where KD-14 is read from the states: the Test Opal's
/// enchantment left since the last agreed state.
#[test] // CR 603.10a, CR 307.1
fn kd_14_in_the_states_allows_only_sorcery_speed_extras() {
    let mut d = one_trigger_more("Test Mourner", TriggerCause::Animated);
    d.trigger_extras.clear();
    both_now(&mut d, |s| s.battlefield.push(permanent("Test Mourner", 0)));
    let mut before = d.old_summary.clone();
    if let Some(s) = &mut before {
        s.battlefield.push(permanent("Test Enchantment", 0));
    }
    d.previous_summary = before;
    only_sorcery_extras_are_explained(&d, "KD-14");
    // It is the state path that reads it.
    refused_from(&d, |d| d.previous_summary = None);
}

/// A permanent that phased out is not one that left (CR 702.26b): KD-14's
/// state path counts it neither as an animated enchantment nor as a
/// creature.
#[test] // CR 603.10a, CR 702.26b
fn kd_14_in_the_states_does_not_count_a_phased_out_permanent() {
    let mut d = one_trigger_more("Test Mourner", TriggerCause::Animated);
    d.trigger_extras.clear();
    both_now(&mut d, |s| s.battlefield.push(permanent("Test Mourner", 0)));
    let mut before = d.old_summary.clone();
    if let Some(s) = &mut before {
        s.battlefield.push(permanent("Test Enchantment", 0));
    }
    d.previous_summary = before;
    assert_eq!(explain(&d), Some("KD-14"), "{d:#?}");
    refused_from(&d, |d| {
        d.new_phased_out = vec![("Test Enchantment".to_owned(), 0, 0)];
    });
}

/// A watcher or a Test Opal that phased out does not watch (CR 702.26b): the
/// state path counts neither.
#[test] // CR 603.10a, CR 702.26b
fn kd_14_in_the_states_does_not_count_a_phased_out_watcher() {
    let mut d = one_trigger_more("Test Mourner", TriggerCause::Animated);
    d.trigger_extras.clear();
    let mut before = d.old_summary.clone();
    if let Some(s) = &mut before {
        s.battlefield.push(permanent("Test Mourner", 0));
        s.battlefield.push(permanent("Test Enchantment", 0));
    }
    d.previous_summary = before;
    assert_eq!(explain(&d), Some("KD-14"), "{d:#?}");
    for name in ["Test Mourner", "Test Opal"] {
        refused_from(&d, |d| {
            d.new_phased_out = vec![(name.to_owned(), 0, 0)];
        });
    }
}

/// A permanent that phased in did not enter (CR 702.26d): KD-11 does not
/// take it for one.
#[test] // CR 614.1d, CR 702.26d
fn kd_11_does_not_take_a_phased_in_token_for_one_that_entered() {
    let mut before = summary(5, 0, [true, true, false]);
    before.battlefield = vec![permanent("Test Frost Orb", 0)];
    let mut old = before.clone();
    let mut token = creature("Beast Token", 1, 3, 3);
    token.token = true;
    old.battlefield.push(token);
    let mut new = old.clone();
    new.battlefield[1].tapped = true;
    let mut d = divergence(DivergenceKind::Summary, old, new);
    d.previous_summary = Some(before);
    assert_eq!(explain(&d), Some("KD-11"), "{d:#?}");
    refused_from(&d, |d| d.new_phased_in = vec![1]);
}

/// Under Test Humbler a token copy of a Mourner phases out as a Bear leaves:
/// the old engine's extra Mourner trigger is not the copy's, which did not
/// leave.
#[test] // CR 603.10a, CR 702.26b, CR 707.2
fn kd_14_in_the_states_does_not_count_a_phased_out_copy() {
    let mut now = summary(5, 0, [true, true, false]);
    now.battlefield = vec![permanent("Test Humbler", 0)];
    let mut before = now.clone();
    let mut copy = creature("Test Mourner", 0, 1, 1);
    copy.token = true;
    before.battlefield.push(copy);
    before.battlefield.push(creature("Test Bear", 0, 1, 1));
    let mut old = now.clone();
    let mut trigger = spell("Test Mourner", 0);
    trigger.triggered = true;
    old.stack.push(trigger);
    let mut d = divergence(DivergenceKind::Summary, old, now);
    d.previous_summary = Some(before);
    assert_eq!(explain(&d), Some("KD-14"), "{d:#?}");
    refused_from(&d, |d| {
        d.new_phased_out = vec![("Test Mourner".to_owned(), 0, 0)];
    });
    // Nor does a Humbler that phased out take any abilities.
    refused_from(&d, |d| {
        d.new_phased_out = vec![("Test Humbler".to_owned(), 0, 0)];
    });
}

/// Gives the first triggered ability named `name` on `s`'s stack to the next
/// player.
fn hand_a_trigger_over(s: &mut PublicSummary, name: &str) {
    let item = s
        .stack
        .iter_mut()
        .find(|i| i.triggered && i.name == name)
        .unwrap_or_else(|| panic!("no {name} trigger on the stack"));
    item.controller = u8::from(item.controller == 0);
}

/// Game `index` of the E4e gate's configuration `name`, which must stop at a
/// divergence that `id` explains.
fn gate_divergence(name: &str, index: u64, id: &str) -> Divergence {
    let cards = card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
    let c = select(e4e(), Some(name), Some(index)).unwrap_or_else(|e| panic!("{e}"));
    let r = run_game(&cards, &c[0].spec(0), &[]);
    let d = r.divergence.unwrap_or_else(|| panic!("no divergence"));
    assert_eq!(d.explained, Some(id), "{d:#?}");
    d
}

/// The names of the triggers only one engine logged, old ones first.
fn extra_names(d: &Divergence) -> Vec<(bool, &str, Option<TriggerCause>)> {
    let mut out: Vec<_> = d
        .trigger_extras
        .iter()
        .map(|x| (x.old_only, x.watcher.as_str(), x.cause))
        .collect();
    out.sort_by_key(|x| (!x.0, x.1));
    out
}

/// `d`'s logged triggers must have their causes, the cards behind them and
/// the numbers that show.
fn refused_without_the_evidence(d: &Divergence, card: &str) {
    refused_from(d, |d| d.trigger_extras.clear());
    refused_from(d, |d| d.trigger_extras[0].cause = None);
    refused_from(d, |d| {
        let x = d.trigger_extras[0].clone();
        d.trigger_extras.push(x);
    });
    refused_from(d, |d| {
        for s in [&mut d.previous_summary, &mut d.new_summary]
            .into_iter()
            .flatten()
        {
            s.battlefield.retain(|p| p.name != card);
        }
        // The states stay as alike as they were.
        if let Some(s) = &mut d.old_summary {
            s.battlefield.retain(|p| p.name != card);
        }
    });
    refused_from(d, |d| new_now(d, |s| s.players[0].life += 1));
}

/// The animated enchantment died at an earlier choice of the same spell.
#[test] // CR 603.10a
fn kd_14_an_animated_enchantment_that_left_earlier_is_explained() {
    let d = gate_divergence("p3-c40-land400-concede0-greedy", 1, "KD-14");
    let mourner = (false, "Test Mourner", Some(TriggerCause::Animated));
    assert_eq!(extra_names(&d), [mourner]);
    refused_without_the_evidence(&d, "Test Opal");
}

/// The old engine has one of mettle-core's two triggers on its stack, and
/// mettle-core asks their order.
#[test] // CR 603.10a, CR 603.3b
fn kd_14_an_order_with_one_trigger_more_is_explained() {
    let d = gate_divergence("p5-x100-land400-concede0-greedy", 6, "KD-14");
    let mourner = (false, "Test Mourner", Some(TriggerCause::Animated));
    assert_eq!(extra_names(&d), [mourner]);
    refused_without_the_evidence(&d, "Test Opal");
    // Nor is the old engine's one trigger someone else's: the names still
    // add up.
    refused_from(&d, |d| {
        if let Some(s) = &mut d.old_summary {
            hand_a_trigger_over(s, "Test Mourner");
        }
    });
}

/// Under Test Humbler the old engine has a Martyr's trigger and two of a
/// Mourner's to order; mettle-core has none.
#[test] // CR 603.10a
fn kd_14_two_cards_triggers_under_the_humbler_are_explained() {
    let d = gate_divergence("p5-x100-land400-concede0-greedy", 36, "KD-14");
    let printed = Some(TriggerCause::Printed);
    assert_eq!(
        extra_names(&d),
        [
            (true, "Test Martyr", printed),
            (true, "Test Mourner", printed),
            (true, "Test Mourner", printed),
        ]
    );
    refused_without_the_evidence(&d, "Test Humbler");
}
