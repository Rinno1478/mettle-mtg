//! The pure part of costs (decided 3, design 5.4): the shape of a total cost
//! (mana symbols and the other parts), how each hybrid or Phyrexian symbol
//! is paid, what remains to be paid of a mana cost (CR 202.1a), whether it
//! can be paid (CR 601.2g, CR 601.2h) and the outcome-distinct ways to pay
//! it (G4). The meaning of the mana functions is the old engine's
//! `mana.rs:35-408`; of the shape, `cast.rs:62-110`.

use std::collections::BTreeSet;

use mettle_types::{Color, ManaSymbol};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::card::effect::{DiscardSel, ObjSet, Qty};
use crate::card::filter::Filter;
use crate::card::{AbilityRef, ManaBag, ManaType};
use crate::counters::CounterKind;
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

impl CostReq {
    pub(crate) fn is_paid(&self) -> bool {
        self.total() == 0
    }

    pub(crate) fn total(&self) -> u32 {
        self.colored.iter().sum::<u32>() + self.colorless + self.generic
    }

    /// Every symbol `n` times over (CR 702.24a: "pay [cost] for each age
    /// counter"; the old engine's `part_req` of a repeated mana part).
    pub(crate) fn times(self, n: u32) -> CostReq {
        CostReq {
            colored: self.colored.map(|c| c.saturating_mul(n)),
            colorless: self.colorless.saturating_mul(n),
            generic: self.generic.saturating_mul(n),
        }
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

/// One mana symbol of a cost, parsed at lowering (CR 107.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ManaSym {
    /// `{0}`, `{1}`, … (CR 107.4b).
    Generic(u32),
    /// `{W}` `{U}` `{B}` `{R}` `{G}` (CR 107.4a).
    Colored(ManaType),
    /// `{C}` (CR 107.4c).
    Colorless,
    /// `{X}`, `{Y}` and `{Z}` alike, as in the old engine (CR 107.3).
    X,
    /// `{W/U}` (CR 107.4e).
    Hybrid(ManaType, ManaType),
    /// `{2/W}` (CR 107.4e).
    TwoHybrid(ManaType),
    /// `{C/W}` (CR 107.4e).
    ColorlessHybrid(ManaType),
    /// `{W/P}` (CR 107.4f).
    Phyrexian(ManaType),
    /// `{W/U/P}` (CR 107.4f).
    HybridPhyrexian(ManaType, ManaType),
}

impl ManaSym {
    /// The symbol as printed, for a decision to name it (J5).
    pub(crate) fn symbol(self) -> ManaSymbol {
        let c = |t: ManaType| match t {
            ManaType::White => Color::White,
            ManaType::Blue => Color::Blue,
            ManaType::Black => Color::Black,
            ManaType::Red => Color::Red,
            // A colored symbol never holds {C}.
            ManaType::Green | ManaType::Colorless => Color::Green,
        };
        match self {
            ManaSym::Generic(n) => ManaSymbol::Generic(n),
            ManaSym::Colored(t) => ManaSymbol::Colored(c(t)),
            ManaSym::Colorless => ManaSymbol::Colorless,
            ManaSym::X => ManaSymbol::Variable('X'),
            ManaSym::Hybrid(a, b) => ManaSymbol::Hybrid(c(a), c(b)),
            ManaSym::TwoHybrid(t) => ManaSymbol::TwoHybrid(c(t)),
            ManaSym::ColorlessHybrid(t) => ManaSymbol::ColorlessHybrid(c(t)),
            ManaSym::Phyrexian(t) => ManaSymbol::Phyrexian(c(t)),
            ManaSym::HybridPhyrexian(a, b) => ManaSymbol::HybridPhyrexian(c(a), c(b)),
        }
    }

