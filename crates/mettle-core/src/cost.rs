//! The pure part of paying a mana cost: what remains to be paid (CR 202.1a),
//! whether it can be paid (CR 601.2g, CR 601.2h) and the outcome-distinct
//! ways to pay it (G4). The meaning of each function is the old engine's
//! `mana.rs:35-408`.

use std::collections::BTreeSet;

use mettle_types::{ManaCost, ManaSymbol};
use smallvec::SmallVec;

use crate::card::{AbilityRef, ManaBag, ManaType};
use crate::decision::PaymentPlan;
use crate::ids::{DefId, ObjectId};
use crate::state::ManaPool;

/// What remains to be paid of a mana cost (CR 202.1a), by kind of symbol.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct CostReq {
    /// Colored symbols in W U B R G order (CR 107.4a).
    pub(crate) colored: [u32; 5],
    /// `{C}` symbols, payable only with colorless mana (CR 107.4c).
    pub(crate) colorless: u32,
    /// Generic mana (CR 107.4b).
    pub(crate) generic: u32,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by plan E2: paying for a spell (CR 601.2h)")
)]
impl CostReq {
    /// `None` if the cost has a symbol other than generic, colored or {C}
    /// (plan E3).
    pub(crate) fn from_cost(cost: &ManaCost) -> Option<CostReq> {
        let mut r = CostReq::default();
        for s in cost.symbols() {
            match s {
                ManaSymbol::Generic(n) => r.generic += n,
                ManaSymbol::Colored(c) => r.colored[ManaType::of_color(*c).index()] += 1,
                ManaSymbol::Colorless => r.colorless += 1,
                _ => return None,
            }
        }
        Some(r)
    }

    pub(crate) fn is_paid(&self) -> bool {
        self.total() == 0
    }

    pub(crate) fn total(&self) -> u32 {
        self.colored.iter().sum::<u32>() + self.colorless + self.generic
    }

    /// Pays one unit with mana of type `t`: its colored symbol, else {C},
    /// else generic. False if `t` can't pay anything that remains.
    pub(crate) fn pay_one(&mut self, t: ManaType) -> bool {
        let i = t.index();
        if i < 5 && self.colored[i] > 0 {
            self.colored[i] -= 1;
        } else if t == ManaType::Colorless && self.colorless > 0 {
            self.colorless -= 1;
        } else if self.generic > 0 {
            self.generic -= 1;
        } else {
            return false;
        }
        true
    }

    /// One entry per colored or {C} symbol, W U B R G C order.
    pub(crate) fn specific_units(&self) -> SmallVec<[ManaType; 8]> {
        let mut out = SmallVec::new();
        for t in ManaType::ALL {
            let n = if t == ManaType::Colorless {
                self.colorless
            } else {
                self.colored[t.index()]
            };
            for _ in 0..n {
                out.push(t);
            }
        }
        out
    }
}

/// An untapped mana source its controller may activate while paying (CR 605.3a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) object: ObjectId,
    /// Each {T}-only mana ability with every outcome of one activation.
    pub(crate) abilities: SmallVec<[(AbilityRef, SmallVec<[ManaBag; 1]>); 2]>,
    /// Interchangeability: sources with equal keys (and equal abilities)
    /// leave identical outcomes.
    pub(crate) key: (DefId, u32),
}

/// One bit per [`ManaType`]: a unit of supply that can be any type in its mask.
fn bit(t: ManaType) -> u8 {
    1 << t.index()
}

fn bag_total(b: &ManaBag) -> u32 {
    b.iter().map(|n| u32::from(*n)).sum()
}

impl Source {
    /// If every outcome is one mana: the mask of types it can be.
    fn single_mask(&self) -> Option<u8> {
        let mut mask = 0u8;
        for (_, bags) in &self.abilities {
            for b in bags {
                if bag_total(b) != 1 {
                    return None;
                }
                for t in ManaType::ALL {
                    if b[t.index()] > 0 {
                        mask |= bit(t);
                    }
                }
            }
        }
        Some(mask)
    }

