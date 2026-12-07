//! JSON-RPC 2.0 request body and response envelope, as Agave
//! `rpc-client-types/src/request.rs` `build_request_json`.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::source::ClusterSourceError;

pub fn request_body(method: &str, params: Value) -> Vec<u8> {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    })
    .to_string()
    .into_bytes()
}

#[derive(Deserialize)]
struct Response<T> {
    result: Option<T>,
    error: Option<ErrorObject>,
}

#[derive(Deserialize)]
struct ErrorObject {
    code: i64,
    message: String,
}

#[derive(Debug, thiserror::Error)]
#[error("response holds neither `result` nor `error`")]
struct MissingResult;

/// Parses a response body. A body that is not a JSON-RPC response is
/// reported as the HTTP status when that status is not 2xx.
pub fn parse_response<T: DeserializeOwned>(
    status: u16,
    body: &[u8],
) -> Result<T, ClusterSourceError> {
    let response: Response<T> = match serde_json::from_slice(body) {
        Ok(response) => response,
        Err(_) if !(200..300).contains(&status) => {
            return Err(ClusterSourceError::HttpStatus(status));
        }
        Err(err) => return Err(ClusterSourceError::InvalidResponse(Box::new(err))),
    };
    match (response.result, response.error) {
        (_, Some(ErrorObject { code, message })) => Err(ClusterSourceError::Rpc { code, message }),
        (Some(result), None) => Ok(result),
        (None, None) => Err(ClusterSourceError::InvalidResponse(Box::new(MissingResult))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_body_matches_agave_shape() {
        let body = request_body("getSlot", json!([{"commitment": "finalized"}]));
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            value,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "getSlot",
                "params": [{"commitment": "finalized"}],
            })
        );
    }

    #[test]
    fn parses_error_object() {
        let body = br#"{"jsonrpc":"2.0","error":{"code":-32602,"message":"Invalid limit; max 720"},"id":1}"#;
        let err = parse_response::<u64>(200, body).unwrap_err();
        assert!(
            matches!(err, ClusterSourceError::Rpc { code: -32602, ref message } if message == "Invalid limit; max 720")
        );
    }

    #[test]
    fn non_json_body_reports_status() {
        let err = parse_response::<u64>(429, b"Too Many Requests").unwrap_err();
        assert!(matches!(err, ClusterSourceError::HttpStatus(429)));
        let err = parse_response::<u64>(200, b"<html>").unwrap_err();
        assert!(matches!(err, ClusterSourceError::InvalidResponse(_)));
    }

    #[test]
    fn missing_result_is_invalid() {
        let err = parse_response::<u64>(200, br#"{"jsonrpc":"2.0","id":1}"#).unwrap_err();
        assert!(matches!(err, ClusterSourceError::InvalidResponse(_)));
    }
}
