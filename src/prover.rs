//! A pool of proving threads that turns payment orders into one aggregate.
//!
//! Workers merge whenever two partial blocks are ready and prove a new payment
//! otherwise, so the number of large uncompressed proofs in memory stays close
//! to the number of workers.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use crate::tachyon::{self, Error, Order, Partial, Payment, Snapshot};

struct Work {
    pending: Vec<(usize, Order)>,
    ready: Vec<Partial>,
    running: usize,
    payments: Vec<Option<Payment>>,
    failure: Option<Error>,
    merged: usize,
}

struct Round {
    chain: Snapshot,
    work: Mutex<Work>,
    changed: Condvar,
}

pub struct Prover {
    workers: Vec<Sender<Arc<Round>>>,
}

enum Job {
    Prove(usize, Box<Order>),
    Merge(Box<Partial>, Box<Partial>),
}

impl Round {
    fn next(&self) -> Option<Job> {
        let mut work = self.work.lock().unwrap();
        loop {
            if work.failure.is_some() {
                return None;
            }
            if work.ready.len() >= 2 {
                // Merging the two smallest keeps the tree balanced.
                work.ready
                    .sort_by_key(|part| std::cmp::Reverse(part.members));
                let right = work.ready.pop().unwrap();
                let left = work.ready.pop().unwrap();
                work.running += 1;
                return Some(Job::Merge(Box::new(left), Box::new(right)));
            }
            if let Some((index, order)) = work.pending.pop() {
                work.running += 1;
                return Some(Job::Prove(index, Box::new(order)));
            }
            if work.running == 0 {
                return None;
            }
            work = self.changed.wait(work).unwrap();
        }
    }

    fn finish(&self, result: Result<(Option<(usize, Payment)>, Partial), Error>) {
        let mut work = self.work.lock().unwrap();
        work.running -= 1;
        match result {
            Ok((proved, partial)) => {
                match proved {
                    Some((index, payment)) => work.payments[index] = Some(payment),
                    None => work.merged += 1,
                }
                work.ready.push(partial);
            }
            Err(error) => work.failure = Some(error),
        }
        drop(work);
        self.changed.notify_all();
    }
}

fn work(rounds: Receiver<Arc<Round>>) {
    let mut app = tachyon::new_app().expect("Tachyon setup");
    let mut rng = tachyon::new_rng();
    while let Ok(round) = rounds.recv() {
        while let Some(job) = round.next() {
            let run = AssertUnwindSafe(|| match job {
                Job::Prove(index, order) => {
                    tachyon::prove_payment(&mut rng, &app, &round.chain, &order)
                        .map(|(payment, part)| (Some((index, payment)), part))
                }
                Job::Merge(left, right) => {
                    tachyon::merge(&mut rng, &app, *left, *right).map(|part| (None, part))
                }
            });
            // A panic inside the prover fails this block, not the server.
            let result = catch_unwind(run);
            let panicked = result.is_err();
            round.finish(result.unwrap_or_else(|_| Err("a prover panicked".into())));
            if panicked {
                app = tachyon::new_app().expect("Tachyon setup");
            }
        }
    }
}

impl Prover {
    /// Start `workers` threads with `threads` cores each.
    pub fn start(workers: usize, threads: usize) -> Result<Self, Error> {
        let mut senders = Vec::new();
        for index in 0..workers {
            let (sender, receiver) = channel::<Arc<Round>>();
            senders.push(sender);
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()?;
            thread::Builder::new()
                .name(format!("prover-{index}"))
                // Running inside the pool keeps this worker's proving threads
                // separate from every other worker's.
                .spawn(move || pool.install(move || work(receiver)))?;
        }
        Ok(Self { workers: senders })
    }

    /// Prove every order and merge the results into one proof. `progress`
    /// receives how many payments are proved and how many merges are done.
    pub fn run(
        &self,
        chain: Snapshot,
        orders: Vec<Order>,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<(Vec<Payment>, Partial), Error> {
        let count = orders.len();
        let round = Arc::new(Round {
            chain,
            work: Mutex::new(Work {
                pending: orders.into_iter().enumerate().rev().collect(),
                ready: Vec::new(),
                running: 0,
                payments: (0..count).map(|_| None).collect(),
                failure: None,
                merged: 0,
            }),
            changed: Condvar::new(),
        });
        for worker in &self.workers {
            worker.send(Arc::clone(&round))?;
        }
        let mut last = (usize::MAX, 0);
        let mut work = round.work.lock().unwrap();
        loop {
            let proved = work.payments.iter().flatten().count();
            let now = (proved, work.merged);
            let done = work.running == 0
                && (work.failure.is_some() || (work.pending.is_empty() && work.ready.len() == 1));
            if now != last {
                last = now;
                drop(work);
                progress(now.0, now.1);
                work = round.work.lock().unwrap();
                continue;
            }
            if done {
                break;
            }
            work = round.changed.wait(work).unwrap();
        }
        if let Some(error) = work.failure.take() {
            return Err(error);
        }
        let whole = work.ready.pop().expect("one partial remains");
        let payments = work.payments.drain(..).flatten().collect();
        Ok((payments, whole))
    }
}
