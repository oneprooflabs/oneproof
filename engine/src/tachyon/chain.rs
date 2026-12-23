//! The in-memory chain that validates and settles blocks.

use std::collections::HashSet;
use std::io::Read as _;
use std::sync::Arc;

use ragu::{Pcd, Proof, WalletRank, pasta::Pasta, udon::field::Field as _};
use rand::rngs::StdRng;
use rayon::prelude::*;
use zcash_tachyon::{
    Anchor, Note, Tachygram, TachygramSetCommit,
    pasta::Fp,
    stamp::proof::{App, pool},
    witness,
};

use super::{Block, Error, OwnedNote, epoch, field, proof_error, set_poly, tachygrams};

pub(super) struct StampEntry {
    pub(super) prev: Anchor,
    pub(super) after: Anchor,
    pub(super) tachygrams: Vec<Tachygram>,
}

/// What a prover needs to know about the chain, frozen at one tip.
#[derive(Clone)]
pub struct Snapshot {
    pub(super) tip: Anchor,
    pub(super) stamps: Vec<Arc<StampEntry>>,
    /// Proves that the first `spanned` stamps follow each other.
    pub(super) span: Option<Pcd<Pasta, WalletRank, pool::AnchorSpan>>,
    pub(super) spanned: usize,
}

/// The demo chain: an anchor history plus every tachygram ever published.
pub struct Chain {
    now: Snapshot,
    seen: HashSet<[u8; 32]>,
}

fn key(tachygram: Tachygram) -> [u8; 32] {
    Fp::from(tachygram).to_bytes()
}

/// The anchor after a stamp that publishes `tachygrams`.
fn advance(prev: Anchor, tachygrams: &[Tachygram]) -> Result<Anchor, Error> {
    let members: Vec<_> = tachygrams.iter().copied().map(Fp::from).collect();
    let commit = TachygramSetCommit::from(set_poly::commit(&members));
    prev.next_stamp(epoch(), &commit).map_err(proof_error)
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

    /// Whether the note's own stamp published it, with this owner and amount.
    pub fn created(&self, input: &OwnedNote) -> bool {
        let commitment = Tachygram::from(input.note.commitment());
        (self.now.stamps.get(input.stamp))
            .is_some_and(|stamp| stamp.tachygrams.contains(&commitment))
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
                if !chain.seen.insert(word) {
                    return Err("the saved chain publishes a tachygram twice".into());
                }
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

    /// The newest anchor, which commits to every stamp before it.
    pub fn tip(&self) -> [u8; 32] {
        Fp::from(self.now.tip).to_bytes()
    }

    /// How many tachygrams the chain has published.
    pub fn published(&self) -> usize {
        self.seen.len()
    }

    /// How many stamps the link covers, from the first.
    pub fn linked(&self) -> usize {
        self.now.spanned
    }

    /// Work the whole history out again. Loading takes each anchor as saved;
    /// this derives every one from the anchor before it and what the stamp
    /// published, and checks the link's proof against the same anchors.
    pub fn audit(&self, rng: &mut StdRng, app: &App<'_>) -> Result<(), Error> {
        let stamps = &self.now.stamps;
        (stamps.par_iter().enumerate()).try_for_each(|(index, stamp)| {
            if advance(stamp.prev, &stamp.tachygrams)? != stamp.after {
                return Err(format!("stamp {index} does not lead to its anchor").into());
            }
            Ok::<_, Error>(())
        })?;
        let Some(span) = &self.now.span else {
            return Ok(());
        };
        let anchors: Vec<_> = (stamps[..self.now.spanned].iter())
            .map(|stamp| Fp::from(stamp.after))
            .collect();
        let [members, _] = span.commitments();
        let proof = app.compress(span, rng).map_err(proof_error)?;
        if members != set_poly::commit(&anchors)
            || !app.verify_compressed(&proof).map_err(proof_error)?
        {
            return Err("the link does not prove this history".into());
        }
        Ok(())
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
        let after = advance(prev, &tachygrams)?;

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
