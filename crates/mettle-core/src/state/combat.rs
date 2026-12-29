//! The combat part (CR 506): the attacking creatures, who blocks them and
//! whether any creature was declared as an attacker or put onto the
//! battlefield attacking (CR 508.8). It is `Some` only from
//! the beginning of combat step to the end of the end of combat step
//! (decided 9, CR 511.3).

use smallvec::SmallVec;

use crate::ids::{ObjectId, PlayerId};

/// One combat phase's attackers and blocks.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Combat {
    attackers: Vec<Attacker>,
    /// `(blocker, attacker)` pairs (CR 509.1).
    blocks: Vec<(ObjectId, ObjectId)>,
    /// CR 509.1g: the blocking creatures, in the order their blocks were
    /// recorded. A creature stays one until it leaves combat or the combat
    /// ends, whether or not the attacker it blocked is still there.
    blocking_creatures: Vec<ObjectId>,
    /// CR 508.8: a creature was declared as an attacker, or put onto the
    /// battlefield attacking, this combat.
    declared: bool,
    /// CR 510.4: the combatants that assigned combat damage in the first
    /// strike damage step (those with first strike or double strike as it
    /// began).
    first_strikers: Vec<ObjectId>,
    /// CR 510.4: a first strike damage step took place this combat, so the
    /// combat damage step is the second one.
    had_first_strike_step: bool,
}

/// An attacking creature (CR 506.2).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attacker {
    object: ObjectId,
    defending: PlayerId,
    /// CR 509.1h: once blocked it stays blocked, whatever happens to its
    /// blockers.
    blocked: bool,
    blockers: SmallVec<[ObjectId; 2]>,
}

impl Combat {
    /// The attacking creatures, in the order they were declared or put
    /// onto the battlefield attacking.
    pub fn attackers(&self) -> &[Attacker] {
        &self.attackers
    }

    pub fn attacker(&self, id: ObjectId) -> Option<&Attacker> {
        self.attackers.iter().find(|a| a.object == id)
    }

    /// The attacker `id` blocks, if it blocks.
    pub fn blocking(&self, id: ObjectId) -> Option<ObjectId> {
        self.blocks
            .iter()
            .find(|(blocker, _)| *blocker == id)
            .map(|(_, attacker)| *attacker)
    }

    /// The blocking creatures (CR 509.1g), in the order recorded: a blocker
    /// stays one when its attacker leaves, though it then blocks no creature
    /// (`blocking` is `None`, CR 510.1d). Public for reading only (the
    /// lockstep comparison counts the ones that block no creature).
    pub fn blocking_creatures(&self) -> &[ObjectId] {
        &self.blocking_creatures
    }

