//! Combat (CR 506 to 511): declaring attackers (`attack`) and blockers
//! (`block`), their combat damage (`damage`), and the rules that judge a declaration as a whole.

mod attack;
mod block;
mod damage;

use mettle_types::CardType;

use crate::card::Keywords;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::creatures::Quality;
use crate::state::ZoneId;

/// Why one attack of a declaration is illegal (decided 10, CR 508.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttackRefusal {
    /// CR 506.3: only a creature can attack, and only a permanent does.
    NotACreature,
    /// CR 508.1a: the attacker is a creature the active player controls.
    NotYours,
    /// CR 508.1a: it must be untapped.
    Tapped,
    /// CR 508.1a, CR 302.6: it needs haste or continuous control since the
    /// turn began.
    SummoningSick,
    /// CR 702.3b: a creature with defender can't attack.
    Defender,
    /// CR 802.3: it attacks a player who is an opponent in the game.
    NotAnOpponent,
}

/// Why one block of a declaration is illegal (decided 10, CR 509.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockRefusal {
    /// CR 509.1a: only a creature can block.
    NotACreature,
    /// CR 509.1a: the blocker is a creature the defending player controls.
    NotYours,
    /// CR 509.1a: it must be untapped.
    Tapped,
    /// CR 702.9b, CR 702.17b: a creature with flying is blocked only by
    /// creatures with flying or reach.
    Flying,
    /// CR 702.16f: an attacker with protection can't be blocked by
    /// creatures that have the stated quality.
    Protection,
    /// CR 802.4a: a defending player blocks only creatures attacking them.
    NotAttackingYou,
    /// CR 509.1a: a creature blocks one creature, so it is in one pair only.
    BlocksTwice,
    /// CR 702.111b: a creature with menace is blocked by two or more
    /// creatures or not at all.
    Menace,
}

impl Game {
    /// Decided 10: what makes a declaration of attackers illegal, for the
    /// whole of it: every attack `(creature, player it attacks)` is judged
    /// and each restriction it disobeys is named, in the order of the
    /// attacks (CR 508.1a, CR 508.1c). The attacking player is the active
    /// player. The requirements and costs of CR 508.1d to CR 508.1h wait for
    /// the cards that have them; until then none is ever violated. The one
    /// judge of attacking: a decision offers only what it accepts.
    pub(crate) fn attack_refusals(&self, attacks: &[(ObjectId, PlayerId)]) -> Vec<AttackRefusal> {
        let active = self.state().turn().active();
        let mut refusals = Vec::new();
        for &(id, defending) in attacks {
            let on_battlefield = self.state().zone_of(id) == Some(ZoneId::Battlefield);
            let Some(chars) = self.chars(id) else {
                refusals.push(AttackRefusal::NotACreature);
                continue;
            };
            if !on_battlefield || !chars.has_type(CardType::Creature) {
                // Nothing else matters for what can't attack at all.
                refusals.push(AttackRefusal::NotACreature);
                continue;
            }
            let Some(o) = self.state().object(id) else {
                continue;
            };
            if o.controller() != active {
                refusals.push(AttackRefusal::NotYours);
            }
            if o.tapped() {
                refusals.push(AttackRefusal::Tapped);
            }
            let keywords = chars.keywords();
            if self.is_summoning_sick(id) && !keywords.has(Keywords::HASTE) {
                refusals.push(AttackRefusal::SummoningSick);
            }
            if keywords.has(Keywords::DEFENDER) {
                refusals.push(AttackRefusal::Defender);
            }
            if defending == active || !self.in_game(defending) {
                refusals.push(AttackRefusal::NotAnOpponent);
            }
        }
        refusals
    }

    /// What keeps `blocker` from blocking at all, whichever attacker
    /// (CR 509.1a): not a creature (or not on the battlefield), not the
    /// defending player's, tapped.
    pub(super) fn blocker_refusals(
        &self,
        defender: PlayerId,
        blocker: ObjectId,
        refusals: &mut Vec<BlockRefusal>,
    ) {
        let (Some(chars), Some(o)) = (self.chars(blocker), self.state().object(blocker)) else {
            refusals.push(BlockRefusal::NotACreature);
            return;
        };
        let on_battlefield = self.state().zone_of(blocker) == Some(ZoneId::Battlefield);
        if !on_battlefield || !chars.has_type(CardType::Creature) {
            // Nothing else matters for what can't block at all.
            refusals.push(BlockRefusal::NotACreature);
            return;
        }
        if o.controller() != defender {
            refusals.push(BlockRefusal::NotYours);
        }
        if o.tapped() {
            refusals.push(BlockRefusal::Tapped);
        }
    }

