//! Everything that touches the Tachyon library: notes, payments, merging and
//! the in-memory chain that validates and settles them.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read as _;
use std::sync::Arc;

use ragu::{Pcd, Proof, WalletRank, pasta::Pasta, udon::field::Field as _};
use rand::{SeedableRng, rngs::StdRng, rngs::SysRng};
use zcash_tachyon::{
    Anchor, Bundle, EpochIndex, Tachygram, TachygramSetPoly, action,
    bundle::Plan,
    entropy::ActionEntropy,
    fee,
    keys::{ProofAuthorizingKey, private::SpendingKey},
    note, nullifier,
    pasta::Fp,
    stamp::{
        self, Stamp,
        proof::{delegation, pool, spendable},
    },
    value, witness,
};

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

pub fn new_app() -> Result<Box<App<'static>>, Error> {
    stamp::proof::new_application::<Pasta, WalletRank>(()).map_err(|e| format!("{e:?}").into())
}

pub fn new_rng() -> StdRng {
    StdRng::try_from_rng(&mut SysRng).expect("operating system randomness")
}

fn proof_error(error: impl std::fmt::Debug) -> Error {
    format!("proof failed: {error:?}").into()
}

fn field(bytes: [u8; 32]) -> Result<Fp, Error> {
    Fp::from_bytes(bytes).ok_or_else(|| "not a canonical field element".into())
}

/// A wallet's keys. The demo server holds these for every player.
#[derive(Clone)]
pub struct Keys {
    bytes: [u8; 32],
    sk: SpendingKey,
    pak: ProofAuthorizingKey,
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

