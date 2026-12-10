//! Card-specific procedures, looked up by name (decided 13, design §5.3), so
//! no card name enters the core's enums. Task 9 registers the first two.

/// The registered names, sorted; an [`EscapeId`] is an index into it.
const NAMES: &[&str] = &[];

/// A registered card-specific procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct EscapeId(pub(crate) u8);

/// The procedure registered under `name`, if any.
pub(crate) fn lookup(name: &str) -> Option<EscapeId> {
    let i = NAMES.binary_search(&name).ok()?;
    u8::try_from(i).ok().map(EscapeId)
}

#[cfg(test)]
mod tests {
    use super::lookup;

    #[test] // decided 13: nothing is registered before Task 9
    fn unknown_names_have_no_procedure() {
        assert_eq!(lookup("doomsday"), None);
        assert_eq!(lookup(""), None);
    }
}
