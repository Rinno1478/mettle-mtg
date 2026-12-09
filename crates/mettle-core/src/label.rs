//! Option labels: short texts that name cards, not ids. Scenarios, playbooks
//! and search keys use them, so they are part of the core; until the switch
//! from the old engine they are the old engine's texts.

use crate::card::{ManaBag, ManaType};
use crate::decision::{Action, DecisionKind, PendingDecision};
use crate::game::Game;
use crate::ids::ObjectId;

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
                Action::ActivateMana { source, ability } => {
                    let m = self.chars(source).and_then(|c| c.mana_ability(ability));
                    let verb = if m.is_some_and(|m| m.tap_only) {
                        "Tap"
                    } else {
                        "Activate"
                    };
                    // The mana, when one activation has only one outcome.
                    let what = match m.map(|m| m.bags.as_slice()) {
                        Some([bag]) => bag_text(bag),
                        _ => "mana".to_owned(),
                    };
                    format!("{verb} {} for {what}", self.name_of(source))
                }
            },
        }
    }

    /// The name of the face an object shows; the id if the object is gone.
    fn name_of(&self, id: ObjectId) -> String {
        self.chars(id)
            .map_or_else(|| id.to_string(), |c| c.name().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{AbilityRef, AbilitySlot, EngineAbility};
    use crate::cr;
    use crate::engine::Task;
    use crate::ids::PlayerId;
    use crate::procs::MoveRequest;
    use crate::state::ZoneId;
    use crate::testing::{FOREST, WASTES, lands, setup};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn drawn(g: &mut Game, p: PlayerId) -> ObjectId {
        g.draw(p).unwrap_or_else(|| panic!("no card"))
    }

    fn on_battlefield(g: &mut Game, p: PlayerId) -> ObjectId {
        let id = drawn(g, p);
        g.move_object(MoveRequest::new(id, ZoneId::Battlefield))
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
}
