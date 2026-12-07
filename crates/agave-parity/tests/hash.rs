//! `SnapshotHash` parses and prints exactly as Agave's `solana_hash::Hash`.
//!
//! Every input goes through both parsers; results must be identical
//! (accept/reject, decoded bytes, printed text). Inputs are deterministic.

use std::str::FromStr;

use solana_hash::Hash;
use solana_snapshot_finder_core::SnapshotHash;

const RANDOM_HASHES: usize = 20_000;
const RANDOM_STRINGS: usize = 50_000;
const MAX_RANDOM_LEN_CHARS: usize = 48;
/// Base58 alphabet plus characters Agave's regex or decoder rejects.
const CHARSET: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz0OIl!-.";

/// xorshift64 with a fixed seed.
struct Xorshift(u64);

impl Xorshift {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes_32(&mut self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for chunk in out.chunks_mut(8) {
            chunk.copy_from_slice(&self.next().to_le_bytes());
        }
        out
    }

    const fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Asserts both parsers agree on `text`.
fn assert_same(text: &str) {
    let ours = SnapshotHash::from_str(text);
    let agave = Hash::from_str(text);
    match (&ours, &agave) {
        (Ok(o), Ok(a)) => {
            assert_eq!(o.to_bytes(), a.to_bytes(), "bytes differ for {text:?}");
            assert_eq!(o.to_string(), a.to_string(), "text differs for {text:?}");
        }
        (Err(_), Err(_)) => {}
        _ => panic!(
            "{text:?}: ours ok={} agave ok={}",
            ours.is_ok(),
            agave.is_ok()
        ),
    }
}

/// Valid hashes: every value Agave prints parses back identically, including
/// every count of leading zero bytes.
#[test]
fn valid_hashes_round_trip_like_agave() {
    let mut rng = Xorshift(0x9e37_79b9_7f4a_7c15);
    let mut values = vec![[0u8; 32], [0xff; 32]];
    for zeros in 0..=32 {
        let mut v = rng.bytes_32();
        v[..zeros].fill(0);
        values.push(v);
    }
    values.extend((0..RANDOM_HASHES).map(|_| rng.bytes_32()));

    for bytes in values {
        let text = Hash::from(bytes).to_string();
        let ours: SnapshotHash = text.parse().unwrap();
        assert_eq!(ours.to_bytes(), bytes);
        assert_eq!(ours.to_string(), text);
    }
}

/// Near-misses of valid hashes: one character changed, removed, or added.
#[test]
fn mutated_hashes_match_agave() {
    let mut rng = Xorshift(0xd1b5_4a32_d192_ed03);
    for _ in 0..2_000 {
        let text = Hash::from(rng.bytes_32()).to_string();
        let pos = rng.below(text.len());
        let mut replaced = text.clone().into_bytes();
        replaced[pos] = CHARSET[rng.below(CHARSET.len())];
        assert_same(&String::from_utf8(replaced).unwrap());
        assert_same(&text[1..]);
        assert_same(&text[..text.len() - 1]);
        assert_same(&format!("1{text}"));
        assert_same(&format!("{text}z"));
    }
}

/// Arbitrary strings of length 0-48 over base58 and invalid characters.
#[test]
fn random_strings_match_agave() {
    let mut rng = Xorshift(0x2545_f491_4f6c_dd1d);
    for _ in 0..RANDOM_STRINGS {
        let len = rng.below(MAX_RANDOM_LEN_CHARS + 1);
        let text: String = (0..len)
            .map(|_| char::from(CHARSET[rng.below(CHARSET.len())]))
            .collect();
        assert_same(&text);
    }
    for len in 0..=MAX_RANDOM_LEN_CHARS {
        assert_same(&"1".repeat(len));
        assert_same(&"z".repeat(len));
    }
}
