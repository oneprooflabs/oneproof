//! One round for the Convex backend: read a job and the chain, prove, merge,
//! check, and report progress as one JSON object per line.
//!
//! The process keeps nothing between rounds. The backend stores the chain, the
//! wallets and their notes, and hands back what the next round needs.

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::time::Instant;

use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::race::{self, House, Showdown, Times, millis};
use crate::tachyon::{self, App, Block, Chain, Error, Keys, MAX_INPUTS, Note, Order, OwnedNote};

#[derive(Deserialize)]
struct Job {
    /// New wallets to mint credits for.
    wallets: usize,
    notes_per_wallet: usize,
    note_credits: u64,
    /// Test payments to race.
    house: usize,
    payments: Vec<Transfer>,
}

/// One player paying another.
#[derive(Deserialize)]
struct Transfer {
    from: String,
    to: String,
    amount: u64,
    inputs: Vec<SavedNote>,
}

#[derive(Deserialize, Serialize)]
struct SavedNote {
    amount: u64,
    psi: String,
    rcm: String,
    stamp: usize,
}

impl SavedNote {
    fn new(note: &Note, stamp: usize) -> Self {
        let [psi, rcm] = tachyon::secrets(note).map(|bytes| hex(&bytes));
        Self {
            amount: note.value.into(),
            psi,
            rcm,
            stamp,
        }
    }

