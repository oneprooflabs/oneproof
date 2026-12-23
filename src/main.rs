//! One Proof: the same private payments, checked one by one and all at once.

mod checker;
mod engine;
mod prover;
mod tachyon;

use std::sync::Arc;
use std::thread;

use checker::Checkers;
use engine::{Game, Machine};
use prover::Prover;
use tachyon::Error;

const HELP: &str = "\
One Proof: the same private payments, checked one by one and all at once.

Usage:
  one-proof bench <payments>   Race one block and print the result as JSON

Environment:
  ONE_PROOF_WORKERS   Proving threads, each using three cores (default cores / 3)";

fn setting<T: std::str::FromStr>(name: &str, default: T) -> Result<T, Error> {
    match std::env::var(name) {
        Err(_) => Ok(default),
        Ok(value) => value
            .parse()
            .map_err(|_| format!("{name} has an invalid value: {value}").into()),
    }
}

fn start_prover() -> Result<Prover, Error> {
    const CORES_PER_WORKER: usize = 3;
    let cores = thread::available_parallelism()?.get();
    let workers = setting("ONE_PROOF_WORKERS", cores.div_ceil(CORES_PER_WORKER))?;
    Prover::start(workers.max(1), CORES_PER_WORKER.min(cores))
}

fn main() -> Result<(), Error> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["bench", count] => bench(count.parse()?),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}

fn start_game(max_run: usize) -> Result<Arc<Game>, Error> {
    let game = Game::new(max_run);
    let machine = Machine {
        prover: start_prover()?,
        checkers: Checkers::start(thread::available_parallelism()?.get())?,
    };
    let player = Arc::clone(&game);
    thread::Builder::new()
        .name("engine".into())
        .spawn(move || {
            if let Err(error) = player.play(&machine) {
                eprintln!("the engine stopped: {error}");
                std::process::exit(1);
            }
        })?;
    Ok(game)
}

/// Drive the same engine the website uses and print the finished block.
#[tokio::main]
async fn bench(count: usize) -> Result<(), Error> {
    let game = start_game(engine::GOAL)?;
    let mut updates = game.updates();
    game.run(count)?;
    let mut last = (0, 0);
    loop {
        updates.changed().await?;
        let view: serde_json::Value = serde_json::from_str(&updates.borrow_and_update())?;
        if let Some(error) = view["error"].as_str() {
            return Err(error.into());
        }
        if let Some(block) = view["blocks"].get(0) {
            println!("{}", serde_json::to_string_pretty(block)?);
            return Ok(());
        }
        let current = &view["current"];
        let now = (
            current["proved"].as_u64().unwrap_or(0),
            current["checked"].as_u64().unwrap_or(0),
        );
        if now != last {
            eprintln!(
                "proved {}/{count}, checked one by one {}/{count}",
                now.0, now.1
            );
            last = now;
        }
    }
}
