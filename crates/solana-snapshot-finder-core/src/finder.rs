//! `Finder`: builds the HTTP adapters from `Config` and runs the search.

use crate::config::Config;
use crate::error::Error;
use crate::peer::HttpPeerClient;
use crate::pipeline::search;
use crate::progress::Progress;
use crate::report::Report;
use crate::rpc::RpcClient;

/// Runs searches with one `Config`.
#[derive(Debug, Clone)]
pub struct Finder {
    config: Config,
}

impl Finder {
    /// Finder for `config`.
    pub const fn new(config: Config) -> Self {
        Self { config }
    }

    /// One search. Dropping the future stops it and removes any `.partial`
    /// file of a download in progress.
    pub async fn run(&self, progress: &impl Progress) -> Result<Report, Error> {
        let http = reqwest::Client::builder()
            .build()
            .map_err(|err| Error::Internal {
                context: "cluster RPC HTTP client",
                source: Box::new(err),
            })?;
        let clusters: Vec<(String, RpcClient)> = self
            .config
            .rpc_url_list()
            .into_iter()
            .map(|url| {
                let client = RpcClient::new(
                    http.clone(),
                    url.clone(),
                    self.config.rpc_timeout_duration(),
                );
                (url, client)
            })
            .collect();
        let peers =
            HttpPeerClient::new(self.config.probe_timeout_duration(), self.config.max_rate())
                .map_err(|err| Error::Internal {
                    context: "peer HTTP client",
                    source: Box::new(err),
                })?;
        search(&clusters, &peers, &self.config.search_settings(), progress).await
    }
}
