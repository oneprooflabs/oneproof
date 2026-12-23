//! The bench: race one block of test payments on this machine.

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use crate::archive;
use crate::checker::Checkers;
use crate::prover::Prover;
use crate::race::{self, House, Showdown, Times};
use crate::tachyon::{self, App, Block, Chain, Error, MAX_BLOCK_PAYMENTS};

/// Race one block of test payments on every core of this machine, and save it
/// to `file` for the `verify` command.
pub fn run(count: usize, file: Option<&Path>) -> Result<(), Error> {
    if !(1..=MAX_BLOCK_PAYMENTS).contains(&count) {
        return Err(format!("Pick between 1 and {MAX_BLOCK_PAYMENTS} payments.").into());
    }
    let cores = thread::available_parallelism()?.get();
    let app = &tachyon::new_app()?;
    let prover = start_prover(cores, app)?;
    let checkers = Checkers::start(cores, app)?;
    let rng = &mut tachyon::new_rng();
    let mut chain = Chain::new();
    let house = House::new(rng, count)?;
    let stamp = chain.mint(&house.notes)?;
    let orders = house.orders(rng, stamp)?;

    let start = Instant::now();
    let (payments, whole) = prover.run(chain.snapshot(), orders, |proved, merged| {
        eprintln!("proved {proved}/{count}, merged {merged}/{}", count - 1);
    })?;
    let block = Block::seal(rng, app, whole, &payments)?;
    let proving = start.elapsed();
    if let Some(file) = file {
        archive::save(file, &block, &payments)?;
    }
    let (_, aggregate) = race::check_and_settle(rng, app, &mut chain, &block)?;
    let payments = Arc::new(payments);
    let separate = race::check_separately(rng, app, &payments, |_, _| {})?;
    let parallel = checkers.verify(&payments)?;
    let times = Times {
        aggregate,
        separate,
        parallel: Some(parallel),
        proving: Some(proving),
    };
    let result = Showdown::new(&block, &payments, &times)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn start_prover(cores: usize, app: &Arc<App<'static>>) -> Result<Prover, Error> {
    const CORES_PER_WORKER: usize = 3;
    let workers = match std::env::var("ONEPROOF_WORKERS") {
        Ok(value) => value.parse()?,
        Err(_) => cores.div_ceil(CORES_PER_WORKER),
    };
    Prover::start(workers.max(1), CORES_PER_WORKER.min(cores), app)
}
