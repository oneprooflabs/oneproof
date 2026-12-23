//! One block, start to finish: the result both the bench and a round report.

use std::time::{Duration, Instant};

use rand::rngs::StdRng;
use serde::Serialize;

use crate::tachyon::{App, Block, Chain, Error, Keys, Note, Order, OwnedNote, Payment};

/// What a test payment spends.
const NOTE_CREDITS: u64 = 20;

/// Both ways of checking one block, measured on the same payments.
#[derive(Serialize)]
pub struct Showdown {
    pub payments: usize,
    /// Checking the block with its one proof.
    pub aggregate_ms: f64,
    /// Checking every payment's own proof, one after another.
    pub separate_ms: f64,
    /// Checking every payment's own proof with one thread per core.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separate_parallel_ms: Option<f64>,
    pub cores: usize,
    pub aggregate_proof_bytes: usize,
    pub separate_proof_bytes: usize,
    pub aggregate_total_bytes: usize,
    pub separate_total_bytes: usize,
    /// Proving every payment and merging the proofs into one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proving_ms: Option<f64>,
}

/// How long each part of a comparison took. A saved block was proved earlier,
/// and a round does not spend time on the parallel check.
pub struct Times {
    pub aggregate: Duration,
    pub separate: Duration,
    pub parallel: Option<Duration>,
    pub proving: Option<Duration>,
}

impl Showdown {
    pub fn new(block: &Block, payments: &[Payment], times: &Times) -> Result<Self, Error> {
        let ours = block.bytes()?;
        let (mut proofs, mut total) = (0, 0);
        for payment in payments {
            let bytes = payment.bytes()?;
            proofs += bytes.proofs;
            total += bytes.total;
        }
        Ok(Self {
            payments: payments.len(),
            aggregate_ms: millis(times.aggregate),
            separate_ms: millis(times.separate),
            separate_parallel_ms: times.parallel.map(millis),
            cores: std::thread::available_parallelism()?.get(),
            aggregate_proof_bytes: ours.proofs,
            separate_proof_bytes: proofs,
            aggregate_total_bytes: ours.total,
            separate_total_bytes: total,
            proving_ms: times.proving.map(millis),
        })
    }
}

pub fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

/// Check every payment with its own proof. `progress` receives how many are
/// checked and how long that has taken.
pub fn check_separately(
    rng: &mut StdRng,
    app: &App<'_>,
    payments: &[Payment],
    mut progress: impl FnMut(usize, Duration),
) -> Result<Duration, Error> {
    let mut spent = Duration::ZERO;
    for (index, payment) in payments.iter().enumerate() {
        let start = Instant::now();
        payment.verify(rng, app)?;
        spent += start.elapsed();
        progress(index + 1, spent);
    }
    Ok(spent)
}

/// Test payments between two throwaway wallets.
pub struct House {
    payer: Keys,
    payee: Keys,
    pub notes: Vec<Note>,
}

impl House {
    pub fn new(rng: &mut StdRng, count: usize) -> Result<Self, Error> {
        let (payer, payee) = (Keys::random(rng), Keys::random(rng));
        let notes = (0..count)
            .map(|_| payer.note(rng, NOTE_CREDITS))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            payer,
            payee,
            notes,
        })
    }

    /// Spend the notes, once `stamp` has published them.
    pub fn orders(self, rng: &mut StdRng, stamp: usize) -> Result<Vec<Order>, Error> {
        let Self {
            payer,
            payee,
            notes,
        } = self;
        notes
            .into_iter()
            .enumerate()
            .map(|(index, note)| {
                let amount = 1 + index as u64 % NOTE_CREDITS;
                Ok(Order {
                    keys: payer.clone(),
                    inputs: vec![OwnedNote { note, stamp }],
                    outputs: vec![
                        payee.note(rng, amount)?,
                        payer.note(rng, NOTE_CREDITS - amount)?,
                    ],
                })
            })
            .collect()
    }
}

/// Seal a finished aggregate, check it and settle it. Returns the block, its
/// place on the chain and how long checking took.
pub fn check_and_settle(
    rng: &mut StdRng,
    app: &App<'_>,
    chain: &mut Chain,
    block: &Block,
) -> Result<(usize, Duration), Error> {
    let start = Instant::now();
    block.verify(rng, app)?;
    let spent = start.elapsed();
    Ok((chain.settle(block)?, spent))
}
