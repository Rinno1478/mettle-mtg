//! State-based actions (CR 704), in the old engine's order (G7, K9). A check
//! asks the legend rule's choices first (CR 704.5j), then offers the command
//! zone to the owner of each commander put into a graveyard or exile since
//! the last check, one at a time (CR 903.9a), then finds the losers
//! and the dying creatures from the state at that moment, and does
//! everything at once (CR 704.3): what is attached wrongly is unattached
//! (CR 704.5n, CR 704.5p), the accepted commanders move, the empty-library
//! draws are forgotten, the tokens off the battlefield and the copies off
//! the stack and the battlefield cease to exist (CR 704.5d, CR 704.5e; the zone-change
//! pipeline caches them, so no check scans every object), +1/+1 and -1/-1 counters cancel (CR
//! 704.5q), the dying creatures move, the legend rule's losers move
//! (leaving together, so a dies ability of one that went first still sees
//! the rest go, CR 603.10a), the Auras attached illegally move too (CR
//! 704.5m; `attach.rs`), the deathtouch marks wear off, then the losers
//! lose (CR 704.5a, CR 704.5b, then CR 704.6c: 21 combat damage from one
//! commander). A creature with toughness 0 or less goes to
//! its owner's graveyard (CR 704.5f); one with lethal damage (CR 704.5g) or
//! damage from a deathtouch source (CR 704.5h) is destroyed, unless it is
//! indestructible (CR 702.12b).

use std::collections::BTreeMap;

use mettle_types::{CardType, Supertype};

use crate::card::{Keywords, supertype_bit};
use crate::counters::CounterKind;
use crate::cr;
use crate::decision::DecisionKind;
use crate::engine::{SbaTask, Task};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::MoveRequest;
use crate::state::{Commander, GameObject, LossReason, ZoneId};

/// What a check finds to perform, apart from the legend rule's groups: the
/// pure half of a check (CR 704.3), which `sba` performs and `sba_would_act`
/// only asks about.
#[derive(Debug)]
struct SbaChecks {
    /// The players who lose: CR 704.5a, CR 704.5b in seat order, then CR
    /// 704.6c.
    losers: Vec<(PlayerId, LossReason)>,
    /// CR 704.5f, CR 704.5g, CR 704.5h: creatures that die, in battlefield
    /// order.
    dying: Vec<(ObjectId, Death)>,
    /// CR 704.5d: tokens in a zone other than the battlefield, in arena
    /// order.
    tokens: Vec<ObjectId>,
    /// CR 704.5e: the copies of spells and cards in a zone other than the
    /// stack and the battlefield, in arena order.
    copies: Vec<ObjectId>,
    /// CR 704.5q: the permanents with both kinds of counters.
    pairs: Vec<(ObjectId, u32)>,
    /// CR 704.5m: the Auras that go to their owners' graveyards, in
    /// battlefield order.
    auras: Vec<ObjectId>,
    /// CR 704.5n, CR 704.5p: the objects that become unattached.
    unattach: Vec<ObjectId>,
}

impl SbaChecks {
    /// Whether the check performs anything.
    fn any(&self) -> bool {
        !self.losers.is_empty()
            || !self.dying.is_empty()
            || !self.tokens.is_empty()
            || !self.copies.is_empty()
            || !self.pairs.is_empty()
            || !self.auras.is_empty()
            || !self.unattach.is_empty()
    }
}

/// How a creature dies to a state-based action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Death {
    /// CR 704.5f: put into its owner's graveyard, not destroyed.
    ZeroToughness,
    /// CR 704.5g, CR 704.5h: destroyed.
    Destroyed,
}

