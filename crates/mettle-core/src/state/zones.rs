//! Zones (CR 400): ordered lists of objects, with a reverse index.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ids::{ObjectId, PlayerId};
use crate::rng::GameRng;

/// A zone (CR 400.1). Libraries, hands and graveyards belong to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ZoneId {
    Library(PlayerId),
    Hand(PlayerId),
    Graveyard(PlayerId),
    Battlefield,
    Stack,
    Exile,
    Command,
}

impl ZoneId {
    /// Public zones (CR 400.2): everything except libraries and hands.
    pub fn is_public(self) -> bool {
        !matches!(self, ZoneId::Library(_) | ZoneId::Hand(_))
    }
}

/// Where in a zone's order an object goes. The top is the last element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Top,
    Bottom,
}

/// A permanent that phased out (CR 702.26b): it stays in the battlefield
/// zone, but is not in the battlefield's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PhasedOut {
    pub(crate) id: ObjectId,
    /// Its controller as it phased out (CR 702.26c).
    pub(crate) controller: PlayerId,
    /// What it was attached to, if it phased out with that object: it phases
    /// in with it (CR 702.26g, 702.26h).
    pub(crate) host: Option<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Zones {
    libraries: Vec<Vec<ObjectId>>,
    hands: Vec<Vec<ObjectId>>,
    graveyards: Vec<Vec<ObjectId>>,
    battlefield: Vec<ObjectId>,
    stack: Vec<ObjectId>,
    exile: Vec<ObjectId>,
    command: Vec<ObjectId>,
    /// The phased-out permanents, in the order they phased out.
    phased_out: Vec<PhasedOut>,
    location: BTreeMap<ObjectId, ZoneId>,
}

impl Zones {
    pub(crate) fn new(seats: usize) -> Zones {
        Zones {
            libraries: vec![Vec::new(); seats],
            hands: vec![Vec::new(); seats],
            graveyards: vec![Vec::new(); seats],
            battlefield: Vec::new(),
            stack: Vec::new(),
            exile: Vec::new(),
            command: Vec::new(),
            phased_out: Vec::new(),
            location: BTreeMap::new(),
        }
    }

    fn vec_mut(&mut self, z: ZoneId) -> &mut Vec<ObjectId> {
        match z {
            ZoneId::Library(p) => &mut self.libraries[usize::from(p.0)],
            ZoneId::Hand(p) => &mut self.hands[usize::from(p.0)],
            ZoneId::Graveyard(p) => &mut self.graveyards[usize::from(p.0)],
            ZoneId::Battlefield => &mut self.battlefield,
            ZoneId::Stack => &mut self.stack,
            ZoneId::Exile => &mut self.exile,
            ZoneId::Command => &mut self.command,
        }
    }

    /// Puts an object into a zone. An object is in at most one zone: inserting
    /// one that is already somewhere moves it.
    pub(crate) fn insert(&mut self, id: ObjectId, zone: ZoneId, place: Place) {
        self.remove(id);
        let v = self.vec_mut(zone);
        match place {
            Place::Top => v.push(id),
            Place::Bottom => v.insert(0, id),
        }
        self.location.insert(id, zone);
    }

    /// Puts an object on top or bottom of the zone it is in, as when a card
    /// goes to the top or bottom of the library it is in (H9). Returns the
    /// zone, or `None` if the object is in none.
    pub(crate) fn reorder(&mut self, id: ObjectId, place: Place) -> Option<ZoneId> {
        let zone = self.zone_of(id)?;
        self.insert(id, zone, place);
        Some(zone)
    }

    pub(crate) fn remove(&mut self, id: ObjectId) -> Option<ZoneId> {
        let zone = self.location.remove(&id)?;
        self.vec_mut(zone).retain(|x| *x != id);
        if zone == ZoneId::Battlefield {
            self.phased_out.retain(|p| p.id != id);
        }
        Some(zone)
    }

    pub(crate) fn list(&self, zone: ZoneId) -> &[ObjectId] {
        let v = match zone {
            ZoneId::Library(p) => self.libraries.get(usize::from(p.0)),
            ZoneId::Hand(p) => self.hands.get(usize::from(p.0)),
            ZoneId::Graveyard(p) => self.graveyards.get(usize::from(p.0)),
            ZoneId::Battlefield => Some(&self.battlefield),
            ZoneId::Stack => Some(&self.stack),
            ZoneId::Exile => Some(&self.exile),
            ZoneId::Command => Some(&self.command),
        };
        v.map_or(&[], Vec::as_slice)
    }

    /// The phased-out permanents, in the order they phased out.
    pub(crate) fn phased_out(&self) -> &[PhasedOut] {
        &self.phased_out
    }

    /// CR 702.26b: takes `entry`'s object, which is in the battlefield's
    /// list, out of the list; its zone stays the battlefield.
    pub(crate) fn phase_out(&mut self, entry: PhasedOut) {
        self.battlefield.retain(|x| *x != entry.id);
        self.phased_out.push(entry);
    }

    /// CR 702.26c: the phased-out object `id` goes back to the end of the
    /// battlefield's list; nothing for one that is not phased out.
    pub(crate) fn phase_in(&mut self, id: ObjectId) {
        if let Some(i) = self.phased_out.iter().position(|p| p.id == id) {
            self.phased_out.remove(i);
            self.battlefield.push(id);
        }
    }

