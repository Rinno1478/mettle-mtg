//! What remains to be paid of a mana cost (CR 202.1a), by kind of symbol.
//! The meaning of each function is the old engine's `mana.rs:35-89`.

use mettle_types::{ManaCost, ManaSymbol};
use smallvec::SmallVec;

use crate::card::ManaType;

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

#[cfg(test)]
mod tests {
    use super::*;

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
