//! One round for the Convex backend: read a job and the chain, prove, merge,
//! check, and report progress as one JSON object per line.
//!
//! The process keeps nothing between rounds. The backend stores the chain, the
//! wallets and their notes, and hands back what the next round needs.

use std::collections::HashSet;
use std::io::{Read as _, Write};
use std::path::Path;
use std::time::Instant;

use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::hex;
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

#[derive(Clone, Deserialize, Serialize)]
struct SavedNote {
    amount: u64,
    psi: String,
    rcm: String,
    stamp: usize,
}

impl SavedNote {
    fn new(note: &Note, stamp: usize) -> Self {
        let [psi, rcm] = tachyon::secrets(note).map(|bytes| hex::encode(&bytes));
        Self {
            amount: note.value.into(),
            psi,
            rcm,
            stamp,
        }
    }

    fn restore(&self, owner: &Keys) -> Result<OwnedNote, Error> {
        Ok(OwnedNote {
            note: owner.restore(
                self.amount,
                [hex::decode(&self.psi)?, hex::decode(&self.rcm)?],
            )?,
            stamp: self.stamp,
        })
    }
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

    let mut orders = player_orders(rng, &chain, &job.payments)?;
    let house = House::new(rng, job.house)?;
    let wallets: Vec<(Keys, Vec<Note>)> = (0..job.wallets)
        .map(|_| {
            let keys = Keys::random(rng);
            let notes = (0..job.notes_per_wallet)
                .map(|_| keys.note(rng, job.note_credits))
                .collect::<Result<_, _>>()?;
            Ok((keys, notes))
        })
        .collect::<Result<_, Error>>()?;
    let minted: Vec<_> = (wallets.iter().flat_map(|(_, notes)| notes))
        .chain(&house.notes)
        .copied()
        .collect();
    let mut stamp = 0;
    if !minted.is_empty() {
        stamp = chain.mint(&minted)?;
        orders.extend(house.orders(rng, stamp)?);
    }
    let wallets: Vec<_> = wallets
        .iter()
        .map(|(keys, notes)| {
            let notes: Vec<_> = notes.iter().map(|n| SavedNote::new(n, stamp)).collect();
            json!({ "key": hex::encode(&keys.to_bytes()), "notes": notes })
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
            json!({ "paid": paid, "change": change, "txid": hex::encode(&payment.txid) })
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

/// Turn the players' payments into orders. Proving takes minutes, so whatever
/// would stop the block from settling is looked for first.
fn player_orders(
    rng: &mut StdRng,
    chain: &Chain,
    transfers: &[Transfer],
) -> Result<Vec<Order>, Error> {
    let mut spent = HashSet::new();
    let mut orders = Vec::with_capacity(transfers.len());
    for transfer in transfers {
        if !(1..=MAX_INPUTS).contains(&transfer.inputs.len()) {
            return Err(format!("a payment spends between 1 and {MAX_INPUTS} notes").into());
        }
        let keys = Keys::from_bytes(hex::decode(&transfer.from)?);
        let payee = Keys::from_bytes(hex::decode(&transfer.to)?);
        let mut inputs = Vec::with_capacity(transfer.inputs.len());
        let mut total: u64 = 0;
        for saved in &transfer.inputs {
            let input = saved.restore(&keys)?;
            if !chain.created(&input) {
                return Err("a payment spends a note that is not on the chain".into());
            }
            if !spent.insert(tachyon::secrets(&input.note)) {
                return Err("a note is spent twice in one block".into());
            }
            total = (total.checked_add(saved.amount)).ok_or("a payment's notes overflow")?;
            inputs.push(input);
        }
        let change = (total.checked_sub(transfer.amount))
            .ok_or("a payment spends more than its notes hold")?;
        orders.push(Order {
            inputs,
            outputs: vec![payee.note(rng, transfer.amount)?, keys.note(rng, change)?],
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
        let notes = &wallet["notes"];
        let pay = |inputs: &[&Value]| {
            json!([{
                "from": wallet["key"], "to": hex::encode(&[7; 32]), "amount": 5, "inputs": inputs,
            }])
        };
        let first = settle(&store, job(0, pay(&[&notes[0]]))).unwrap();

        // The note is spent, which only settling finds out. By then the round
        // has minted a stamp and linked it to the others.
        let before = store.load().unwrap().to_bytes();
        let error = settle(&store, job(1, pay(&[&notes[0]])))
            .unwrap_err()
            .to_string();
        assert!(error.contains("double spend"), "{error}");
        assert_eq!(store.load().unwrap().to_bytes(), before);

        // So the wallet's other note, also from an old stamp, can still be spent,
        // and so can the change from the payment that settled.
        let change = &first["payments"][0]["change"];
        let settled = settle(&store, job(0, pay(&[&notes[1], change]))).unwrap();
        assert_eq!(settled["linked"], true);
        store.load_link(&mut store.load().unwrap()).unwrap();
    }

    #[test]
    fn a_job_that_cannot_settle_is_refused_before_proving() {
        let rng = &mut tachyon::new_rng();
        let (payer, payee) = (Keys::random(rng), Keys::random(rng));
        let mut chain = Chain::new();
        let notes = [20, 30].map(|amount| payer.note(rng, amount).unwrap());
        let stamp = chain.mint(&notes).unwrap();
        let [twenty, thirty] = [0, 1].map(|index| SavedNote::new(&notes[index], stamp));
        let pay = |from: &Keys, amount: u64, inputs: &[&SavedNote]| Transfer {
            from: hex::encode(&from.to_bytes()),
            to: hex::encode(&payee.to_bytes()),
            amount,
            inputs: inputs.iter().map(|&note| note.clone()).collect(),
        };
        let mut refusal = |transfers: &[Transfer]| {
            let orders = player_orders(rng, &chain, transfers);
            orders.map_or_else(|error| error.to_string(), |_| "accepted".into())
        };

        assert_eq!(refusal(&[pay(&payer, 45, &[&twenty, &thirty])]), "accepted");
        assert!(refusal(&[pay(&payer, 0, &[])]).contains("between 1 and 4"));
        assert!(refusal(&[pay(&payer, 21, &[&twenty])]).contains("more than its notes hold"));

        // The same note twice, in one payment and across two.
        let twice = "a note is spent twice in one block";
        assert_eq!(refusal(&[pay(&payer, 5, &[&twenty, &twenty])]), twice);
        let both = [pay(&payer, 5, &[&twenty]), pay(&payer, 6, &[&twenty])];
        assert_eq!(refusal(&both), twice);

        // A wrong stamp, amount or owner makes it a note nobody published.
        let nowhere = "a payment spends a note that is not on the chain";
        let elsewhere = SavedNote {
            stamp: 9,
            ..twenty.clone()
        };
        assert_eq!(refusal(&[pay(&payer, 5, &[&elsewhere])]), nowhere);
        let richer = SavedNote {
            amount: 2_000,
            ..twenty.clone()
        };
        assert_eq!(refusal(&[pay(&payer, 5, &[&richer])]), nowhere);
        assert_eq!(refusal(&[pay(&payee, 5, &[&twenty])]), nowhere);
        let absurd = SavedNote {
            amount: u64::MAX,
            ..twenty
        };
        assert_ne!(refusal(&[pay(&payer, 5, &[&absurd])]), "accepted");
    }
}
