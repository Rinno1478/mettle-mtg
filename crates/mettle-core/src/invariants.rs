//! Consistency checks between the parts of a game state. They read only.

use std::collections::BTreeMap;

use crate::card::ManaType;
use crate::decision::DecisionKind;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId, PlayerSet};
use crate::procs::loops::{HISTORY, LOOP_MIN_DECISIONS};
use crate::state::{GameObject, PlayerState, PlayerStatus, StackItem, Step, ZoneId};

impl Game {
    /// Every zone of this game, per-player zones in seat order.
    pub(crate) fn all_zones(&self) -> Vec<ZoneId> {
        let mut zones = Vec::new();
        for p in self.state().seats() {
            zones.extend([ZoneId::Library(p), ZoneId::Hand(p), ZoneId::Graveyard(p)]);
        }
        zones.extend([
            ZoneId::Battlefield,
            ZoneId::Stack,
            ZoneId::Exile,
            ZoneId::Command,
        ]);
        zones
    }

    /// Checks that the state's parts agree with each other; the first
    /// violation is the error.
    pub fn check_invariants(&self) -> Result<(), String> {
        let state = self.state();
        let seats = state.player_count();

        // (1) Each live object is in exactly one zone list, the one `zone_of` names.
        let mut listed: BTreeMap<ObjectId, ZoneId> = BTreeMap::new();
        for z in self.all_zones() {
            for id in state.zone(z) {
                if state.object(*id).is_none() {
                    return Err(format!("{id} is listed in {z:?} but is not a live object"));
                }
                if let Some(other) = listed.insert(*id, z) {
                    return Err(format!("{id} is listed in both {other:?} and {z:?}"));
                }
            }
        }
        // A permanent is in the battlefield's list or phased out, exactly
        // one of the two (CR 702.26b).
        for p in state.phased_out() {
            let id = p.id;
            if state.object(id).is_none() {
                return Err(format!("{id} is phased out but is not a live object"));
            }
            if let Some(other) = listed.insert(id, ZoneId::Battlefield) {
                return Err(format!("{id} is listed in {other:?} and phased out"));
            }
        }
        // Per seat: the objects that are cards (for 7), and every object (for 8).
        let mut owned = vec![0usize; seats];
        let mut owned_all = vec![0usize; seats];
        // The tokens off the battlefield, in arena order (for 11).
        let mut tokens_off: Vec<ObjectId> = Vec::new();
        // The copies (of cards and spells) in a zone other than the stack or the
        // battlefield, in arena order (for 11b).
        let mut copies_off: Vec<ObjectId> = Vec::new();
        for (id, o) in state.objects() {
            let Some(zone) = listed.get(&id) else {
                return Err(format!("{id} is alive but in no zone"));
            };
            if state.zone_of(id) != Some(*zone) {
                return Err(format!(
                    "{id} is listed in {zone:?} but zone_of says {:?}",
                    state.zone_of(id)
                ));
            }
            // (2) Its card is in this game's set.
            if !self.runtime().cards().contains(o.card()) {
                return Err(format!("{id} is {:?}, which is not in the game", o.card()));
            }
            // (3) Knowledge (CR 400.2, CR 401.2).
            let k = o.knowledge();
            if k.position.union(k.identity) != k.identity {
                return Err(format!("{id}: its position is known beyond its identity"));
            }
            // A card exiled face down can be examined by no player except as
            // instructions allow (CR 406.3), so the public zone's rule does
            // not hold for it; that it is there is public (decided 14).
            let face_down = o.face().face_down && *zone == ZoneId::Exile;
            match zone {
                ZoneId::Hand(p) if !k.identity.contains(*p) => {
                    return Err(format!("{id} is in {p}'s hand and {p} does not know it"));
                }
                z if z.is_public() && !face_down && k.identity != PlayerSet::all(seats) => {
                    return Err(format!("{id} is in public zone {z:?} and not all know it"));
                }
                _ => {}
            }
            if !matches!(zone, ZoneId::Library(_)) && !k.position.is_empty() {
                return Err(format!("{id} has a known position outside a library"));
            }
            // (4) Only a permanent has damage marked on it (CR 120.3e, CR 400.7).
            if o.damage() > 0 && *zone != ZoneId::Battlefield {
                return Err(format!(
                    "{id} has damage outside the battlefield, in {zone:?}"
                ));
            }
            // (4b) Only a permanent has counters (decided 6, CR 122.2).
            if !o.counters().is_empty() && *zone != ZoneId::Battlefield {
                return Err(format!(
                    "{id} has counters outside the battlefield, in {zone:?}"
                ));
            }
            // (4c) Only a permanent on the battlefield is attached to
            // another object (CR 303.4, CR 301.5, decided 10): a move takes
            // an object off what it was attached to (CR 400.7).
            if o.attached_to().is_some() && *zone != ZoneId::Battlefield {
                return Err(format!(
                    "{id} is attached to something outside the battlefield, in {zone:?}"
                ));
            }
            // (7a) A token is no card of its owner's deck (CR 111.1).
            let token = self.is_token_card(o.card());
            if token && *zone != ZoneId::Battlefield {
                tokens_off.push(id);
            }
            if o.is_copy() && !matches!(zone, ZoneId::Stack | ZoneId::Battlefield) {
                copies_off.push(id);
            }
            let seat = usize::from(o.owner().0);
            match (owned.get_mut(seat), owned_all.get_mut(seat)) {
                (Some(n), Some(all)) => {
                    // (7b) A copy is no card of the deck either (CR 707.10,
                    // CR 707.12, CR 704.5e).
                    *n += usize::from(!token && !o.is_copy());
                    *all += 1;
                }
                _ => return Err(format!("{id} has the unknown owner {}", o.owner())),
            }
        }

        // (5) The spell items are the stack zone's objects, in its order (CR
        // 405.2); an ability is no object in the zone (decided 6).
        let items: Vec<ObjectId> = state
            .stack()
            .iter()
            .filter(|i| i.is_spell())
            .map(StackItem::object)
            .collect();
        if items != state.zone(ZoneId::Stack) {
            return Err(format!(
                "the stack zone holds {:?} but the stack items are for {items:?}",
                state.zone(ZoneId::Stack)
            ));
        }
        // (6) Each spell's controller has not left the game (CR 800.4a); a
        // game can end with the winner's spells on the stack (CR 104.2a).
        for item in state.stack() {
            let who = item.controller();
            let left = state
                .player(who)
                .is_none_or(|s| matches!(s.status(), PlayerStatus::Lost(_)));
            if left {
                return Err(format!(
                    "{} is controlled by {who}, who is not in the game",
                    item.object()
                ));
            }
        }

        // (7) a player in the game owns all their deck and their commanders
        // (the objects that are no tokens or copies), (8) one who left owns nothing,
        // tokens included (CR 800.4a).
        for p in state.seats() {
            let count = owned[usize::from(p.0)];
            if matches!(
                state.player(p).map(PlayerState::status),
                Some(PlayerStatus::Lost(_))
            ) {
                let all = owned_all[usize::from(p.0)];
                if all != 0 {
                    return Err(format!("{p} left the game and still owns {all} objects"));
                }
            } else {
                let deck = self.runtime().cards().deck_size(p);
                let commanders = state.commanders().owned(p);
                if count != deck + commanders {
                    return Err(format!(
                        "{p} owns {count} objects; their deck has {deck} and their commanders are {commanders}"
                    ));
                }
            }
        }

        // (9) The commander table refers to live cards of the listed owner
        // and definition (CR 903.3); only an owner who left the game has an
        // entry without one (CR 800.4a).
        for c in state.commanders().list() {
            let (owner, def) = (c.owner(), c.def());
            let Some(id) = c.object() else {
                if self.in_game(owner) {
                    return Err(format!(
                        "{owner} is in the game and their commander {def:?} is gone"
                    ));
                }
                continue;
            };
            match state.object(id) {
                Some(o) if o.owner() == owner && o.card() == def => {}
                Some(o) => {
                    return Err(format!(
                        "commander {id} is {:?} owned by {}, the table says {def:?} owned by {owner}",
                        o.card(),
                        o.owner()
                    ));
                }
                None => return Err(format!("commander {id} is not a live object")),
            }
        }
        // (9b) No commander went into its owner's hand or library without
        // its owner being asked (CR 903.9b; decided 11 of plan E4g).
        let unasked = state.commanders().unasked();
        if unasked > 0 {
            return Err(format!(
                "{unasked} commander moves into a hand or library were made unasked"
            ));
        }

        // (10) A combat is only in the combat phase (CR 511.3), every
        // creature it names is on the battlefield (CR 506.4), and every
        // attacker, declared or put onto the battlefield attacking, is the
        // active player's (CR 506.3b, CR 506.4).
        if let Some(combat) = state.combat() {
            if !matches!(
                state.turn().step(),
                Step::BeginCombat
                    | Step::DeclareAttackers
                    | Step::DeclareBlockers
                    | Step::FirstStrikeDamage
                    | Step::CombatDamage
                    | Step::EndCombat
            ) {
                return Err(format!(
                    "a combat exists outside the combat phase, in {:?}",
                    state.turn().step()
                ));
            }
            let named = combat
                .attackers()
                .iter()
                .flat_map(|a| std::iter::once(a.object()).chain(a.blockers().iter().copied()));
            for id in named.chain(combat.blocking_creatures().iter().copied()) {
                if state.zone_of(id) != Some(ZoneId::Battlefield) {
                    return Err(format!("{id} is in combat and not on the battlefield"));
                }
            }
            let active = state.turn().active();
            for a in combat.attackers() {
                let controller = state.object(a.object()).map(GameObject::controller);
                if controller != Some(active) {
                    return Err(format!(
                        "{} attacks under {controller:?}, not the active player {active}",
                        a.object()
                    ));
                }
            }
        }

        // (10b) A card a player may cast this turn is in a graveyard (CR
        // 601.3, decided 7 of plan E4h): its move forgets the permission
        // (CR 400.7).
        for &(card, p) in state.turn().cast_permissions() {
            if !matches!(state.zone_of(card), Some(ZoneId::Graveyard(_))) {
                return Err(format!("{p} may cast {card}, which is in no graveyard"));
            }
        }

        // (11) The tokens off the battlefield are the cache's objects that
        // still exist (K9, CR 704.5d): every token that left the battlefield
        // since the last check of state-based actions is cached, and none
        // else; one that left the game with its owner (CR 800.4a) is gone.
        let mut cached: Vec<ObjectId> = self
            .runtime()
            .caches()
            .tokens_left()
            .iter()
            .copied()
            .filter(|id| state.object(*id).is_some())
            .collect();
        cached.sort_unstable();
        if cached != tokens_off {
            return Err(format!(
                "the tokens off the battlefield are {tokens_off:?}, but the cache holds {cached:?}"
            ));
        }

        // (11b) The copies (of spells and cards) off the stack and the
        // battlefield are the cache's objects that still exist (CR 704.5e),
        // as the tokens are (11).
        let mut cached: Vec<ObjectId> = self
            .runtime()
            .caches()
            .copies_left()
            .iter()
            .copied()
            .filter(|id| state.object(*id).is_some())
            .collect();
        cached.sort_unstable();
        if cached != copies_off {
            return Err(format!(
                "the copies off the stack and the battlefield are {copies_off:?}, but the cache holds {cached:?}"
            ));
        }

        // (12) Each pending or delayed triggered ability's controller has not
        // left the game (CR 800.4a, L8); as with (6), the winner's may still
        // wait.
        let waiting = state
            .pending_triggers()
            .iter()
            .map(|t| (t.source, t.controller));
        let delayed = state
            .delayed_triggers()
            .iter()
            .map(|d| (d.ctx.source, d.ctx.controller));
        for (source, who) in waiting.chain(delayed) {
            let left = state
                .player(who)
                .is_none_or(|s| matches!(s.status(), PlayerStatus::Lost(_)));
            if left {
                return Err(format!(
                    "a triggered ability of {source} waits for {who}, who is not in the game"
                ));
            }
        }
        // (13) No triggered ability waits while a player is asked with
        // priority: they go on the stack first (CR 117.5, CR 603.3b).
        if let Some(d) = self.pending()
            && matches!(d.kind, DecisionKind::Priority { .. })
            && !state.pending_triggers().is_empty()
        {
            return Err(format!(
                "{} triggered abilities wait while {} has priority",
                state.pending_triggers().len(),
                d.player
            ));
        }

        // (13b) A check of state-based actions, finished or abandoned, leaves
        // no CR 903.9a offer unanswered or unperformed while a player has
        // priority. A commander not yet taken up by a check may wait then:
        // one the leaving player controlled is exiled (CR 800.4a) after their
        // check was dropped, and priority comes with no new check, as in the
        // old engine (a gap from CR 117.5 and CR 903.9a, Q55).
        if let Some(d) = self.pending()
            && matches!(d.kind, DecisionKind::Priority { .. })
            && !state.commanders().offers_settled()
        {
            return Err(format!(
                "a commander waits for its CR 903.9a offer while {} has priority",
                d.player
            ));
        }

        // (14) Loop detection (L13) remembers at most HISTORY points, one
        // per grant of priority of its step from the LOOP_MIN_DECISIONS-th:
        // the count and the points start over together.
        let loops = state.loop_tracker();
        let room = loops
            .decisions()
            .saturating_sub(LOOP_MIN_DECISIONS - 1)
            .min(u32::try_from(HISTORY).unwrap_or(u32::MAX));
        if u32::try_from(loops.history_len()).unwrap_or(u32::MAX) > room {
            return Err(format!(
                "loop detection remembers {} points after {} grants of priority",
                loops.history_len(),
                loops.decisions()
            ));
        }

        // (15) The look-back group of CR 603.10a is a work area: nothing is
        // asked while its permanents move, so it is empty whenever a
        // decision waits (L3).
        if self.pending().is_some() && !self.runtime().leaving().is_empty() {
            return Err(format!(
                "the look-back group holds {:?} while a decision waits",
                self.runtime().leaving()
            ));
        }

        // (16) The layer cache, if filled, is what a fresh computation gives
        // (decided 5, design 5.6): every change of the state empties it.
        if let Some(cached) = self.runtime().caches().cached_layers() {
            let fresh = self.compute_layers();
            if *cached != fresh {
                return Err(format!(
                    "the layer cache holds {cached:?}, but the layers give {fresh:?}"
                ));
            }
        }

        // (17) No permanent is controlled by a player who left the game
        // (CR 800.4a, decided 9); as with (6), the winner has not left.
        for &id in state.zone(ZoneId::Battlefield) {
            let Some(who) = state.object(id).map(GameObject::controller) else {
                continue;
            };
            let left = state
                .player(who)
                .is_none_or(|s| matches!(s.status(), PlayerStatus::Lost(_)));
            if left {
                return Err(format!(
                    "{id} is controlled by {who}, who has left the game"
                ));
            }
        }

        // (18) Restricted mana is part of the pool (CR 106.6; decided 7 of
        // plan E4g, the old engine's invariant 10): of each type, a player
        // has no more marks than units.
        for p in state.seats() {
            let Some(s) = state.player(p) else {
                continue;
            };
            for t in ManaType::ALL {
                let marked = s.restricted().iter().filter(|r| r.mana == t).count();
                let units = s.mana_pool().get(t);
                if u32::try_from(marked).unwrap_or(u32::MAX) > units {
                    return Err(format!(
                        "{p} has {marked} restricted {t:?} but {units} in the pool"
                    ));
                }
            }
        }

        // (9) The game is over or waiting for a player who is in it.
        match (state.result(), self.pending()) {
            (None, None) => return Err("the game is not over and asks nothing".to_owned()),
            (None, Some(d)) => {
                let who: PlayerId = self.decider().unwrap_or(d.player);
                if !state.player(who).is_some_and(PlayerState::in_game) {
                    return Err(format!("the decision is for {who}, who is not in the game"));
                }
            }
            (Some(_), _) => {}
        }
        Ok(())
    }

