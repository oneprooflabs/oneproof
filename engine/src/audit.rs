//! The `audit` command: check a saved chain from its first stamp to its last.

use std::path::Path;

use serde_json::json;

use crate::hex;
use crate::store::Store;
use crate::tachyon::{self, Error};

/// Audit the chain in `folder`, and its link if there is one, and print what
/// was covered. Fails if any of it does not follow.
pub fn run(folder: &Path) -> Result<(), Error> {
    let store = Store::new(folder);
    let mut chain = store.load()?;
    if chain.len() == 0 {
        return Err("there is no chain in this folder".into());
    }
    store.load_link(&mut chain)?;
    chain.audit(&mut tachyon::new_rng(), &*tachyon::new_app()?)?;
    let report = json!({
        "stamps": chain.len(),
        "tachygrams": chain.published(),
        "linked_stamps": chain.linked(),
        "tip": hex::encode(&chain.tip()),
    });
    println!("{report:#}");
    Ok(())
}