    /// What keeps `blocker` from blocking `attacker` on its own (CR 509.1a,
    /// CR 509.1b), menace aside: the one judge of whether a creature can
    /// block an attacker.
    pub(super) fn pair_refusals(
        &self,
        defender: PlayerId,
        blocker: ObjectId,
        attacker: ObjectId,
        refusals: &mut Vec<BlockRefusal>,
    ) {
        let start = refusals.len();
        self.blocker_refusals(defender, blocker, refusals);
        if refusals.len() > start && refusals[start] == BlockRefusal::NotACreature {
            return;
        }
        let attacking = self
            .state()
            .combat()
            .and_then(|c| c.attacker(attacker))
            .is_some_and(|a| a.defending() == defender);
        let (Some(a), Some(b), Some(o)) = (
            self.chars(attacker),
            self.chars(blocker),
            self.state().object(blocker),
        ) else {
            refusals.push(BlockRefusal::NotAttackingYou);
            return;
        };
        if !attacking {
            refusals.push(BlockRefusal::NotAttackingYou);
        }
        if a.keywords().has(Keywords::FLYING)
            && !b.keywords().has(Keywords::FLYING)
            && !b.keywords().has(Keywords::REACH)
        {
            refusals.push(BlockRefusal::Flying);
        }
        if self.protected_from(attacker, Quality::Object(blocker), o.controller()) {
            refusals.push(BlockRefusal::Protection);
        }
    }

    /// Decided 10: what makes `defender`'s declaration of blockers illegal,
    /// for the whole of it: every block `(blocker, attacker)` is judged,
    /// then each menace attacker with just one blocker, in the order of the
    /// blocks (CR 509.1a, CR 509.1b, CR 802.4a). The restrictions and costs
    /// of CR 509.1b to CR 509.1d that cards have wait for those cards. The
    /// one judge of blocking: a decision offers only what it accepts.
    pub(crate) fn block_refusals(
        &self,
        defender: PlayerId,
        blocks: &[(ObjectId, ObjectId)],
    ) -> Vec<BlockRefusal> {
        let mut refusals = Vec::new();
        for (i, &(blocker, attacker)) in blocks.iter().enumerate() {
            self.pair_refusals(defender, blocker, attacker, &mut refusals);
            if blocks[..i].iter().any(|&(b, _)| b == blocker) {
                refusals.push(BlockRefusal::BlocksTwice);
            }
        }
        refusals.extend(
            self.menace_deficits(blocks)
                .into_iter()
                .map(|_| BlockRefusal::Menace),
        );
        refusals
    }

    /// CR 702.111b: the attackers with menace that `blocks` leave with
    /// exactly one blocker, in the order they first appear.
    fn menace_deficits(&self, blocks: &[(ObjectId, ObjectId)]) -> Vec<ObjectId> {
        let mut deficits: Vec<ObjectId> = Vec::new();
        for &(_, attacker) in blocks {
            if deficits.contains(&attacker) {
                continue;
            }
            let menace = self
                .chars(attacker)
                .is_some_and(|c| c.keywords().has(Keywords::MENACE));
            if menace && blocks.iter().filter(|(_, a)| *a == attacker).count() == 1 {
                deficits.push(attacker);
            }
        }
        deficits
    }

    /// Whether the declaration `chosen` can still be made legal by the
    /// creatures in `remaining`, which the defending player has yet to
    /// declare: every menace attacker of theirs with one blocker needs a
    /// distinct other creature that can block it (CR 702.111b, K3's
    /// bipartite matching). It is [`Game::block_refusals`]' menace rule
    /// looked ahead.
    pub(super) fn block_can_complete(
        &self,
        defender: PlayerId,
        chosen: &[(ObjectId, ObjectId)],
        remaining: &[ObjectId],
    ) -> bool {
        let deficits: Vec<ObjectId> = self
            .menace_deficits(chosen)
            .into_iter()
            .filter(|a| {
                self.state()
                    .combat()
                    .and_then(|c| c.attacker(*a))
                    .is_some_and(|x| x.defending() == defender)
            })
            .collect();
        if deficits.len() > remaining.len() {
            return false;
        }
        // Match each deficit attacker to a distinct remaining creature that can block it.
        let mut owner: Vec<Option<usize>> = vec![None; remaining.len()];
        for d in 0..deficits.len() {
            let mut seen = vec![false; remaining.len()];
            if !self.match_deficit(defender, d, &deficits, remaining, &mut owner, &mut seen) {
                return false;
            }
        }
        true
    }

    /// One augmenting path of the matching (Kuhn's algorithm).
    fn match_deficit(
        &self,
        defender: PlayerId,
        d: usize,
        deficits: &[ObjectId],
        remaining: &[ObjectId],
        owner: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for (c, &candidate) in remaining.iter().enumerate() {
            let mut refusals = Vec::new();
            self.pair_refusals(defender, candidate, deficits[d], &mut refusals);
            if seen[c] || !refusals.is_empty() {
                continue;
            }
            seen[c] = true;
            if owner[c]
                .is_none_or(|o| self.match_deficit(defender, o, deficits, remaining, owner, seen))
            {
                owner[c] = Some(d);
                return true;
            }
        }
        false
    }
}
