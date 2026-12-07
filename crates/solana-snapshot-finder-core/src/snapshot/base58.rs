//! Base58 (Bitcoin alphabet) encoding and decoding of 32-byte values.
//!
//! Matches `solana_hash::Hash`: `FromStr` rejects text longer than
//! `MAX_BASE58_LEN` and decodes with `five8::decode_32`, which succeeds only
//! when the text decodes to exactly 32 bytes; `Display` is the inverse.
//! `crates/agave-parity/tests/hash.rs` checks both directions against `solana-hash`.

/// Decoded size in bytes.
pub(super) const LEN_BYTES: usize = 32;
/// Longest text accepted (`solana_hash::MAX_BASE58_LEN`).
const MAX_LEN_CHARS: usize = 44;
const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const NOT_IN_ALPHABET: u8 = u8::MAX;
const RADIX: u32 = 58;

/// ASCII byte to digit value; `NOT_IN_ALPHABET` for any other byte.
const DIGIT_OF: [u8; 128] = {
    let mut map = [NOT_IN_ALPHABET; 128];
    let mut i = 0;
    while i < ALPHABET.len() {
        map[ALPHABET[i] as usize] = i as u8;
        i += 1;
    }
    map
};

/// Decodes `text` to exactly 32 bytes; `None` for any other input.
pub(super) fn decode_32(text: &str) -> Option<[u8; LEN_BYTES]> {
    if text.len() > MAX_LEN_CHARS {
        return None;
    }
    // Little-endian accumulator: value = sum(acc[i] << 8i), `used` bytes in use.
    let mut acc = [0u8; LEN_BYTES];
    let mut used = 0;
    for byte in text.bytes() {
        let digit = *DIGIT_OF.get(usize::from(byte))?;
        if digit == NOT_IN_ALPHABET {
            return None;
        }
        let mut carry = u32::from(digit);
        for limb in &mut acc[..used] {
            carry += u32::from(*limb) * RADIX;
            *limb = (carry & 0xff) as u8;
            carry >>= 8;
        }
        while carry > 0 {
            *acc.get_mut(used)? = (carry & 0xff) as u8;
            used += 1;
            carry >>= 8;
        }
    }
    let leading_zeros = text.bytes().take_while(|&b| b == ALPHABET[0]).count();
    if leading_zeros + used != LEN_BYTES {
        return None;
    }
    let mut out = [0u8; LEN_BYTES];
    for (dst, src) in out[leading_zeros..]
        .iter_mut()
        .zip(acc[..used].iter().rev())
    {
        *dst = *src;
    }
    Some(out)
}

/// Encodes 32 bytes as base58 text.
pub(super) fn encode_32(bytes: &[u8; LEN_BYTES]) -> String {
    // Little-endian base58 digits of the value.
    let mut digits = [0u8; MAX_LEN_CHARS];
    let mut used = 0;
    for &byte in bytes {
        let mut carry = u32::from(byte);
        for digit in &mut digits[..used] {
            carry += u32::from(*digit) << 8;
            *digit = (carry % RADIX) as u8;
            carry /= RADIX;
        }
        while carry > 0 {
            digits[used] = (carry % RADIX) as u8;
            used += 1;
            carry /= RADIX;
        }
    }
    let leading_zeros = bytes.iter().take_while(|&&b| b == 0).count();
    let mut text = String::with_capacity(leading_zeros + used);
    text.extend(std::iter::repeat_n(char::from(ALPHABET[0]), leading_zeros));
    text.extend(
        digits[..used]
            .iter()
            .rev()
            .map(|&d| char::from(ALPHABET[usize::from(d)])),
    );
    text
}
