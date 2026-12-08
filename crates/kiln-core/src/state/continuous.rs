//! Continuous effects (CR 611). For now only the timestamp counter.

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Continuous {
    timestamp: u64,
}

impl Continuous {
    /// CR 613.7d: timestamps are handed out in increasing order, from 1.
    pub(crate) fn next_timestamp(&mut self) -> u64 {
        self.timestamp += 1;
        self.timestamp
    }
}