    /// Whether `id` is a blocking creature (CR 509.1g).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "tests read it; other code reads blocking_creatures"
        )
    )]
    pub(crate) fn is_blocking(&self, id: ObjectId) -> bool {
        self.blocking_creatures.contains(&id)
    }

    /// Whether any creature was declared as an attacker, or put onto the
    /// battlefield attacking, this combat (CR 508.8): not whether one still
    /// attacks.
    pub fn declared_attackers(&self) -> bool {
        self.declared
    }

    /// The `(blocker, attacker)` pairs, in the order declared (CR 509.1).
    pub(crate) fn blocks(&self) -> &[(ObjectId, ObjectId)] {
        &self.blocks
    }

    /// CR 510.4: the combatants that assigned damage in the first strike
    /// damage step.
    pub(crate) fn first_strikers(&self) -> &[ObjectId] {
        &self.first_strikers
    }

    /// CR 510.4: whether a first strike damage step took place.
    pub(crate) fn had_first_strike_step(&self) -> bool {
        self.had_first_strike_step
    }

    /// CR 510.4: the first strike damage step begins; `strikers` are the
    /// creatures that assign combat damage in it.
    pub(crate) fn begin_first_strike_step(&mut self, strikers: Vec<ObjectId>) {
        self.first_strikers = strikers;
        self.had_first_strike_step = true;
    }

    /// CR 508.1: `object` is declared as an attacker of `defending`.
    pub(crate) fn declare(&mut self, object: ObjectId, defending: PlayerId) {
        self.push_attacker(object, defending);
    }

    /// CR 508.4: `object` is put onto the battlefield attacking `defending`,
    /// after the attackers there are, with no blocker: one that enters before
    /// blockers are declared may still be blocked (CR 508.4), and one that
    /// enters during the declare blockers step or later is an unblocked
    /// creature (CR 508.4d). It was not declared, but the declare blockers and combat damage steps are not
    /// skipped for it (CR 508.8).
    pub(crate) fn enter(&mut self, object: ObjectId, defending: PlayerId) {
        self.push_attacker(object, defending);
    }

    /// `object` attacks `defending`, unblocked, after the attackers there
    /// are, whether declared (CR 508.1) or put onto the battlefield
    /// attacking (CR 508.4); either way the declare blockers and combat
    /// damage steps are not skipped (CR 508.8).
    fn push_attacker(&mut self, object: ObjectId, defending: PlayerId) {
        self.attackers.push(Attacker {
            object,
            defending,
            blocked: false,
            blockers: SmallVec::new(),
        });
        self.declared = true;
    }

    /// CR 509.1: `blocker` is declared as a blocker of `attacker`, which
    /// becomes blocked (CR 509.1h) even if `blocker` has left since
    /// (`present` is false: CR 506.4, CR 509.1g, so it is not recorded).
    /// A blocker that is present stays a blocking creature even if
    /// `attacker` has left (CR 509.1g, ruling R6): it blocks no creature
    /// then, but it can still add the first strike damage step (CR 510.4).
    /// An attacker that is not attacking is not blocked.
    pub(crate) fn block(&mut self, blocker: ObjectId, attacker: ObjectId, present: bool) {
        if present && !self.blocking_creatures.contains(&blocker) {
            self.blocking_creatures.push(blocker);
        }
        let Some(a) = self.attackers.iter_mut().find(|a| a.object == attacker) else {
            return;
        };
        a.blocked = true;
        if present {
            a.blockers.push(blocker);
            self.blocks.push((blocker, attacker));
        }
    }

    /// CR 506.4: a permanent that leaves the battlefield is removed from
    /// combat. An attacker it blocked stays blocked (CR 509.1h). When an
    /// attacker leaves, its pairs go but its blockers stay blocking
    /// creatures (CR 509.1g, CR 510.4: they can still add the first strike
    /// damage step). The old engine drops them with the attacker (KD-7,
    /// recorded in Task 8).
    pub(crate) fn remove(&mut self, id: ObjectId) {
        self.blocking_creatures.retain(|b| *b != id);
        self.attackers.retain(|a| a.object != id);
        for a in &mut self.attackers {
            a.blockers.retain(|b| *b != id);
        }
        self.blocks.retain(|(b, a)| *b != id && *a != id);
    }
}

impl Attacker {
    pub fn object(&self) -> ObjectId {
        self.object
    }

    /// The player it attacks (CR 506.2).
    pub fn defending(&self) -> PlayerId {
        self.defending
    }

    /// CR 509.1h: it has been blocked this combat.
    pub fn blocked(&self) -> bool {
        self.blocked
    }

    /// The creatures blocking it now.
    pub fn blockers(&self) -> &[ObjectId] {
        &self.blockers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P2: PlayerId = PlayerId(1);

    fn id(index: u32) -> ObjectId {
        ObjectId {
            index,
            generation: 0,
        }
    }

    #[test] // CR 508.8
    fn declaring_is_remembered_even_when_the_attacker_goes() {
        let mut c = Combat::default();
        assert!(!c.declared_attackers());
        c.declare(id(1), P2);
        assert!(c.declared_attackers());
        c.remove(id(1));
        assert!(c.attackers().is_empty() && c.declared_attackers());
    }

    #[test] // CR 506.4, CR 509.1h
    fn removing_a_blocker_keeps_the_attacker_blocked() {
        let mut c = Combat::default();
        c.declare(id(1), P2);
        c.attackers[0].blocked = true;
        c.attackers[0].blockers.push(id(2));
        c.blocks.push((id(2), id(1)));
        assert_eq!(c.blocking(id(2)), Some(id(1)));
        c.remove(id(2));
        let a = c.attacker(id(1));
        assert!(a.is_some_and(|a| a.blocked() && a.blockers().is_empty()));
        assert_eq!(c.blocking(id(2)), None);
        assert_eq!(a.map(|a| (a.object(), a.defending())), Some((id(1), P2)));
    }
}
