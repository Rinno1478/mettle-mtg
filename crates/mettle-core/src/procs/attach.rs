//! Auras and Equipment (CR 303.4, CR 301.5, CR 701.3; plan E4d, decided 10):
//! attaching one to an object, and the state-based actions that put an Aura
//! into its owner's graveyard (CR 704.5m) or unattach what is attached
//! wrongly (CR 704.5n, CR 704.5p), and the hosts an Aura put onto the
//! battlefield without being cast may choose (CR 303.4f). An Aura spell's
//! target and its entering attached are in `cast.rs`, `resolve.rs` and
//! `zone_move.rs`; an effect's choice of a host is in `effect/pick.rs`.

use mettle_types::CardType;

use crate::card::filter::TargetKind;
use crate::chars::Chars;
use crate::events::Event;
use crate::game::Game;
use crate::ids::ObjectId;
use crate::procs::creatures::Quality;
use crate::state::{GameObject, ZoneId};

impl Game {
    /// CR 701.3a, CR 301.5c: attaches `id` to `host`; nothing happens unless
    /// both are on the battlefield and an Equipment may be attached to the
    /// host (a creature, and itself none). The one attached to what it is
    /// attached to already stays so, with no new timestamp or event (CR
    /// 701.3b); attached to another, it gets a new timestamp (CR 701.3c).
    pub(crate) fn attach(&mut self, id: ObjectId, host: ObjectId) {
        let on_battlefield = |g: &Game, id| g.state().zone_of(id) == Some(ZoneId::Battlefield);
        if !on_battlefield(self, id) || !on_battlefield(self, host) {
            return;
        }
        let equipment = self.pool().equipment_type();
        let may = match (self.chars(id), self.chars(host)) {
            (Some(c), Some(h)) => {
                !c.has_subtype(equipment)
                    || (h.has_type(CardType::Creature) && !c.has_type(CardType::Creature))
            }
            _ => false,
        };
        if !may || self.state().object(id).and_then(GameObject::attached_to) == Some(host) {
            return;
        }
        // A non-Equipment (an Aura) attaches here whatever the host is; its
        // legality is left to the state-based actions (CR 704.5m).
        self.state_mut().set_attached(id, Some(host));
        self.log(Event::Attached {
            object: id,
            to: host,
        });
    }

    /// CR 704.5m, CR 704.5n, CR 704.5p: the Auras that go to their owners'
    /// graveyards and the objects that become unattached, each in
    /// battlefield order (the old engine's `attachment_sbas`, N13).
    pub(crate) fn attachment_sbas(&self) -> (Vec<ObjectId>, Vec<ObjectId>) {
        let mut auras = Vec::new();
        let mut unattach = Vec::new();
        let (aura, equipment) = (self.pool().aura_type(), self.pool().equipment_type());
        let has_auras = self.pool().has_auras();
        for &id in self.state().zone(ZoneId::Battlefield) {
            let attached = self.state().object(id).and_then(GameObject::attached_to);
            // Nothing is attached, and no Aura is there to want a host: it
            // is not read.
            if attached.is_none() && !has_auras {
                continue;
            }
            let Some(c) = self.chars(id) else {
                continue;
            };
            if c.has_subtype(aura) {
                if !self.aura_is_legal(id, &c, attached) {
                    auras.push(id);
                }
            } else if attached.is_some_and(|host| {
                !(c.has_subtype(equipment) && self.equipment_is_legal(&c, id, host))
            }) {
                // CR 704.5p: what is attached and is no Aura or Equipment
                // (or an Equipment attached wrongly, CR 704.5n).
                unattach.push(id);
            }
        }
        (auras, unattach)
    }

    /// CR 303.4f: the permanents the Aura `id` could enchant as it is put
    /// onto the battlefield other than by resolving, in battlefield order,
    /// judged as the state-based actions judge an Aura's host (CR 704.5m);
    /// `None` unless it enchants something and is in a zone other than the
    /// battlefield and the stack (the old engine's `aura_hosts`). A
    /// phased-out permanent is not there (CR 702.26b). The old engine also
    /// looks in graveyards, for an enchant ability whose filter names that
    /// zone, which lowering refuses (plan E4).
    pub(crate) fn aura_hosts(&self, id: ObjectId) -> Option<Vec<ObjectId>> {
        if !self.pool().has_auras()
            || matches!(
                self.state().zone_of(id)?,
                ZoneId::Battlefield | ZoneId::Stack
            )
        {
            return None;
        }
        let c = self.chars(id)?;
        c.enchant()?;
        Some(
            self.state()
                .zone(ZoneId::Battlefield)
                .iter()
                .copied()
                .filter(|&h| self.on_battlefield(h) && self.aura_is_legal(id, &c, Some(h)))
                .collect(),
        )
    }

