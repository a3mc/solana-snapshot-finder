//! `--json`: one ASCII-safe JSON document on stdout.

use std::error::Error as _;
use std::fmt::Write as _;

use serde_json::Value;
use solana_snapshot_finder_core::{Error, Report};

/// `schema_version` of the documents written here without a `Report`.
const SCHEMA_VERSION: u32 = 1;

/// Fields in `Report` declaration order, as the `docs/OUTPUT.md` example.
pub fn report(report: &Report) -> Result<String, serde_json::Error> {
    serde_json::to_string(report).map(|text| ascii(&text))
}

pub fn error(err: &Error) -> String {
    document(err.kind(), &message(err))
}

/// Error document of kind `internal`.
pub fn internal(message: &str) -> String {
    document("internal", message)
}

pub fn interrupted() -> String {
    format!(r#"{{"schema_version":{SCHEMA_VERSION},"outcome":"interrupted"}}"#)
}

fn document(kind: &str, message: &str) -> String {
    let text = format!(
        r#"{{"schema_version":{SCHEMA_VERSION},"outcome":"error","error":{{"kind":{},"message":{}}}}}"#,
        Value::from(kind),
        Value::from(message)
    );
    ascii(&text)
}

/// The error and its sources, joined by `: `.
pub fn message(err: &Error) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        let _ = write!(text, ": {cause}");
        source = cause.source();
    }
    text
}

/// Non-ASCII characters only occur inside JSON strings, where `\uXXXX`
/// (UTF-16, surrogate pairs above U+FFFF) is equivalent.
fn ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                let _ = write!(out, "\\u{unit:04x}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn escapes_non_ascii_inside_strings() {
        let path = "/mnt/l\u{e9}dger/\u{1f600}";
        let text = ascii(&json!({ "file": path }).to_string());
        assert!(text.is_ascii());
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back["file"], path);
    }

    #[test]
    fn interrupted_document() {
        let value: Value = serde_json::from_str(&interrupted()).unwrap();
        assert_eq!(value["outcome"], "interrupted");
    }
}
