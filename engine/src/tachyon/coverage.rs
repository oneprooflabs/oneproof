//! Checking a set of bundles against the one stamp that covers them.
//!
//! This is the library's `Bundle::verify`, with the bundles checked in parallel
//! and the set polynomials built by [`set_poly`](super::set_poly). The tests hold
//! it to the library's answer.

use std::collections::HashSet;
use std::hash::Hash;

use ragu::{
    Rank as _, WalletRank,
    udon::{curve::Affine as _, field::Field as _},
};
use rand::rngs::StdRng;
use rayon::prelude::*;
use zcash_tachyon::{
    ActionSetCommit, Bundle, SignatureError, TachygramSetCommit,
    pasta::{EpAffine, Fp},
    stamp::{Proof as _, StampState, proof::App},
};

use super::{Error, Published, Stripped, proof_error, set_poly, tachygrams};

/// What one bundle adds to the stamp that covers it.
struct Part {
    /// Every action and the fee, by digest.
    digests: Vec<Fp>,
    descriptors: Vec<[u8; 64]>,
    fee: ([u8; 32], u64),
    tachygrams: Vec<Fp>,
}

impl Part {
    fn new<S: StampState>(bundle: &Bundle<S>) -> Self {
        let (mut digests, descriptors) = (bundle.actions.iter())
            .map(|action| {
                let mut descriptor = [0; 64];
                descriptor[..32].copy_from_slice(&EpAffine::from(action.descriptor.cv).to_bytes());
                descriptor[32..].copy_from_slice(&EpAffine::from(action.descriptor.rk).to_bytes());
                (Fp::from(action.digest()), descriptor)
            })
            .unzip::<_, _, Vec<_>, Vec<_>>();
        let fee = bundle.fee;
        digests.push(fee.digest(bundle.fee_auth).into());
        Self {
            digests,
            descriptors,
            fee: (fee.cv_feemax.into(), fee.v_fee.into()),
            tachygrams: tachygrams(bundle).map(Fp::from).collect(),
        }
    }
}

fn part<S: StampState>(bundle: &Bundle<S>, sighash: &[u8; 32]) -> Result<Part, SignatureError> {
    bundle.verify_signatures(sighash)?;
    Ok(Part::new(bundle))
}

/// Whether nothing in `items` repeats.
fn distinct<T: Eq + Hash>(items: impl IntoIterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    items.into_iter().all(|item| seen.insert(item))
}

/// Check everything about a carrier and the adjuncts its stamp covers: the
/// signatures of each bundle over its own signature hash, that the stamp covers
/// these bundles and nothing else, and the proof.
///
/// Bundles do not depend on each other, so their share of the work is spread
/// over the current thread pool. A single payment has only one bundle.
pub fn verify(
    rng: &mut StdRng,
    app: &App<'_>,
    (carrier, sighash): (&Published, &[u8; 32]),
    adjuncts: &[(&Stripped, &[u8; 32])],
) -> Result<(), Error> {
    let (first, rest) = rayon::join(
        || part(carrier, sighash),
        || {
            (adjuncts.par_iter())
                .map(|(bundle, sighash)| part(bundle, sighash))
                .collect::<Result<Vec<_>, _>>()
        },
    );
    let mut parts = rest?;
    parts.push(first?);

    let covered: Vec<_> = parts
        .iter()
        .flat_map(|part| &part.tachygrams)
        .copied()
        .collect();
    // A polynomial with this many roots has one more coefficient.
    if covered.len() >= WalletRank::num_coeffs() {
        return Err("the block holds more than one stamp can cover".into());
    }
    if !distinct(parts.iter().flat_map(|part| &part.descriptors)) {
        return Err("an action appears twice".into());
    }
    if !distinct(parts.iter().map(|part| part.fee)) {
        return Err("a fee appears twice".into());
    }
    if !distinct(covered.iter().map(Fp::to_bytes)) {
        return Err("a tachygram appears twice".into());
    }

    let digests: Vec<_> = parts
        .iter()
        .flat_map(|part| &part.digests)
        .copied()
        .collect();
    let (tachygram_set, action_set) = rayon::join(
        || TachygramSetCommit::from(set_poly::commit(&covered)),
        || ActionSetCommit::from(set_poly::commit(&digests)),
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