    /// CR 704.5m, CR 303.4d: whether the Aura `id`, with characteristics
    /// `c`, is attached to a legal object.
    fn aura_is_legal(&self, id: ObjectId, c: &Chars<'_>, host: Option<ObjectId>) -> bool {
        let Some(host) = host else {
            return false;
        };
        let Some(controller) = self.state().object(id).map(GameObject::controller) else {
            return false;
        };
        // CR 303.4d: an Aura that is also a creature can't enchant, and an
        // Aura can't enchant itself.
        if c.has_type(CardType::Creature)
            || host == id
            || self.state().zone_of(host) != Some(ZoneId::Battlefield)
        {
            return false;
        }
        // CR 702.16c: not an object with protection from the Aura.
        if self.protected_from(host, Quality::Object(id), controller) {
            return false;
        }
        // CR 303.4a, CR 702.5a: what the Aura can enchant.
        match c.enchant() {
            Some(TargetKind::Object(f)) => self.matches(f, host, controller, None),
            Some(TargetKind::Any) => true,
            _ => false,
        }
    }

    /// CR 704.5n, CR 301.5c: whether the Equipment `id`, with characteristics
    /// `c`, is attached to a creature on the battlefield that is not
    /// protected from it, and is no creature itself.
    fn equipment_is_legal(&self, c: &Chars<'_>, id: ObjectId, host: ObjectId) -> bool {
        let Some(controller) = self.state().object(id).map(GameObject::controller) else {
            return false;
        };
        !c.has_type(CardType::Creature)
            && self.state().zone_of(host) == Some(ZoneId::Battlefield)
            && self
                .chars(host)
                .is_some_and(|h| h.has_type(CardType::Creature))
            && !self.protected_from(host, Quality::Object(id), controller)
    }
}

