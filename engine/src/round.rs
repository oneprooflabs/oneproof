//! One round for the Convex backend: read a job and the chain, prove, merge,
//! check, and report progress as one JSON object per line.
//!
//! The process keeps nothing between rounds. The backend stores the chain, the
//! wallets and their notes, and hands back what the next round needs.

use std::io::{Read as _, Write};
use std::path::Path;
use std::time::Instant;

use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::race::{self, House, Showdown, Times, millis};
use crate::store::Store;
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

fn tell(out: &mut impl Write, event: Value) -> Result<(), Error> {
    writeln!(out, "{event}")?;
    Ok(out.flush()?)
}

/// Run the job on standard input against the chain saved in `folder`.
pub fn run(folder: &Path) -> Result<(), Error> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let job = serde_json::from_str(&input)?;
    let app = &*tachyon::new_app()?;
    play(app, &job, &Store::new(folder), &mut std::io::stdout())
}

/// Play one round and report to `out`. The files are saved before the round is
/// reported as settled, and a round that fails before then does not touch them.
fn play(app: &App<'_>, job: &Job, store: &Store, out: &mut impl Write) -> Result<(), Error> {
    let rng = &mut tachyon::new_rng();
    let mut chain = store.load()?;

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
        store.load_link(&mut chain)?;
        chain.link(rng, app)?;
    }

    if orders.is_empty() {
        store.save(&chain, false)?;
        let settled = json!({
            "event": "settled", "linked": false, "stamps": chain.len(),
            "aggregate_ms": 0, "wallets": wallets, "payments": [],
        });
        return tell(out, settled);
    }

    let start = Instant::now();
    let (block, payments) = prove(rng, app, &chain, &orders, out)?;
    let proving = start.elapsed();
    tell(out, json!({ "event": "racing" }))?;
    let (stamp, aggregate) = race::check_and_settle(rng, app, &mut chain, &block)?;
    store.save(&chain, linked)?;
    let settled: Vec<_> = orders
        .iter()
        .zip(&payments)
        .take(job.payments.len())
        .map(|(order, payment)| {
            let [paid, change] = [0, 1].map(|index| SavedNote::new(&order.outputs[index], stamp));
            json!({ "paid": paid, "change": change, "txid": hex(&payment.txid) })
        })
        .collect();
    let settled = json!({
        "event": "settled", "linked": linked, "stamps": chain.len(),
        "aggregate_ms": millis(aggregate), "wallets": wallets, "payments": settled,
    });
    tell(out, settled)?;

    // The payments are settled. What follows is only the comparison.
    let separate = race::check_separately(rng, app, &payments, |checked, spent| {
        let spent = millis(spent);
        let _ = tell(
            out,
            json!({ "event": "checked", "checked": checked, "separate_ms": spent }),
        );
    })?;
    let times = Times {
        aggregate,
        separate,
        parallel: None,
        proving: Some(proving),
    };
    let result = Showdown::new(&block, &payments, &times)?;
    tell(out, json!({ "event": "done", "result": result }))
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
    out: &mut impl Write,
) -> Result<(Block, Vec<tachyon::Payment>), Error> {
    let snapshot = chain.snapshot();
    let mut payments = Vec::new();
    let mut whole = None;
    for (index, order) in orders.iter().enumerate() {
        let (payment, part) = tachyon::prove_payment(rng, app, &snapshot, order)?;
        payments.push(payment);
        let merged = index.saturating_sub(1);
        tell(
            out,
            json!({ "event": "proving", "proved": index + 1, "merged": merged }),
        )?;
        whole = Some(match whole {
            None => part,
            Some(whole) => tachyon::merge(rng, app, whole, part)?,
        });
        tell(
            out,
            json!({ "event": "proving", "proved": index + 1, "merged": index }),
        )?;
    }
    let whole = whole.ok_or("a block needs a payment")?;
    Ok((Block::seal(rng, app, whole, &payments)?, payments))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty folder that goes away with the test.
    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("oneproof-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Play a job and return what its `settled` event said.
    fn settle(store: &Store, job: Value) -> Result<Value, Error> {
        let mut out = Vec::new();
        play(
            tachyon::test_app(),
            &serde_json::from_value(job)?,
            store,
            &mut out,
        )?;
        let events = String::from_utf8(out)?;
        let mut events = events
            .lines()
            .map(|line| serde_json::from_str(line).unwrap());
        Ok(events
            .find(|event: &Value| event["event"] == "settled")
            .unwrap())
    }

    fn job(wallets: usize, payments: Value) -> Value {
        json!({
            "wallets": wallets, "notes_per_wallet": 2, "note_credits": 20,
            "house": 0, "payments": payments,
        })
    }

    #[test]
    fn a_failed_round_leaves_the_folder_as_it_was() {
        let folder = Folder::new("failed-round");
        let store = Store::new(&folder.0);
        let minted = settle(&store, job(1, json!([]))).unwrap();
        let wallet = &minted["wallets"][0];
        let pay = |note: usize| {
            json!([{
                "from": wallet["key"], "to": hex(&[7; 32]), "amount": 5,
                "inputs": [wallet["notes"][note]],
            }])
        };
        settle(&store, job(0, pay(0))).unwrap();

        // The note is spent, which only settling finds out. By then the round
        // has minted a stamp and linked it to the others.
        let before = store.load().unwrap().to_bytes();
        let error = settle(&store, job(1, pay(0))).unwrap_err().to_string();
        assert!(error.contains("double spend"), "{error}");
        assert_eq!(store.load().unwrap().to_bytes(), before);

        // So the wallet's other note, also from an old stamp, can still be spent.
        let settled = settle(&store, job(0, pay(1))).unwrap();
        assert_eq!(settled["linked"], true);
        store.load_link(&mut store.load().unwrap()).unwrap();
    }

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
