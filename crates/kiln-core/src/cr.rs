//! Comprehensive Rules references used by the core.

use kiln_types::cr::CrRef;

/// CR 103.5: mulligans.
#[allow(
    dead_code,
    reason = "used by the turn and priority code in later E1 tasks"
)]
pub(crate) const MULLIGAN: CrRef = CrRef::from_parts(103, Some(5), None);
/// CR 117.1: priority.
#[allow(
    dead_code,
    reason = "used by the turn and priority code in later E1 tasks"
)]
pub(crate) const PRIORITY: CrRef = CrRef::from_parts(117, Some(1), None);
/// CR 514.1: cleanup-step discard to maximum hand size.
#[allow(
    dead_code,
    reason = "used by the turn and priority code in later E1 tasks"
)]
pub(crate) const CLEANUP_DISCARD: CrRef = CrRef::from_parts(514, Some(1), None);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cr_constants_are_real_references() {
        for (c, text) in [
            (MULLIGAN, "103.5"),
            (PRIORITY, "117.1"),
            (CLEANUP_DISCARD, "514.1"),
        ] {
            assert_eq!(text.parse::<CrRef>().ok(), Some(c));
            assert_eq!(c.to_string(), text);
        }
    }
}