    /// Runs the pending decision's task again on a fork: it must ask the same
    /// decision (player, kind, options, rule) and leave the same state, apart
    /// from decision ids, and log no event (an event logged before asking
    /// would be logged again by every rerun). Ok when no decision is pending
    /// (Q48).
    pub fn check_rerun(&self) -> Result<(), String> {
        let Some(original) = self.pending().cloned() else {
            return Ok(());
        };
        let tag = original.kind.tag();
        let mut fork = self.fork();
        let procedure = fork.state_mut().procedure_mut();
        let next = procedure.next_decision();
        // The task that asked is on top; running it again asks again.
        procedure.take_pending();
        // A fork keeps no log; give it an empty one to see what the rerun logs.
        fork.runtime_mut().start_log();
        fork.run();
        let Some(again) = fork.pending().cloned() else {
            return Err(format!("{tag}: asked again, nothing is pending"));
        };
        if (again.player, &again.kind, again.cr) != (original.player, &original.kind, original.cr) {
            return Err(format!(
                "{tag}: asked again, a different decision: {again:?} instead of {original:?}"
            ));
        }
        if let Some(event) = fork.events().first() {
            return Err(format!(
                "{tag}: asking again logged an event before asking: {event:?}"
            ));
        }
        fork.state_mut()
            .procedure_mut()
            .restore_decision_ids(original.id, next);
        let parts = fork.state().differing_parts(self.state());
        if parts.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "{tag}: asking again changed the game: {}",
                parts.join(", ")
            ))
        }
    }
}

