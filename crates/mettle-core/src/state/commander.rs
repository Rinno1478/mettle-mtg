//! Commander state (CR 903): the commander table, after the old engine's
//! (`kiln-engine/src/commander.rs`). Being a commander belongs to the card,
//! not to its characteristics (CR 903.3), so the table follows the card from
//! zone to zone.

use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::ZoneId;

/// One commander (CR 903.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Commander {
    owner: PlayerId,
    def: DefId,
    object: Option<ObjectId>,
    casts: u32,
    damage: Vec<u32>,
}

impl Commander {
    pub fn owner(&self) -> PlayerId {
        self.owner
    }

    pub fn def(&self) -> DefId {
        self.def
    }

    /// The card now; `None` once it has left the game.
    pub fn object(&self) -> Option<ObjectId> {
        self.object
    }

    /// Times it has been cast from the command zone (CR 903.8).
    pub fn casts(&self) -> u32 {
        self.casts
    }

    /// Combat damage it has dealt to `p` (CR 903.10a).
    pub fn damage_to(&self, p: PlayerId) -> u32 {
        self.damage.get(usize::from(p.0)).copied().unwrap_or(0)
    }
}

/// The commander table and what is pending about commanders. Empty outside
/// Commander games. It is part of the state hash, not of a loop's key (plan
/// E4f, decided 3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Commanders {
    /// In setup order: by seat, then as listed.
    commanders: Vec<Commander>,
    /// Owners' answers to "put it into the command zone instead?" (CR
    /// 903.9b), recorded before the move that consumes them.
    answers: Vec<(ObjectId, bool)>,
    /// Commanders put into a graveyard or exile since state-based actions
    /// were last checked (CR 903.9a).
    since_sba: Vec<ObjectId>,
    /// This check's CR 903.9a offers still to be answered, and those
    /// accepted.
    offers: Vec<ObjectId>,
    accepted: Vec<ObjectId>,
    /// Spells being cast from the command zone and the tax they pay (CR
    /// 903.8).
    taxed: Vec<(ObjectId, u32)>,
}

impl Commanders {
    /// The commanders of this game, in setup order.
    pub fn list(&self) -> &[Commander] {
        &self.commanders
    }

    /// Whether object `id` is a commander (CR 903.3).
    pub fn is_commander(&self, id: ObjectId) -> bool {
        self.index_of(id).is_some()
    }

    /// Whether this is no Commander game.
    pub(crate) fn is_empty(&self) -> bool {
        self.commanders.is_empty()
    }

    /// CR 903.6: `object` is `owner`'s commander, in a game of `seats`.
    pub(crate) fn add(&mut self, owner: PlayerId, def: DefId, object: ObjectId, seats: usize) {
        self.commanders.push(Commander {
            owner,
            def,
            object: Some(object),
            casts: 0,
            damage: vec![0; seats],
        });
    }

    /// The table index of object `id`, if it is a commander.
    pub(crate) fn index_of(&self, id: ObjectId) -> Option<usize> {
        self.commanders.iter().position(|c| c.object == Some(id))
    }

    /// CR 400.7, CR 903.3: the object `old` became `new` in the zone `to`,
    /// or left the game (`None`). A commander put into a graveyard or exile
    /// waits for the next check of state-based actions (CR 903.9a).
    pub(crate) fn moved(&mut self, old: ObjectId, new: Option<ObjectId>, to: ZoneId) {
        if self.is_empty() {
            return;
        }
        self.taxed.retain(|(spell, _)| *spell != old);
        let Some(i) = self.index_of(old) else {
            return;
        };
        self.commanders[i].object = new;
        if let Some(new) = new
            && matches!(to, ZoneId::Graveyard(_) | ZoneId::Exile)
        {
            self.since_sba.push(new);
        }
    }

    /// CR 903.8: the tax for casting `card`, if it is a commander: {2} for
    /// each earlier cast from the command zone. The caller has seen that the
    /// card is in the command zone.
    pub(crate) fn command_zone_tax(&self, card: ObjectId) -> Option<u32> {
        self.index_of(card).map(|i| 2 * self.commanders[i].casts)
    }

    /// The tax the spell `spell` was cast from the command zone with; 0 for
    /// any other object.
    pub(crate) fn tax(&self, spell: ObjectId) -> u32 {
        self.taxed
            .iter()
            .find(|(s, _)| *s == spell)
            .map_or(0, |&(_, tax)| tax)
    }

    /// CR 903.8: a commander cast from the command zone is now `spell`: the
    /// cast is counted and its tax fixed.
    pub(crate) fn cast(&mut self, spell: ObjectId, tax: u32) {
        if let Some(i) = self.index_of(spell) {
            self.commanders[i].casts += 1;
            self.taxed.push((spell, tax));
        }
    }

    /// CR 733.1: the cast of `spell` is reversed before it moves back, so a
    /// cast from the command zone is not counted.
    pub(crate) fn uncast(&mut self, spell: ObjectId) {
        if self.taxed.iter().any(|(s, _)| *s == spell)
            && let Some(i) = self.index_of(spell)
        {
            self.commanders[i].casts -= 1;
        }
    }

    /// Sets how often commander `i` has been cast, for tests.
    #[cfg(test)]
    pub(crate) fn set_casts(&mut self, i: usize, casts: u32) {
        self.commanders[i].casts = casts;
    }

    /// The commanders `p` owns that are still in the game.
    pub(crate) fn owned(&self, p: PlayerId) -> usize {
        self.commanders
            .iter()
            .filter(|c| c.owner == p && c.object.is_some())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    fn id(index: u32) -> ObjectId {
        ObjectId {
            index,
            generation: 0,
        }
    }

    fn table() -> Commanders {
        let mut c = Commanders::default();
        c.add(P1, DefId(3), id(0), 2);
        c.add(P2, DefId(4), id(1), 2);
        c
    }

    #[test] // CR 903.3, CR 903.9a
    fn a_move_takes_the_entry_along() {
        let mut c = table();
        c.taxed = vec![(id(0), 2), (id(1), 4)];
        // To the stack: followed, its old tax entry dropped, nothing offered.
        c.moved(id(0), Some(id(5)), ZoneId::Stack);
        assert_eq!(c.list()[0].object(), Some(id(5)));
        assert!(c.is_commander(id(5)) && !c.is_commander(id(0)));
        assert_eq!(c.taxed, [(id(1), 4)]);
        assert!(c.since_sba.is_empty());
        c.moved(id(5), Some(id(6)), ZoneId::Graveyard(P1));
        c.moved(id(1), Some(id(7)), ZoneId::Exile);
        assert_eq!(c.since_sba, [id(6), id(7)]);
        assert!(c.taxed.is_empty());
    }

    #[test] // CR 800.4a
    fn a_commander_that_leaves_the_game_stays_in_the_table() {
        let mut c = table();
        c.moved(id(0), None, ZoneId::Graveyard(P1));
        assert_eq!(c.list()[0].object(), None);
        assert_eq!((c.owned(P1), c.owned(P2), c.list().len()), (0, 1, 2));
        assert!(c.since_sba.is_empty());
    }

    #[test]
    fn a_card_that_is_no_commander_changes_nothing() {
        let mut c = table();
        c.moved(id(9), Some(id(10)), ZoneId::Exile);
        assert_eq!(c, table());
    }
}
