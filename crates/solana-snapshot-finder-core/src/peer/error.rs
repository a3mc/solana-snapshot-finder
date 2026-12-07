//! `reqwest::Error` to `PeerError`.

use crate::source::PeerError;

impl From<reqwest::Error> for PeerError {
    fn from(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            Self::Timeout
        } else {
            Self::Transport(Box::new(err))
        }
    }
}