#[cfg(test)]
mod tests {
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{GameObject, Place, Step, ZoneId};
    use crate::testing::{
        FOREST, MOUNTAIN, MURDER, PLAINS, cast, choose, def_e4d, e4d, main_phase_in, pass_until,
        pass_until_resolved, put,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const BF: ZoneId = ZoneId::Battlefield;

    fn game() -> Game {
        main_phase_in(e4d(), 2, vec![MURDER; 20])
    }

    fn bear(g: &mut Game, owner: PlayerId) -> ObjectId {
        put(g, def_e4d("Test Bear"), owner, BF)
    }

    fn pt(g: &Game, id: ObjectId) -> (Option<i32>, Option<i32>) {
        let c = g.chars(id).unwrap_or_else(|| panic!("no chars"));
        (c.power(), c.toughness())
    }

    fn attached_to(g: &Game, id: ObjectId) -> Option<ObjectId> {
        g.state().object(id).and_then(GameObject::attached_to)
    }

    fn timestamp(g: &Game, id: ObjectId) -> u64 {
        g.state()
            .object(id)
            .map(GameObject::timestamp)
            .unwrap_or_else(|| panic!("no object"))
    }

    /// The first object on the battlefield that is `name`.
    fn on_battlefield(g: &Game, name: &str) -> ObjectId {
        let card = def_e4d(name);
        g.state()
            .zone(BF)
            .iter()
            .copied()
            .find(|&id| g.state().object(id).is_some_and(|o| o.card() == card))
            .unwrap_or_else(|| panic!("no {name} on the battlefield"))
    }

    fn attached_events(g: &Game) -> Vec<(ObjectId, ObjectId)> {
        g.events()
            .iter()
            .filter_map(|e| match e {
                Event::Attached { object, to } => Some((*object, *to)),
                _ => None,
            })
            .collect()
    }

    /// A Blessing of `owner`'s on the battlefield, attached to `host` before
    /// the state-based actions look at it (CR 704.5m).
    fn blessing_on(g: &mut Game, owner: PlayerId, host: ObjectId) -> ObjectId {
        let card = def_e4d("Test Blessing");
        g.runtime_mut().add_card(card, owner);
        let id = g.create_object(card, owner, BF, Place::Top);
        g.attach(id, host);
        g.ask_again();
        id
    }

    /// P1 has a Blessing in hand and a Plains to cast it with.
    fn with_blessing(g: &mut Game) {
        put(g, def_e4d("Test Blessing"), P1, ZoneId::Hand(P1));
        put(g, PLAINS, P1, BF);
    }

    #[test] // CR 303.4a, CR 303.4f, CR 701.3a, CR 613.4c
    fn blessing_enchants_any_creature() {
        let mut g = game();
        let theirs = bear(&mut g, P2);
        bear(&mut g, P1);
        with_blessing(&mut g);
        choose(&mut g, "Cast Test Blessing");
        // Every creature, the opponent's too, in battlefield order.
        assert_eq!(
            g.option_labels(),
            ["Target Test Bear (P2)", "Target Test Bear (P1)"]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Target Test Bear (P2)");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        let blessing = on_battlefield(&g, "Test Blessing");
        assert_eq!(attached_to(&g, blessing), Some(theirs));
        assert_eq!(pt(&g, theirs), (Some(3), Some(3)));
        // CR 303.4f: it enters, and then it is attached.
        let entered = g
            .events()
            .iter()
            .position(|e| matches!(e, Event::ZoneChange { to: BF, new, .. } if *new == blessing));
        let attached = g
            .events()
            .iter()
            .position(|e| matches!(e, Event::Attached { .. }));
        assert!(
            entered.is_some() && entered < attached,
            "{entered:?} {attached:?}"
        );
        assert_eq!(attached_events(&g), [(blessing, theirs)]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 303.4a: an Aura spell needs something to enchant
    fn blessing_needs_a_creature() {
        let mut g = game();
        with_blessing(&mut g);
        assert!(
            !g.option_labels()
                .iter()
                .any(|l| l.starts_with("Cast Test Blessing")),
            "{:?}",
            g.option_labels()
        );
        bear(&mut g, P2);
        assert!(g.option_labels().iter().any(|l| l == "Cast Test Blessing"));
    }

    #[test] // CR 608.3b: Review Focus, the Aura's target leaves in response
    fn blessing_whose_target_left_does_not_resolve() {
        let mut g = game();
        let target = bear(&mut g, P2);
        with_blessing(&mut g);
        cast(&mut g, "Test Blessing", &["Target Test Bear (P2)"]);
        let gone = g.move_object(MoveRequest::new(target, ZoneId::Graveyard(P2)));
        assert!(gone.moved().is_some());
        pass_until_resolved(&mut g);
        let did_not_resolve = g.events().iter().any(
            |e| matches!(e, Event::DidNotResolve { card, .. } if *card == def_e4d("Test Blessing")),
        );
        assert!(did_not_resolve);
        assert!(!g.events().iter().any(
            |e| matches!(e, Event::Resolved { card, .. } if *card == def_e4d("Test Blessing"))
        ));
        assert_eq!(
            crate::testing::zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Blessing"]
        );
        assert!(attached_events(&g).is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5m, CR 704.5n: Review Focus, the host dies
    fn a_dead_host_drops_its_aura_and_equipment() {
        let mut g = game();
        let host = bear(&mut g, P1);
        let blessing = blessing_on(&mut g, P1, host);
        let sword = put(&mut g, def_e4d("Test Sword"), P1, BF);
        g.attach(sword, host);
        assert_eq!(pt(&g, host), (Some(5), Some(3)));
        assert_eq!(attached_to(&g, blessing), Some(host));
        // Lethal damage (CR 704.5g): the Bear dies in one check, and the
        // next finds the Aura and the Equipment with nothing to be on.
        g.state_mut().add_damage(host, 3);
        g.ask_again();
        assert_eq!(g.state().zone_of(host), None);
        assert_eq!(
            crate::testing::zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Bear", "Test Blessing"]
        );
        assert_eq!(g.state().zone_of(sword), Some(BF));
        assert_eq!(attached_to(&g, sword), None);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5m: an Aura attached to nothing is put into the graveyard
    fn an_aura_attached_to_nothing_goes_to_the_graveyard() {
        let mut g = game();
        put(&mut g, def_e4d("Test Blessing"), P1, BF);
        assert_eq!(
            crate::testing::zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Blessing"]
        );
        // CR 704.5p: nothing but an Aura or Equipment is ever attached.
        let host = bear(&mut g, P1);
        let other = bear(&mut g, P1);
        g.state_mut().set_attached(other, Some(host));
        g.ask_again();
        assert_eq!(attached_to(&g, other), None);
        assert_eq!(g.state().zone_of(other), Some(BF));
    }

    #[test] // CR 303.4d: an Aura can't enchant itself
    fn an_aura_attached_to_itself_goes_to_the_graveyard() {
        let mut g = game();
        let card = def_e4d("Test Blessing");
        g.runtime_mut().add_card(card, P1);
        let id = g.create_object(card, P1, BF, Place::Top);
        g.attach(id, id);
        g.ask_again();
        assert_eq!(
            crate::testing::zone_names(&g, ZoneId::Graveyard(P1)),
            ["Test Blessing"]
        );
    }

    #[test] // CR 702.6a, CR 701.3c: equip at sorcery speed, and again
    fn equip_moves_the_sword_at_sorcery_speed() {
        let mut g = game();
        let (first, second) = (bear(&mut g, P1), bear(&mut g, P1));
        let sword = put(&mut g, def_e4d("Test Sword"), P1, BF);
        for _ in 0..3 {
            put(&mut g, FOREST, P1, BF);
        }
        let equip = "Activate Test Sword ability 3";
        let offered = |g: &Game| g.option_labels().iter().any(|l| l == equip);
        assert!(offered(&g));
        choose(&mut g, equip);
        assert_eq!(g.option_labels(), ["Target Test Bear (P1)"; 2]);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        // While the ability is on the stack (CR 602.5d): not again.
        assert!(g.pending().is_some_and(|d| d.kind.tag() == "PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert!(!offered(&g), "{:?}", g.option_labels());
        pass_until_resolved(&mut g);
        assert_eq!(attached_to(&g, sword), Some(first));
        assert_eq!(pt(&g, first), (Some(4), Some(2)));
        let stamp = timestamp(&g, sword);
        // To the other Bear: the first is 2/2 again, the Sword's timestamp is new.
        choose(&mut g, equip);
        g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(attached_to(&g, sword), Some(second));
        assert_eq!(pt(&g, first), (Some(2), Some(2)));
        assert_eq!(pt(&g, second), (Some(4), Some(2)));
        assert!(timestamp(&g, sword) > stamp);
        assert_eq!(attached_events(&g), [(sword, first), (sword, second)]);
        // Not in the opponent's turn, nor in a step that is no main phase.
        pass_until(&mut g, |g| g.state().turn().step() == Step::BeginCombat);
        assert!(!offered(&g));
        pass_until(&mut g, |g| {
            g.state().turn().number() == 2
                && g.state().turn().step() == Step::PrecombatMain
                && g.pending().is_some_and(|d| d.player == P1)
        });
        assert!(!offered(&g), "{:?}", g.option_labels());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 702.6a, CR 117.1a: nor with something on the stack
    fn equip_is_not_offered_with_a_spell_on_the_stack() {
        let mut g = game();
        bear(&mut g, P1);
        put(&mut g, def_e4d("Test Sword"), P1, BF);
        put(&mut g, def_e4d("Test Growth"), P1, ZoneId::Hand(P1));
        put(&mut g, FOREST, P1, BF);
        put(&mut g, FOREST, P1, BF);
        assert!(
            g.option_labels()
                .iter()
                .any(|l| l == "Activate Test Sword ability 3")
        );
        cast(&mut g, "Test Growth", &["Target Test Bear (P1)"]);
        assert!(!g.state().stack().is_empty());
        assert!(
            !g.option_labels()
                .iter()
                .any(|l| l.starts_with("Activate Test Sword")),
            "{:?}",
            g.option_labels()
        );
    }

    #[test] // CR 701.3b: attached to it already, nothing happens
    fn equipping_the_same_creature_again_does_nothing() {
        let mut g = game();
        let host = bear(&mut g, P1);
        let sword = put(&mut g, def_e4d("Test Sword"), P1, BF);
        for _ in 0..2 {
            put(&mut g, FOREST, P1, BF);
        }
        g.attach(sword, host);
        let (stamp, logged) = (timestamp(&g, sword), attached_events(&g));
        choose(&mut g, "Activate Test Sword ability 3");
        // The Bear it is equipped to is a candidate too.
        assert_eq!(g.option_labels(), ["Target Test Bear (P1)"]);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(attached_to(&g, sword), Some(host));
        assert_eq!(timestamp(&g, sword), stamp);
        assert_eq!(attached_events(&g), logged);
        assert_eq!(logged.len(), 1);
    }

    #[test] // CR 301.5c, CR 701.3a: Equipment attaches only to a creature
    fn a_sword_does_not_attach_to_a_non_creature() {
        let mut g = game();
        let land = put(&mut g, MOUNTAIN, P1, BF);
        let sword = put(&mut g, def_e4d("Test Sword"), P1, BF);
        g.attach(sword, land);
        assert_eq!(attached_to(&g, sword), None);
        assert!(attached_events(&g).is_empty());
        // Nor to a host that is gone.
        let host = bear(&mut g, P1);
        g.move_object(MoveRequest::new(host, ZoneId::Graveyard(P1)));
        g.attach(sword, host);
        assert_eq!(attached_to(&g, sword), None);
    }

    #[test] // CR 303.4f: an Aura enters attached, so one with no host is refused
    fn an_aura_is_not_put_onto_the_battlefield_without_a_host() {
        let mut g = game();
        let host = bear(&mut g, P1);
        let card = put(&mut g, def_e4d("Test Blessing"), P1, ZoneId::Hand(P1));
        assert!(g.move_object(MoveRequest::new(card, BF)).moved().is_none());
        assert_eq!(g.state().zone_of(card), Some(ZoneId::Hand(P1)));
        let entered = g.move_object(MoveRequest::new(card, BF).host(host));
        let aura = entered
            .moved()
            .unwrap_or_else(|| panic!("the Aura did not enter"));
        assert_eq!(attached_to(&g, aura), Some(host));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 303.4e: the Aura keeps its controller when the host is stolen
    fn an_aura_keeps_its_controller_when_the_host_is_stolen() {
        let mut g = game();
        let stolen = bear(&mut g, P2);
        let blessing = blessing_on(&mut g, P1, stolen);
        put(&mut g, def_e4d("Test Usurper"), P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, BF);
        for _ in 0..4 {
            put(&mut g, FOREST, P1, BF);
        }
        cast(&mut g, "Test Usurper", &[]);
        pass_until_resolved(&mut g);
        choose(&mut g, "Target Test Bear (P2)");
        pass_until_resolved(&mut g);
        let controller = |id| g.state().object(id).map(GameObject::controller);
        assert_eq!(controller(stolen), Some(P1));
        assert_eq!(controller(blessing), Some(P1));
        assert_eq!(attached_to(&g, blessing), Some(stolen));
        assert_eq!(g.state().zone_of(blessing), Some(BF));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5n, CR 301.5c: the Equipment falls off what stops being a creature
    fn equipment_falls_off_what_stops_being_a_creature() {
        let mut g = game();
        let anthem = put(&mut g, def_e4d("Test Anthem"), P1, BF);
        let opal = put(&mut g, def_e4d("Test Opal"), P1, BF);
        let sword = put(&mut g, def_e4d("Test Sword"), P1, BF);
        // The Opal makes the Anthem a creature (CR 613.1d).
        g.attach(sword, anthem);
        assert_eq!(attached_to(&g, sword), Some(anthem));
        g.ask_again();
        assert_eq!(attached_to(&g, sword), Some(anthem));
        let gone = g.move_object(MoveRequest::new(opal, ZoneId::Graveyard(P1)));
        assert!(gone.moved().is_some());
        g.ask_again();
        assert_eq!(g.state().zone_of(sword), Some(BF));
        assert_eq!(attached_to(&g, sword), None);
        assert_eq!(g.state().zone_of(anthem), Some(BF));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
