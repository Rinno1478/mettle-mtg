//! Option labels: short texts that name cards, not ids. Scenarios, playbooks
//! and search keys use them, so they are part of the core; until the switch
//! from the old engine they are the old engine's texts.

use crate::card::{ManaBag, ManaType};
use crate::cost::SymbolPay;
use crate::decision::{Action, DecisionKind, ManaStep, OptionalKind, PendingDecision, Purpose};
use crate::game::Game;
use crate::ids::ObjectId;
use crate::state::{CastCost, GameObject, Target, ZoneId};

/// Mana symbols in W U B R G C order: `{G}`, `{C}{C}`.
fn bag_text(bag: &ManaBag) -> String {
    let mut s = String::new();
    for t in ManaType::ALL {
        for _ in 0..bag[t.index()] {
            s.push_str(t.symbol());
        }
    }
    s
}

impl Game {
    /// The label of option `i` of the pending decision.
    pub fn option_label(&self, i: usize) -> Option<String> {
        let d = self.pending()?;
        (i < d.option_count()).then(|| self.label(d, i))
    }

    /// The labels of every option of the pending decision, in option order.
    pub fn option_labels(&self) -> Vec<String> {
        self.pending()
            .map(|d| (0..d.option_count()).map(|i| self.label(d, i)).collect())
            .unwrap_or_default()
    }

