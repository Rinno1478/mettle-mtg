//! What abilities remember across resolutions (CR 607.2a, 406.6): the
//! cards a source's ability exiled, by the name its other abilities read
//! them by (plan E4e, decided 5).

use smallvec::SmallVec;

use crate::ids::ObjectId;

/// The links, sorted by `(source, name)`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Links {
    links: Vec<Link>,
}

/// What `source`'s abilities remember under `name`. A source that leaves the
/// battlefield and returns is a new object, with no link (CR 400.7).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Link {
    pub(crate) source: ObjectId,
    pub(crate) name: u8,
    pub(crate) objects: SmallVec<[ObjectId; 2]>,
}

impl Links {
    fn find(&self, source: ObjectId, name: u8) -> Result<usize, usize> {
        self.links
            .binary_search_by_key(&(source, name), |l| (l.source, l.name))
    }

    /// The objects remembered; `None` if nothing was ever remembered under
    /// this name.
    pub(crate) fn get(&self, source: ObjectId, name: u8) -> Option<&[ObjectId]> {
        let i = self.find(source, name).ok()?;
        Some(&self.links[i].objects)
    }

    /// The source of each link, in order (one with two names comes twice).
    pub(crate) fn sources(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.links.iter().map(|l| l.source)
    }

    /// Replaces what is remembered, even with nothing.
    pub(crate) fn set(&mut self, source: ObjectId, name: u8, objects: SmallVec<[ObjectId; 2]>) {
        let link = Link {
            source,
            name,
            objects,
        };
        match self.find(source, name) {
            Ok(i) => self.links[i] = link,
            Err(i) => self.links.insert(i, link),
        }
    }

    /// Adds to what is remembered.
    pub(crate) fn extend(&mut self, source: ObjectId, name: u8, objects: &[ObjectId]) {
        match self.find(source, name) {
            Ok(i) => self.links[i].objects.extend_from_slice(objects),
            Err(i) => self.links.insert(
                i,
                Link {
                    source,
                    name,
                    objects: SmallVec::from_slice(objects),
                },
            ),
        }
    }

    /// Renames `old` to `new` in every link, where the rules keep it the same
    /// card despite a new id (a reversed cast, CR 733.1); otherwise CR 400.7
    /// makes it a new object that nothing remembers.
    pub(crate) fn replace(&mut self, old: ObjectId, new: ObjectId) {
        for link in &mut self.links {
            for object in &mut link.objects {
                if *object == old {
                    *object = new;
                }
            }
        }
    }

    /// Whether `source` remembers `card`, under any name.
    pub(crate) fn holds(&self, source: ObjectId, card: ObjectId) -> bool {
        self.links
            .iter()
            .any(|l| l.source == source && l.objects.contains(&card))
    }

    /// Keeps the links `keep` picks.
    pub(crate) fn retain(&mut self, keep: impl FnMut(&Link) -> bool) {
        self.links.retain(keep);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.links.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use smallvec::smallvec;

    use super::*;

    fn id(index: u32) -> ObjectId {
        ObjectId {
            index,
            generation: 0,
        }
    }

    #[test] // CR 400.7, CR 607.2a
    fn replace_rewrites_every_held_occurrence() {
        let (s, other, old, new, kept) = (id(0), id(1), id(2), id(3), id(4));
        let mut links = Links::default();
        links.set(s, 0, smallvec![old, kept]);
        links.set(other, 1, smallvec![kept, old, old]);
        links.replace(old, new);
        assert_eq!(links.get(s, 0), Some(&[new, kept][..]));
        assert_eq!(links.get(other, 1), Some(&[kept, new, new][..]));
        assert!(!links.holds(s, old) && !links.holds(other, old));
    }

    #[test] // CR 607.2a
    fn a_link_is_replaced_even_with_nothing_and_extended() {
        let (s, other, a, b) = (id(0), id(1), id(2), id(3));
        let mut links = Links::default();
        assert!(links.is_empty() && links.get(s, 0).is_none());
        links.set(s, 0, smallvec![a]);
        links.set(s, 0, smallvec![]);
        assert_eq!(links.get(s, 0), Some(&[][..]));
        assert!(!links.holds(s, a));
        links.extend(s, 1, &[b]);
        links.extend(s, 1, &[b]);
        assert_eq!(links.get(s, 1), Some(&[b, b][..]));
        assert!(links.holds(s, b));
        assert!(!links.holds(other, b));
        // Kept in (source, name) order, whatever order they are made in.
        links.set(other, 0, smallvec![a]);
        links.set(s, 2, smallvec![a]);
        let order: Vec<(ObjectId, u8)> = links.links.iter().map(|l| (l.source, l.name)).collect();
        assert_eq!(order, [(s, 0), (s, 1), (s, 2), (other, 0)]);
        links.retain(|l| l.source == other);
        assert_eq!(links.get(s, 1), None);
        assert_eq!(links.get(other, 0), Some(&[a][..]));
    }
}
