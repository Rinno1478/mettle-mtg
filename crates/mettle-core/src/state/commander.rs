//! Commander state (CR 903): the commander table, after the old engine's
//! (`kiln-engine/src/commander.rs`). Being a commander belongs to the card,
//! not to its characteristics (CR 903.3), so the table follows the card from
//! zone to zone.

use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::ZoneId;

/// CR 903.10a: the combat damage from one commander that loses the game.
const DAMAGE_LIMIT: u32 = 21;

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
    /// The moves of a commander into its owner's hand or library made
    /// without its owner's answer (CR 903.9b; the old engine's `unasked`,
    /// decided 11 of plan E4g). Always 0 in a legal game.
    unasked: u32,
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

    /// CR 903.9b: whether the move of object `id`, owned by `owner`, from
    /// `zone` to `to` needs that owner's answer first: it is a commander,
    /// `to` is another zone, its owner's hand or library, and no answer has
    /// been recorded.
    pub(crate) fn choice_needed(
        &self,
        id: ObjectId,
        zone: ZoneId,
        to: ZoneId,
        owner: PlayerId,
    ) -> bool {
        zone != to
            && matches!(to, ZoneId::Hand(p) | ZoneId::Library(p) if p == owner)
            && self.is_commander(id)
            && !self.answers.iter().any(|(x, _)| *x == id)
    }

    /// How many moves of a commander into its owner's hand or library were
    /// made without its owner's answer (CR 903.9b); 0 in a legal game.
    pub(crate) fn unasked(&self) -> u32 {
        self.unasked
    }

    /// Counts a move of a commander into its owner's hand or library that
    /// no one asked its owner about (CR 903.9b).
    pub(crate) fn note_unasked(&mut self) {
        self.unasked += 1;
    }

    /// Records the owner's CR 903.9b answer for the coming move of `id`.
    pub(crate) fn answer(&mut self, id: ObjectId, command_zone: bool) {
        self.answers.push((id, command_zone));
    }

    /// The answer for the move of `id` now being made, used up by it.
    pub(crate) fn take_answer(&mut self, id: ObjectId) -> Option<bool> {
        let i = self.answers.iter().position(|(x, _)| *x == id)?;
        Some(self.answers.remove(i).1)
    }

    /// Whether an answer no move has consumed is recorded.
    pub(crate) fn has_answers(&self) -> bool {
        !self.answers.is_empty()
    }

    /// Forgets the answers no move consumed (the move didn't happen).
    pub(crate) fn clear_answers(&mut self) {
        self.answers.clear();
    }

    /// Whether no commander waits to be offered or moved (CR 903.9a).
    pub(crate) fn offers_idle(&self) -> bool {
        self.since_sba.is_empty() && self.offers.is_empty() && self.accepted.is_empty()
    }

    /// Whether the last check left no offer unanswered or unperformed;
    /// commanders that wait for the next check do not count.
    pub(crate) fn offers_settled(&self) -> bool {
        self.offers.is_empty() && self.accepted.is_empty()
    }

    /// CR 903.9a: a check of state-based actions starts. The commanders put
    /// into a graveyard or exile since the last check that are `still_there`
    /// get an offer, in the order they were put there. The list is replaced,
    /// as the old engine's: an offer left unasked by a check that a
    /// concession ended (the leaver had a legend-rule choice) is not made,
    /// though CR 903.9a would still give the owner the choice (Q55).
    pub(crate) fn begin_offers(&mut self, still_there: impl Fn(ObjectId) -> bool) {
        self.offers = std::mem::take(&mut self.since_sba);
        self.offers.retain(|id| still_there(*id));
    }

    /// A check of state-based actions is abandoned (the player it asked
    /// left the game): the offers it had not made go with it, as the old
    /// engine's, whose next check replaces the list. Without this they would
    /// sit unasked while a player has priority, though a check comes first
    /// (CR 117.5); CR 903.9a would still give the owner the choice (Q55).
    pub(crate) fn abandon_offers(&mut self) {
        self.offers.clear();
        self.accepted.clear();
    }

    /// The commander offered next.
    pub(crate) fn next_offer(&self) -> Option<ObjectId> {
        self.offers.first().copied()
    }

    /// Drops the offers whose commander is gone: its owner left the game
    /// (CR 800.4a). The other owners are still asked (CR 903.9a).
    pub(crate) fn skip_gone_offers(&mut self, exists: impl Fn(ObjectId) -> bool) {
        self.offers.retain(|id| exists(*id));
    }

    /// The owner's answer to the offer [`Commanders::next_offer`].
    pub(crate) fn offer_answer(&mut self, yes: bool) {
        if self.offers.is_empty() {
            return;
        }
        let id = self.offers.remove(0);
        if yes {
            self.accepted.push(id);
        }
    }

    /// The accepted offers' commanders, moved with the check's other actions.
    pub(crate) fn take_accepted(&mut self) -> Vec<ObjectId> {
        std::mem::take(&mut self.accepted)
    }

    /// Whether the next check of state-based actions would make an offer.
    pub(crate) fn offer_pending(&self, in_gy_or_exile: impl Fn(ObjectId) -> bool) -> bool {
        self.since_sba.iter().any(|id| in_gy_or_exile(*id))
    }

    /// CR 903.10a: `source` dealt `amount` combat damage to `p`. It is added
    /// to the commander `source` is, if it is one; a token or a copy of a
    /// commander is none (CR 903.3).
    pub(crate) fn record_damage(&mut self, source: ObjectId, p: PlayerId, amount: u32) {
        let Some(i) = self.index_of(source) else {
            return;
        };
        if let Some(dealt) = self.commanders[i].damage.get_mut(usize::from(p.0)) {
            *dealt += amount;
        }
    }

    /// CR 704.6c: the players one commander has dealt 21 or more combat
    /// damage, by commander then seat, each listed once. The partners are
    /// counted apart (CR 702.124d).
    pub(crate) fn damage_losers(&self) -> Vec<PlayerId> {
        let mut out = Vec::new();
        for c in &self.commanders {
            for (seat, &dealt) in (0..).map(PlayerId).zip(&c.damage) {
                if dealt >= DAMAGE_LIMIT && !out.contains(&seat) {
                    out.push(seat);
                }
            }
        }
        out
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

    #[test] // CR 903.9b
    fn only_a_move_into_the_owners_hand_or_library_needs_an_answer() {
        let mut c = table();
        let (field, hand, lib) = (ZoneId::Battlefield, ZoneId::Hand(P1), ZoneId::Library(P1));
        assert!(c.choice_needed(id(0), field, hand, P1));
        assert!(c.choice_needed(id(0), ZoneId::Exile, lib, P1));
        // Within a zone, to a public zone, or no commander: no question.
        assert!(!c.choice_needed(id(0), lib, lib, P1));
        assert!(!c.choice_needed(id(0), field, ZoneId::Graveyard(P1), P1));
        assert!(!c.choice_needed(id(9), field, hand, P1));
        c.answer(id(0), true);
        assert!(!c.choice_needed(id(0), field, hand, P1) && c.has_answers());
        assert_eq!(c.take_answer(id(1)), None);
        assert_eq!(c.take_answer(id(0)), Some(true));
        assert!(!c.has_answers());
        c.answer(id(0), false);
        c.clear_answers();
        assert_eq!(c.take_answer(id(0)), None);
    }

    #[test] // CR 903.9a, CR 800.4a
    fn offers_go_in_move_order_and_a_gone_one_drops_alone() {
        let mut c = table();
        c.moved(id(1), Some(id(5)), ZoneId::Exile);
        c.moved(id(0), Some(id(6)), ZoneId::Graveyard(P1));
        assert!(c.offer_pending(|x| x == id(6)));
        c.begin_offers(|_| true);
        assert!(!c.offer_pending(|_| true));
        assert_eq!(c.next_offer(), Some(id(5)));
        c.skip_gone_offers(|x| x != id(5));
        assert_eq!(c.next_offer(), Some(id(6)));
        c.offer_answer(true);
        assert_eq!(c.next_offer(), None);
        assert_eq!(c.take_accepted(), [id(6)]);
        assert!(c.take_accepted().is_empty());
    }

    #[test] // CR 903.10a, CR 702.124d
    fn losers_have_21_from_one_commander_and_are_listed_once() {
        let mut c = table();
        let (first, second) = (id(0), id(1));
        c.record_damage(first, P2, 11);
        c.record_damage(second, P2, 10);
        c.record_damage(id(9), P2, 30);
        assert!(c.damage_losers().is_empty(), "not summed");
        c.record_damage(second, P2, 11);
        assert_eq!(c.damage_losers(), [P2]);
        // By commander, then seat.
        c.record_damage(second, P1, 21);
        assert_eq!(c.damage_losers(), [P1, P2]);
        c.record_damage(first, P2, 10);
        assert_eq!(c.damage_losers(), [P2, P1]);
    }

    #[test]
    fn a_card_that_is_no_commander_changes_nothing() {
        let mut c = table();
        c.moved(id(9), Some(id(10)), ZoneId::Exile);
        assert_eq!(c, table());
    }
}
