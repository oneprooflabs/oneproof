//! A block in a file, with the payments' own proofs beside it, so that anyone
//! can repeat the comparison without proving the payments again.
//!
//! | Bytes | What |
//! | --- | --- |
//! | 8 | `oneproof` |
//! | 4 | Format version, little-endian |
//! | 4 | Payments, little-endian |
//! | the rest | The block, then every payment with its own proof |
//!
//! Bundles use Tachyon's own encoding, which says where each one ends.

use std::collections::BTreeSet;
use std::path::Path;

use crate::tachyon::{Block, Error, MAX_BLOCK_PAYMENTS, Payment};

const MAGIC: &[u8; 8] = b"oneproof";
const VERSION: u32 = 1;

pub fn save(path: &Path, block: &Block, payments: &[Payment]) -> Result<(), Error> {
    Ok(std::fs::write(path, encode(block, payments)?)?)
}

pub fn load(path: &Path) -> Result<(Block, Vec<Payment>), Error> {
    decode(&std::fs::read(path)?)
}

fn encode(block: &Block, payments: &[Payment]) -> Result<Vec<u8>, Error> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend(VERSION.to_le_bytes());
    bytes.extend(u32::try_from(payments.len())?.to_le_bytes());
    block.write(&mut bytes)?;
    for payment in payments {
        payment.write(&mut bytes)?;
    }
    Ok(bytes)
}

/// Read a block and its payments, which have to be the same transactions. This
/// checks the encoding only: nothing is verified yet.
fn decode(bytes: &[u8]) -> Result<(Block, Vec<Payment>), Error> {
    let bytes = bytes.strip_prefix(MAGIC).ok_or("not a Oneproof block")?;
    let (version, bytes) = number(bytes)?;
    if version != VERSION {
        return Err(format!("block format {version} is not supported").into());
    }
    let (count, mut bytes) = number(bytes)?;
    let count = usize::try_from(count)?;
    if !(1..=MAX_BLOCK_PAYMENTS).contains(&count) {
        return Err(format!("a block cannot hold {count} payments").into());
    }
    let block = Block::read(&mut bytes)?;
    let payments = (0..count)
        .map(|_| Payment::read(&mut bytes))
        .collect::<Result<Vec<_>, _>>()?;
    if !bytes.is_empty() {
        return Err("the file goes on after the last payment".into());
    }
    let separate: BTreeSet<_> = payments.iter().map(|payment| payment.txid).collect();
    if separate.len() != count || separate != block.txids() {
        return Err("the block and the separate proofs are for different payments".into());
    }
    Ok((block, payments))
}

fn number(bytes: &[u8]) -> Result<(u32, &[u8]), Error> {
    let (number, rest) = bytes.split_first_chunk().ok_or("the file is cut short")?;
    Ok((u32::from_le_bytes(*number), rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tachyon::{self, FIXTURE};

    #[test]
    fn a_saved_block_verifies_and_saves_the_same() {
        let app = tachyon::test_app();
        let rng = &mut tachyon::new_rng();
        let (block, payments) = decode(FIXTURE).unwrap();
        block.verify(rng, app).unwrap();
        for payment in &payments {
            payment.verify(rng, app).unwrap();
        }
        assert_eq!(encode(&block, &payments).unwrap(), FIXTURE);
    }

    #[test]
    fn a_file_of_the_wrong_length_is_refused() {
        for end in (0..FIXTURE.len()).step_by(61).chain([FIXTURE.len() - 1]) {
            assert!(decode(&FIXTURE[..end]).is_err(), "cut at {end}");
        }
        assert!(decode(&[FIXTURE, &[0]].concat()).is_err());
    }

    #[test]
    fn a_file_from_elsewhere_is_refused() {
        let error = |at: usize, byte: u8| {
            let mut bytes = FIXTURE.to_vec();
            bytes[at] = byte;
            decode(&bytes).err().unwrap().to_string()
        };
        assert!(error(0, b'O').contains("not a Oneproof block"));
        assert!(error(8, 2).contains("format 2"));
        assert!(error(12, 0).contains("0 payments"));
    }

    #[test]
    fn the_separate_proofs_must_be_for_the_same_payments() {
        let (block, mut payments) = decode(FIXTURE).unwrap();
        payments.swap(0, 1);
        decode(&encode(&block, &payments).unwrap()).unwrap();
        let mut wire = Vec::new();
        payments[0].write(&mut wire).unwrap();
        payments[1] = Payment::read(&mut &wire[..]).unwrap();
        assert!(decode(&encode(&block, &payments).unwrap()).is_err());
    }
}