impl Game {
    /// CR 704.3: one check. The legend-rule groups are found once, when the
    /// check starts, and asked one by one (nothing changes while asking, so
    /// asking again asks the same); once the answers are in, everything
    /// applicable is performed at once, and the check is made again if any
    /// action was performed and the game goes on.
    pub(crate) fn sba(&mut self, mut t: SbaTask) {
        // Nothing is touched while no commander waits for an offer.
        let commanders = !self.state().commanders().offers_idle();
        if commanders && t.groups.is_none() {
            self.begin_commander_offers();
        }
        let groups = t.groups.get_or_insert_with(|| self.legend_groups());
        if let Some((p, candidates)) = groups.get(t.kept.len()).cloned() {
            self.decide(
                p,
                DecisionKind::LegendRule { candidates },
                cr::LEGEND_RULE,
                Task::Sba(t),
            );
            return;
        }
        // CR 903.9a: then each commander's owner is offered the command
        // zone, one at a time, in the order they were put away.
        let mut to_command = Vec::new();
        if commanders {
            if let Some((owner, kind)) = self.next_commander_offer() {
                self.decide(owner, kind, cr::COMMANDER_FROM_PUBLIC, Task::Sba(t));
                return;
            }
            to_command = self.state_mut().commanders_mut().take_accepted();
        }
        let checks = self.sba_checks();
        let acting = checks.any();
        let SbaChecks {
            losers,
            dying,
            tokens,
            copies,
            pairs,
            auras,
            unattach,
        } = checks;
        // CR 704.5n, CR 704.5p: first, what becomes unattached (no event).
        for &id in &unattach {
            self.state_mut().set_attached(id, None);
        }
        // The cache holds only what this check performs (K9).
        self.runtime_mut().caches_mut().take_tokens_left();
        self.runtime_mut().caches_mut().take_copies_left();
        // CR 704.5j: the rest of each group go to their owners' graveyards,
        // not destroyed.
        let legend_out: Vec<ObjectId> = t
            .groups
            .iter()
            .flatten()
            .flat_map(|(_, group)| group.iter().copied())
            .filter(|id| !t.kept.contains(id))
            .collect();
        // CR 903.9a: the commanders whose owners accepted.
        for &id in &to_command {
            self.move_object(MoveRequest::new(id, ZoneId::Command));
        }
        // CR 704.5b looks at the draws since the last check.
        for p in self.state().seats().collect::<Vec<_>>() {
            self.state_mut().player_mut(p).clear_empty_draw();
        }
        // CR 704.5d, as the old engine (K9): a token in a zone other than
        // the battlefield ceases to exist, with no event.
        for &id in &tokens {
            self.remove_object(id);
        }
        // CR 704.5e, CR 707.10a: so does a copy of a spell off the stack, or
        // of a card off the stack and the battlefield (found the same way),
        // with no event.
        for &id in &copies {
            self.remove_object(id);
        }
        // CR 704.5q: +1/+1 first.
        for &(id, n) in &pairs {
            self.take_counters(id, CounterKind::PLUS_ONE, n);
            self.take_counters(id, CounterKind::MINUS_ONE, n);
        }
        // CR 603.10a, L3: what this check puts into graveyards leaves at once.
        let leaving: Vec<ObjectId> = dying
            .iter()
            .map(|&(id, _)| id)
            .chain(legend_out.iter().copied())
            .chain(auras.iter().copied())
            .collect();
        self.begin_leaving(&leaving);
        for &(id, death) in &dying {
            match death {
                Death::ZeroToughness => self.put_in_graveyard(id),
                Death::Destroyed => self.destroy(id),
            }
        }
        for &id in &legend_out {
            self.put_in_graveyard(id);
        }
        // CR 704.5m: the Auras last, after the legend rule (N13).
        for &id in &auras {
            self.put_in_graveyard(id);
        }
        // CR 704.5h looks at the damage since the last check.
        self.state_mut().clear_deathtouch();
        self.end_leaving();
        if !losers.is_empty() {
            self.players_lose(&losers);
        }
        let performed = acting || !legend_out.is_empty() || !to_command.is_empty();
        if performed && self.result().is_none() {
            self.push_task(Task::Sba(SbaTask::default()));
        }
    }

