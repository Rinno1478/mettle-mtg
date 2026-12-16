//! The card pool and its name tables.

use std::collections::BTreeMap;

use mettle_cards::ir::TokenSpec;

use super::tokens::token_def_input;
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
    /// The token forms the cards use, in first-use order (decided 7): the
    /// i-th is the definition `token_base + i`.
    tokens: Vec<TokenSpec>,
    /// The DefId of the first token definition: the number of inputs.
    token_base: u32,
}

impl Names {
    pub(crate) fn name(&mut self, s: &str) -> NameId {
        NameId(self.names.intern(s))
    }

    pub(crate) fn subtype(&mut self, s: &str) -> u32 {
        self.subtypes.intern(s)
    }

    /// The definition of the token `spec` makes (decided 7): the same form
    /// is one definition, numbered after the inputs in first-use order. The
    /// pool makes the definition once the inputs are lowered.
    pub(crate) fn token(&mut self, spec: &TokenSpec) -> DefId {
        let i = self
            .tokens
            .iter()
            .position(|t| t == spec)
            .unwrap_or_else(|| {
                self.tokens.push(spec.clone());
                self.tokens.len() - 1
            });
        DefId(
            self.token_base
                .saturating_add(u32::try_from(i).unwrap_or(u32::MAX)),
        )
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
        let mut names = Names {
            token_base: u32::try_from(inputs.len()).unwrap_or(u32::MAX),
            ..Names::default()
        };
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
        // Decided 7: after the inputs, the tokens they create (lowered like
        // any card; a token makes no token).
        let mut made = 0;
        while let Some(spec) = names.tokens.get(made).cloned() {
            made += 1;
            let unsupported = |reason: &str| Unsupported {
                name: format!("{spec:?}"),
                reason: reason.to_owned(),
            };
            let input = token_def_input(&spec).ok_or_else(|| unsupported("no such token"))?;
            let mut def = lower(&input, &mut names)?;
            def.token = true;
            let name = input.faces.first().map_or("", |f| f.name.as_str());
            let id = DefId(u32::try_from(defs.len()).unwrap_or(u32::MAX));
            // A name a card has keeps that card; two token forms with one
            // name keep the first.
            by_name.entry(name.to_owned()).or_insert(id);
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

    /// The definition `def`, if the pool has one.
    pub(crate) fn find(&self, def: DefId) -> Option<&CardDef> {
        self.defs.get(def.0 as usize)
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

    /// Definitions a player may name (decided 11): all the cards, in DefId
    /// order; a token's name is no card name (CR 201.4, decided 7).
    pub(crate) fn nameable(&self) -> impl Iterator<Item = DefId> + '_ {
        self.defs
            .iter()
            .enumerate()
            .filter(|(_, def)| !def.is_token())
            .map(|(i, _)| DefId(u32::try_from(i).unwrap_or(u32::MAX)))
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::DefId;
    use crate::testing::{def_a, e3, e4a};

    #[test] // decided 11
    fn nameable_lists_every_definition_in_order() {
        let ids: Vec<DefId> = e3().nameable().collect();
        assert_eq!(ids, (0..44).map(DefId).collect::<Vec<_>>());
    }

    #[test] // decided 7, decided 2
    fn token_defs_follow_the_inputs_in_first_use_order() {
        let pool = e4a();
        assert_eq!(pool.len(), 92);
        let names: Vec<&str> = (89..92).map(|i| pool.card_name(DefId(i))).collect();
        assert_eq!(names, ["Treasure", "Clue", "Beast Token"]);
        for i in 0..92 {
            assert_eq!(pool.get(DefId(i)).is_token(), i >= 89, "{i}");
        }
        for (maker, token) in [
            ("Test Treasure Maker", 89),
            ("Test Clue Maker", 90),
            ("Test Beast Gift", 91),
        ] {
            assert_eq!(pool.get(def_a(maker)).creates(), [DefId(token)], "{maker}");
        }
        assert!(pool.get(def_a("Test Bear")).creates().is_empty());
        assert_eq!(pool.by_name("Treasure"), Some(DefId(89)));
    }

    #[test] // CR 201.4
    fn tokens_are_not_nameable() {
        let pool = e4a();
        let named: Vec<DefId> = pool.nameable().collect();
        assert_eq!(named, (0..89).map(DefId).collect::<Vec<_>>());
    }
}