    fn label(&self, d: &PendingDecision, i: usize) -> String {
        match &d.kind {
            DecisionKind::Mulligan { .. } => if i == 0 { "Keep" } else { "Mulligan" }.to_owned(),
            DecisionKind::BottomCard { cards, .. } => format!("Bottom {}", self.name_of(cards[i])),
            DecisionKind::Discard { cards, .. } => format!("Discard {}", self.name_of(cards[i])),
            DecisionKind::Priority { actions } => match actions[i] {
                Action::Pass => "Pass".to_owned(),
                Action::PlayLand(id) => format!("Play {}", self.name_of(id)),
                Action::Cast { card, .. } => format!("Cast {}", self.name_of(card)),
                Action::ActivateMana { source, ability } => {
                    let m = self.chars(source).and_then(|c| c.mana_ability(ability));
                    let verb = if m.is_some_and(|m| m.tap_only) {
                        "Tap"
                    } else {
                        "Activate"
                    };
                    // The mana, when one activation has only one outcome now.
                    let controller = self.state().object(source).map(GameObject::controller);
                    let bags = m
                        .zip(controller)
                        .map(|(m, p)| self.mana_ability_bags(m, source, p));
                    let what = match bags.as_deref() {
                        Some([bag]) => bag_text(bag),
                        _ => "mana".to_owned(),
                    };
                    format!("{verb} {} for {what}", self.name_of(source))
                }
                // Decided 12: the ability's number is its index on the face
                // plus one (the old engine's labels count from 1).
                Action::Activate { source, ability } => format!(
                    "Activate {} ability {}",
                    self.name_of(source),
                    ability.slot.number()
                ),
            },
            // H16: modes count from 1.
            DecisionKind::ChooseMode { modes, .. } => match modes[i] {
                None => "No more modes".to_owned(),
                Some(m) => format!("Mode {}", u16::from(m) + 1),
            },
            // J2: the mana cost, or the alternative cost counted from 1.
            DecisionKind::ChooseCost { options, .. } => match options[i] {
                CastCost::Normal => "Pay the mana cost".to_owned(),
                CastCost::Alternative(a) => format!("Pay alternative cost {}", u16::from(a) + 1),
                CastCost::WithoutPaying => "Cast without paying its mana cost".to_owned(),
            },
            // J4: the value of X is the option's number plus the least.
            DecisionKind::ChooseNumber { min, .. } => {
                format!("Choose {}", usize::try_from(*min).unwrap_or(0) + i)
            }
            // J5: `Pay {W/U} with {W}`, `Pay {2/W} with {2}`, `Pay {W/P} with 2 life`.
            DecisionKind::ChooseSymbolPay {
                symbol, options, ..
            } => {
                let with = match options[i] {
                    SymbolPay::Mana(t) => t.symbol().to_owned(),
                    SymbolPay::TwoGeneric => "{2}".to_owned(),
                    SymbolPay::TwoLife => "2 life".to_owned(),
                };
                format!("Pay {symbol} with {with}")
            }
            DecisionKind::ChooseTarget { targets, .. } => match targets[i] {
                None => "No more targets".to_owned(),
                Some(Target::Player(p)) => format!("Target {p}"),
                Some(Target::Object(id)) => format!("Target {}", self.name_and_controller(id)),
            },
            DecisionKind::PayMana { plans, .. } => match plans.get(i) {
                None => "Pay manually".to_owned(),
                Some(plan) => {
                    // The sources it taps, then the mana it takes from the pool.
                    let mut parts: Vec<String> = plan
                        .activations
                        .iter()
                        .map(|(id, _, _)| self.name_of(*id))
                        .collect();
                    let produced: u32 = plan
                        .activations
                        .iter()
                        .map(|(_, _, bag)| bag.iter().map(|n| u32::from(*n)).sum::<u32>())
                        .sum();
                    let from_pool = plan.spend.iter().sum::<u32>().saturating_sub(produced);
                    if from_pool > 0 {
                        parts.push(format!("{from_pool} from pool"));
                    }
                    format!("Pay with {}", parts.join(", "))
                }
            },
            DecisionKind::ManaStep { steps, .. } => match steps[i] {
                ManaStep::Activate { source, bag, .. } => {
                    format!("Tap {} for {}", self.name_of(source), bag_text(&bag))
                }
                ManaStep::Spend(m) => format!("Spend {}", m.symbol()),
            },
            // H16: option 0 declines.
            DecisionKind::Optional { kind, .. } => match (kind, i) {
                (OptionalKind::May | OptionalKind::IfDoes, 0) => "No",
                (OptionalKind::May | OptionalKind::IfDoes, _) => "Yes",
                (OptionalKind::PayUnless, 0) => "Don't pay",
                (OptionalKind::PayUnless, _) => "Pay",
                (OptionalKind::Kicker, 0) => "Don't kick",
                (OptionalKind::Kicker, _) => "Kick",
                (OptionalKind::TapOrUntap, 0) => "Tap",
                (OptionalKind::TapOrUntap, _) => "Untap",
            }
            .to_owned(),
            // H16: a permanent with its controller; `Stop` declines.
            DecisionKind::ChooseCard { purpose, cards, .. } => match cards[i] {
                None => "Stop".to_owned(),
                Some(id) => {
                    let verb = match purpose {
                        Purpose::Search => "Find",
                        Purpose::Discard => "Discard",
                        Purpose::Sacrifice => "Sacrifice",
                        Purpose::Exile => "Exile",
                        Purpose::Tap => "Tap",
                        Purpose::PutOnTop => "Put on top",
                        Purpose::PutOnBottom => "Put on bottom",
                        Purpose::Take => "Take",
                        Purpose::ReturnToHand => "Return to hand",
                        Purpose::PutOntoBattlefield => "Put onto the battlefield",
                        Purpose::PutIntoGraveyard => "Put into graveyard",
                        Purpose::PutCounters => "Put counters on",
                        Purpose::Copy => "Copy",
                        Purpose::BeginOnBattlefield => "Begin the game with",
                        Purpose::Enchant => "Enchant",
                    };
                    format!("{verb} {}", self.name_and_controller(id))
                }
            },
            // H16: decided 11.
            DecisionKind::ChooseName { names, .. } => match names[i] {
                Some(card) => format!("Name {}", self.pool().card_name(card)),
                None => "Name a card not in this game".to_owned(),
            },
            // H16: `Add {G}`, `Add {B}{B}{B}`.
            DecisionKind::ChooseMana { options, .. } => format!("Add {}", bag_text(&options[i])),
            // Same-name permanents are told apart by position (1-based,
            // battlefield order).
            DecisionKind::LegendRule { candidates } => {
                format!("Keep {} [{}]", self.name_of(candidates[i]), i + 1)
            }
            // CR 903.9a (it is in `to` already) and 903.9b (it is not).
            DecisionKind::CommanderZone { commander, to } => {
                let name = self.name_of(*commander);
                let zone = match to {
                    ZoneId::Hand(_) => "hand",
                    ZoneId::Library(_) => "library",
                    ZoneId::Graveyard(_) => "graveyard",
                    _ => "exile",
                };
                let already = self.state().zone_of(*commander) == Some(*to);
                match (i, already) {
                    (0, true) => format!("Leave {name} in {zone}"),
                    (0, false) => format!("Put {name} into {zone}"),
                    _ => format!("Put {name} into the command zone"),
                }
            }
            // CR 508.4: the old engine's `<name> attacks <player>`.
            DecisionKind::ChooseAttacked { creature, players } => {
                format!("{} attacks {}", self.name_of(*creature), players[i])
            }
            // K2: option 0 is no attack.
            DecisionKind::DeclareAttacker { creature, targets } => match targets[i] {
                None => format!("{} doesn't attack", self.name_of(*creature)),
                Some(p) => format!("{} attacks {p}", self.name_of(*creature)),
            },
            // K3: option 0 is no block, when that is legal.
            DecisionKind::DeclareBlocker {
                creature,
                attackers,
            } => match attackers[i] {
                None => format!("{} doesn't block", self.name_of(*creature)),
                Some(a) => format!(
                    "{} blocks {}",
                    self.name_of(*creature),
                    self.name_and_controller(a)
                ),
            },
            // K4: one point to a creature or to the player.
            DecisionKind::AssignDamage { recipients, .. } => match recipients[i] {
                Target::Object(id) => format!("1 damage to {}", self.name_and_controller(id)),
                Target::Player(p) => format!("1 damage to {p}"),
            },
            // L4: the definition's name, even once the source is gone, and
            // the ability's number.
            DecisionKind::OrderTriggers { triggers } => {
                let ability = triggers[i].1;
                format!(
                    "Put {} ability {} on the stack",
                    self.pool().card_name(ability.card),
                    ability.slot.number()
                )
            }
            // L13: option 0 declines.
            DecisionKind::ProposeShortcut { counts } => match i {
                0 => "Don't take a shortcut".to_owned(),
                _ => format!("Repeat the loop {} times", counts[i - 1]),
            },
            // L13: option 0 accepts; a stop of 0 acts before the next iteration.
            DecisionKind::RespondShortcut { proposed, stops } => match (i, proposed) {
                (0, Some(n)) => format!("Accept {n} iterations"),
                (0, None) => "Let the loop continue".to_owned(),
                _ if stops[i - 1] == 0 => "Act before the next iteration".to_owned(),
                _ => format!("Stop after {} iterations", stops[i - 1]),
            },
            // M7: the definition's name and the ability's number, so two
            // copies of one card give the same label.
            DecisionKind::ChooseReplacement { options } => {
                let ability = options[i].ability;
                format!(
                    "Apply {} ability {}",
                    self.pool().card_name(ability.card),
                    ability.slot.number()
                )
            }
            // CR 707.10c: option 0 keeps the target, written as a target
            // choice is.
            DecisionKind::ChangeTarget {
                current, options, ..
            } => {
                let (verb, target) = if i == 0 {
                    ("Keep", *current)
                } else {
                    ("New", options[i - 1])
                };
                match target {
                    Target::Player(p) => format!("{verb} target {p}"),
                    Target::Object(id) => {
                        format!("{verb} target {}", self.name_and_controller(id))
                    }
                }
            }
        }
    }