    pub fn note(&self, rng: &mut StdRng, amount: u64) -> Note {
        Note {
            pk: self.sk.derive_payment_key(),
            value: value::Positive::try_from(amount).expect("credit amounts are small"),
            psi: nullifier::Trapdoor::random(rng),
            rcm: note::CommitmentTrapdoor::random(rng),
        }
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

struct StampEntry {
    prev: Anchor,
    after: Anchor,
    tachygrams: Vec<Tachygram>,
}

/// What a prover needs to know about the chain, frozen at one tip.
#[derive(Clone)]
pub struct Snapshot {
    tip: Anchor,
    stamps: Vec<Arc<StampEntry>>,
    /// Proves that the first `spanned` stamps follow each other.
    span: Option<Pcd<Pasta, WalletRank, pool::AnchorSpan>>,
    spanned: usize,
}

/// A payment waiting to be proved.
#[derive(Clone)]
pub struct Order {
    pub keys: Keys,
    pub inputs: Vec<OwnedNote>,
    pub outputs: Vec<Note>,
}

/// A payment proved once and kept in the two forms the comparison needs.
pub struct Payment {
    pub published: Published,
    pub txid: [u8; 32],
    pub sighash: [u8; 32],
}

/// Part of a block: a carrier bundle whose stamp covers `members` payments.
pub struct Partial {
    carrier: Proved,
    actions: BTreeMap<action::Descriptor, (Tachygram, Tachygram)>,
    fees: BTreeMap<fee::Descriptor, Tachygram>,
    pub members: usize,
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

/// Prove one shielded payment and compress its standalone proof.
pub fn prove_payment(
    rng: &mut StdRng,
    app: &App<'_>,
    chain: &Snapshot,
    order: &Order,
) -> Result<(Payment, Partial), Error> {
    let pak = order.keys.pak;
    let mut spends = Vec::new();
    let mut spend_proofs = Vec::new();
    for input in &order.inputs {
        let entry = &chain.stamps[input.stamp];
        let (secret, ()) = app
            .seed(
                rng,
                delegation::NoteSeed,
                witness::note_seed(((), ()), input.note, pak),
            )
            .map_err(proof_error)?;
        let (nullifiers, ()) = app
            .fuse(
                rng,
                delegation::NullifierDerive,
                witness::nullifier_derive((*secret.data(), ()), epoch()),
                secret.clone(),
                app.bootstrap_proof().clone().carry::<()>(()),
            )
            .map_err(proof_error)?;
        let (spendable, ()) = app
            .fuse(
                rng,
                spendable::SpendableInit,
                witness::spendable_init(
                    (*nullifiers.data(), ()),
                    entry.prev,
                    &entry.tachygrams,
                    epoch(),
                ),
                nullifiers,
                app.bootstrap_proof().clone().carry::<()>(()),
            )
            .map_err(proof_error)?;
        let spans = if entry.after == chain.tip {
            vec![]
        } else {
            if chain.spanned != chain.stamps.len() {
                return Err("the chain is not linked up to its tip".into());
            }
            chain.span.iter().cloned().collect()
        };
        spends.push(action::Plan::spend(
            input.note,
            ActionEntropy::random(rng),
            value::Trapdoor::random(rng),
            |alpha| pak.ak.derive_action_public(&alpha),
        ));
        spend_proofs.push((secret, spendable, spans));
    }
    let outputs = order
        .outputs
        .iter()
        .map(|&note| {
            action::Plan::output(
                note,
                ActionEntropy::random(rng),
                value::Trapdoor::random(rng),
            )
        })
        .collect();
    let plan = Plan::new(spends, outputs, order.keys.note(rng, 0));
    let sighash = sighash(&plan.commitment()?);
    let signatures = plan
        .sign(rng, &sighash, &order.keys.sk.derive_auth_private())
        .map_err(proof_error)?;
    let proof = plan
        .stamp_plan(chain.tip, value::Positive::ZERO)
        .prove(rng, app, &pak, spend_proofs)
        .map_err(proof_error)?;
    let carrier = plan.assemble(signatures, proof);
    let published = publish(rng, app, &carrier)?;
    let partial = Partial {
        actions: carrier
            .actions
            .iter()
            .map(|action| (action.descriptor, action.tachygrams))
            .collect(),
        fees: BTreeMap::from([(carrier.fee, carrier.fee_auth)]),
        carrier,
        members: 1,
    };
    let payment = Payment {
        txid: txid(&published.commitment()),
        published,
        sighash,
    };
    Ok((payment, partial))
}

fn publish(rng: &mut StdRng, app: &App<'_>, bundle: &Proved) -> Result<Published, Error> {
    let stamp = bundle
        .stamp
        .clone()
        .rerandomize(rng, app)
        .and_then(|stamp| stamp.compress(rng, app))
        .map_err(proof_error)?;
    Ok(bundle.clone().with_stamp(stamp))
}

/// Merge two partial blocks into one proof covering both.
pub fn merge(
    rng: &mut StdRng,
    app: &App<'_>,
    mut left: Partial,
    right: Partial,
) -> Result<Partial, Error> {
    let right_txid = txid(&right.carrier.commitment());
    left.carrier.stamp = left
        .carrier
        .stamp
        .merge(
            rng,
            app,
            (&left.actions, &left.fees),
            (right.carrier.stamp, right_txid, &right.actions, &right.fees),
        )
        .map_err(proof_error)?;
    left.actions.extend(right.actions);
    left.fees.extend(right.fees);
    left.members += right.members;
    Ok(left)
}

/// A block as a node receives it: one bundle keeps the aggregate proof, every
/// other payment travels without one.
pub struct Block {
    aggregate: Published,
    sighash: [u8; 32],
    adjuncts: Vec<(Stripped, [u8; 32], [u8; 32])>,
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
        self.aggregate
            .verify(rng, app, &self.sighash, &bundles)
            .map_err(proof_error)?;
        Ok(())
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

impl Payment {
    /// Everything a node checks about this payment, using its own proof.
    pub fn verify(&self, rng: &mut StdRng, app: &App<'_>) -> Result<(), Error> {
        self.published
            .verify(rng, app, &self.sighash, &[])
            .map_err(proof_error)?;
        Ok(())
    }

    pub fn bytes(&self) -> Result<Bytes, Error> {
        let mut wire = Vec::new();
        self.published.write(&mut wire).map_err(proof_error)?;
        Ok(Bytes {
            proofs: self
                .published
                .stamp
                .proof
                .to_bytes()
                .map_err(proof_error)?
                .len(),
            total: wire.len(),
        })
    }
}

/// The demo chain: an anchor history plus every tachygram ever published.
pub struct Chain {
    now: Snapshot,
    seen: HashSet<[u8; 32]>,
}

fn key(tachygram: Tachygram) -> [u8; 32] {
    Fp::from(tachygram).to_bytes()
}

impl Chain {
    pub fn new() -> Self {
        Self {
            now: Snapshot {
                tip: Anchor::default(),
                stamps: Vec::new(),
                span: None,
                spanned: 0,
            },
            seen: HashSet::new(),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.now.clone()
    }

    /// Stamps on the chain. A round adds at most two.
    pub fn len(&self) -> usize {
        self.now.stamps.len()
    }

    /// Whether spending notes from `stamp` needs a [`link`](Self::link) first.
    pub fn needs_link(&self, stamp: usize) -> bool {
        stamp + 1 != self.now.stamps.len()
    }

    /// Every stamp and what it published, without the proof that links them.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for stamp in &self.now.stamps {
            bytes.extend(Fp::from(stamp.after).to_bytes());
            bytes.extend((stamp.tachygrams.len() as u32).to_le_bytes());
            bytes.extend(stamp.tachygrams.iter().flat_map(|&tg| key(tg)));
        }
        bytes
    }

    pub fn from_bytes(mut bytes: &[u8]) -> Result<Self, Error> {
        let mut chain = Self::new();
        let mut word = [0; 32];
        while !bytes.is_empty() {
            bytes.read_exact(&mut word)?;
            let after = Anchor(field(word)?);
            let mut count = [0; 4];
            bytes.read_exact(&mut count)?;
            let mut tachygrams = Vec::new();
            for _ in 0..u32::from_le_bytes(count) {
                bytes.read_exact(&mut word)?;
                chain.seen.insert(word);
                tachygrams.push(Tachygram::from(field(word)?));
            }
            let prev = std::mem::replace(&mut chain.now.tip, after);
            chain.now.stamps.push(Arc::new(StampEntry {
                prev,
                after,
                tachygrams,
            }));
        }
        Ok(chain)
    }

    /// The proof [`link`](Self::link) builds. It is large, so it is kept apart.
    pub fn span_to_bytes(&self) -> Result<Vec<u8>, Error> {
        let span = self.now.span.as_ref().ok_or("the chain has no link yet")?;
        let mut bytes = (self.now.spanned as u32).to_le_bytes().to_vec();
        bytes.extend(span.proof().to_bytes().map_err(proof_error)?);
        Ok(bytes)
    }

    pub fn restore_span(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let (count, proof) = bytes.split_first_chunk().ok_or("the link is cut short")?;
        let spanned = u32::from_le_bytes(*count) as usize;
        let last = spanned.checked_sub(1).and_then(|i| self.now.stamps.get(i));
        let end = last.ok_or("the link does not belong to this chain")?.after;
        let proof = Proof::<Pasta, WalletRank>::from_bytes(proof).map_err(proof_error)?;
        self.now.span = Some(proof.carry::<pool::AnchorSpan>((Anchor::default(), end)));
        self.now.spanned = spanned;
        Ok(())
    }

    /// Extend the proof that links every past anchor to the tip. Spending any
    /// note that is not from the newest stamp needs it.
    pub fn link(&mut self, rng: &mut StdRng, app: &App<'_>) -> Result<(), Error> {
        for index in self.now.spanned..self.now.stamps.len() {
            let stamp = &self.now.stamps[index];
            let (seed, ()) = app
                .seed(
                    rng,
                    pool::AnchorSpanSeed,
                    witness::anchor_span_seed(((), ()), stamp.prev, epoch(), &stamp.tachygrams),
                )
                .map_err(proof_error)?;
            let span = match self.now.span.take() {
                None => seed,
                Some(span) => {
                    let earlier: Vec<_> =
                        self.now.stamps[..index].iter().map(|s| s.after).collect();
                    let witness = witness::anchor_span_fuse(
                        (*span.data(), *seed.data()),
                        &earlier,
                        &[stamp.after],
                    );
                    app.fuse(rng, pool::AnchorSpanFuse, witness, span, seed)
                        .map_err(proof_error)?
                        .0
                }
            };
            self.now.span = Some(span);
            self.now.spanned = index + 1;
        }
        Ok(())
    }

    /// Create test credits. This is the demo's faucet: the notes are real, the
    /// right to create them is not proved.
    pub fn mint(&mut self, notes: &[Note]) -> Result<usize, Error> {
        let tachygrams = notes
            .iter()
            .map(|note| Tachygram::from(note.commitment()))
            .collect();
        self.append(tachygrams)
    }

    /// Check a block against the chain and settle it. The caller has already
    /// verified the block's proof and signatures.
    pub fn settle(&mut self, block: &Block) -> Result<usize, Error> {
        if block.aggregate.stamp.anchor != self.now.tip {
            return Err("block does not extend the tip".into());
        }
        let all = tachygrams(&block.aggregate)
            .chain(
                block
                    .adjuncts
                    .iter()
                    .flat_map(|(bundle, ..)| tachygrams(bundle)),
            )
            .collect();
        self.append(all)
    }

    fn append(&mut self, tachygrams: Vec<Tachygram>) -> Result<usize, Error> {
        let mut fresh = HashSet::with_capacity(tachygrams.len());
        if !tachygrams
            .iter()
            .all(|&tg| !self.seen.contains(&key(tg)) && fresh.insert(key(tg)))
        {
            return Err("double spend: a tachygram was already published".into());
        }
        let prev = self.now.tip;
        let commit = tachygrams
            .iter()
            .copied()
            .collect::<TachygramSetPoly>()
            .commit();
        let after = prev.next_stamp(epoch(), &commit).map_err(proof_error)?;

        self.seen.extend(fresh);
        self.now.tip = after;
        self.now.stamps.push(Arc::new(StampEntry {
            prev,
            after,
            tachygrams,
        }));
        Ok(self.now.stamps.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One mint, two chained blocks, and the attacks a node must reject.
    #[test]
    fn payments_settle_across_blocks() {
        let app = &*new_app().unwrap();
        let rng = &mut new_rng();
        let (alice, bob) = (Keys::random(rng), Keys::random(rng));
        let mut chain = Chain::new();

        let minted = [alice.note(rng, 60), alice.note(rng, 40)];
        let stamp = chain.mint(&minted).unwrap();
        let prove = |chain: &Chain, keys: &Keys, input: (Note, usize), outputs: [Note; 2]| {
            let (note, stamp) = input;
            let order = Order {
                keys: keys.clone(),
                inputs: vec![OwnedNote { note, stamp }],
                outputs: outputs.into(),
            };
            prove_payment(&mut new_rng(), app, &chain.snapshot(), &order).unwrap()
        };

        let to_bob = bob.note(rng, 50);
        let first = prove(
            &chain,
            &alice,
            (minted[0], stamp),
            [to_bob, alice.note(rng, 10)],
        );
        let second = prove(
            &chain,
            &alice,
            (minted[1], stamp),
            [bob.note(rng, 40), alice.note(rng, 0)],
        );
        let payments = [first.0, second.0];
        for payment in &payments {
            payment.verify(rng, app).unwrap();
        }
        let whole = merge(rng, app, first.1, second.1).unwrap();
        let mut block = Block::seal(rng, app, whole, &payments).unwrap();
        block.verify(rng, app).unwrap();
        let single = payments[0].bytes().unwrap().proofs;
        assert_eq!(block.bytes().unwrap().proofs, single);

        // Dropping a covered payment or breaking its signature fails the block.
        let adjunct = block.adjuncts.pop().unwrap();
        assert!(block.verify(rng, app).is_err());
        block.adjuncts.push((adjunct.0.clone(), adjunct.1, [7; 32]));
        assert!(block.verify(rng, app).is_err());
        *block.adjuncts.last_mut().unwrap() = adjunct;

        let settled = chain.settle(&block).unwrap();
        assert!(chain.settle(&block).is_err(), "replay");

        // The chain survives being saved and loaded between blocks.
        let mut chain = Chain::from_bytes(&chain.to_bytes()).unwrap();

        // Bob spends a note created by an aggregate, joined with nothing else.
        let next = prove(
            &chain,
            &bob,
            (to_bob, settled),
            [alice.note(rng, 50), bob.note(rng, 0)],
        );
        let block = Block::seal(rng, app, next.1, &[next.0]).unwrap();
        block.verify(rng, app).unwrap();
        chain.settle(&block).unwrap();

        // Spending an older note needs the link, which is saved on its own.
        assert!(chain.needs_link(stamp));
        chain.link(rng, app).unwrap();
        let link = chain.span_to_bytes().unwrap();
        let mut chain = Chain::from_bytes(&chain.to_bytes()).unwrap();
        chain.restore_span(&link).unwrap();

        // Alice spends an old note again. The proof is valid; the chain is not fooled.
        let again = prove(
            &chain,
            &alice,
            (minted[0], stamp),
            [bob.note(rng, 60), alice.note(rng, 0)],
        );
        let block = Block::seal(rng, app, again.1, &[again.0]).unwrap();
        block.verify(rng, app).unwrap();
        let error = chain.settle(&block).unwrap_err().to_string();
        assert!(error.contains("double spend"), "{error}");
    }
}
