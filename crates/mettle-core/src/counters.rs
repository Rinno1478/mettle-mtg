//! Counters (CR 122): the kinds, as an open set of ids with a table of names
//! (design 5.7). The counters on an object live in the object (decided 6).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::events::Event;
use crate::game::Game;
use crate::ids::ObjectId;
use crate::state::ZoneId;

/// A kind of counter (CR 122.1): an id into the table of names. The ids run
/// in the order of the card IR's `CounterKind`, so sorting by kind is the old
/// engine's table order (+1/+1 before -1/-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CounterKind(u16);

/// The names of the kinds, indexed by id: the IR's serde names.
/// The wire form is the IR's name, never the id (design 5.7).
impl Serialize for CounterKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for CounterKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        mettle_cards::ir::CounterKind::deserialize(deserializer).map(CounterKind::of_ir)
    }
}

const NAMES: [&str; 9] = [
    "+1/+1", "-1/-1", "charge", "loyalty", "age", "luck", "wish", "chorus", "time",
];

impl CounterKind {
    /// CR 122.1a: a +1/+1 counter.
    pub const PLUS_ONE: CounterKind = CounterKind(0);
    /// CR 122.1a: a -1/-1 counter.
    pub const MINUS_ONE: CounterKind = CounterKind(1);
    pub const CHARGE: CounterKind = CounterKind(2);

    /// The name of the kind, as the card IR writes it.
    pub fn name(self) -> &'static str {
        NAMES.get(usize::from(self.0)).copied().unwrap_or("unknown")
    }

    /// The kind the card IR names.
    pub(crate) fn of_ir(k: mettle_cards::ir::CounterKind) -> CounterKind {
        use mettle_cards::ir::CounterKind as Ir;
        CounterKind(match k {
            Ir::PlusOne => 0,
            Ir::MinusOne => 1,
            Ir::Charge => 2,
            Ir::Loyalty => 3,
            Ir::Age => 4,
            Ir::Luck => 5,
            Ir::Wish => 6,
            Ir::Chorus => 7,
            Ir::Time => 8,
        })
    }
}

impl Game {
    /// CR 122.1: puts `n` counters of kind `k` on the permanent `id`. Only a
    /// permanent can have counters (decided 6); `CountersPut` is logged only
    /// when some are put (K7).
    pub(crate) fn put_counters(&mut self, id: ObjectId, k: CounterKind, n: u32) {
        if n == 0 || self.state().zone_of(id) != Some(ZoneId::Battlefield) {
            return;
        }
        self.state_mut().add_counters(id, k, n);
        self.log(Event::CountersPut {
            object: id,
            counter: k,
            amount: n,
        });
    }

    /// CR 609.3: removes as many as `n` counters of kind `k` from `id` as
    /// there are, and returns how many; `CountersRemoved` is logged only when
    /// some are removed (K7).
    pub(crate) fn take_counters(&mut self, id: ObjectId, k: CounterKind, n: u32) -> u32 {
        let removed = self.state_mut().remove_counters(id, k, n);
        if removed > 0 {
            self.log(Event::CountersRemoved {
                object: id,
                counter: k,
                amount: removed,
            });
        }
        removed
    }

    /// CR 704.5q: the permanents with both +1/+1 and -1/-1 counters, in
    /// battlefield order, with how many of each go.
    pub(crate) fn counter_pairs(&self) -> Vec<(ObjectId, u32)> {
        self.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter_map(|&id| {
                let o = self.state().object(id)?;
                let n = o
                    .counter(CounterKind::PLUS_ONE)
                    .min(o.counter(CounterKind::MINUS_ONE));
                (n > 0).then_some((id, n))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mettle_cards::ir::CounterKind as Ir;

    #[test] // CR 122.1: the names and order are the IR's, in its own serde
    fn kinds_have_the_names_and_order_of_the_ir() {
        use serde::de::IntoDeserializer;
        let all = [
            Ir::PlusOne,
            Ir::MinusOne,
            Ir::Charge,
            Ir::Loyalty,
            Ir::Age,
            Ir::Luck,
            Ir::Wish,
            Ir::Chorus,
            Ir::Time,
        ];
        let kinds: Vec<CounterKind> = all.iter().map(|k| CounterKind::of_ir(*k)).collect();
        assert!(kinds.windows(2).all(|w| w[0] < w[1]));
        for (k, ir) in kinds.iter().zip(all) {
            // The name, read by the IR's serde, is the IR kind it came from.
            let back = Ir::deserialize(
                IntoDeserializer::<serde::de::value::Error>::into_deserializer(k.name()),
            );
            assert_eq!(back, Ok(ir), "{}", k.name());
            // And ours reads the same name.
            let ours = CounterKind::deserialize(
                IntoDeserializer::<serde::de::value::Error>::into_deserializer(k.name()),
            );
            assert_eq!(ours, Ok(*k));
        }
        assert_eq!(CounterKind::of_ir(Ir::PlusOne), CounterKind::PLUS_ONE);
        assert_eq!(CounterKind::of_ir(Ir::MinusOne), CounterKind::MINUS_ONE);
        assert_eq!(CounterKind::of_ir(Ir::Charge), CounterKind::CHARGE);
    }

    #[test] // design 5.7: the wire form is the name; an unknown name is refused
    fn an_unknown_name_is_refused() {
        use serde::de::IntoDeserializer;
        use serde::de::value::{Error, StrDeserializer};
        let bad: StrDeserializer<'_, Error> = "no such counter".into_deserializer();
        assert!(CounterKind::deserialize(bad).is_err());
    }
}
