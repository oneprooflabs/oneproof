//! Blocks: many payments covered by one proof.

use std::collections::BTreeSet;

use rand::rngs::StdRng;
use zcash_tachyon::stamp::proof::App;

use super::payment::publish;
use super::{
    Error, Partial, Payment, Published, Stripped, coverage, malformed, proof_error, sighash, txid,
};

/// A block as a node receives it: one bundle keeps the aggregate proof, every
/// other payment travels without one.
pub struct Block {
    pub(super) aggregate: Published,
    pub(super) sighash: [u8; 32],
    pub(super) adjuncts: Vec<(Stripped, [u8; 32], [u8; 32])>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bytes {
    pub proofs: usize,
    pub total: usize,
}

impl Block {
    pub fn seal(
        rng: &mut StdRng,
        app: &App<'_>,
        whole: Partial,
        payments: &[Payment],
    ) -> Result<Self, Error> {
        if whole.members != payments.len() {
            return Err("aggregate does not cover the block".into());
        }
        let aggregate = publish(rng, app, &whole.carrier)?;
        let commitment = aggregate.commitment();
        let carrier = txid(&commitment);
        Ok(Self {
            sighash: sighash(&commitment),
            aggregate,
            adjuncts: payments
                .iter()
                .filter(|payment| payment.txid != carrier)
                .map(|payment| {
                    let stripped = payment.published.clone().strip();
                    (stripped, payment.txid, payment.sighash)
                })
                .collect(),
        })
    }

    /// Read what [`write`](Self::write) wrote. Transaction ids and signature
    /// hashes are not in the bytes: they are worked out from each bundle, so a
    /// file cannot claim them.
    pub fn read(reader: &mut &[u8]) -> Result<Self, Error> {
        let aggregate = Published::read(&mut *reader).map_err(malformed)?;
        let adjuncts = (0..aggregate.stamp.adjuncts.len())
            .map(|_| {
                let bundle = Stripped::read(&mut *reader).map_err(malformed)?;
                let commitment = bundle.commitment();
                Ok((bundle, txid(&commitment), sighash(&commitment)))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self {
            sighash: sighash(&aggregate.commitment()),
            aggregate,
            adjuncts,
        })
    }

    /// The block as a node receives it: the bundle with the proof, then the
    /// others in the order their payments were made.
    pub fn write(&self, wire: &mut Vec<u8>) -> Result<(), Error> {
        self.aggregate.write(&mut *wire).map_err(malformed)?;
        for (bundle, ..) in &self.adjuncts {
            bundle.write(&mut *wire).map_err(malformed)?;
        }
        Ok(())
    }

    /// The transactions in the block.
    pub fn txids(&self) -> BTreeSet<[u8; 32]> {
        (self.adjuncts.iter().map(|(_, txid, _)| *txid))
            .chain([txid(&self.aggregate.commitment())])
            .collect()
    }

    /// Everything a node checks about the block's payments, with one proof.
    pub fn verify(&self, rng: &mut StdRng, app: &App<'_>) -> Result<(), Error> {
        let listed: BTreeSet<_> = self.adjuncts.iter().map(|(_, txid, _)| *txid).collect();
        if listed != self.aggregate.stamp.adjuncts || listed.len() != self.adjuncts.len() {
            return Err("aggregate lists different transactions".into());
        }
        let adjuncts: Vec<_> = (self.adjuncts.iter())
            .map(|(bundle, _, sighash)| (bundle, sighash))
            .collect();
        coverage::verify(rng, app, (&self.aggregate, &self.sighash), &adjuncts)
    }

    pub fn bytes(&self) -> Result<Bytes, Error> {
        let mut wire = Vec::new();
        self.write(&mut wire)?;
        Ok(Bytes {
            proofs: self
                .aggregate
                .stamp
                .proof
                .to_bytes()
                .map_err(proof_error)?
                .len(),
            total: wire.len(),
        })
    }
}