    /// The symbol the engine models; `None` for snow (CR 107.4h, plan E4)
    /// and the non-tournament symbols.
    pub(crate) fn parse(s: &ManaSymbol) -> Option<ManaSym> {
        let t = ManaType::of_color;
        Some(match s {
            ManaSymbol::Generic(n) => ManaSym::Generic(*n),
            ManaSymbol::Colored(c) => ManaSym::Colored(t(*c)),
            ManaSymbol::Colorless => ManaSym::Colorless,
            ManaSymbol::Variable(_) => ManaSym::X,
            ManaSymbol::Hybrid(a, b) => ManaSym::Hybrid(t(*a), t(*b)),
            ManaSymbol::TwoHybrid(c) => ManaSym::TwoHybrid(t(*c)),
            ManaSymbol::ColorlessHybrid(c) => ManaSym::ColorlessHybrid(t(*c)),
            ManaSymbol::Phyrexian(c) => ManaSym::Phyrexian(t(*c)),
            ManaSymbol::HybridPhyrexian(a, b) => ManaSym::HybridPhyrexian(t(*a), t(*b)),
            ManaSymbol::Snow | ManaSymbol::Unsupported(_) => return None,
        })
    }
}

/// The mana symbols of a cost, in printed order.
pub(crate) type ManaShape = SmallVec<[ManaSym; 4]>;

/// CR 609.4b (P12): `shape` when mana of any color pays for it. Each colored,
/// hybrid, two-generic hybrid and colorless hybrid symbol asks for one mana of
/// any kind; `{C}`, Phyrexian symbols and the rest stay. The old engine leaves
/// the two-generic hybrid `{2/X}` unconverted, against CR 107.4e and 609.4b.
pub(crate) fn with_any_color(shape: &ManaShape) -> ManaShape {
    shape
        .iter()
        .map(|&s| match s {
            ManaSym::Colored(_)
            | ManaSym::Hybrid(..)
            | ManaSym::TwoHybrid(_)
            | ManaSym::ColorlessHybrid(_) => ManaSym::Generic(1),
            other => other,
        })
        .collect()
}

/// How one hybrid or Phyrexian symbol is paid (CR 107.4e, CR 107.4f).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SymbolPay {
    /// One mana of this type (`Colorless` is `{C}`).
    Mana(ManaType),
    /// Two generic mana (`{2/W}`).
    TwoGeneric,
    /// 2 life (Phyrexian).
    TwoLife,
}

/// A cost component other than mana (J7).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum CostPart {
    /// {T} (CR 107.5).
    Tap,
    /// {Q} (CR 107.6).
    Untap,
    /// CR 119.4
    PayLife(Qty),
    /// CR 701.21a
    Sacrifice(ObjSet),
    /// CR 701.9a
    Discard(DiscardSel),
    ExileFromHand(Filter),
    ExileFromGraveyard {
        count: u32,
        other: bool,
    },
    /// CR 118.1, CR 122.1: remove `amount` counters of kind `counter` from
    /// the source; payable only if it has that many (K7).
    RemoveCounters {
        counter: CounterKind,
        amount: u32,
    },
    /// Tap `count` untapped permanents you control (CR 701.26a).
    TapUntapped {
        what: Filter,
        count: u32,
    },
}

/// The total cost of a spell or ability: mana symbols, then the other parts
/// in printed order (J6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct CostShape {
    pub(crate) mana: ManaShape,
    /// CR 702.24a: the mana symbols are paid this many times over, worked
    /// out as the cost is paid ("pay {1} for each age counter on it"; the
    /// old engine's `ManaRepeated`). Only an effect's cost has it (lowering
    /// turns it away elsewhere).
    pub(crate) mana_times: Option<Qty>,
    pub(crate) parts: SmallVec<[CostPart; 2]>,
}

impl CostShape {
    /// `other`'s symbols and parts after this one's (an additional cost, the
    /// kicker cost). Neither repeats its mana: only an effect's cost does.
    pub(crate) fn append(&mut self, other: &CostShape) {
        debug_assert!(
            self.mana_times.is_none() && other.mana_times.is_none(),
            "a spell's or ability's cost repeats its mana"
        );
        self.mana.extend(other.mana.iter().copied());
        self.parts.extend(other.parts.iter().cloned());
    }

    /// Whether X is announced for this cost: `{X}`, or "pay X life" (J4).
    pub(crate) fn has_x(&self) -> bool {
        self.mana.contains(&ManaSym::X) || self.parts.contains(&CostPart::PayLife(Qty::X))
    }

    /// {T} or {Q} of the source (CR 107.5, CR 107.6): the source stays out of
    /// the mana used to pay the rest.
    pub(crate) fn taps_source(&self) -> bool {
        self.parts
            .iter()
            .any(|p| matches!(p, CostPart::Tap | CostPart::Untap))
    }

    /// The hybrid and Phyrexian symbols, in order: each is paid its own way.
    pub(crate) fn open_symbols(&self) -> impl Iterator<Item = ManaSym> + '_ {
        self.mana
            .iter()
            .copied()
            .filter(|s| !symbol_options(*s).is_empty())
    }
}

