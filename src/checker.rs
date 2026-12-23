//! One checking thread per core, so separate proofs get the whole machine.
//!
//! This is the strongest case for checking payments one by one. The live race
//! checks both sides in sequence; this number keeps that race honest.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use crate::tachyon::{self, Error, Payment};

/// Payments to check, handed out one at a time.
struct Batch {
    payments: Arc<Vec<Payment>>,
    next: AtomicUsize,
    done: Sender<Result<(), Error>>,
}

pub struct Checkers {
    threads: Vec<Sender<Arc<Batch>>>,
}

impl Checkers {
    /// Returns once every thread is ready to check.
    pub fn start(count: usize) -> Result<Self, Error> {
        let ready = Arc::new(Barrier::new(count + 1));
        let mut threads = Vec::new();
        for index in 0..count {
            let (sender, batches) = channel();
            threads.push(sender);
            let ready = Arc::clone(&ready);
            let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build()?;
            thread::Builder::new()
                .name(format!("checker-{index}"))
                .spawn(move || pool.install(move || check(batches, &ready)))?;
        }
        ready.wait();
        Ok(Self { threads })
    }

    pub fn count(&self) -> usize {
        self.threads.len()
    }

    /// Check every payment's own proof and return how long that took.
    pub fn verify(&self, payments: &Arc<Vec<Payment>>) -> Result<Duration, Error> {
        let (done, results) = channel();
        let batch = Arc::new(Batch {
            payments: Arc::clone(payments),
            next: AtomicUsize::new(0),
            done,
        });
        let start = Instant::now();
        for thread in &self.threads {
            thread.send(Arc::clone(&batch))?;
        }
        drop(batch);
        for _ in 0..payments.len() {
            results.recv()??;
        }
        Ok(start.elapsed())
    }
}

fn check(batches: Receiver<Arc<Batch>>, ready: &Barrier) {
    let app = tachyon::new_app().expect("Tachyon setup");
    let mut rng = tachyon::new_rng();
    ready.wait();
    while let Ok(batch) = batches.recv() {
        while let Some(payment) = batch
            .payments
            .get(batch.next.fetch_add(1, Ordering::Relaxed))
        {
            // The caller stops listening after the first failure.
            let _ = batch.done.send(payment.verify(&mut rng, &app));
        }
    }
}