    /// Every distinct outcome of activating this source once.
    fn outcomes(&self) -> Vec<ManaBag> {
        let mut v: Vec<ManaBag> = self
            .abilities
            .iter()
            .flat_map(|(_, b)| b.iter().copied())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// Most outcome combinations of multi-mana sources tried by [`payable`].
const MAX_COMBINATIONS: usize = 4096;

/// G4: whether `pool` and `sources` can pay `req`.
pub(crate) fn payable(req: &CostReq, pool: &ManaPool, sources: &[Source]) -> bool {
    let cap = req.total();
    // Single-mana supply: pool mana (more than the demand never helps) and sources.
    let mut base: SmallVec<[u8; 32]> = SmallVec::new();
    for t in ManaType::ALL {
        for _ in 0..pool.get(t).min(cap) {
            base.push(bit(t));
        }
    }
    let mut multi: Vec<Vec<ManaBag>> = Vec::new();
    for s in sources {
        match s.single_mask() {
            Some(mask) => base.push(mask),
            None => multi.push(s.outcomes()),
        }
    }
    if multi.is_empty() {
        return matches(req, &base);
    }
    // Try each combination of outcomes of the multi-mana sources.
    let mut idx = vec![0usize; multi.len()];
    for _ in 0..MAX_COMBINATIONS {
        let mut supply = base.clone();
        for (o, i) in multi.iter().zip(&idx) {
            let bag = o[*i];
            for t in ManaType::ALL {
                for _ in 0..bag[t.index()] {
                    supply.push(bit(t));
                }
            }
        }
        if matches(req, &supply) {
            return true;
        }
        let mut k = 0;
        loop {
            if k == idx.len() {
                return false;
            }
            idx[k] += 1;
            if idx[k] < multi[k].len() {
                break;
            }
            idx[k] = 0;
            k += 1;
        }
    }
    false
}

/// Kuhn's algorithm: every specific symbol gets a distinct supply unit, and
/// enough units remain for the generic part.
fn matches(req: &CostReq, supply: &[u8]) -> bool {
    if supply.len() < req.total() as usize {
        return false;
    }
    let specific = req.specific_units();
    let mut owner: SmallVec<[usize; 32]> = SmallVec::from_elem(usize::MAX, supply.len());
    for d in 0..specific.len() {
        let mut seen: SmallVec<[bool; 32]> = SmallVec::from_elem(false, supply.len());
        if !augment(d, &specific, supply, &mut owner, &mut seen) {
            return false;
        }
    }
    supply.len() - specific.len() >= req.generic as usize
}

fn augment(
    d: usize,
    demand: &[ManaType],
    supply: &[u8],
    owner: &mut [usize],
    seen: &mut [bool],
) -> bool {
    let b = bit(demand[d]);
    for s in 0..supply.len() {
        if supply[s] & b == 0 || seen[s] {
            continue;
        }
        seen[s] = true;
        if owner[s] == usize::MAX || augment(owner[s], demand, supply, owner, seen) {
            owner[s] = d;
            return true;
        }
    }
    false
}

/// Most plans offered by one payment decision.
pub(crate) const MAX_PLANS: usize = 32;
/// Most search nodes [`enumerate_plans`] visits.
const MAX_NODES: usize = 20_000;

/// One way to activate a group of interchangeable sources: an ability and its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActClass {
    group: usize,
    ability: AbilityRef,
    bag: ManaBag,
}

/// G4: outcome-distinct plans, at most MAX_PLANS, in the old engine's order.
///
/// Class indices 0..6 are pool mana by type; activations follow. Consecutive
/// demand units of the same kind take non-decreasing classes, which skips
/// permutations; mana floated by an earlier activation may always be spent.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by plan E2: paying for a spell (CR 601.2h)")
)]
pub(crate) fn enumerate_plans(
    req: &CostReq,
    pool: &ManaPool,
    sources: &[Source],
) -> Vec<PaymentPlan> {
    // Group interchangeable sources, in source order.
    let mut groups: Vec<Vec<&Source>> = Vec::new();
    for s in sources {
        match groups
            .iter_mut()
            .find(|g| g[0].key == s.key && g[0].abilities == s.abilities)
        {
            Some(g) => g.push(s),
            None => groups.push(vec![s]),
        }
    }
    let mut classes: Vec<ActClass> = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        for (ability, bags) in &g[0].abilities {
            for bag in bags {
                classes.push(ActClass {
                    group: gi,
                    ability: *ability,
                    bag: *bag,
                });
            }
        }
    }
    // Demand units: specific symbols (grouped by type) then generic.
    let mut demand: Vec<Option<ManaType>> = req.specific_units().into_iter().map(Some).collect();
    demand.extend(std::iter::repeat_n(None, req.generic as usize));

    let mut st = Search {
        classes: &classes,
        demand: &demand,
        initial: pool.0,
        pool_left: pool.0,
        group_left: groups.iter().map(Vec::len).collect(),
        usage: vec![0; classes.len()],
        found: BTreeSet::new(),
        nodes: 0,
    };
    st.dfs(0, 0);
    st.found
        .into_iter()
        .take(MAX_PLANS)
        .map(|(_, usage, final_pool)| {
            let mut plan = PaymentPlan {
                activations: SmallVec::new(),
                spend: [0; 6],
            };
            let mut produced = [0u32; 6];
            let mut next_member = vec![0usize; groups.len()];
            for (ci, n) in usage.iter().enumerate() {
                let c = classes[ci];
                for _ in 0..*n {
                    plan.activations.push((
                        groups[c.group][next_member[c.group]].object,
                        c.ability,
                        c.bag,
                    ));
                    next_member[c.group] += 1;
                    for t in ManaType::ALL {
                        produced[t.index()] += u32::from(c.bag[t.index()]);
                    }
                }
            }
            for t in ManaType::ALL {
                let i = t.index();
                plan.spend[i] = (pool.0[i] + produced[i]).saturating_sub(final_pool[i]);
            }
            plan
        })
        .collect()
}