    fn restore(&self, owner: &Keys) -> Result<OwnedNote, Error> {
        Ok(OwnedNote {
            note: owner.restore(self.amount, [unhex(&self.psi)?, unhex(&self.rcm)?])?,
            stamp: self.stamp,
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Result<[u8; 32], Error> {
    let digits = text.as_bytes();
    if digits.len() != 64 || !text.is_ascii() {
        return Err("expected 64 hex digits".into());
    }
    let mut bytes = [0; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)?;
    }
    Ok(bytes)
}

fn tell(event: Value) -> Result<(), Error> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{event}")?;
    Ok(out.flush()?)
}

/// Run the job on standard input against the chain saved in `folder`. The
/// folder's `chain` and `link` files are updated before the round is reported
/// as settled.
pub fn run(folder: &Path) -> Result<(), Error> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let job: Job = serde_json::from_str(&input)?;
    let app = &*tachyon::new_app()?;
    let rng = &mut tachyon::new_rng();

    let (chain_file, link_file) = (folder.join("chain"), folder.join("link"));
    let mut chain = if chain_file.exists() {
        Chain::from_bytes(&fs::read(&chain_file)?)?
    } else {
        Chain::new()
    };

    let mut orders = player_orders(rng, &job.payments)?;
    let house = House::new(rng, job.house);
    let wallets: Vec<(Keys, Vec<Note>)> = (0..job.wallets)
        .map(|_| {
            let keys = Keys::random(rng);
            let notes = (0..job.notes_per_wallet)
                .map(|_| keys.note(rng, job.note_credits))
                .collect();
            (keys, notes)
        })
        .collect();
    let minted: Vec<_> = (wallets.iter().flat_map(|(_, notes)| notes))
        .chain(&house.notes)
        .copied()
        .collect();
    let mut stamp = 0;
    if !minted.is_empty() {
        stamp = chain.mint(&minted)?;
        orders.extend(house.orders(rng, stamp));
    }
    let wallets: Vec<_> = wallets
        .iter()
        .map(|(keys, notes)| {
            let notes: Vec<_> = notes.iter().map(|n| SavedNote::new(n, stamp)).collect();
            json!({ "key": hex(&keys.to_bytes()), "notes": notes })
        })
        .collect();

    // Only notes from before the newest stamp need the link.
    let old = |order: &Order| order.inputs.iter().any(|note| chain.needs_link(note.stamp));
    let linked = orders.iter().any(old);
    if linked {
        if link_file.exists() {
            chain.restore_span(&fs::read(&link_file)?)?;
        }
        chain.link(rng, app)?;
        fs::write(&link_file, chain.span_to_bytes()?)?;
    }

    if orders.is_empty() {
        fs::write(&chain_file, chain.to_bytes())?;
        return tell(json!({
            "event": "settled", "linked": false, "stamps": chain.len(),
            "aggregate_ms": 0, "wallets": wallets, "payments": [],
        }));
    }

    let start = Instant::now();
    let (block, payments) = prove(rng, app, &chain, &orders)?;
    let proving = start.elapsed();
    tell(json!({ "event": "racing" }))?;
    let (stamp, aggregate) = race::check_and_settle(rng, app, &mut chain, &block)?;
    fs::write(&chain_file, chain.to_bytes())?;
    let settled: Vec<_> = orders
        .iter()
        .zip(&payments)
        .take(job.payments.len())
        .map(|(order, payment)| {
            let [paid, change] = [0, 1].map(|index| SavedNote::new(&order.outputs[index], stamp));
            json!({ "paid": paid, "change": change, "txid": hex(&payment.txid) })
        })
        .collect();
    tell(json!({
        "event": "settled", "linked": linked, "stamps": chain.len(),
        "aggregate_ms": millis(aggregate), "wallets": wallets, "payments": settled,
    }))?;

    // The payments are settled. What follows is only the comparison.
    let separate = race::check_separately(rng, app, &payments, |checked, spent| {
        let _ = tell(json!({
            "event": "checked", "checked": checked, "separate_ms": millis(spent),
        }));
    })?;
    let times = Times {
        aggregate,
        separate,
        parallel: None,
        proving: Some(proving),
    };
    let result = Showdown::new(&block, &payments, &times)?;
    tell(json!({ "event": "done", "result": result }))
}

fn player_orders(rng: &mut StdRng, transfers: &[Transfer]) -> Result<Vec<Order>, Error> {
    let mut orders = Vec::new();
    for transfer in transfers {
        let keys = Keys::from_bytes(unhex(&transfer.from)?);
        let payee = Keys::from_bytes(unhex(&transfer.to)?);
        let total: u64 = transfer.inputs.iter().map(|note| note.amount).sum();
        if transfer.inputs.len() > MAX_INPUTS {
            return Err("a payment spends too many notes".into());
        }
        let change = total
            .checked_sub(transfer.amount)
            .ok_or("a payment spends more than its notes hold")?;
        orders.push(Order {
            inputs: transfer
                .inputs
                .iter()
                .map(|note| note.restore(&keys))
                .collect::<Result<_, _>>()?,
            outputs: vec![payee.note(rng, transfer.amount), keys.note(rng, change)],
            keys,
        });
    }
    Ok(orders)
}

/// Prove the payments in turn, merging each into the block as soon as it is
/// ready. That keeps at most two unfinished proofs, of 34 MB each, in memory.
fn prove(
    rng: &mut StdRng,
    app: &App<'_>,
    chain: &Chain,
    orders: &[Order],
) -> Result<(Block, Vec<tachyon::Payment>), Error> {
    let snapshot = chain.snapshot();
    let mut payments = Vec::new();
    let mut whole = None;
    for (index, order) in orders.iter().enumerate() {
        let (payment, part) = tachyon::prove_payment(rng, app, &snapshot, order)?;
        payments.push(payment);
        tell(
            json!({ "event": "proving", "proved": index + 1, "merged": index.saturating_sub(1) }),
        )?;
        whole = Some(match whole {
            None => part,
            Some(whole) => tachyon::merge(rng, app, whole, part)?,
        });
        tell(json!({ "event": "proving", "proved": index + 1, "merged": index }))?;
    }
    let whole = whole.ok_or("a block needs a payment")?;
    Ok((Block::seal(rng, app, whole, &payments)?, payments))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        let bytes = [0xa5; 32];
        assert_eq!(unhex(&hex(&bytes)).unwrap(), bytes);
        assert!(unhex("zz").is_err());
        assert!(unhex(&"é".repeat(32)).is_err());
    }

    #[test]
    fn a_payment_cannot_exceed_its_notes() {
        let transfer = Transfer {
            from: hex(&[1; 32]),
            to: hex(&[2; 32]),
            amount: 5,
            inputs: vec![],
        };
        assert!(player_orders(&mut tachyon::new_rng(), &[transfer]).is_err());
    }
}
