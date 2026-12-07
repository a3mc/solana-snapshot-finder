//! HTTP client for snapshot-serving nodes. Implements `source::PeerClient`.
//!
//! Endpoints and responses mirror Agave `rpc/src/rpc_service.rs`. Does not
//! choose peers.

mod client;
mod download;
mod error;
mod probe;
mod speed_test;

pub use client::HttpPeerClient;
