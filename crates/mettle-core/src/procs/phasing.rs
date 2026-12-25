//! Phasing (CR 702.26, plan E4e decided 4): phasing out, with what is
//! attached going along, and phasing in before the untap step's untapping.
//! Neither asks a decision nor triggers anything.

use smallvec::SmallVec;

use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{GameObject, ZoneId};

impl Game {
    /// CR 702.26b: in the battlefield list (not phased out).
    pub(crate) fn on_battlefield(&self, id: ObjectId) -> bool {
        self.state().zone_of(id) == Some(ZoneId::Battlefield)
            && !self.state().phased_out().iter().any(|p| p.id == id)
    }

    /// CR 702.26g, 702.26h: each of `set` in order, each followed by what is
    /// attached to it in timestamp order; `host` is set for an attachment
    /// whose host phases out in the same event (decided 4). What is not on
    /// the battlefield is passed over.
    pub(crate) fn phase_out_all(&mut self, set: &[ObjectId]) {
        // (host, timestamp, attachment): the order each host's are taken in.
        let mut attached: Vec<(ObjectId, u64, ObjectId)> = self
            .state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|&id| {
                let o = self.state().object(id)?;
                Some((o.attached_to()?, o.timestamp(), id))
            })
            .collect();
        attached.sort_unstable();
        // The whole event first, so that `host` can be judged against it.
        let mut leaving = Vec::new();
        for &id in set {
            if self.on_battlefield(id) {
                with_attachments(id, &attached, &mut leaving);
            }
        }
        for &id in &leaving {
            let host = self
                .state()
                .object(id)
                .and_then(GameObject::attached_to)
                .filter(|h| leaving.contains(h));
            self.state_mut().phase_out(id, host);
            self.log(Event::PhasedOut { object: id });
        }
    }

    /// CR 502.1, 702.26c, 702.26g: the active player's direct ones, and the
    /// indirect ones whose host phases in now, in phase-out order. One whose
    /// host is no longer phased out (it left the game with its owner) has
    /// nothing to come back with and counts as a direct one, as in the old
    /// engine.
    pub(crate) fn phase_in_for(&mut self, active: PlayerId) {
        let out = self.state().phased_out();
        if out.is_empty() {
            return;
        }
        let is_out = |id| out.iter().any(|p| p.id == id);
        let coming: SmallVec<[ObjectId; 4]> = out
            .iter()
            .filter(|p| p.controller == active && !p.host.is_some_and(is_out))
            .map(|p| p.id)
            .collect();
        self.phase_in_chains(coming);
    }

    /// CR 702.26g: the phased-out `id` phases in, and with it what phased out
    /// indirectly with it.
    pub(crate) fn phase_in_with_attachments(&mut self, id: ObjectId) {
        self.phase_in_chains(SmallVec::from_slice(&[id]));
    }

    /// CR 702.26g: `coming` and what each of those takes with it, to the end
    /// of every chain, phase in one at a time in phase-out order.
    fn phase_in_chains(&mut self, mut coming: SmallVec<[ObjectId; 4]>) {
        let out = self.state().phased_out();
        let mut next = 0;
        while let Some(&host) = coming.get(next) {
            coming.extend(out.iter().filter(|p| p.host == Some(host)).map(|p| p.id));
            next += 1;
        }
        let ordered: SmallVec<[ObjectId; 4]> = out
            .iter()
            .map(|p| p.id)
            .filter(|id| coming.contains(id))
            .collect();
        for id in ordered {
            self.phase_in(id);
        }
    }

    /// CR 702.26c: `id` phases in. It did not enter the battlefield, so
    /// nothing triggers and it is not new to its controller (CR 702.26d).
    fn phase_in(&mut self, id: ObjectId) {
        self.state_mut().phase_in(id);
        self.log(Event::PhasedIn { object: id });
    }
}

/// `id`, then what is attached to it (`attached`, sorted by host and
/// timestamp), and so on; each once.
fn with_attachments(id: ObjectId, attached: &[(ObjectId, u64, ObjectId)], out: &mut Vec<ObjectId>) {
    if out.contains(&id) {
        return;
    }
    out.push(id);
    for &(_, _, a) in attached.iter().filter(|(host, ..)| *host == id) {
        with_attachments(a, attached, out);
    }
}

