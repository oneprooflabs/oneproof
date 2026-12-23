//! Everything that touches the Tachyon library. The rest of the engine only uses
//! what this module exports.

mod block;
mod chain;
mod coverage;
mod keys;
mod payment;
mod set_poly;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ragu::{WalletRank, pasta::Pasta, udon::field::Field as _};
use rand::{SeedableRng, rngs::StdRng, rngs::SysRng};
use zcash_tachyon::{
    Bundle, EpochIndex, Tachygram,
    pasta::Fp,
    stamp::{self, Stamp},
};

pub use block::{Block, Bytes};
pub use chain::{Chain, Snapshot};
pub use keys::{Keys, OwnedNote, secrets};
pub use payment::{Order, Partial, Payment, merge, prove_payment};
pub use zcash_tachyon::{Note, stamp::proof::App};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Proved = Bundle<Stamp<stamp::Uncompressed>>;
pub type Published = Bundle<Stamp<stamp::Compressed>>;
pub type Stripped = Bundle<()>;

/// Most payments one block may hold. With at most four inputs and two outputs
/// a payment publishes 13 tachygrams, so this stays under the 16,383 that one
/// Tachyon stamp can cover.
pub const MAX_BLOCK_PAYMENTS: usize = 1_000;
pub const MAX_INPUTS: usize = 4;

fn epoch() -> EpochIndex {
    EpochIndex::new(0)
}

/// Every circuit a payment or a merge can need, ready to prove and check. It
/// takes about a second to build and never changes, so threads share one.
pub fn new_app() -> Result<Arc<App<'static>>, Error> {
    let app = stamp::proof::new_application::<Pasta, WalletRank>(());
    app.map(Arc::from).map_err(|e| format!("{e:?}").into())
}

/// One application for every test, because each takes a second to build.
#[cfg(test)]
pub fn test_app() -> &'static App<'static> {
    static APP: std::sync::OnceLock<Arc<App<'static>>> = std::sync::OnceLock::new();
    APP.get_or_init(|| new_app().unwrap())
}

/// Two payments in one block, saved by `oneproof bench 2 <file>`. Save it again
/// when Tachyon's pinned revision changes what a proof looks like.
#[cfg(test)]
pub const FIXTURE: &[u8] = include_bytes!("../../testdata/two-payments.block");

pub fn new_rng() -> StdRng {
    StdRng::try_from_rng(&mut SysRng).expect("operating system randomness")
}

fn proof_error(error: impl std::fmt::Debug) -> Error {
    format!("proof failed: {error:?}").into()
}

fn malformed(error: impl std::fmt::Display) -> Error {
    format!("malformed block: {error}").into()
}

fn field(bytes: [u8; 32]) -> Result<Fp, Error> {
    Fp::from_bytes(bytes).ok_or_else(|| "not a canonical field element".into())
}

fn tagged(personal: &[u8], bytes: &[u8]) -> [u8; 32] {
    let hash = blake2b_simd::Params::new()
        .hash_length(32)
        .personal(personal)
        .hash(bytes);
    hash.as_bytes().try_into().expect("32-byte hash")
}

/// Tachyon does not fix a transaction format yet, so the demo derives its
/// transaction id and signature hash from the bundle commitment.
fn txid(commitment: &[u8; 32]) -> [u8; 32] {
    tagged(b"OneProof__txid__", commitment)
}

fn sighash(commitment: &[u8; 32]) -> [u8; 32] {
    tagged(b"OneProof_sighash", commitment)
}

fn tachygrams<S: stamp::StampState>(bundle: &Bundle<S>) -> impl Iterator<Item = Tachygram> + '_ {
    bundle
        .actions
        .iter()
        .flat_map(|action| <[Tachygram; 2]>::from(action.tachygrams))
        .chain([bundle.fee_auth])
}