#[cfg(test)]
impl Game {
    /// The test task `Task::TestBumpThenAsk`: changes the game, then asks.
    pub(crate) fn test_bump_then_ask(&mut self) {
        self.state_mut().player_mut(PlayerId(0)).add_life(1);
        self.decide(
            PlayerId(0),
            crate::decision::DecisionKind::Priority {
                actions: vec![crate::decision::Action::Pass],
            },
            crate::cr::PRIORITY,
            crate::engine::Task::TestBumpThenAsk,
        );
    }
}

#[cfg(test)]
impl Game {
    /// The test task `Task::TestLogThenAsk`: logs an event, then asks.
    pub(crate) fn test_log_then_ask(&mut self) {
        self.log(crate::events::Event::Shuffled {
            player: PlayerId(0),
        });
        self.decide(
            PlayerId(0),
            crate::decision::DecisionKind::Priority {
                actions: vec![crate::decision::Action::Pass],
            },
            crate::cr::PRIORITY,
            crate::engine::Task::TestLogThenAsk,
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::counters::CounterKind;
    use crate::engine::Task;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId, PlayerSet};
    use crate::state::{GameResult, Knowledge, LossReason, PhasedOut, PlayerStatus, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, PLAINS, RENEWAL, WALL, cast, commander_main, commander_pool,
        commander_setup, lands, main_phase, mixed, pass_until_resolved, put, setup, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn game() -> Game {
        Game::new(lands(), &setup(vec![mixed(20); 2], Some(P1))).unwrap_or_else(|e| panic!("{e}"))
    }

    fn only(p: PlayerId) -> Knowledge {
        Knowledge {
            identity: PlayerSet::empty().with(p),
            position: PlayerSet::empty(),
        }
    }

    fn everyone() -> Knowledge {
        Knowledge {
            identity: PlayerSet::all(2),
            position: PlayerSet::empty(),
        }
    }

    /// Adds a 21st object to `P1`'s deck in `zone` and returns the error.
    fn broken(zone: ZoneId, knowledge: Knowledge, def: DefId) -> String {
        let mut g = game();
        assert_eq!(g.check_invariants(), Ok(()));
        g.create_object_known_by(def, P1, knowledge, zone);
        g.check_invariants()
            .err()
            .unwrap_or_else(|| panic!("no violation"))
    }

    #[test]
    fn a_fresh_game_is_consistent_and_checking_does_not_change_it() {
        let g = game();
        let h = g.state_hash();
        assert_eq!(g.check_invariants(), Ok(()));
        assert_eq!(g.state_hash(), h);
    }

    #[test]
    fn knowledge_must_match_the_zone() {
        let hand = broken(ZoneId::Hand(P1), only(P2), DefId(0));
        assert!(hand.contains("does not know it"), "{hand}");
        let public = broken(ZoneId::Battlefield, only(P1), DefId(0));
        assert!(public.contains("public zone"), "{public}");
        let outside = broken(
            ZoneId::Hand(P1),
            Knowledge {
                identity: PlayerSet::all(2),
                position: PlayerSet::all(2),
            },
            DefId(0),
        );
        assert!(outside.contains("position outside"), "{outside}");
        let beyond = broken(
            ZoneId::Library(P1),
            Knowledge {
                identity: PlayerSet::empty(),
                position: PlayerSet::empty().with(P1),
            },
            DefId(0),
        );
        assert!(beyond.contains("beyond its identity"), "{beyond}");
    }

    #[test] // CR 406.3, plan E4c decided 14 (found by the E4c parity gate, Task 9)
    fn a_card_exiled_face_down_need_not_be_known_to_all() {
        use crate::procs::MoveRequest;
        let mut g = game();
        let top = *g
            .state()
            .zone(ZoneId::Library(P1))
            .last()
            .unwrap_or_else(|| panic!("empty library"));
        let exiled = g
            .move_object(MoveRequest::new(top, ZoneId::Exile).face_down())
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let knowledge = g.state().object(exiled).map(|o| o.knowledge().identity);
        assert_eq!(knowledge, Some(PlayerSet::empty()));
        assert_eq!(g.check_invariants(), Ok(()));
        // A face-up card in exile is still known to all.
        let public = broken(ZoneId::Exile, only(P1), DefId(0));
        assert!(public.contains("public zone"), "{public}");
    }

    #[test] // CR 106.6, decided 7 of plan E4g: the old engine's invariant 10
    fn restricted_mana_never_exceeds_the_pool() {
        use crate::card::{AbilityRef, AbilitySlot, ManaType};
        use crate::state::RestrictedMana;
        let mut g = game();
        let mark = RestrictedMana {
            mana: ManaType::Green,
            ability: AbilityRef {
                card: DefId(0),
                face: 0,
                slot: AbilitySlot::Printed(0),
            },
            uncounterable: true,
        };
        let p1 = g.state_mut().player_mut(P1);
        p1.add_mana([0, 0, 0, 0, 1, 0]);
        p1.add_restricted(mark);
        assert_eq!(g.check_invariants(), Ok(()));
        // A second mark on the one {G}.
        g.state_mut().player_mut(P1).add_restricted(mark);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("2 restricted Green but 1"), "{e}");
    }

    #[test]
    fn every_card_must_be_in_the_game() {
        let e = broken(ZoneId::Library(P1), Knowledge::default(), DefId(99));
        assert!(e.contains("not in the game"), "{e}");
    }

    #[test]
    fn owners_in_the_game_have_exactly_their_deck() {
        let extra = broken(ZoneId::Library(P1), Knowledge::default(), DefId(0));
        assert!(
            extra.contains("owns 21 objects; their deck has 20"),
            "{extra}"
        );
        let mut g = game();
        let id = g.state().zone(ZoneId::Library(P1))[0];
        g.remove_object(id);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("owns 19 objects"), "{e}");
    }