    /// The name of the face an object shows; the id if the object is gone.
    fn name_of(&self, id: ObjectId) -> String {
        self.chars(id)
            .map_or_else(|| id.to_string(), |c| c.name().to_owned())
    }

    /// A permanent's name with its controller, `Test Wall (P2)`; elsewhere just the name.
    fn name_and_controller(&self, id: ObjectId) -> String {
        let name = self.name_of(id);
        match self.state().object(id) {
            Some(o) if self.state().zone_of(id) == Some(ZoneId::Battlefield) => {
                format!("{name} ({})", o.controller())
            }
            _ => name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{AbilityRef, AbilitySlot, EngineAbility};
    use crate::cr;
    use crate::decision::PaymentPlan;
    use crate::engine::Task;
    use crate::ids::{DecisionId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::testing::{
        BOLT, COMMANDER, FOREST, MOUNTAIN, MURDER, SWAMP, WALL, WASTES, commander_pool, lands,
        main_phase, main_phase_in, mixed, put, setup,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    #[test] // CR 903.9a, CR 903.9b: the old engine's texts
    fn commander_zone_labels_copy_the_old_texts() {
        let mut g = main_phase_in(commander_pool(), 2, mixed(20));
        for (from, to, leave) in [
            (
                ZoneId::Graveyard(P1),
                ZoneId::Graveyard(P1),
                "Leave Test Commander in graveyard",
            ),
            (
                ZoneId::Exile,
                ZoneId::Exile,
                "Leave Test Commander in exile",
            ),
            (
                ZoneId::Battlefield,
                ZoneId::Hand(P1),
                "Put Test Commander into hand",
            ),
            (
                ZoneId::Battlefield,
                ZoneId::Library(P1),
                "Put Test Commander into library",
            ),
        ] {
            let commander = put(&mut g, COMMANDER, P1, from);
            let d = PendingDecision {
                id: DecisionId(0),
                player: P1,
                kind: DecisionKind::CommanderZone { commander, to },
                cr: cr::COMMANDER_INSTEAD,
            };
            assert_eq!(
                [g.label(&d, 0), g.label(&d, 1)],
                [leave, "Put Test Commander into the command zone"]
            );
        }
    }

    fn drawn(g: &mut Game, p: PlayerId) -> ObjectId {
        g.draw(p).unwrap_or_else(|| panic!("no card"))
    }

    fn on_battlefield(g: &mut Game, p: PlayerId) -> ObjectId {
        let id = drawn(g, p);
        g.move_object(MoveRequest::new(id, ZoneId::Battlefield))
            .moved()
            .unwrap_or_else(|| panic!("no move"))
    }

    #[test]
    fn bag_text_is_in_wubrgc_order() {
        assert_eq!(bag_text(&[0, 0, 0, 0, 1, 0]), "{G}");
        assert_eq!(bag_text(&[0, 0, 0, 0, 0, 2]), "{C}{C}");
        assert_eq!(bag_text(&[0, 0, 0, 0, 1, 1]), "{G}{C}");
        assert_eq!(bag_text(&[1, 1, 1, 1, 0, 0]), "{W}{U}{B}{R}");
    }

    #[test] // F9
    fn labels_name_cards_in_option_order() {
        let mut g = Game::setup(
            lands(),
            &setup(vec![vec![WASTES; 4], vec![FOREST; 4]], None),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let wastes = on_battlefield(&mut g, P1);
        let forest = on_battlefield(&mut g, P2);
        let in_hand = drawn(&mut g, P1);
        let hand = g.state().zone(ZoneId::Hand(P1)).to_vec();
        assert!(g.option_labels().is_empty() && g.option_label(0).is_none());

        let kind = |g: &mut Game, kind, cr| {
            g.decide(P1, kind, cr, Task::BeginTurn);
            g.option_labels()
        };
        assert_eq!(
            kind(
                &mut g,
                DecisionKind::Mulligan { mulligans_taken: 1 },
                cr::MULLIGAN
            ),
            vec!["Keep", "Mulligan"]
        );
        assert_eq!(
            kind(
                &mut g,
                DecisionKind::BottomCard {
                    remaining: 1,
                    cards: hand.clone()
                },
                cr::MULLIGAN
            ),
            vec!["Bottom Test Wastes"]
        );
        assert_eq!(
            kind(
                &mut g,
                DecisionKind::Discard {
                    remaining: 1,
                    cards: hand
                },
                cr::CLEANUP_DISCARD
            ),
            vec!["Discard Test Wastes"]
        );
        // CR 305.6: a basic land's intrinsic ability; Test Wastes' printed {T}: Add {C}.
        let actions = vec![
            Action::Pass,
            Action::PlayLand(in_hand),
            Action::ActivateMana {
                source: wastes,
                ability: AbilityRef {
                    card: WASTES,
                    face: 0,
                    slot: AbilitySlot::Printed(0),
                },
            },
            Action::ActivateMana {
                source: forest,
                ability: AbilityRef {
                    card: FOREST,
                    face: 0,
                    slot: AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Green)),
                },
            },
        ];
        assert_eq!(
            kind(&mut g, DecisionKind::Priority { actions }, cr::PRIORITY),
            vec![
                "Pass",
                "Play Test Wastes",
                "Tap Test Wastes for {C}",
                "Tap Test Forest for {G}"
            ]
        );
        assert_eq!(g.option_label(1).as_deref(), Some("Play Test Wastes"));
        assert_eq!(g.option_label(4), None);
    }

    #[test] // H16, CR 608.2d
    fn optional_labels_decline_first() {
        let mut g = Game::setup(lands(), &setup(vec![vec![WASTES; 2]; 2], None))
            .unwrap_or_else(|e| panic!("{e}"));
        let source = drawn(&mut g, P1);
        for (kind, labels) in [
            (OptionalKind::May, ["No", "Yes"]),
            (OptionalKind::IfDoes, ["No", "Yes"]),
            (OptionalKind::PayUnless, ["Don't pay", "Pay"]),
            (OptionalKind::Kicker, ["Don't kick", "Kick"]),
            (OptionalKind::TapOrUntap, ["Tap", "Untap"]),
        ] {
            g.decide(
                P1,
                DecisionKind::Optional { source, kind },
                cr::RESOLUTION_CHOICE,
                Task::BeginTurn,
            );
            assert_eq!(g.option_labels(), labels, "{kind:?}");
        }
    }

    #[test] // J4, J5, CR 107.3a, CR 601.2b: X counts from its least; symbols name their way
    fn x_and_symbol_labels() {
        use mettle_types::{Color, ManaSymbol};
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Stack);
        let asks = |g: &mut Game, kind| {
            g.decide(P1, kind, cr::COST, Task::BeginTurn);
            g.option_labels()
        };
        let number = DecisionKind::ChooseNumber {
            source: bolt,
            min: 2,
            max: 4,
        };
        assert_eq!(asks(&mut g, number), ["Choose 2", "Choose 3", "Choose 4"]);
        let two = DecisionKind::ChooseSymbolPay {
            spell: bolt,
            symbol: ManaSymbol::TwoHybrid(Color::White),
            options: vec![SymbolPay::Mana(ManaType::White), SymbolPay::TwoGeneric],
        };
        assert_eq!(
            asks(&mut g, two),
            ["Pay {2/W} with {W}", "Pay {2/W} with {2}"]
        );
        let colorless = DecisionKind::ChooseSymbolPay {
            spell: bolt,
            symbol: ManaSymbol::HybridPhyrexian(Color::Blue, Color::Black),
            options: vec![
                SymbolPay::Mana(ManaType::Blue),
                SymbolPay::Mana(ManaType::Black),
                SymbolPay::TwoLife,
            ],
        };
        assert_eq!(
            asks(&mut g, colorless),
            [
                "Pay {U/B/P} with {U}",
                "Pay {U/B/P} with {B}",
                "Pay {U/B/P} with 2 life"
            ]
        );
    }

    #[test] // J2, CR 601.2b: no option declines a cost choice
    fn cost_labels_count_alternative_costs_from_one() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Stack);
        g.decide(
            P1,
            DecisionKind::ChooseCost {
                spell: bolt,
                options: vec![
                    CastCost::Normal,
                    CastCost::Alternative(0),
                    CastCost::Alternative(1),
                ],
            },
            cr::COST,
            Task::BeginTurn,
        );
        assert_eq!(
            g.option_labels(),
            [
                "Pay the mana cost",
                "Pay alternative cost 1",
                "Pay alternative cost 2"
            ]
        );
    }

