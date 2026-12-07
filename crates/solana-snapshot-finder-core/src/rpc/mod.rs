//! JSON-RPC client for the cluster RPC. Implements `source::ClusterSource`.
//!
//! Request and response shapes mirror Agave `rpc-client` and
//! `rpc-client-types`. No filtering or ranking.

mod client;
mod contact_info;
mod envelope;
mod identity;
mod perf_sample;

pub use client::RpcClient;
