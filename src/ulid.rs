//! Minimal ULID generator (Crockford base32, 26 chars) so that IDs created by
//! Mixer Application MIDI look exactly like the IDs created by the original MIDI Mixer
//! (which uses the `ulid` npm package).

use std::time::{SystemTime, UNIX_EPOCH};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Generate a new ULID based on the current time and random bytes.
pub fn new_ulid() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
        & ((1u64 << 48) - 1);

    let mut bytes = [0u8; 16];
    bytes[0] = ((ms >> 40) & 0xff) as u8;
    bytes[1] = ((ms >> 32) & 0xff) as u8;
    bytes[2] = ((ms >> 24) & 0xff) as u8;
    bytes[3] = ((ms >> 16) & 0xff) as u8;
    bytes[4] = ((ms >> 8) & 0xff) as u8;
    bytes[5] = (ms & 0xff) as u8;
    let r = uuid::Uuid::new_v4();
    bytes[6..16].copy_from_slice(&r.as_bytes()[..10]);

    encode(&bytes)
}

/// Encode 16 bytes as a 26 character Crockford base32 ULID.
pub fn encode(bytes: &[u8; 16]) -> String {
    let mut out = String::with_capacity(26);
    // 128 bits -> 26 groups of 5 bits (130 bits, with two leading zero bits).
    let mut value = 0u128;
    for b in bytes {
        value = (value << 8) | (*b as u128);
    }
    // The 2 leading zero bits make the first character always 0..7.
    for i in (0..26).rev() {
        let idx = ((value >> (5 * i)) & 0x1f) as usize;
        out.push(ALPHABET[idx] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ulid_format() {
        let id = new_ulid();
        assert_eq!(id.len(), 26);
        assert!(id.chars().all(|c| ALPHABET.contains(&(c as u8))));
        assert!(id.starts_with('0'));
        let id2 = new_ulid();
        assert_ne!(id, id2);
    }

    #[test]
    fn encode_known_value() {
        // ULID timestamp 0, random all zero -> all '0'
        assert_eq!(encode(&[0u8; 16]), "00000000000000000000000000");
        // First byte 0x80 -> top bit set: first char = 0b00100 = '4'
        let mut b = [0u8; 16];
        b[0] = 0x80;
        assert!(encode(&b).starts_with("4"));
    }
}
