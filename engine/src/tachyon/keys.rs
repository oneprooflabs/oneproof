//! Wallet keys and the notes they own.

use ragu::udon::field::Field as _;
use rand::rngs::StdRng;
use zcash_tachyon::{
    Note,
    keys::{ProofAuthorizingKey, private::SpendingKey},
    note, nullifier,
    pasta::Fp,
    value,
};

use super::{Error, field};

/// A wallet's keys. The demo server holds these for every player.
#[derive(Clone)]
pub struct Keys {
    bytes: [u8; 32],
    pub(super) sk: SpendingKey,
    pub(super) pak: ProofAuthorizingKey,
}

impl Keys {
    pub fn random(rng: &mut StdRng) -> Self {
        let mut bytes = [0; 32];
        rand::Rng::fill_bytes(rng, &mut bytes);
        Self::from_bytes(bytes)
    }

    /// Any 32 bytes are a spending key.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        let sk = SpendingKey::from(bytes);
        Self {
            bytes,
            sk,
            pak: sk.derive_proof_private(),
        }
    }

    pub fn to_bytes(&self) -> [u8; 32] {
        self.bytes
    }

    /// Rebuild one of this wallet's notes from what [`secrets`] returned.
    pub fn restore(&self, amount: u64, [psi, rcm]: [[u8; 32]; 2]) -> Result<Note, Error> {
        Ok(Note {
            pk: self.sk.derive_payment_key(),
            value: value::Positive::try_from(amount).map_err(|e| format!("{e:?}"))?,
            psi: field(psi)?.into(),
            rcm: field(rcm)?.into(),
        })
    }

    pub fn note(&self, rng: &mut StdRng, amount: u64) -> Result<Note, Error> {
        Ok(Note {
            pk: self.sk.derive_payment_key(),
            value: value::Positive::try_from(amount).map_err(|e| format!("{e:?}"))?,
            psi: nullifier::Trapdoor::random(rng),
            rcm: note::CommitmentTrapdoor::random(rng),
        })
    }
}

/// The two random values that, with the owner's key and the amount, are a note.
pub fn secrets(note: &Note) -> [[u8; 32]; 2] {
    [Fp::from(note.psi).to_bytes(), Fp::from(note.rcm).to_bytes()]
}

/// A note and the index of the chain stamp that created it.
#[derive(Clone, Copy)]
pub struct OwnedNote {
    pub note: Note,
    pub stamp: usize,
}