#[cfg(test)]
mod tests {
    use crate::card::effect::Qty;
    use crate::card::filter::Filter;
    use crate::card::{AbilityRef, AbilitySlot, type_bit};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::effect::EffectCtx;
    use crate::procs::{MoveRequest, zone_move::MoveOutcome};
    use crate::state::{Duration, GameObject, Place, Step, ZoneId};
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, cast, choose, def_e4e, e4e, main_phase_in, pass_until,
        pass_until_resolved, put, zone_names,
    };
    use mettle_types::CardType;

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);
    const BF: ZoneId = ZoneId::Battlefield;

    fn game(players: usize) -> Game {
        main_phase_in(e4e(), players, vec![MURDER; 20])
    }

    fn bear(g: &mut Game, owner: PlayerId) -> ObjectId {
        put(g, def_e4e("Test Bear"), owner, BF)
    }

    fn blessing_on(g: &mut Game, owner: PlayerId, host: ObjectId) -> ObjectId {
        let card = def_e4e("Test Blessing");
        g.runtime_mut().add_card(card, owner);
        let id = g.create_object(card, owner, BF, Place::Top);
        g.attach(id, host);
        g.ask_again();
        id
    }

    fn phase_out(g: &mut Game, set: &[ObjectId]) {
        g.phase_out_all(set);
        g.ask_again();
    }

    fn phased(g: &Game) -> Vec<(ObjectId, Option<ObjectId>)> {
        g.state()
            .phased_out()
            .iter()
            .map(|p| (p.id, p.host))
            .collect()
    }

    fn listed(g: &Game, id: ObjectId) -> bool {
        g.state().zone(BF).contains(&id)
    }

    fn attached_to(g: &Game, id: ObjectId) -> Option<ObjectId> {
        g.state().object(id).and_then(GameObject::attached_to)
    }

    fn pt(g: &Game, id: ObjectId) -> (Option<i32>, Option<i32>) {
        let c = g.chars(id).unwrap_or_else(|| panic!("no chars"));
        (c.power(), c.toughness())
    }

    fn damage(g: &Game, id: ObjectId) -> Option<u32> {
        g.state().object(id).map(GameObject::damage)
    }

    fn untap_step_of(g: &mut Game, turn: u32) {
        pass_until(g, |g| {
            g.state().turn().number() == turn && g.state().turn().step() == Step::Upkeep
        });
    }

    fn creature_count(g: &Game, source: ObjectId) -> i64 {
        let ability = AbilityRef {
            card: BOLT,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let creatures = Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        };
        g.quantity(&EffectCtx::new(source, P1, ability), &Qty::Count(creatures))
    }

    fn check(g: &Game) {
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 702.26g, CR 702.26h
    fn phasing_out_takes_attachments_after_their_host() {
        let mut g = game(2);
        let land = put(&mut g, MOUNTAIN, P1, BF);
        let host = bear(&mut g, P1);
        let aura = blessing_on(&mut g, P1, host);
        let before = g.events().len();
        phase_out(&mut g, &[land, host, aura]);
        assert_eq!(phased(&g), [(land, None), (host, None), (aura, Some(host))]);
        assert_eq!(
            g.events()[before..],
            [
                Event::PhasedOut { object: land },
                Event::PhasedOut { object: host },
                Event::PhasedOut { object: aura }
            ]
        );
        check(&g);
    }

    #[test] // CR 702.26h: named before its host, the Aura is still indirect
    fn an_aura_phasing_out_with_its_host_is_indirect_in_either_order() {
        let mut g = game(2);
        let host = bear(&mut g, P1);
        let aura = blessing_on(&mut g, P1, host);
        phase_out(&mut g, &[aura, host]);
        assert_eq!(phased(&g), [(aura, Some(host)), (host, None)]);
        check(&g);
        untap_step_of(&mut g, 3);
        assert!(listed(&g, host) && listed(&g, aura));
        assert_eq!(attached_to(&g, aura), Some(host));
        check(&g);
    }

    #[test] // CR 702.26b
    fn a_phased_out_permanent_is_treated_as_though_it_does_not_exist() {
        let mut g = game(2);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let land = put(&mut g, MOUNTAIN, P1, BF);
        let other = put(&mut g, MOUNTAIN, P1, BF);
        let anthem = put(&mut g, def_e4e("Test Anthem"), P1, BF);
        let mine = bear(&mut g, P1);
        let theirs = bear(&mut g, P2);
        let tap = "Tap Test Mountain for {R}";
        let taps = |g: &Game| g.option_labels().iter().filter(|l| *l == tap).count();
        assert_eq!(pt(&g, mine), (Some(3), Some(3)));
        assert_eq!((taps(&g), creature_count(&g, land)), (2, 2));

        phase_out(&mut g, &[anthem, other, theirs]);
        assert_eq!(pt(&g, mine), (Some(2), Some(2)));
        assert_eq!((taps(&g), creature_count(&g, land)), (1, 1));
        // Lethal damage, and state-based actions do not see it.
        g.state_mut().add_damage(theirs, 5);
        g.ask_again();
        assert_eq!(g.state().zone_of(theirs), Some(BF));
        assert_eq!(phased(&g).len(), 3);
        check(&g);
        choose(&mut g, "Cast Test Bolt");
        let labels = g.option_labels();
        assert!(
            labels.contains(&"Target Test Bear (P1)".to_owned()),
            "{labels:?}"
        );
        assert!(
            !labels.contains(&"Target Test Bear (P2)".to_owned()),
            "{labels:?}"
        );
    }

    #[test] // CR 506.4
    fn phasing_out_removes_it_from_combat() {
        let mut g = game(2);
        let attacker = bear(&mut g, P1);
        g.state_mut().set_control_since(attacker, 0);
        pass_until(&mut g, |g| {
            g.pending()
                .is_some_and(|d| d.kind.tag() == "DeclareAttacker")
        });
        choose(&mut g, "Test Bear attacks P2");
        assert!(
            g.state()
                .combat()
                .is_some_and(|c| c.attacker(attacker).is_some())
        );
        phase_out(&mut g, &[attacker]);
        assert!(
            g.state()
                .combat()
                .is_some_and(|c| c.attacker(attacker).is_none())
        );
        check(&g);
    }

    #[test] // CR 502.1, CR 702.26d
    fn the_active_player_phases_in_before_untapping() {
        let mut g = game(2);
        let creature = bear(&mut g, P1);
        let land = put(&mut g, MOUNTAIN, P1, BF);
        for id in [creature, land] {
            g.state_mut().set_tapped(id, true);
        }
        let since = g.state().object(creature).map(GameObject::control_since);
        phase_out(&mut g, &[creature]);
        // P2's untap step leaves it phased out.
        untap_step_of(&mut g, 2);
        assert_eq!(phased(&g), [(creature, None)]);
        let before = g.events().len();
        untap_step_of(&mut g, 3);
        let events = &g.events()[before..];
        let start = events
            .iter()
            .position(|e| *e == Event::StepBegan { step: Step::Untap })
            .unwrap_or_else(|| panic!("no untap step"));
        assert_eq!(
            events[start..start + 4],
            [
                Event::StepBegan { step: Step::Untap },
                Event::PhasedIn { object: creature },
                Event::Untapped { object: land },
                Event::Untapped { object: creature }
            ]
        );
        assert!(!events.iter().any(|e| matches!(
            e,
            Event::ZoneChange { old, .. } if *old == creature
        ) || matches!(e, Event::Triggered { .. })));
        assert_eq!(
            g.state().object(creature).map(GameObject::control_since),
            since
        );
        assert!(phased(&g).is_empty());
        check(&g);
    }

    #[test] // CR 702.26g: an indirect one waits for its host
    fn an_opponents_aura_phases_in_with_its_host() {
        let mut g = game(2);
        let host = bear(&mut g, P1);
        let aura = blessing_on(&mut g, P2, host);
        // P1's permanents, and so what is attached to them.
        phase_out(&mut g, &[host]);
        assert_eq!(phased(&g), [(host, None), (aura, Some(host))]);
        untap_step_of(&mut g, 2);
        assert_eq!(phased(&g), [(host, None), (aura, Some(host))]);
        check(&g);
        untap_step_of(&mut g, 3);
        assert!(listed(&g, host) && listed(&g, aura));
        assert_eq!(attached_to(&g, aura), Some(host));
        check(&g);
    }

    #[test] // CR 702.26i
    fn a_directly_phased_out_aura_comes_back_attached() {
        let mut g = game(2);
        let host = bear(&mut g, P1);
        let aura = blessing_on(&mut g, P2, host);
        phase_out(&mut g, &[aura]);
        assert_eq!(phased(&g), [(aura, None)]);
        assert_eq!(pt(&g, host), (Some(2), Some(2)));
        untap_step_of(&mut g, 2);
        assert!(listed(&g, aura));
        assert_eq!(attached_to(&g, aura), Some(host));
        assert_eq!(pt(&g, host), (Some(3), Some(3)));
        check(&g);
    }

    #[test] // CR 702.26b: its host left the game while both were phased out
    fn an_attachment_whose_host_is_gone_phases_in_on_its_own() {
        let mut g = game(3);
        let host = bear(&mut g, P2);
        let aura = blessing_on(&mut g, P1, host);
        phase_out(&mut g, &[host]);
        assert!(g.concede(P2));
        assert_eq!(phased(&g), [(aura, Some(host))]);
        // Not on another player's untap step (turn 2 is P3's).
        untap_step_of(&mut g, 2);
        assert_eq!(phased(&g), [(aura, Some(host))]);
        let before = g.events().len();
        untap_step_of(&mut g, 3);
        assert!(g.events()[before..].contains(&Event::PhasedIn { object: aura }));
        assert!(phased(&g).is_empty());
        assert_eq!(g.state().zone_of(aura), None);
        check(&g);
    }

    #[test] // CR 514.2 (KD-19)
    fn cleanup_removes_damage_from_phased_out_permanents() {
        let mut g = game(2);
        let creature = bear(&mut g, P1);
        g.state_mut().add_damage(creature, 1);
        phase_out(&mut g, &[creature]);
        assert_eq!(damage(&g, creature), Some(1));
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(phased(&g).len(), 1);
        assert_eq!(damage(&g, creature), Some(0));
    }

    #[test] // CR 702.26b
    fn a_phased_out_permanent_cannot_be_moved() {
        let mut g = game(2);
        let creature = bear(&mut g, P1);
        phase_out(&mut g, &[creature]);
        let (hash, events) = (g.state_hash(), g.events().len());
        let outcome = g.move_object(MoveRequest::new(creature, ZoneId::Graveyard(P1)));
        assert_eq!(outcome, MoveOutcome::Gone);
        assert_eq!((g.state_hash(), g.events().len()), (hash, events));
    }

    #[test] // CR 702.26k, CR 800.4a
    fn a_leaving_player_takes_phased_out_permanents_with_them() {
        let mut g = game(3);
        let theirs = bear(&mut g, P2);
        // P1's card under P2's control with no effect that would end.
        let card = put(&mut g, def_e4e("Test Bear"), P1, ZoneId::Hand(P1));
        let held = g
            .move_object(MoveRequest::new(card, BF).controller(P2))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        // Taken by an effect: control goes back to P1 and it stays out (Q55).
        let stolen = bear(&mut g, P1);
        g.gain_control(stolen, P2, Duration::Permanent);
        phase_out(&mut g, &[theirs, held, stolen]);
        let before = g.events().len();
        assert!(g.concede(P2));
        let events = &g.events()[before..];
        assert_eq!(phased(&g), [(stolen, None)]);
        assert_eq!(g.state().zone_of(theirs), None);
        assert!(events.contains(&Event::PhasedIn { object: held }));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::ZoneChange { old, to: ZoneId::Exile, .. } if *old == held
        )));
        assert!(!events.iter().any(|e| matches!(e, Event::Triggered { .. })));
        check(&g);
    }

    #[test] // CR 702.26g, CR 800.4a, CR 704.5m
    fn a_leavers_permanent_phases_in_with_what_went_with_it() {
        let mut g = game(3);
        // P1's card under P2's control with no effect that would end.
        let card = put(&mut g, def_e4e("Test Bear"), P1, ZoneId::Hand(P1));
        let held = g
            .move_object(MoveRequest::new(card, BF).controller(P2))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        let on_held = blessing_on(&mut g, P3, held);
        phase_out(&mut g, &[held]);
        assert_eq!(phased(&g), [(held, None), (on_held, Some(held))]);
        let before = g.events().len();
        assert!(g.concede(P2));
        let events = &g.events()[before..];
        let at = |wanted: Event| {
            events
                .iter()
                .position(|e| *e == wanted)
                .unwrap_or_else(|| panic!("no {wanted:?} in {events:?}"))
        };
        let exiled = events
            .iter()
            .position(
                |e| matches!(e, Event::ZoneChange { old, to: ZoneId::Exile, .. } if *old == held),
            )
            .unwrap_or_else(|| panic!("not exiled"));
        assert!(at(Event::PhasedIn { object: held }) < at(Event::PhasedIn { object: on_held }));
        assert!(at(Event::PhasedIn { object: on_held }) < exiled);
        assert!(phased(&g).is_empty());
        // CR 704.5m: an Aura attached to nothing goes to its owner's graveyard.
        assert!(zone_names(&g, ZoneId::Graveyard(P3)).contains(&"Test Blessing".to_owned()));
        assert_eq!(g.state().zone_of(on_held), None);
        check(&g);
    }

    #[test] // CR 608.2b
    fn a_bolt_on_a_phased_out_target_does_not_resolve() {
        let mut g = game(2);
        let creature = bear(&mut g, P2);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, BF);
        cast(&mut g, "Test Bolt", &["Target Test Bear (P2)"]);
        phase_out(&mut g, &[creature]);
        pass_until_resolved(&mut g);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::DidNotResolve { card, .. } if *card == BOLT))
        );
        assert_eq!(damage(&g, creature), Some(0));
    }
}
