//! Oneproof: the same private payments, checked one by one and all at once.

mod bench;
mod checker;
mod prover;
mod race;
mod round;
mod tachyon;

use std::path::Path;

use tachyon::Error;

const HELP: &str = "\
Oneproof: the same private payments, checked one by one and all at once.

Usage:
  oneproof bench <payments>   Race one block and print the result as JSON
  oneproof round <folder>     Run one round for the Convex backend

Environment:
  ONEPROOF_WORKERS    Payments the bench proves at once, on three cores each
                      (default cores / 3)";

fn main() -> Result<(), Error> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["bench", count] => bench::run(count.parse()?),
        ["round", folder] => round::run(Path::new(folder)),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}
