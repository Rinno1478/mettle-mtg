//! The card pool and its name tables.

use std::collections::BTreeMap;

use super::{CardDef, CardInput, Unsupported, lower};
use crate::ids::{DefId, NameId};

/// An interning table: card names and subtypes each get one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Table {
    strings: Vec<String>,
    index: BTreeMap<String, u32>,
}

impl Table {
    fn intern(&mut self, s: &str) -> u32 {
        if let Some(i) = self.index.get(s) {
            return *i;
        }
        let i = u32::try_from(self.strings.len()).unwrap_or(u32::MAX);
        self.strings.push(s.to_owned());
        self.index.insert(s.to_owned(), i);
        i
    }

    fn get(&self, i: u32) -> &str {
        self.strings.get(i as usize).map_or("", String::as_str)
    }
}

/// The pool's name and subtype tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Names {
    names: Table,
    subtypes: Table,
}

impl Names {
    pub(crate) fn name(&mut self, s: &str) -> NameId {
        NameId(self.names.intern(s))
    }

    pub(crate) fn subtype(&mut self, s: &str) -> u32 {
        self.subtypes.intern(s)
    }
}

/// Compiled definitions, indexed by [`DefId`] (the order of the inputs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPool {
    defs: Vec<CardDef>,
    names: Names,
    by_name: BTreeMap<String, DefId>,
}

impl CardPool {
    pub fn from_inputs(inputs: &[CardInput]) -> Result<CardPool, Unsupported> {
        let mut names = Names::default();
        let mut defs = Vec::with_capacity(inputs.len());
        let mut by_name = BTreeMap::new();
        for input in inputs {
            let def = lower(input, &mut names)?;
            let name = input.faces.first().map_or("", |f| f.name.as_str());
            let id = DefId(u32::try_from(defs.len()).unwrap_or(u32::MAX));
            if by_name.insert(name.to_owned(), id).is_some() {
                return Err(Unsupported {
                    name: name.to_owned(),
                    reason: "duplicate card name".into(),
                });
            }
            defs.push(def);
        }
        Ok(CardPool {
            defs,
            names,
            by_name,
        })
    }

    pub fn get(&self, def: DefId) -> &CardDef {
        &self.defs[def.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    pub fn name(&self, id: NameId) -> &str {
        self.names.names.get(id.0)
    }

    /// The front face's name.
    pub fn card_name(&self, def: DefId) -> &str {
        self.name(self.get(def).front().name())
    }

    pub fn by_name(&self, name: &str) -> Option<DefId> {
        self.by_name.get(name).copied()
    }

    /// Definitions a player may name (decided 11): all of them, in DefId order.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used by Task 5: choosing a card name")
    )]
    pub(crate) fn nameable(&self) -> impl Iterator<Item = DefId> + '_ {
        (0..self.defs.len()).map(|i| DefId(u32::try_from(i).unwrap_or(u32::MAX)))
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::DefId;
    use crate::testing::e3;

    #[test] // decided 11
    fn nameable_lists_every_definition_in_order() {
        let ids: Vec<DefId> = e3().nameable().collect();
        assert_eq!(ids, (0..42).map(DefId).collect::<Vec<_>>());
    }
}
