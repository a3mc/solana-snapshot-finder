//! `getIdentity` result: Agave `RpcIdentity` (`rpc-client-types/src/response.rs`).

use serde::Deserialize;

#[derive(Deserialize)]
pub struct RpcIdentity {
    pub identity: String,
}
