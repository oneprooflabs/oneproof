//! One Proof: the same private payments, checked one by one and all at once.

mod checker;
mod prover;
mod race;
mod round;
mod tachyon;

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use checker::Checkers;
use prover::Prover;
use race::{House, Showdown};
use tachyon::{Block, Chain, Error, MAX_BLOCK_PAYMENTS};

const HELP: &str = "\
One Proof: the same private payments, checked one by one and all at once.

Usage:
  one-proof bench <payments>   Race one block and print the result as JSON
  one-proof round <folder>     Run one round for the Convex backend

Environment:
  ONE_PROOF_WORKERS   Payments the bench proves at once, on three cores each
                      (default cores / 3)";

fn main() -> Result<(), Error> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["bench", count] => bench(count.parse()?),
        ["round", folder] => round::run(Path::new(folder)),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}

fn start_prover(cores: usize) -> Result<Prover, Error> {
    const CORES_PER_WORKER: usize = 3;
    let workers = match std::env::var("ONE_PROOF_WORKERS") {
        Ok(value) => value.parse()?,
        Err(_) => cores.div_ceil(CORES_PER_WORKER),
    };
    Prover::start(workers.max(1), CORES_PER_WORKER.min(cores))
}

/// Race one block of test payments on every core of this machine.
fn bench(count: usize) -> Result<(), Error> {
    if !(1..=MAX_BLOCK_PAYMENTS).contains(&count) {
        return Err(format!("Pick between 1 and {MAX_BLOCK_PAYMENTS} payments.").into());
    }
    let cores = thread::available_parallelism()?.get();
    let prover = start_prover(cores)?;
    let checkers = Checkers::start(cores)?;
    let app = &*tachyon::new_app()?;
    let rng = &mut tachyon::new_rng();
    let mut chain = Chain::new();
    let house = House::new(rng, count);
    let stamp = chain.mint(&house.notes)?;
    let orders = house.orders(rng, stamp);

    let start = Instant::now();
    let (payments, whole) = prover.run(chain.snapshot(), orders, |proved, merged| {
        eprintln!("proved {proved}/{count}, merged {merged}/{}", count - 1);
    })?;
    let block = Block::seal(rng, app, whole, &payments)?;
    let proving = start.elapsed();
    let (_, aggregate) = race::check_and_settle(rng, app, &mut chain, &block)?;
    let payments = Arc::new(payments);
    let separate = race::check_separately(rng, app, &payments, |_, _| {})?;
    let parallel = checkers.verify(&payments)?;
    let times = [proving, aggregate, separate];
    let result = Showdown::new(&block, &payments, times, Some(parallel))?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
