//! Agreement count for `--min-agreement`.

use super::candidate::Candidate;
use crate::snapshot::FullSnapshotArchive;

/// Candidates serving a full archive with the slot and hash of `chosen`, in
/// any format. The candidate that serves `chosen` is counted.
pub fn peers_serving(candidates: &[Candidate], chosen: &FullSnapshotArchive) -> usize {
    candidates
        .iter()
        .filter(|c| c.full().slot() == chosen.slot() && c.full().hash() == chosen.hash())
        .count()
}

#[cfg(test)]
mod tests {
    use super::super::candidate::fixture::*;
    use super::*;

    #[test]
    fn counts_same_slot_and_hash_in_any_format() {
        let chosen = full(1000, &hash(1));
        let lz4 = chosen.replace("tar.zst", "tar.lz4");
        let candidates = [
            candidate("a", &chosen, None),
            candidate("b", &lz4, None),
            candidate("c", &full(1000, &hash(2)), None),
            candidate("d", &full(999, &hash(1)), None),
        ];
        assert_eq!(peers_serving(&candidates, &chosen.parse().unwrap()), 2);
    }
}
