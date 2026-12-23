//! Bytes as text, for the JSON that the engine and the backend exchange.

use crate::tachyon::Error;

pub fn encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Exactly 32 bytes. Only digits count: the standard library would also take a
/// sign, so two texts could stand for one key.
pub fn decode(text: &str) -> Result<[u8; 32], Error> {
    if text.len() != 64 || !text.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return Err("expected 64 hex digits".into());
    }
    let mut bytes = [0; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)?;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_survive_the_round_trip() {
        let bytes = std::array::from_fn(|index| index as u8 * 8);
        assert_eq!(decode(&encode(&bytes)).unwrap(), bytes);
    }

    #[test]
    fn anything_but_64_digits_is_refused() {
        let signs = "+f".repeat(32);
        let accents = "é".repeat(32);
        for text in ["", "zz", &"0".repeat(63), &"0".repeat(65), &signs, &accents] {
            assert!(decode(text).is_err(), "{text}");
        }
    }
}
