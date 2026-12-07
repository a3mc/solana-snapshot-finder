//! `Slot`.

use std::fmt;

/// A slot number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(transparent)]
pub struct Slot(u64);

impl Slot {
    /// Wraps a slot number.
    pub const fn new(slot: u64) -> Self {
        Self(slot)
    }

    /// The slot number.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Slots from `earlier` to `self`; 0 when `earlier` is not before `self`.
    pub(crate) const fn slots_after(self, earlier: Self) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_as_plain_number() {
        assert_eq!(Slot::new(318_442_917).to_string(), "318442917");
    }

    #[test]
    fn slots_after_saturates() {
        assert_eq!(Slot::new(100).slots_after(Slot::new(60)), 40);
        assert_eq!(Slot::new(60).slots_after(Slot::new(100)), 0);
    }
}
