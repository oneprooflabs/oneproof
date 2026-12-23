//! Checking that one stamp covers exactly a set of bundles.
//!
//! This is the library's `Bundle::verify_covered` and `verify_proof`, with the
//! set polynomials built by [`set_poly`](super::set_poly). The tests hold it to
//! the library's answer.

use std::collections::HashSet;
use std::hash::Hash;

use ragu::{
    Rank as _, WalletRank,
    udon::{curve::Affine as _, field::Field as _},
};
use rand::rngs::StdRng;
use zcash_tachyon::{
    ActionSetCommit, Bundle, TachygramSetCommit,
    pasta::{EpAffine, Fp},
    stamp::{Proof as _, StampState, proof::App},
};

use super::{Error, Published, Stripped, proof_error, set_poly, tachygrams};

/// What a stamp has to account for: every action and fee, by digest, and every
/// tachygram.
#[derive(Default)]
struct Covered {
    digests: Vec<Fp>,
    tachygrams: Vec<Fp>,
    descriptors: Vec<[u8; 64]>,
    fees: Vec<([u8; 32], u64)>,
}

impl Covered {
    fn add<S: StampState>(&mut self, bundle: &Bundle<S>) {
        for action in &bundle.actions {
            let mut descriptor = [0; 64];
            descriptor[..32].copy_from_slice(&EpAffine::from(action.descriptor.cv).to_bytes());
            descriptor[32..].copy_from_slice(&EpAffine::from(action.descriptor.rk).to_bytes());
            self.descriptors.push(descriptor);
            self.digests.push(action.digest().into());
        }
        let fee = bundle.fee;
        self.fees.push((fee.cv_feemax.into(), fee.v_fee.into()));
        self.digests.push(fee.digest(bundle.fee_auth).into());
        self.tachygrams.extend(tachygrams(bundle).map(Fp::from));
    }
}

/// Whether nothing in `items` repeats.
fn distinct<T: Eq + Hash>(items: impl IntoIterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    items.into_iter().all(|item| seen.insert(item))
}

/// Check that the carrier's stamp covers it and `adjuncts`, and nothing else,
/// and that its proof is valid. The signatures are checked separately.
pub fn verify(
    rng: &mut StdRng,
    app: &App<'_>,
    carrier: &Published,
    adjuncts: &[&Stripped],
) -> Result<(), Error> {
    let mut covered = Covered::default();
    covered.add(carrier);
    for bundle in adjuncts {
        covered.add(bundle);
    }
    // A polynomial with this many roots has one more coefficient.
    if covered.tachygrams.len() >= WalletRank::num_coeffs() {
        return Err("the block holds more than one stamp can cover".into());
    }
    if !distinct(&covered.descriptors) {
        return Err("an action appears twice".into());
    }
    if !distinct(&covered.fees) {
        return Err("a fee appears twice".into());
    }
    if !distinct(covered.tachygrams.iter().map(Fp::to_bytes)) {
        return Err("a tachygram appears twice".into());
    }

    let (tachygram_set, action_set) = rayon::join(
        || TachygramSetCommit::from(set_poly::commit(&covered.tachygrams)),
        || ActionSetCommit::from(set_poly::commit(&covered.digests)),
    );
    let stamp = &carrier.stamp;
    if stamp.tachygram_set != tachygram_set {
        return Err("the stamp covers other tachygrams".into());
    }
    let header = (action_set, tachygram_set, stamp.anchor);
    if !(stamp.proof.verify(rng, app, header)).map_err(proof_error)? {
        return Err("the aggregate proof is not valid".into());
    }
    Ok(())
}
