//! The combat part (CR 506): the attacking creatures, who blocks them and
//! whether any creature was declared as an attacker. It is `Some` only from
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
    /// CR 508.8: a creature was declared as an attacker this combat.
    declared: bool,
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
    /// The attacking creatures, in the order they were declared.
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

    /// Whether any creature was declared as an attacker this combat
    /// (CR 508.8): not whether one still attacks.
    pub fn declared_attackers(&self) -> bool {
        self.declared
    }

    /// CR 508.1: `object` is declared as an attacker of `defending`.
    pub(crate) fn declare(&mut self, object: ObjectId, defending: PlayerId) {
        self.attackers.push(Attacker {
            object,
            defending,
            blocked: false,
            blockers: SmallVec::new(),
        });
        self.declared = true;
    }

    /// CR 509.1: `blocker` is declared as a blocker of `attacker`. An
    /// attacker with a blocker declared becomes blocked (CR 509.1h). A
    /// blocker that has left the game since (`present` is false) is not a
    /// blocking creature (CR 509.1g, CR 506.4), but its attacker is blocked
    /// all the same; an attacker that has left is not blocked at all.
    pub(crate) fn block(&mut self, blocker: ObjectId, attacker: ObjectId, present: bool) {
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
    /// combat. An attacker it blocked stays blocked (CR 509.1h).
    pub(crate) fn remove(&mut self, id: ObjectId) {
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
