//! The `verify` command: check a saved block and repeat the comparison.

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::archive;
use crate::checker::Checkers;
use crate::race::{self, Showdown, Times};
use crate::tachyon::{self, Error};

/// The block is quick to check, so it is checked this many times and the median
/// reported.
const SAMPLES: usize = 9;

/// Check the block saved at `path` and every payment in it, and print how long
/// both ways took. Fails if anything in the file does not verify.
pub fn run(path: &Path) -> Result<(), Error> {
    let (block, payments) = archive::load(path)?;
    let app = &tachyon::new_app()?;
    let rng = &mut tachyon::new_rng();

    let mut samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        block.verify(rng, app)?;
        samples.push(start.elapsed());
    }
    let aggregate = median(samples);
    eprintln!("the block is valid: {} payments, one proof", payments.len());

    let payments = Arc::new(payments);
    let checkers = Checkers::start(thread::available_parallelism()?.get(), app)?;
    let parallel = checkers.verify(&payments)?;
    eprintln!("so is each payment's own proof; checking them again one by one");
    let separate = race::check_separately(rng, app, &payments, |_, _| {})?;

    let times = Times {
        aggregate,
        separate,
        parallel: Some(parallel),
        proving: None,
    };
    let result = Showdown::new(&block, &payments, &times)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}