    /// What a check performs, found from the state as it is (the part of a
    /// check that reads and changes nothing).
    fn sba_checks(&self) -> SbaChecks {
        let mut losers: Vec<(PlayerId, LossReason)> = self
            .state()
            .seats()
            .filter(|p| self.in_game(*p))
            .filter_map(|p| {
                let player = self.state().player(p)?;
                if player.life() <= 0 {
                    Some((p, LossReason::ZeroLife))
                } else if player.drew_from_empty() {
                    Some((p, LossReason::DrewFromEmptyLibrary))
                } else {
                    None
                }
            })
            .collect();
        // CR 704.6c: 21 or more combat damage from one commander. Once a
        // "can't lose the game" rule exists (plan E4i, Angel's Grace), these
        // losers must be filtered for it too.
        for p in self.state().commanders().damage_losers() {
            if self.in_game(p) && !losers.iter().any(|(q, _)| *q == p) {
                losers.push((p, LossReason::CommanderDamage));
            }
        }
        let dying: Vec<(ObjectId, Death)> = self
            .state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|&id| self.death(id).map(|d| (id, d)))
            .collect();
        let (auras, unattach) = self.attachment_sbas();
        SbaChecks {
            losers,
            dying,
            tokens: self.tokens_off_battlefield(),
            copies: self.copies_off_stack(),
            pairs: self.counter_pairs(),
            auras,
            unattach,
        }
    }

    /// CR 514.3a: whether a check would perform anything: a player to lose,
    /// a creature to die, a token or a copy to cease to exist,
    /// counters to cancel, an attachment to put right, a legend-rule group
    /// to put right or a commander's CR 903.9a offer pending. The same judge
    /// `sba` performs from.
    pub(crate) fn sba_would_act(&self) -> bool {
        self.sba_checks().any()
            || !self.legend_groups().is_empty()
            || self.commander_offer_pending()
    }

    /// CR 903.9a: whether object `id` is in a graveyard or exile.
    fn in_graveyard_or_exile(&self, id: ObjectId) -> bool {
        matches!(
            self.state().zone_of(id),
            Some(ZoneId::Graveyard(_) | ZoneId::Exile)
        )
    }

    /// Whether the next check would make a CR 903.9a offer.
    fn commander_offer_pending(&self) -> bool {
        self.state()
            .commanders()
            .offer_pending(|id| self.in_graveyard_or_exile(id))
    }

    /// The commanders put away since the last check that are still there get
    /// an offer at this one.
    fn begin_commander_offers(&mut self) {
        let there: Vec<ObjectId> = self
            .commander_objects()
            .filter(|&id| self.in_graveyard_or_exile(id))
            .collect();
        self.state_mut()
            .commanders_mut()
            .begin_offers(|id| there.contains(&id));
    }

    /// The commanders still in the game, as objects.
    fn commander_objects(&self) -> impl Iterator<Item = ObjectId> {
        self.state()
            .commanders()
            .list()
            .iter()
            .filter_map(Commander::object)
    }

    /// The next CR 903.9a offer: its owner, and the question about where the
    /// commander is. One whose commander left the game is dropped alone (plan
    /// E4f, decided 6).
    fn next_commander_offer(&mut self) -> Option<(PlayerId, DecisionKind)> {
        let present: Vec<ObjectId> = self.commander_objects().collect();
        self.state_mut()
            .commanders_mut()
            .skip_gone_offers(|id| present.contains(&id));
        let commander = self.state().commanders().next_offer()?;
        let object = self.state().object(commander)?;
        let (owner, to) = (object.owner(), self.state().zone_of(commander)?);
        Some((owner, DecisionKind::CommanderZone { commander, to }))
    }

    /// The answer to a legend-rule question (the chosen permanent stays) or
    /// to a CR 903.9a offer (option 1 accepts).
    pub(crate) fn sba_answer(
        &mut self,
        mut t: SbaTask,
        decision: crate::decision::PendingDecision,
        option: usize,
    ) {
        match decision.kind {
            // The answer to the group `t.kept.len()`; the next is asked next.
            DecisionKind::LegendRule { candidates } => t.kept.push(candidates[option]),
            DecisionKind::CommanderZone { .. } => {
                self.state_mut().commanders_mut().offer_answer(option == 1);
            }
            kind => unreachable!("state-based actions asked {kind:?}"),
        }
        self.push_task(Task::Sba(t));
    }

    /// Puts `id` into its owner's graveyard; nothing if it is gone already.
    fn put_in_graveyard(&mut self, id: ObjectId) {
        if let Some(owner) = self.state().object(id).map(GameObject::owner) {
            self.move_object(MoveRequest::new(id, ZoneId::Graveyard(owner)));
        }
    }

    /// CR 704.5j: the groups of two or more legendary permanents with the
    /// same name and controller, by controller then name (the old engine's
    /// `BTreeMap` order; a name's rank orders as the name does); each in
    /// battlefield order.
    fn legend_groups(&self) -> Vec<(PlayerId, Vec<ObjectId>)> {
        let legendary = supertype_bit(Supertype::Legendary);
        let cards = self.runtime().cards();
        let mut by: BTreeMap<(PlayerId, u32), Vec<ObjectId>> = BTreeMap::new();
        for &id in self.state().zone(ZoneId::Battlefield) {
            let (Some(o), Some(c)) = (self.state().object(id), self.chars(id)) else {
                continue;
            };
            if c.supertypes() & legendary != 0 {
                let name = cards.name_rank(c.name_id());
                by.entry((o.controller(), name)).or_default().push(id);
            }
        }
        by.into_iter()
            .filter(|(_, group)| group.len() > 1)
            .map(|((p, _), group)| (p, group))
            .collect()
    }

    /// CR 704.5d: the tokens in a zone other than the battlefield, in arena
    /// order: those the cache holds (K9), less those that left the game
    /// with their owner (CR 800.4a).
    fn tokens_off_battlefield(&self) -> Vec<ObjectId> {
        let mut tokens = self.runtime().caches().tokens_left().to_vec();
        tokens.retain(|id| self.state().object(*id).is_some());
        // Live objects have slots of their own, so id order is arena order.
        tokens.sort_unstable();
        tokens
    }

    /// CR 704.5e: the copies off the stack and the battlefield, in arena order:
    /// those the cache holds, less those that left the game with their
    /// owner (CR 800.4a), as `tokens_off_battlefield`.
    fn copies_off_stack(&self) -> Vec<ObjectId> {
        let mut copies = self.runtime().caches().copies_left().to_vec();
        copies.retain(|id| self.state().object(*id).is_some());
        copies.sort_unstable();
        copies
    }

    /// Whether the permanent `id` dies to CR 704.5f or CR 704.5g: only a
    /// creature does; a toughness it lacks counts as 0.
    fn death(&self, id: ObjectId) -> Option<Death> {
        let c = self.chars(id)?;
        if !c.has_type(CardType::Creature) {
            return None;
        }
        let toughness = i64::from(c.toughness().unwrap_or(0));
        let damage = i64::from(self.state().object(id)?.damage());
        if toughness <= 0 {
            Some(Death::ZeroToughness)
        } else if (damage >= toughness || self.state().object(id)?.deathtouched())
            && !c.keywords().has(Keywords::INDESTRUCTIBLE)
        {
            Some(Death::Destroyed)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::counters::CounterKind;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{Place, ZoneId};
    use crate::testing::{
        cast, choose, def_a, e4a, main_phase_in, pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    /// A game of decks of Test Beast Gift (so Beast Token is in the game),
    /// P1's first main phase, and a Beast Token of P2's on the battlefield.
    fn with_beast() -> (Game, DefId) {
        let beast = def_a("Beast Token");
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Beast Gift"); 20]);
        assert_eq!(g.create_tokens(beast, P2, 1).len(), 1);
        g.ask_again();
        (g, beast)
    }

    /// A permanent of `p`'s on the battlefield; unlike `put`, it asks
    /// nothing again, so no check of state-based actions runs until the
    /// test's `g.ask_again()` (CR 117.5).
    fn place(g: &mut Game, card: DefId, p: PlayerId) -> ObjectId {
        g.runtime_mut().add_card(card, p);
        g.create_object(card, p, ZoneId::Battlefield, Place::Top)
    }

    fn two_champions(g: &mut Game, p: PlayerId) -> (ObjectId, ObjectId) {
        {
            let champion = def_a("Test Champion");
            (place(g, champion, p), place(g, champion, p))
        }
    }

    #[test] // CR 704.5j
    fn two_champions_ask_which_to_keep() {
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Beast Gift"); 20]);
        let (first, second) = two_champions(&mut g, P1);
        let logged = g.events().len();
        g.ask_again();
        let d = g
            .pending()
            .cloned()
            .unwrap_or_else(|| panic!("no decision"));
        assert_eq!(
            (d.player, d.kind.tag(), d.cr.to_string()),
            (P1, "LegendRule", "704.5j".to_owned())
        );
        assert_eq!(
            g.option_labels(),
            ["Keep Test Champion [1]", "Keep Test Champion [2]"]
        );
        // Asking changed nothing: both are still there, nothing logged.
        assert_eq!(g.events().len(), logged);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Keep Test Champion [2]");
        let bf = g.state().zone(ZoneId::Battlefield).to_vec();
        assert!(bf.contains(&second) && !bf.contains(&first), "{bf:?}");
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Champion"]);
        // The legend rule puts them into the graveyard, not destroys (CR 704.5j).
        assert!(
            g.events()[logged..]
                .iter()
                .all(|e| !matches!(e, Event::Destroyed { .. }))
        );
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5j: one group per controller and name
    fn legend_groups_go_by_controller_then_name() {
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Beast Gift"); 20]);
        // P2's pair is first on the battlefield, but P1's group is asked first.
        let (p2a, _) = two_champions(&mut g, P2);
        let (p1a, p1b) = two_champions(&mut g, P1);
        g.ask_again();
        assert_eq!(
            g.pending().map(|d| (d.player, d.kind.tag())),
            Some((P1, "LegendRule"))
        );
        choose(&mut g, "Keep Test Champion [1]");
        assert_eq!(
            g.pending().map(|d| (d.player, d.kind.tag())),
            Some((P2, "LegendRule"))
        );
        // Nothing moved before the last group is answered (K9).
        assert!(g.state().zone(ZoneId::Battlefield).contains(&p1b));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Keep Test Champion [2]");
        let bf = g.state().zone(ZoneId::Battlefield).to_vec();
        assert!(bf.contains(&p1a) && !bf.contains(&p1b), "{bf:?}");
        assert!(!bf.contains(&p2a) && bf.len() == 2, "{bf:?}");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    }

    #[test] // K9, CR 704.3: one check follows the old engine's order
    fn one_check_follows_the_old_order() {
        let mut g = main_phase_in(e4a(), 3, vec![def_a("Test Beast Gift"); 20]);
        let (beast, bear, ogre, wurm) = (
            def_a("Beast Token"),
            def_a("Test Bear"),
            def_a("Test Ogre"),
            def_a("Test Wurm"),
        );
        // A token in P2's graveyard.
        let token = g.create_tokens(beast, P2, 1)[0];
        g.move_object(MoveRequest::new(token, ZoneId::Graveyard(P2)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        // Two creatures with lethal damage, in battlefield order.
        let bear = place(&mut g, bear, P1);
        let ogre = place(&mut g, ogre, P2);
        g.state_mut().add_damage(bear, 2);
        g.state_mut().add_damage(ogre, 2);
        // A pair of counters (CR 704.5q) on a creature that stays.
        let wurm = place(&mut g, wurm, P3);
        g.put_counters(wurm, CounterKind::PLUS_ONE, 1);
        g.put_counters(wurm, CounterKind::MINUS_ONE, 1);
        // A legend rule loser, and a player with no life.
        let (_, second) = two_champions(&mut g, P1);
        let life = g
            .state()
            .player(P3)
            .map_or(0, crate::state::PlayerState::life);
        g.state_mut().player_mut(P3).add_life(-life);
        let who = |id: ObjectId| if id == bear { "Test Bear" } else { "Test Ogre" };
        let from = g.events().len();
        g.ask_again();
        // Nothing happened yet: the choice comes first.
        assert_eq!(g.events().len(), from);
        choose(&mut g, "Keep Test Champion [2]");
        let seen: Vec<String> = g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::CountersRemoved { counter, .. } if *counter == CounterKind::PLUS_ONE => {
                    Some("remove +1/+1".to_owned())
                }
                Event::CountersRemoved { .. } => Some("remove -1/-1".to_owned()),
                Event::Destroyed { object } => Some(format!("destroy {}", who(*object))),
                Event::ZoneChange {
                    card,
                    to: ZoneId::Graveyard(owner),
                    ..
                } => Some(format!(
                    "{} to {owner}'s graveyard",
                    g.pool().card_name(*card)
                )),
                Event::PlayerLost { player, .. } => Some(format!("{player} loses")),
                _ => None,
            })
            .collect();
        assert_eq!(
            seen,
            [
                "remove +1/+1",
                "remove -1/-1",
                "destroy Test Bear",
                "Test Bear to P1's graveyard",
                "destroy Test Ogre",
                "Test Ogre to P2's graveyard",
                "Test Champion to P1's graveyard",
                "P3 loses",
            ]
        );
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Bear", "Test Champion"]
        );
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Ogre"]);
        // The token ceased to exist, with no event.
        assert!(g.state().object(token).is_none());
        assert!(g.state().zone(ZoneId::Battlefield).contains(&second));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 514.3a: the judge of cleanup agrees with the check
    fn sba_would_act_agrees_with_the_check() {
        let mut g = main_phase_in(e4a(), 3, vec![def_a("Test Beast Gift"); 20]);
        assert!(!g.sba_would_act());
        let (beast, bear, wurm) = (def_a("Beast Token"), def_a("Test Bear"), def_a("Test Wurm"));
        // Each thing a check performs, one at a time, is judged.
        let token = g.create_tokens(beast, P2, 1)[0];
        g.move_object(MoveRequest::new(token, ZoneId::Graveyard(P2)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert!(g.sba_would_act(), "a token off the battlefield");
        g.sba(crate::engine::SbaTask::default());
        assert!(!g.sba_would_act());
        let wurm = place(&mut g, wurm, P3);
        g.put_counters(wurm, CounterKind::PLUS_ONE, 1);
        g.put_counters(wurm, CounterKind::MINUS_ONE, 1);
        assert!(g.sba_would_act(), "counters to cancel");
        g.sba(crate::engine::SbaTask::default());
        assert!(!g.sba_would_act());
        let bear = place(&mut g, bear, P1);
        g.state_mut().add_damage(bear, 2);
        assert!(g.sba_would_act(), "a creature with lethal damage");
        g.sba(crate::engine::SbaTask::default());
        assert!(!g.sba_would_act());
        // A legend-rule group waits for its choice, whatever came before.
        two_champions(&mut g, P1);
        assert!(g.sba_would_act(), "a legend-rule group");
        let life = g
            .state()
            .player(P3)
            .map_or(0, crate::state::PlayerState::life);
        g.state_mut().player_mut(P3).add_life(-life);
        g.ask_again();
        choose(&mut g, "Keep Test Champion [2]");
        assert!(!g.sba_would_act());
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5d, CR 111.8
    fn a_token_that_left_ceases_to_exist() {
        let (mut g, beast) = with_beast();
        put(&mut g, def_a("Test Murder"), P1, ZoneId::Hand(P1));
        for land in [
            crate::testing::SWAMP,
            crate::testing::SWAMP,
            crate::testing::PLAINS,
        ] {
            put(&mut g, land, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Murder", &["Target Beast Token (P2)"]);
        pass_until_resolved(&mut g);
        // It was put into the graveyard (a zone change was logged) …
        let moved = |e: &Event| {
            matches!(
                e,
                Event::ZoneChange {
                    card,
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(P2),
                    ..
                } if *card == beast
            )
        };
        let at = g
            .events()
            .iter()
            .position(moved)
            .unwrap_or_else(|| panic!("no zone change: {:?}", g.events()));
        // … and then ceased to exist, with no event of its own.
        assert!(zone_names(&g, ZoneId::Graveyard(P2)).is_empty());
        assert!(
            zone_names(&g, ZoneId::Battlefield)
                .iter()
                .all(|n| n != "Beast Token")
        );
        assert!(
            g.events()[at + 1..]
                .iter()
                .all(|e| !matches!(e, Event::ZoneChange { card, .. } if *card == beast))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 111.8, CR 704.5d
    fn a_token_off_the_battlefield_stays_until_the_check() {
        let (mut g, _) = with_beast();
        let id = *g
            .state()
            .zone(ZoneId::Battlefield)
            .last()
            .unwrap_or_else(|| panic!("empty"));
        let dead = g
            .move_object(MoveRequest::new(id, ZoneId::Graveyard(P2)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        // It can't move again before it ceases to exist.
        let logged = g.events().len();
        for to in [ZoneId::Hand(P2), ZoneId::Exile, ZoneId::Battlefield] {
            assert_eq!(
                g.move_object(MoveRequest::new(dead, to)).moved(),
                None,
                "{to:?}"
            );
        }
        assert_eq!(g.state().zone_of(dead), Some(ZoneId::Graveyard(P2)));
        assert_eq!(g.events().len(), logged);
        // The next check removes it from every zone, with no event.
        g.sba(crate::engine::SbaTask::default());
        assert!(g.state().object(dead).is_none());
        assert!(g.state().zone(ZoneId::Graveyard(P2)).is_empty());
        assert_eq!(g.events().len(), logged);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
