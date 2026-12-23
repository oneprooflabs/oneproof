//! Blocks: many payments covered by one proof.

use std::collections::BTreeSet;

use rand::rngs::StdRng;
use zcash_tachyon::stamp::proof::App;

use super::payment::publish;
use super::{Error, Partial, Payment, Published, Stripped, coverage, proof_error, sighash, txid};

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

    /// Everything a node checks about the block's payments, with one proof.
    pub fn verify(&self, rng: &mut StdRng, app: &App<'_>) -> Result<(), Error> {
        let listed: BTreeSet<_> = self.adjuncts.iter().map(|(_, txid, _)| *txid).collect();
        if listed != self.aggregate.stamp.adjuncts || listed.len() != self.adjuncts.len() {
            return Err("aggregate lists different transactions".into());
        }
        let mut bundles = Vec::with_capacity(self.adjuncts.len());
        for (bundle, _, sighash) in &self.adjuncts {
            bundle.verify_signatures(sighash)?;
            bundles.push(bundle);
        }
        self.aggregate.verify_signatures(&self.sighash)?;
        coverage::verify(rng, app, &self.aggregate, &bundles)
    }

    pub fn bytes(&self) -> Result<Bytes, Error> {
        let mut wire = Vec::new();
        self.aggregate.write(&mut wire).map_err(proof_error)?;
        for (bundle, ..) in &self.adjuncts {
            bundle.write(&mut wire).map_err(proof_error)?;
        }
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