    #[test] // CR 903.6: a commander is owned on top of the deck
    fn conservation_counts_commanders() {
        let mut g =
            Game::new(commander_pool(), &commander_setup()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(g.check_invariants(), Ok(()));
        let id = g.state().zone(ZoneId::Command)[0];
        g.remove_object(id);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(
            e.contains("owns 10 objects; their deck has 10 and their commanders are 1"),
            "{e}"
        );
    }

    #[test] // CR 903.3
    fn the_commander_table_refers_to_live_cards() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        assert_eq!(g.check_invariants(), Ok(()));
        let id = g.state().zone(ZoneId::Command)[0];
        let dead = ObjectId {
            index: u32::MAX,
            generation: 0,
        };
        g.state_mut()
            .commanders_mut()
            .moved(id, Some(dead), ZoneId::Command);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("is not a live object"), "{e}");
    }

    #[test] // CR 903.9a, CR 117.5
    fn no_commander_waits_for_its_offer_at_priority() {
        let mut g = commander_main([&["Test Commander"], &[]]);
        let id = g.state().zone(ZoneId::Command)[0];
        g.state_mut()
            .commanders_mut()
            .moved(id, Some(id), ZoneId::Exile);
        // Waiting for the next check is allowed; a check's unasked offer is not.
        assert_eq!(g.check_invariants(), Ok(()));
        g.state_mut().commanders_mut().begin_offers(|_| true);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("waits for its CR 903.9a offer"), "{e}");
    }

    #[test]
    fn a_player_who_left_owns_nothing() {
        // CR 800.4a
        let mut g = game();
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("left the game and still owns"), "{e}");
    }

    #[test] // CR 113.7a, decided 6
    fn an_ability_item_is_no_object_of_the_stack_zone() {
        use crate::card::AbilitySlot;
        use crate::state::StackItem;
        use crate::testing::{extra, extra_def, main_phase_in};
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        let totem = put(&mut g, extra_def("Test Totem"), P1, ZoneId::Battlefield);
        let ability = g
            .chars(totem)
            .map(|c| c.ability(AbilitySlot::Printed(0)))
            .unwrap_or_else(|| panic!("no chars"));
        g.state_mut().push_ability_item(StackItem::new_ability(
            totem,
            P1,
            ability,
            ZoneId::Battlefield,
        ));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 405.1, CR 800.4a, CR 120.3e
    fn the_stack_and_damage_must_agree_with_the_zones() {
        let first_error = |g: &Game| {
            g.check_invariants()
                .err()
                .unwrap_or_else(|| panic!("no violation"))
        };
        // An object on the stack without its stack item.
        let mut g = main_phase(2, vec![MURDER; 20]);
        g.runtime_mut().add_card(BOLT, P1);
        g.create_object_known_by(BOLT, P1, everyone(), ZoneId::Stack);
        let e = first_error(&g);
        assert!(e.contains("the stack zone holds"), "{e}");
        // A spell controlled by a player who is no longer in the game.
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, BOLT, P2, ZoneId::Stack);
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        let e = first_error(&g);
        assert!(
            e.contains("controlled by P2, who is not in the game"),
            "{e}"
        );
        // Damage on an object that is not a permanent.
        let mut g = main_phase(2, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P1, ZoneId::Hand(P1));
        g.state_mut().add_damage(wall, 1);
        let e = first_error(&g);
        assert!(e.contains("damage outside the battlefield"), "{e}");
    }

    #[test] // CR 122.2, decided 6
    fn counters_live_only_on_the_battlefield() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P1, ZoneId::Battlefield);
        g.state_mut().add_counters(wall, CounterKind::CHARGE, 1);
        assert_eq!(g.check_invariants(), Ok(()));
        let mut g = main_phase(2, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P1, ZoneId::Hand(P1));
        g.state_mut().add_counters(wall, CounterKind::CHARGE, 1);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("counters outside the battlefield"), "{e}");
    }

    #[test] // CR 104.2a, CR 800.4a
    fn a_game_won_with_the_winners_spell_on_the_stack_is_consistent() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        g.state_mut().player_mut(P2).add_life(-17);
        for card in [RENEWAL, BOLT] {
            put(&mut g, card, P1, ZoneId::Hand(P1));
        }
        for card in [PLAINS, MOUNTAIN] {
            put(&mut g, card, P1, ZoneId::Battlefield);
        }
        // Bolt goes on top of Renewal (CR 117.3c), resolves first and wins the game.
        cast(&mut g, "Test Renewal", &[]);
        cast(&mut g, "Test Bolt", &["Target P2"]);
        pass_until_resolved(&mut g);
        assert_eq!(
            g.result(),
            Some(&GameResult::Win {
                winner: P1,
                turn: 1
            })
        );
        assert_eq!(zone_names(&g, ZoneId::Stack), ["Test Renewal"]);
        assert_eq!(g.check_invariants(), Ok(()));
    }

    #[test]
    fn a_running_game_needs_a_decision() {
        let mut g = game();
        g.state_mut().procedure_mut().take_pending();
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("asks nothing"), "{e}");
    }

    #[test] // Q48: asking again must change nothing
    fn rerun_holds_for_every_e1_decision_kind() {
        let mut g = Game::new(lands(), &setup(vec![mixed(9); 2], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        let (mut seen, mut mulliganed) = (std::collections::BTreeSet::new(), false);
        // P1 mulligans once (BottomCard); then everyone passes and never plays a
        // land, so P2's hand reaches 8 in turn 2 (Discard).
        while let Some(d) = g.pending().cloned() {
            let tag = d.kind.tag();
            seen.insert(tag);
            g.check_rerun().unwrap_or_else(|e| panic!("{tag}: {e}"));
            let option = if tag == "Mulligan" && !mulliganed {
                mulliganed = true;
                1
            } else {
                0
            };
            g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
            if seen.len() == 4 || g.state().turn().number() > 12 {
                break;
            }
        }
        for tag in ["Mulligan", "BottomCard", "Priority", "Discard"] {
            assert!(seen.contains(tag), "{tag} not reached: {seen:?}");
        }
        // CR 704.5j: the legend rule asks, and asking again changes nothing.
        use crate::testing::{def_a, e4a, main_phase_in, put};
        let champion = def_a("Test Champion");
        let mut g = main_phase_in(e4a(), 2, vec![champion; 20]);
        for _ in 0..2 {
            put(&mut g, champion, P1, ZoneId::Battlefield);
        }
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("LegendRule"));
        g.check_rerun()
            .unwrap_or_else(|e| panic!("LegendRule: {e}"));
        // CR 508.1a: so does the declaration of an attacker.
        let mut g = main_phase_in(e4a(), 3, vec![champion; 20]);
        let bear = put(&mut g, def_a("Test Bear"), P1, ZoneId::Battlefield);
        crate::testing::ready(&mut g, bear);
        put(&mut g, def_a("Test Bear"), PlayerId(1), ZoneId::Battlefield);
        crate::testing::pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareAttacker")
        });
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("DeclareAttacker"));
        g.check_rerun()
            .unwrap_or_else(|e| panic!("DeclareAttacker: {e}"));
        // CR 509.1a: and the declaration of a blocker.
        g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
        crate::testing::pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareBlocker")
        });
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("DeclareBlocker"));
        g.check_rerun()
            .unwrap_or_else(|e| panic!("DeclareBlocker: {e}"));
        // CR 510.1c: and the assignment of a trampler's damage.
        let mut g = main_phase_in(e4a(), 2, vec![champion; 20]);
        let rhino = put(&mut g, def_a("Test Rhino"), P1, ZoneId::Battlefield);
        crate::testing::ready(&mut g, rhino);
        put(&mut g, def_a("Test Bear"), PlayerId(1), ZoneId::Battlefield);
        crate::testing::pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareAttacker")
        });
        g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
        crate::testing::pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareBlocker")
        });
        g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
        crate::testing::pass_until(&mut g, |g| {
            g.pending().is_some_and(|d| d.kind.tag() == "AssignDamage")
        });
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("AssignDamage"));
        g.check_rerun()
            .unwrap_or_else(|e| panic!("AssignDamage: {e}"));
    }

    #[test] // CR 506.4, CR 511.3
    fn combat_names_only_live_creatures() {
        use crate::state::Step;
        use crate::testing::{def_a, e4a, main_phase_in, put};
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Bear"); 20]);
        let bear = put(&mut g, def_a("Test Bear"), P1, ZoneId::Battlefield);
        let stray = put(&mut g, def_a("Test Bear"), P1, ZoneId::Graveyard(P1));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // A combat outside the combat phase.
        g.state_mut().begin_combat();
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("outside the combat phase"), "{e}");
        // In the combat phase, an attacker on the battlefield is fine.
        g.state_mut().turn_mut().set_step(Step::DeclareAttackers);
        g.state_mut().declare_attacker(bear, P2);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // One that is not on the battlefield is not.
        g.state_mut().declare_attacker(stray, P2);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("not on the battlefield"), "{e}");
    }

    #[test] // CR 506.3b, CR 508.4: whichever way it came to attack
    fn attackers_are_the_active_players() {
        use crate::state::Step;
        use crate::testing::{def_a, e4a, main_phase_in, put};
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Bear"); 20]);
        let bear = put(&mut g, def_a("Test Bear"), P1, ZoneId::Battlefield);
        let theirs = put(&mut g, def_a("Test Bear"), P2, ZoneId::Battlefield);
        g.state_mut().begin_combat();
        g.state_mut().turn_mut().set_step(Step::DeclareAttackers);
        g.state_mut().enter_attacking(bear, P2);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.state_mut().enter_attacking(theirs, P1);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("not the active player"), "{e}");
    }

    #[test] // Q55: asking must not log events either
    fn rerun_catches_a_procedure_that_logs_before_asking() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(9); 2], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(Task::TestLogThenAsk);
        g.run();
        let e = g.check_rerun().err().unwrap_or_default();
        assert!(e.contains("event"), "{e}");
    }

    #[test]
    fn rerun_catches_a_procedure_that_changes_the_game_before_asking() {
        let mut g = Game::setup(lands(), &setup(vec![mixed(9); 2], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        g.push_task(Task::TestBumpThenAsk);
        g.run();
        assert!(g.check_rerun().is_err());
    }

    #[test] // CR 111.1, decided 7: the deck is the non-token objects
    fn token_objects_are_not_counted_with_the_deck() {
        use crate::testing::{def_a, e4a, main_phase_in};
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Treasure Maker"); 20]);
        g.create_tokens(def_a("Treasure"), P1, 2);
        assert_eq!(g.check_invariants(), Ok(()));
    }

    #[test] // CR 800.4a, decided 7: only (7) leaves tokens out
    fn a_player_who_left_owns_no_token_either() {
        use crate::testing::{def_a, e4a, main_phase_in};
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Treasure Maker"); 20]);
        g.create_tokens(def_a("Treasure"), P2, 1);
        // The deck's cards are gone with the player, so only the token is left.
        let cards: Vec<_> = g
            .state()
            .objects()
            .filter(|(_, o)| o.owner() == P2 && !g.is_token_card(o.card()))
            .map(|(id, _)| id)
            .collect();
        for id in cards {
            g.remove_object(id);
        }
        g.state_mut()
            .player_mut(P2)
            .set_status(PlayerStatus::Lost(LossReason::Conceded));
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("left the game and still owns 1 objects"), "{e}");
    }

    #[test] // K9, CR 704.5d, CR 111.10a, CR 800.4a
    fn the_token_cache_matches_a_scan() {
        use crate::procs::MoveRequest;
        use crate::testing::{choose, def_a, e4a, main_phase_in};
        let treasure = def_a("Treasure");
        // Three players, so the game goes on when P2 concedes.
        let mut g = main_phase_in(e4a(), 3, vec![def_a("Test Treasure Maker"); 20]);
        for land in [MOUNTAIN, MOUNTAIN] {
            put(&mut g, land, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Treasure Maker", &[]);
        pass_until_resolved(&mut g);
        let treasures = |g: &Game, z: ZoneId| {
            zone_names(g, z)
                .iter()
                .filter(|n| n.as_str() == "Treasure")
                .count()
        };
        assert_eq!(treasures(&g, ZoneId::Battlefield), 2);
        // The cached objects that still exist, and all the cache holds.
        let cached = |g: &Game| {
            let all = g.runtime().caches().tokens_left();
            let live = all
                .iter()
                .filter(|id| g.state().object(**id).is_some())
                .count();
            (live, all.len())
        };
        assert_eq!(cached(&g), (0, 0));
        // A Treasure is sacrificed to pay for its own ability (CR 111.10a)
        // and its color is asked before state-based actions are checked:
        // the token is in the graveyard, and in the cache.
        choose(&mut g, "Activate Treasure for mana");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseMana"));
        assert_eq!(treasures(&g, ZoneId::Graveyard(P1)), 1);
        assert_eq!(cached(&g), (1, 1));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // A fork keeps the cache (design §5.2).
        g.fork()
            .check_invariants()
            .unwrap_or_else(|e| panic!("fork: {e}"));
        // The next check removes the token (CR 704.5d) and empties the cache.
        choose(&mut g, "Add {R}");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(treasures(&g, ZoneId::Graveyard(P1)), 0);
        assert_eq!(cached(&g), (0, 0));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // The other Treasure goes the same way. While its color is asked, P2
        // concedes with a token of theirs in their graveyard: the concession
        // removes it (CR 800.4a), and the id the cache keeps is skipped.
        choose(&mut g, "Activate Treasure for mana");
        let theirs = g.create_tokens(treasure, P2, 1)[0];
        let gone = g
            .move_object(MoveRequest::new(theirs, ZoneId::Graveyard(P2)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert_eq!(cached(&g), (2, 2));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        assert!(g.concede(P2));
        assert!(g.state().object(gone).is_none());
        assert_eq!(
            g.pending().map(|d| (d.player, d.kind.tag())),
            Some((P1, "ChooseMana"))
        );
        assert_eq!(cached(&g), (1, 2));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Add {R}");
        assert_eq!(cached(&g), (0, 0));
        assert_eq!(treasures(&g, ZoneId::Battlefield), 0);
        assert_eq!(treasures(&g, ZoneId::Graveyard(P1)), 0);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // K9, CR 704.5d
    fn a_token_the_cache_lost_breaks_the_invariant() {
        use crate::procs::MoveRequest;
        use crate::testing::{def_a, e4a, main_phase_in};
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Treasure Maker"); 20]);
        let token = g.create_tokens(def_a("Treasure"), P1, 1)[0];
        g.move_object(MoveRequest::new(token, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.runtime_mut().caches_mut().take_tokens_left();
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("tokens off the battlefield"), "{e}");
    }

    #[test] // CR 111.1, decided 7
    fn a_token_object_has_a_token_definition() {
        use crate::testing::{def_a, e4a, main_phase_in};
        let maker = def_a("Test Treasure Maker");
        let mut g = main_phase_in(e4a(), 2, vec![maker; 20]);
        // A "token" of a card that is not a token's definition is one more
        // object of the deck.
        g.create_tokens(maker, P1, 1);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("owns 21 objects; their deck has 20"), "{e}");
        // A token no deck card creates is not in the game's set.
        let mut g = main_phase_in(e4a(), 2, vec![maker; 20]);
        g.create_tokens(def_a("Clue"), P1, 1);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("not in the game"), "{e}");
    }

    /// A game of `players` at P1's priority with a Test Mourner of P1's on
    /// the battlefield, after `before`, and then a pending trigger of the
    /// Mourner for `controller`, pushed by hand.
    fn waiting_trigger(
        players: usize,
        controller: PlayerId,
        before: impl FnOnce(&mut Game),
    ) -> Game {
        use crate::card::AbilitySlot;
        use crate::state::{PendingTrigger, TriggerInfo};
        use crate::testing::{def_e4b, e4b, main_phase_in};
        let mourner = def_e4b("Test Mourner");
        let mut g = main_phase_in(e4b(), players, vec![mourner; 20]);
        let source = put(&mut g, mourner, P1, ZoneId::Battlefield);
        let ability = g
            .chars(source)
            .map(|c| c.ability(AbilitySlot::Printed(0)))
            .unwrap_or_else(|| panic!("no chars"));
        before(&mut g);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.state_mut().push_pending_trigger(PendingTrigger {
            source,
            ability,
            controller,
            info: TriggerInfo::default(),
            delayed: None,
            source_lki: None,
        });
        g
    }

    #[test] // CR 800.4a
    fn a_pending_trigger_needs_its_controller_in_the_game() {
        let g = waiting_trigger(3, P2, |g| assert!(g.concede(P2)));
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("waits for P2, who is not in the game"), "{e}");
    }

    #[test] // CR 800.4a, L8
    fn a_delayed_trigger_needs_its_controller_in_the_game() {
        use crate::card::filter::Rel;
        use crate::card::{StepName, TriggerWhen};
        use crate::procs::effect::EffectCtx;
        use crate::state::DelayedTrigger;
        let mut g = waiting_trigger(3, P1, |_| {});
        let Some(t) = g.state_mut().take_pending_trigger(0) else {
            panic!("no pending trigger");
        };
        assert!(g.concede(P2));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.state_mut().push_delayed_trigger(DelayedTrigger {
            when: TriggerWhen::BeginningOf {
                step: StepName::Upkeep,
                whose: Rel::You,
            },
            ctx: EffectCtx::new(t.source, P2, t.ability),
            path: Default::default(),
        });
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("waits for P2, who is not in the game"), "{e}");
    }

    #[test] // CR 117.5, CR 603.3b
    fn no_trigger_waits_at_priority() {
        let g = waiting_trigger(2, P1, |_| {});
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(
            e.contains("1 triggered abilities wait while P1 has priority"),
            "{e}"
        );
    }

    #[test] // CR 603.10a, L3
    fn leaving_must_be_empty_while_a_decision_waits() {
        use crate::testing::{def_a, e4a, main_phase_in};
        let mut g = main_phase_in(e4a(), 2, vec![def_a("Test Bear"); 20]);
        let bear = put(&mut g, def_a("Test Bear"), P1, ZoneId::Battlefield);
        let known = g.known_of(bear).unwrap_or_else(|| panic!("no look-back"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // A group that began and ended between decisions leaves nothing.
        g.runtime_mut().set_leaving(vec![(bear, known)]);
        g.runtime_mut().clear_leaving();
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // One still set while P1 is asked for priority breaks (15).
        g.runtime_mut().set_leaving(vec![(bear, known)]);
        assert!(g.pending().is_some());
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(
            e.contains("look-back group") && e.contains("while a decision waits"),
            "{e}"
        );
    }

    #[test] // decided 5, design 5.6
    fn a_stale_layer_cache_is_caught() {
        use crate::layers::LayerState;
        use crate::testing::{MURDER, def_e4d, e4d, main_phase_in};
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        put(&mut g, def_e4d("Test Anthem"), P1, ZoneId::Battlefield);
        let bear = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        assert_eq!(g.chars(bear).and_then(|c| c.power()), Some(3));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // A result that is not what the state gives breaks (16).
        g.runtime_mut()
            .caches_mut()
            .set_layers(LayerState::default());
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("layer cache"), "{e}");
    }

    #[test] // CR 800.4a, decided 9
    fn no_permanent_is_controlled_by_one_who_left() {
        use crate::testing::{def_e4d, e4d, main_phase_in};
        let mut g = main_phase_in(e4d(), 3, vec![MURDER; 20]);
        let bear = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        assert!(g.concede(P2));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.state_mut().set_controller(bear, P2, 1);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(
            e.contains("is controlled by P2, who has left the game"),
            "{e}"
        );
    }

    #[test] // CR 702.26b
    fn a_battlefield_object_is_listed_or_phased_out() {
        use crate::testing::{def_e4d, e4d, main_phase_in};
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        let bear = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        g.state_mut().phase_out(bear, None);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // In neither.
        g.state_mut().zones_part_mut().drop_phased_out(bear);
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("is alive but in no zone"), "{e}");
        // In both.
        let bear = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        g.state_mut().zones_part_mut().add_phased_out(PhasedOut {
            id: bear,
            controller: P1,
            host: None,
        });
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("phased out"), "{e}");
    }

    #[test] // CR 400.7, decided 10: only what is on the battlefield is attached
    fn an_attachment_is_on_the_battlefield() {
        use crate::testing::{def_e4d, e4d, main_phase_in};
        let mut g = main_phase_in(e4d(), 2, vec![MURDER; 20]);
        let host = put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Battlefield);
        let sword = put(&mut g, def_e4d("Test Sword"), P1, ZoneId::Battlefield);
        g.attach(sword, host);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        let card = put(&mut g, def_e4d("Test Sword"), P1, ZoneId::Hand(P1));
        g.state_mut().set_attached(card, Some(host));
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(
            e.contains("is attached to something outside the battlefield"),
            "{e}"
        );
    }
}