/// (sort key, activation usage per class, final pool)
type Found = (Vec<i64>, Vec<u32>, [u32; 6]);

struct Search<'a> {
    classes: &'a [ActClass],
    demand: &'a [Option<ManaType>],
    initial: [u32; 6],
    pool_left: [u32; 6],
    group_left: Vec<usize>,
    usage: Vec<u32>,
    found: BTreeSet<Found>,
    nodes: usize,
}

impl Search<'_> {
    fn record(&mut self) {
        // The old engine's order: pool usage for the types the pool started
        // with, then activations by class.
        let mut key: Vec<i64> = ManaType::ALL
            .iter()
            .filter(|t| self.initial[t.index()] > 0)
            .map(|t| i64::from(self.initial[t.index()]) - i64::from(self.pool_left[t.index()]))
            .collect();
        key.extend(self.usage.iter().map(|u| i64::from(*u)));
        self.found.insert((key, self.usage.clone(), self.pool_left));
    }

    fn dfs(&mut self, d: usize, min_class: usize) {
        self.nodes += 1;
        if self.found.len() >= MAX_PLANS || self.nodes > MAX_NODES {
            return;
        }
        if d == self.demand.len() {
            self.record();
            return;
        }
        let kind = self.demand[d];
        let start = if d > 0 && self.demand[d - 1] == kind {
            min_class
        } else {
            0
        };
        // Pool mana (classes 0..6).
        for t in ManaType::ALL {
            let i = t.index();
            if kind.is_some_and(|k| k != t) || self.pool_left[i] == 0 {
                continue;
            }
            // Floated mana from an activation may be spent regardless of order.
            let floated = self.pool_left[i] > self.initial[i];
            if i < start && !floated {
                continue;
            }
            self.pool_left[i] -= 1;
            self.dfs(d + 1, i.max(start));
            self.pool_left[i] += 1;
        }
        // Activations (classes 6..).
        for ci in start.saturating_sub(6)..self.classes.len() {
            let c = self.classes[ci];
            if self.group_left[c.group] == 0 {
                continue;
            }
            self.group_left[c.group] -= 1;
            self.usage[ci] += 1;
            for t in ManaType::ALL {
                self.pool_left[t.index()] += u32::from(c.bag[t.index()]);
            }
            for t in ManaType::ALL {
                let i = t.index();
                if c.bag[i] == 0 || kind.is_some_and(|k| k != t) {
                    continue;
                }
                self.pool_left[i] -= 1;
                self.dfs(d + 1, 6 + ci);
                self.pool_left[i] += 1;
            }
            for t in ManaType::ALL {
                self.pool_left[t.index()] -= u32::from(c.bag[t.index()]);
            }
            self.usage[ci] -= 1;
            self.group_left[c.group] += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::AbilitySlot;

    // The old engine's test fixtures (mana.rs:822-845), this module's own.
    fn bag(t: ManaType, n: u8) -> ManaBag {
        let mut b = [0; 6];
        b[t.index()] = n;
        b
    }

    fn src(i: u32, def: u32, outcomes: &[ManaBag]) -> Source {
        let ability = AbilityRef {
            card: DefId(def),
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        Source {
            object: ObjectId {
                index: i,
                generation: 0,
            },
            abilities: SmallVec::from_elem((ability, outcomes.iter().copied().collect()), 1),
            key: (DefId(def), 0),
        }
    }

    fn land(i: u32, def: u32, t: ManaType) -> Source {
        src(i, def, &[bag(t, 1)])
    }

    fn req(s: &str) -> CostReq {
        CostReq::from_cost(&s.parse().unwrap_or_default()).unwrap_or_else(|| panic!("{s}"))
    }

    #[test] // CR 601.2g, CR 601.2h
    fn feasibility() {
        let forest = |i| land(i, 1, ManaType::Green);
        let island = |i| land(i, 2, ManaType::Blue);
        let pool = ManaPool::default();
        assert!(payable(&req("{1}{G}"), &pool, &[forest(0), island(1)]));
        assert!(!payable(&req("{G}{G}"), &pool, &[forest(0), island(1)]));
        assert!(!payable(&req("{2}{G}"), &pool, &[forest(0), island(1)]));
        // A dual source covers either color but only once.
        let dual = src(3, 3, &[bag(ManaType::Green, 1), bag(ManaType::Blue, 1)]);
        assert!(payable(&req("{G}{U}"), &pool, &[forest(0), dual.clone()]));
        assert!(!payable(&req("{G}{U}{U}"), &pool, &[forest(0), dual]));
        let mut floating = ManaPool::default();
        floating.0[ManaType::Colorless.index()] += 2;
        assert!(payable(&req("{2}"), &floating, &[]));
        assert!(!payable(&req("{C}{G}"), &floating, &[island(1)]));
    }

    #[test] // CR 601.2g, CR 601.2h
    fn multi_mana_sources() {
        let pool = ManaPool::default();
        let sol = src(0, 9, &[bag(ManaType::Colorless, 2)]);
        assert!(payable(&req("{2}"), &pool, std::slice::from_ref(&sol)));
        assert!(payable(&req("{C}{C}"), &pool, std::slice::from_ref(&sol)));
        assert!(!payable(&req("{1}{G}"), &pool, std::slice::from_ref(&sol)));
        assert!(payable(
            &req("{2}{G}"),
            &pool,
            &[sol.clone(), land(1, 1, ManaType::Green)]
        ));
        // One activation of "three mana of any one color".
        let lotus: Vec<ManaBag> = ManaType::ALL[..5].iter().map(|t| bag(*t, 3)).collect();
        let lotus = src(2, 8, &lotus);
        assert!(payable(
            &req("{U}{U}{U}"),
            &pool,
            std::slice::from_ref(&lotus)
        ));
        assert!(!payable(
            &req("{U}{G}"),
            &pool,
            std::slice::from_ref(&lotus)
        ));
        // Plans: Sol Ring alone pays {2} (one plan); {1} leaves {C} floating.
        let plans = enumerate_plans(&req("{2}"), &pool, std::slice::from_ref(&sol));
        assert_eq!(plans.len(), 1, "{plans:?}");
        assert_eq!(plans[0].spend, bag(ManaType::Colorless, 2).map(u32::from));
        let plans = enumerate_plans(&req("{1}"), &pool, &[sol]);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].spend.iter().sum::<u32>(), 1);
    }

    #[test] // CR 601.2h
    fn plans_are_outcome_distinct() {
        let pool = ManaPool::default();
        // Three identical Forests and an Island: {1}{G} can be paid as G+G or G+U.
        let sources = vec![
            land(0, 1, ManaType::Green),
            land(1, 1, ManaType::Green),
            land(2, 1, ManaType::Green),
            land(3, 2, ManaType::Blue),
        ];
        let plans = enumerate_plans(&req("{1}{G}"), &pool, &sources);
        assert_eq!(plans.len(), 2, "{plans:?}");
        for plan in &plans {
            assert_eq!(plan.activations.len(), 2);
            assert_eq!(plan.spend.iter().sum::<u32>(), 2);
        }
    }

    #[test] // CR 601.2h
    fn plans_use_pool_mana() {
        let mut pool = ManaPool::default();
        pool.0[ManaType::Red.index()] += 1;
        let plans = enumerate_plans(&req("{R}"), &pool, &[land(0, 4, ManaType::Red)]);
        // Spend the floating R, or tap the Mountain.
        assert_eq!(plans.len(), 2);
        assert!(
            plans
                .iter()
                .any(|p| p.activations.is_empty() && p.spend[ManaType::Red.index()] == 1)
        );
    }

    #[test] // G4: the order of plans is the old engine's
    fn a_tapped_land_comes_before_floating_mana() {
        let mut pool = ManaPool::default();
        pool.0[ManaType::Red.index()] = 1;
        let plans = enumerate_plans(&req("{R}"), &pool, &[land(0, 4, ManaType::Red)]);
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].activations.len(), 1);
        assert!(plans[1].activations.is_empty());
    }

    #[test] // CR 202.1a, CR 107.4b
    fn cost_requirements_count_symbols_and_pay_colored_first() {
        let mut r = CostReq::from_cost(&"{1}{B}{B}".parse().unwrap_or_default())
            .unwrap_or_else(|| panic!("plain cost"));
        assert_eq!(
            (r.colored, r.colorless, r.generic, r.total()),
            ([0, 0, 2, 0, 0], 0, 1, 3)
        );
        assert!(r.pay_one(ManaType::Black) && r.pay_one(ManaType::Red));
        assert!(!r.pay_one(ManaType::Green) && !r.is_paid());
        assert_eq!(r.specific_units().as_slice(), &[ManaType::Black]);
        assert!(r.pay_one(ManaType::Black) && r.is_paid());
        assert!(CostReq::from_cost(&"{X}{R}".parse().unwrap_or_default()).is_none());
        assert!(CostReq::from_cost(&"{G/U}".parse().unwrap_or_default()).is_none());
    }
}