    /// Records an object as phased out whatever the list holds (the
    /// invariants' tests only).
    #[cfg(test)]
    pub(crate) fn add_phased_out(&mut self, entry: PhasedOut) {
        self.phased_out.push(entry);
    }

    /// Forgets that `id` phased out, listing it nowhere (the invariants'
    /// tests only).
    #[cfg(test)]
    pub(crate) fn drop_phased_out(&mut self, id: ObjectId) {
        self.phased_out.retain(|p| p.id != id);
    }

    pub(crate) fn zone_of(&self, id: ObjectId) -> Option<ZoneId> {
        self.location.get(&id).copied()
    }

    /// Shuffles a library into a random order (CR 701.24a).
    pub(crate) fn shuffle_library(&mut self, p: PlayerId, rng: &mut GameRng) {
        rng.shuffle(&mut self.libraries[usize::from(p.0)]);
    }

    /// CR 701.24b: shuffles `p`'s library except the objects of `top` in
    /// it, which stay in the library and then go on top in this order, the
    /// last one on top. Returns the objects shuffled.
    pub(crate) fn shuffle_library_under(
        &mut self,
        p: PlayerId,
        top: &[ObjectId],
        rng: &mut GameRng,
    ) -> Vec<ObjectId> {
        let library = &mut self.libraries[usize::from(p.0)];
        let kept: Vec<ObjectId> = top
            .iter()
            .copied()
            .filter(|id| library.contains(id))
            .collect();
        library.retain(|id| !kept.contains(id));
        rng.shuffle(library);
        let shuffled = library.clone();
        library.extend(kept);
        shuffled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: PlayerId = PlayerId(0);

    fn id(i: u32) -> ObjectId {
        ObjectId {
            index: i,
            generation: 0,
        }
    }

    #[test]
    fn zone_of_follows_insert_and_remove() {
        let mut z = Zones::new(2);
        let (a, b, c) = (id(0), id(1), id(2));
        z.insert(a, ZoneId::Hand(P1), Place::Top);
        z.insert(b, ZoneId::Hand(P1), Place::Top);
        z.insert(c, ZoneId::Hand(P1), Place::Bottom);
        assert_eq!(z.list(ZoneId::Hand(P1)), &[c, a, b]);
        assert_eq!(z.remove(a), Some(ZoneId::Hand(P1)));
        assert_eq!(z.zone_of(a), None);
        assert_eq!(z.zone_of(b), Some(ZoneId::Hand(P1)));
        assert_eq!(z.list(ZoneId::Hand(P1)), &[c, b]);
    }

    #[test] // H9
    fn reorder_moves_an_object_within_its_zone() {
        let mut z = Zones::new(2);
        let (a, b, c) = (id(0), id(1), id(2));
        for x in [a, b, c] {
            z.insert(x, ZoneId::Library(P1), Place::Top);
        }
        assert_eq!(z.reorder(a, Place::Top), Some(ZoneId::Library(P1)));
        assert_eq!(z.list(ZoneId::Library(P1)), &[b, c, a]);
        assert_eq!(z.reorder(c, Place::Bottom), Some(ZoneId::Library(P1)));
        assert_eq!(z.list(ZoneId::Library(P1)), &[c, b, a]);
        assert_eq!(z.zone_of(c), Some(ZoneId::Library(P1)));
        assert_eq!(z.reorder(id(9), Place::Top), None);
    }

    #[test]
    fn public_zones_are_all_but_library_and_hand() {
        assert!(!ZoneId::Library(P1).is_public() && !ZoneId::Hand(P1).is_public());
        assert!(ZoneId::Graveyard(P1).is_public() && ZoneId::Battlefield.is_public());
        assert!(
            ZoneId::Stack.is_public() && ZoneId::Exile.is_public() && ZoneId::Command.is_public()
        );
    }

    #[test]
    fn shuffle_keeps_the_same_objects() {
        let mut z = Zones::new(1);
        for i in 0..10 {
            z.insert(id(i), ZoneId::Library(P1), Place::Top);
        }
        let mut rng = GameRng::new(3);
        z.shuffle_library(P1, &mut rng);
        let mut v = z.list(ZoneId::Library(P1)).to_vec();
        v.sort();
        assert_eq!(v, (0..10).map(id).collect::<Vec<_>>());
        assert_eq!(rng.draws(), 9);
    }

    #[test] // CR 701.24b, H11
    fn shuffle_under_keeps_the_found_cards_on_top_in_order() {
        let mut z = Zones::new(1);
        for i in 0..6 {
            z.insert(id(i), ZoneId::Library(P1), Place::Top);
        }
        let mut rng = GameRng::new(3);
        let mut expected = vec![id(0), id(2), id(3), id(5)];
        let mut copy = rng.clone();
        // id(9) is in no library: it is not put anywhere.
        let shuffled = z.shuffle_library_under(P1, &[id(4), id(1), id(9)], &mut rng);
        copy.shuffle(&mut expected);
        assert_eq!(shuffled, expected);
        expected.extend([id(4), id(1)]);
        assert_eq!(z.list(ZoneId::Library(P1)), expected.as_slice());
        assert_eq!(
            (rng.draws(), z.zone_of(id(1))),
            (3, Some(ZoneId::Library(P1)))
        );
        assert_eq!(z.zone_of(id(9)), None);
    }
}
