//! Oneproof: the same private payments, checked one by one and all at once.

mod archive;
mod audit;
mod bench;
mod checker;
mod hex;
mod prover;
mod race;
mod round;
mod store;
mod tachyon;
mod verify;

use std::path::Path;

use tachyon::Error;

const HELP: &str = "\
Oneproof: the same private payments, checked one by one and all at once.

Usage:
  oneproof bench <payments> [file]   Race one block, print the result as JSON
                                     and save the block to the file
  oneproof verify <file>             Check a saved block and race it again
  oneproof audit <folder>            Check a saved chain from its first stamp
  oneproof round <folder>            Run one round for the Convex backend

Environment:
  ONEPROOF_WORKERS    Payments the bench proves at once, on three cores each
                      (default cores / 3)";

fn main() -> Result<(), Error> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["bench", count] => bench::run(count.parse()?, None),
        ["bench", count, file] => bench::run(count.parse()?, Some(Path::new(file))),
        ["verify", file] => verify::run(Path::new(file)),
        ["audit", folder] => audit::run(Path::new(folder)),
        ["round", folder] => round::run(Path::new(folder)),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}