    #[test] // H16, CR 700.2a
    fn mode_labels_count_from_one_and_decline_first() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Stack);
        g.decide(
            P1,
            DecisionKind::ChooseMode {
                spell: bolt,
                modes: vec![None, Some(0), Some(2)],
            },
            cr::MODES,
            Task::BeginTurn,
        );
        assert_eq!(g.option_labels(), ["No more modes", "Mode 1", "Mode 3"]);
    }

    #[test] // H16, CR 106.4
    fn choose_mana_labels_say_the_mana_in_wubrgc_order() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let options = vec![[0, 0, 3, 0, 0, 0], [1, 1, 0, 0, 0, 0], [0, 0, 0, 0, 1, 1]];
        g.decide(
            P1,
            DecisionKind::ChooseMana {
                source: bolt,
                options,
            },
            cr::ADD_MANA,
            Task::BeginTurn,
        );
        assert_eq!(
            g.option_labels(),
            ["Add {B}{B}{B}", "Add {W}{U}", "Add {G}{C}"]
        );
    }

    #[test] // H16
    fn choose_card_labels_say_the_purpose_and_stop_first() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let mut ask = |purpose, cards: Vec<Option<ObjectId>>| {
            g.decide(
                P1,
                DecisionKind::ChooseCard {
                    source: bolt,
                    purpose,
                    cards,
                },
                cr::RESOLUTION_CHOICE,
                Task::BeginTurn,
            );
            g.option_labels()
        };
        // A permanent shows its controller; a card elsewhere just its name.
        assert_eq!(
            ask(Purpose::Sacrifice, vec![None, Some(wall), Some(bolt)]),
            ["Stop", "Sacrifice Test Wall (P2)", "Sacrifice Test Bolt"]
        );
        for (purpose, verb) in [
            (Purpose::Search, "Find"),
            (Purpose::Discard, "Discard"),
            (Purpose::Exile, "Exile"),
            (Purpose::Tap, "Tap"),
            (Purpose::PutOnTop, "Put on top"),
            (Purpose::PutOnBottom, "Put on bottom"),
            (Purpose::Take, "Take"),
            (Purpose::ReturnToHand, "Return to hand"),
            (Purpose::PutOntoBattlefield, "Put onto the battlefield"),
            (Purpose::PutIntoGraveyard, "Put into graveyard"),
            (Purpose::PutCounters, "Put counters on"),
            (Purpose::Copy, "Copy"),
            (Purpose::BeginOnBattlefield, "Begin the game with"),
            (Purpose::Enchant, "Enchant"),
        ] {
            assert_eq!(
                ask(purpose, vec![Some(bolt)]),
                [format!("{verb} Test Bolt")],
                "{purpose:?}"
            );
        }
    }

    #[test]
    fn a_gone_object_is_named_by_its_id() {
        let mut g = Game::setup(lands(), &setup(vec![vec![WASTES; 2]; 2], None))
            .unwrap_or_else(|e| panic!("{e}"));
        let old = drawn(&mut g, P1);
        g.move_object(MoveRequest::new(old, ZoneId::Graveyard(P1)));
        g.decide(
            P1,
            DecisionKind::Discard {
                remaining: 1,
                cards: vec![old],
            },
            cr::CLEANUP_DISCARD,
            Task::BeginTurn,
        );
        assert_eq!(g.option_labels(), vec![format!("Discard {old}")]);
    }

    #[test] // G10
    fn casting_labels_name_targets_and_the_sources_of_a_plan() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let [m, s] = [MOUNTAIN, SWAMP].map(|c| put(&mut g, c, P1, ZoneId::Battlefield));
        let tap = |id: ObjectId| {
            let c = g.chars(id).unwrap_or_else(|| panic!("no chars"));
            c.ability(
                c.mana_abilities()
                    .next()
                    .map(|m| m.slot)
                    .unwrap_or_else(|| panic!("no mana ability")),
            )
        };
        let (tap_m, tap_s) = (tap(m), tap(s));
        // No more targets; a card off the battlefield has no controller shown.
        let targets = vec![None, Some(Target::Object(bolt)), Some(Target::Object(m))];
        g.decide(
            P1,
            DecisionKind::ChooseTarget {
                spell: bolt,
                slot: 0,
                targets,
            },
            cr::TARGETS,
            Task::BeginTurn,
        );
        assert_eq!(
            g.option_labels(),
            [
                "No more targets",
                "Target Test Bolt",
                "Target Test Mountain (P1)"
            ]
        );
        // Each source a plan taps, then what it takes from the pool.
        let plan = PaymentPlan {
            activations: [
                (m, tap_m, [0, 0, 0, 1, 0, 0]),
                (s, tap_s, [0, 0, 1, 0, 0, 0]),
            ]
            .into_iter()
            .collect(),
            spend: [0, 0, 1, 1, 0, 1],
        };
        g.decide(
            P1,
            DecisionKind::PayMana {
                spell: bolt,
                plans: vec![plan],
            },
            cr::PAY_MANA,
            Task::BeginTurn,
        );
        assert_eq!(
            g.option_labels(),
            [
                "Pay with Test Mountain, Test Swamp, 1 from pool",
                "Pay manually"
            ]
        );
    }
}
