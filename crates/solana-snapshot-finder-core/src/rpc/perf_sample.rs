//! `getRecentPerformanceSamples` element: the fields of Agave
//! `RpcPerfSample` (`rpc-client-types/src/response.rs`) that slot time uses.

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcPerfSample {
    num_slots: u64,
    sample_period_secs: u16,
}

impl RpcPerfSample {
    /// `(num_slots, sample_period_secs)`, the input of `SlotTime::from_samples`.
    pub fn slots_and_secs(&self) -> (u64, u64) {
        (self.num_slots, u64::from(self.sample_period_secs))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Agave `rpc_perf_sample_deserialize_old`: no `numNonVoteTransactions`.
    #[test]
    fn parses_sample_without_non_vote_count() {
        let value = json!({
            "slot": 424,
            "numTransactions": 2597,
            "numSlots": 2783,
            "samplePeriodSecs": 398,
        });
        let sample: RpcPerfSample = serde_json::from_value(value).unwrap();
        assert_eq!(sample.slots_and_secs(), (2783, 398));
    }

    /// Agave `rpc_perf_sample_serializes_num_non_vote_transactions` output.
    #[test]
    fn parses_sample_with_non_vote_count() {
        let value = json!({
            "slot": 1286,
            "numTransactions": 1732,
            "numNonVoteTransactions": 757,
            "numSlots": 393,
            "samplePeriodSecs": 197,
        });
        let sample: RpcPerfSample = serde_json::from_value(value).unwrap();
        assert_eq!(sample.slots_and_secs(), (393, 197));
    }
}