/// J5: how each kind of hybrid or Phyrexian symbol may be paid, in the old
/// engine's order; none for the other symbols.
pub(crate) fn symbol_options(s: ManaSym) -> SmallVec<[SymbolPay; 3]> {
    let m = SymbolPay::Mana;
    match s {
        ManaSym::Hybrid(a, b) => SmallVec::from_slice(&[m(a), m(b)]),
        ManaSym::TwoHybrid(c) => SmallVec::from_slice(&[m(c), SymbolPay::TwoGeneric]),
        ManaSym::ColorlessHybrid(c) => SmallVec::from_slice(&[m(ManaType::Colorless), m(c)]),
        ManaSym::Phyrexian(c) => SmallVec::from_slice(&[m(c), SymbolPay::TwoLife]),
        ManaSym::HybridPhyrexian(a, b) => SmallVec::from_slice(&[m(a), m(b), SymbolPay::TwoLife]),
        ManaSym::Generic(_) | ManaSym::Colored(_) | ManaSym::Colorless | ManaSym::X => {
            SmallVec::new()
        }
    }
}

/// CR 601.2f: the mana `mana` asks for with X = `x` and the open symbols
/// paid as `pays` (the k-th open symbol by the k-th entry; a symbol without
/// an entry asks for nothing yet), and the life its Phyrexian symbols ask
/// for (J5; the old engine's `requirement`).
pub(crate) fn requirement(mana: &[ManaSym], x: u32, pays: &[SymbolPay]) -> (CostReq, u32) {
    let mut req = CostReq::default();
    let mut life = 0;
    let mut k = 0;
    for s in mana {
        match s {
            ManaSym::Generic(n) => req.generic += n,
            ManaSym::Colored(t) => req.colored[t.index()] += 1,
            ManaSym::Colorless => req.colorless += 1,
            ManaSym::X => req.generic += x,
            open => {
                if symbol_options(*open).is_empty() {
                    continue;
                }
                match pays.get(k) {
                    Some(SymbolPay::Mana(ManaType::Colorless)) => req.colorless += 1,
                    Some(SymbolPay::Mana(t)) => req.colored[t.index()] += 1,
                    Some(SymbolPay::TwoGeneric) => req.generic += 2,
                    Some(SymbolPay::TwoLife) => life += 2,
                    None => {}
                }
                k += 1;
            }
        }
    }
    (req, life)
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
    use mettle_types::ManaCost;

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

    fn shape(s: &str) -> ManaShape {
        let cost: ManaCost = s.parse().unwrap_or_else(|e| panic!("{s}: {e}"));
        cost.symbols()
            .iter()
            .map(|x| ManaSym::parse(x).unwrap_or_else(|| panic!("{s}: {x:?}")))
            .collect()
    }

    fn req(s: &str) -> CostReq {
        requirement(&shape(s), 0, &[]).0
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

    #[test] // CR 601.2h: `can_pay_in` looks at no source when no mana is due
    fn no_mana_due_is_payable_with_any_supply() {
        let none = requirement(&ManaShape::new(), 3, &[]).0;
        assert!(none.is_paid());
        let pool = ManaPool::default();
        let lotus: Vec<ManaBag> = ManaType::ALL[..5].iter().map(|t| bag(*t, 3)).collect();
        assert!(payable(&none, &pool, &[]));
        assert!(payable(
            &none,
            &pool,
            &[land(0, 1, ManaType::Green), src(1, 8, &lotus)]
        ));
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
        let mut r = req("{1}{B}{B}");
        assert_eq!(
            (r.colored, r.colorless, r.generic, r.total()),
            ([0, 0, 2, 0, 0], 0, 1, 3)
        );
        assert!(r.pay_one(ManaType::Black) && r.pay_one(ManaType::Red));
        assert!(!r.pay_one(ManaType::Green) && !r.is_paid());
        assert_eq!(r.specific_units().as_slice(), &[ManaType::Black]);
        assert!(r.pay_one(ManaType::Black) && r.is_paid());
    }

    #[test] // CR 702.24a: "pay [cost] for each age counter on it"
    fn a_requirement_repeats_every_symbol() {
        let r = req("{1}{U}{C}").times(3);
        assert_eq!((r.colored, r.colorless, r.generic), ([0, 3, 0, 0, 0], 3, 3));
        assert!(req("{2}{G}").times(0).is_paid());
        assert_eq!(req("{2}{G}").times(1), req("{2}{G}"));
    }

    #[test] // CR 107.4e, CR 107.4f, J5
    fn symbol_options_are_in_the_old_engines_order() {
        use ManaType::{Blue, Colorless, White};
        let opts = |s: &str| symbol_options(shape(s)[0]).to_vec();
        assert_eq!(
            opts("{W/U}"),
            [SymbolPay::Mana(White), SymbolPay::Mana(Blue)]
        );
        assert_eq!(
            opts("{2/W}"),
            [SymbolPay::Mana(White), SymbolPay::TwoGeneric]
        );
        assert_eq!(
            opts("{C/W}"),
            [SymbolPay::Mana(Colorless), SymbolPay::Mana(White)]
        );
        assert_eq!(opts("{W/P}"), [SymbolPay::Mana(White), SymbolPay::TwoLife]);
        assert_eq!(
            opts("{W/U/P}"),
            [
                SymbolPay::Mana(White),
                SymbolPay::Mana(Blue),
                SymbolPay::TwoLife
            ]
        );
        // The other symbols are not open.
        for s in ["{3}", "{W}", "{C}", "{X}"] {
            assert!(opts(s).is_empty(), "{s}");
        }
    }

    #[test] // CR 107.3a, CR 107.4e, CR 107.4f, CR 601.2f
    fn requirement_counts_x_and_the_chosen_halves() {
        use ManaType::{Green, Red};
        // {X}{X}{R} with X = 3: six generic, one red.
        let (r, life) = requirement(&shape("{X}{X}{R}"), 3, &[]);
        assert_eq!((r.generic, r.colored, life), (6, [0, 0, 0, 1, 0], 0));
        let (r, life) = requirement(&shape("{R/G}"), 0, &[SymbolPay::Mana(Green)]);
        assert_eq!((r.total(), r.colored, life), (1, [0, 0, 0, 0, 1], 0));
        let (r, life) = requirement(&shape("{U/P}"), 0, &[SymbolPay::TwoLife]);
        assert_eq!((r.total(), life), (0, 2));
        let (r, life) = requirement(&shape("{2/W}"), 0, &[SymbolPay::TwoGeneric]);
        assert_eq!((r.generic, r.total(), life), (2, 2, 0));
        let (r, _) = requirement(&shape("{C/W}"), 0, &[SymbolPay::Mana(ManaType::Colorless)]);
        assert_eq!((r.colorless, r.total()), (1, 1));
        // An open symbol with no way to pay yet asks for nothing.
        let (r, life) = requirement(&shape("{R/G}"), 0, &[]);
        assert_eq!((r, life), (CostReq::default(), 0));
        // The k-th way is for the k-th open symbol, whatever lies between.
        let (r, _) = requirement(
            &shape("{R/G}{1}{G/U}"),
            0,
            &[SymbolPay::Mana(Red), SymbolPay::Mana(ManaType::Blue)],
        );
        assert_eq!((r.generic, r.colored), (1, [0, 1, 0, 1, 0]));
    }

    #[test] // J4, J6
    fn shapes_append_and_report_x_and_taps() {
        let mut s = CostShape {
            mana: shape("{1}{R}"),
            mana_times: None,
            parts: SmallVec::from_elem(CostPart::Tap, 1),
        };
        assert!(s.taps_source() && !s.has_x());
        s.append(&CostShape {
            mana: shape("{X}"),
            mana_times: None,
            parts: SmallVec::from_elem(CostPart::PayLife(Qty::Fixed(1)), 1),
        });
        assert_eq!(s.mana, shape("{1}{R}{X}"));
        assert_eq!(s.parts.len(), 2);
        assert!(s.has_x());
        // "Pay X life" announces X too.
        let life = CostShape {
            mana: ManaShape::new(),
            mana_times: None,
            parts: SmallVec::from_elem(CostPart::PayLife(Qty::X), 1),
        };
        assert!(life.has_x() && !life.taps_source());
        assert_eq!(
            CostShape {
                mana: shape("{W/U}{2}{U/P}"),
                mana_times: None,
                parts: SmallVec::new()
            }
            .open_symbols()
            .count(),
            2
        );
    }

    #[test] // CR 609.4b (the old engine's P12)
    fn any_color_turns_colored_and_hybrid_symbols_into_generic() {
        let turned = |cost: &str| with_any_color(&shape(cost));
        let three = requirement(&turned("{1}{U}{B}"), 0, &[]).0;
        assert_eq!(three, requirement(&shape("{3}"), 0, &[]).0);
        for cost in ["{G/W}", "{2/R}", "{C/W}"] {
            assert_eq!(turned(cost), shape("{1}"), "{cost}");
        }
        for cost in ["{U/P}", "{C}", "{G/W/P}", "{X}", "{2}"] {
            assert_eq!(turned(cost), shape(cost), "{cost}");
        }
    }
}
