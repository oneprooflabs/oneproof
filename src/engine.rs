//! The live game: players, their credits, and the loop that turns queued
//! payments into blocks and races the two ways of checking them.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rand::rngs::StdRng;
use serde::Serialize;
use tokio::sync::watch;
use zcash_tachyon::Note;

use crate::checker::Checkers;
use crate::prover::Prover;
use crate::tachyon::{
    self, App, Block, Chain, Error, Keys, MAX_BLOCK_PAYMENTS, MAX_INPUTS, Order, OwnedNote, Payment,
};

pub const GOAL: usize = 1_000;
const STARTING_NOTES: usize = 5;
const NOTE_CREDITS: u64 = 20;
/// Wallets funded ahead of time, so joining never waits for a block.
const READY_WALLETS: usize = 64;
const MAX_PLAYERS: usize = 5_000;
const MAX_QUEUED: usize = 2_000;
const MAX_RECEIPTS: usize = 30;
const BLOCKS_SHOWN: usize = 12;
/// How long a block stays open for more payments after the first one.
const BLOCK_WINDOW: Duration = Duration::from_secs(8);

type PlayerId = usize;

#[derive(Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Queued,
    Proving,
    Settled,
    Failed,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Sent,
    Received,
}

/// One line of a player's private history. Only its owner is ever sent it.
#[derive(Clone, Serialize)]
struct Receipt {
    id: u64,
    direction: Direction,
    with: String,
    amount: u64,
    message: String,
    status: Status,
    block: Option<usize>,
    txid: Option<String>,
}

struct Player {
    handle: String,
    keys: Keys,
    spendable: Vec<OwnedNote>,
    receipts: Vec<Receipt>,
}

/// A player's payment, and everything needed to settle or refund it.
#[derive(Clone)]
struct Transfer {
    id: u64,
    from: PlayerId,
    to: PlayerId,
    inputs: Vec<OwnedNote>,
    paid: Note,
    change: Note,
}

/// Both ways of checking one block, measured on the same payments.
#[derive(Clone, Serialize)]
pub struct Showdown {
    pub block: usize,
    pub payments: usize,
    pub finished_at: u64,
    /// Checking the block with its one aggregate proof.
    pub aggregate_ms: f64,
    /// Checking every payment's own proof, one after another.
    pub separate_ms: f64,
    /// Checking every payment's own proof, one on each of `cores` threads.
    pub separate_parallel_ms: f64,
    pub cores: usize,
    pub aggregate_proof_bytes: usize,
    pub separate_proof_bytes: usize,
    pub aggregate_total_bytes: usize,
    pub separate_total_bytes: usize,
    /// Proving every payment and merging the proofs into one.
    pub proving_ms: f64,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Phase {
    #[default]
    Starting,
    Idle,
    Filling,
    Proving,
    Racing,
}

/// The block being built or raced right now.
#[derive(Clone, Default, Serialize)]
struct Current {
    phase: Phase,
    block: usize,
    payments: usize,
    proved: usize,
    merged: usize,
    aggregate_ms: Option<f64>,
    checked: usize,
    separate_ms: f64,
    /// How long this phase has run and, while filling, how long it has left.
    #[serde(skip)]
    since: Option<Instant>,
    elapsed_ms: u64,
    window_ms: u64,
}

/// What everyone sees. It never names a player or an amount.
#[derive(Serialize)]
struct Public<'a> {
    goal: usize,
    settled: usize,
    players: usize,
    queued: usize,
    max_run: usize,
    current: &'a Current,
    blocks: &'a [Showdown],
    error: Option<&'a str>,
}

#[derive(Serialize)]
pub struct Me {
    handle: String,
    spendable: u64,
    /// Change on its way back from payments that have not settled.
    settling: u64,
    /// The most one payment can send right now.
    sendable: u64,
    receipts: Vec<Receipt>,
}

struct State {
    players: Vec<Player>,
    handles: HashMap<String, PlayerId>,
    tokens: HashMap<String, PlayerId>,
    ready: Vec<(Keys, Vec<OwnedNote>)>,
    transfers: Vec<Transfer>,
    active: Vec<Transfer>,
    /// Test payments asked for with the run button, not yet in a block.
    run: usize,
    running: bool,
    next_id: u64,
    settled: usize,
    blocks: Vec<Showdown>,
    current: Current,
    error: Option<String>,
    closed: bool,
    rng: StdRng,
}

pub struct Game {
    state: Mutex<State>,
    wake: Condvar,
    updates: watch::Sender<String>,
    max_run: usize,
}

/// The threads a game runs its proofs on.
pub struct Machine {
    pub prover: Prover,
    pub checkers: Checkers,
}

/// A request the player can fix. The text is shown to them as is.
pub type Refusal = String;

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Pick notes for `amount`: the smallest single note that covers it, or the
/// largest few together.
fn choose(notes: &[OwnedNote], amount: u64) -> Option<Vec<usize>> {
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&index| notes[index].amount());
    if let Some(&single) = order.iter().find(|&&index| notes[index].amount() >= amount) {
        return Some(vec![single]);
    }
    let mut total = 0;
    let mut chosen = Vec::new();
    for &index in order.iter().rev().take(MAX_INPUTS) {
        total += notes[index].amount();
        chosen.push(index);
        if total >= amount {
            return Some(chosen);
        }
    }
    None
}

fn sendable(notes: &[OwnedNote]) -> u64 {
    let mut amounts: Vec<u64> = notes.iter().map(OwnedNote::amount).collect();
    amounts.sort_unstable_by(|a, b| b.cmp(a));
    amounts.iter().take(MAX_INPUTS).sum()
}

impl State {
    fn receipt(&mut self, player: PlayerId, id: u64, change: impl FnOnce(&mut Receipt)) {
        let receipts = &mut self.players[player].receipts;
        if let Some(receipt) = receipts.iter_mut().find(|receipt| receipt.id == id) {
            change(receipt);
        }
    }

    fn add_receipt(&mut self, player: PlayerId, receipt: Receipt) {
        let receipts = &mut self.players[player].receipts;
        receipts.insert(0, receipt);
        receipts.truncate(MAX_RECEIPTS);
    }

    fn phase(&mut self, phase: Phase) {
        self.current.phase = phase;
        self.current.since = Some(Instant::now());
    }
}

impl Game {
    pub fn new(max_run: usize) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                players: Vec::new(),
                handles: HashMap::new(),
                tokens: HashMap::new(),
                ready: Vec::new(),
                transfers: Vec::new(),
                active: Vec::new(),
                run: 0,
                running: false,
                next_id: 1,
                settled: 0,
                blocks: Vec::new(),
                current: Current::default(),
                error: None,
                closed: false,
                rng: tachyon::new_rng(),
            }),
            wake: Condvar::new(),
            updates: watch::channel(String::from("{}")).0,
            max_run: max_run.min(MAX_BLOCK_PAYMENTS),
        })
    }

    pub fn updates(&self) -> watch::Receiver<String> {
        self.updates.subscribe()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn announce(&self, state: &mut State) {
        let current = &mut state.current;
        current.elapsed_ms = current
            .since
            .map_or(0, |since| since.elapsed().as_millis() as u64);
        current.window_ms = BLOCK_WINDOW.as_millis() as u64;
        let first = state.blocks.len().saturating_sub(BLOCKS_SHOWN);
        let view = Public {
            goal: GOAL,
            settled: state.settled,
            players: state.players.len(),
            queued: state.transfers.len() + state.run,
            max_run: self.max_run,
            current: &state.current,
            blocks: &state.blocks[first..],
            error: state.error.as_deref(),
        };
        self.updates
            .send_replace(serde_json::to_string(&view).expect("the view serializes"));
    }

    /// Change the state and tell every open page.
    fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.lock();
        let result = change(&mut state);
        self.announce(&mut state);
        result
    }

    /// Claim a handle and a funded wallet. Returns the player's secret token.
    pub fn join(&self, handle: &str) -> Result<String, Refusal> {
        let handle = handle.trim().trim_start_matches('@').to_lowercase();
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        if !(2..=16).contains(&handle.len()) || !handle.chars().all(allowed) {
            return Err("Use 2 to 16 letters, numbers or underscores.".into());
        }
        self.update(|state| {
            if state.closed {
                return Err("This chain is full. The host needs to restart it.".into());
            }
            if state.handles.contains_key(&handle) {
                return Err(format!("@{handle} is taken. Try another handle."));
            }
            if state.players.len() >= MAX_PLAYERS {
                return Err("Every seat is taken for this event.".into());
            }
            let Some((keys, spendable)) = state.ready.pop() else {
                return Err("Test credits are being minted. Try again after this block.".into());
            };
            let mut token = [0; 32];
            rand::Rng::fill_bytes(&mut state.rng, &mut token);
            let token = hex(&token);
            let id = state.players.len();
            state.handles.insert(handle.clone(), id);
            state.tokens.insert(token.clone(), id);
            state.players.push(Player {
                handle,
                keys,
                spendable,
                receipts: Vec::new(),
            });
            Ok(token)
        })
    }

    pub fn me(&self, token: &str) -> Option<Me> {
        let state = self.lock();
        let id = *state.tokens.get(token)?;
        let player = &state.players[id];
        let settling = state
            .transfers
            .iter()
            .chain(&state.active)
            .filter(|transfer| transfer.from == id)
            .map(|transfer| u64::from(transfer.change.value))
            .sum();
        Some(Me {
            handle: player.handle.clone(),
            spendable: player.spendable.iter().map(OwnedNote::amount).sum(),
            settling,
            sendable: sendable(&player.spendable),
            receipts: player.receipts.clone(),
        })
    }

    /// Queue a private payment between two players.
    pub fn send(&self, token: &str, to: &str, amount: u64, message: &str) -> Result<(), Refusal> {
        let to = to.trim().trim_start_matches('@').to_lowercase();
        let message: String = message.trim().chars().take(80).collect();
        self.update(|state| {
            let from = *state
                .tokens
                .get(token)
                .ok_or("Join first to send credits.")?;
            if state.closed {
                return Err("This chain is full. The host needs to restart it.".into());
            }
            let to = *state
                .handles
                .get(&to)
                .ok_or_else(|| format!("Nobody called @{to} has joined yet."))?;
            if from == to {
                return Err("Send to someone else. You already have your own credits.".into());
            }
            if amount == 0 {
                return Err("Send at least 1 credit.".into());
            }
            if state.transfers.len() >= MAX_QUEUED {
                return Err("The queue is full. Try again after this block.".into());
            }
            let notes = &state.players[from].spendable;
            let Some(mut chosen) = choose(notes, amount) else {
                return Err(match sendable(notes) {
                    0 => "Your credits are settling. They come back after this block.".into(),
                    most => format!("You can send up to {most} credits right now."),
                });
            };
            // Remove from the back so earlier indexes stay valid.
            chosen.sort_unstable_by(|a, b| b.cmp(a));
            let inputs: Vec<_> = chosen
                .into_iter()
                .map(|index| state.players[from].spendable.swap_remove(index))
                .collect();
            let total: u64 = inputs.iter().map(OwnedNote::amount).sum();
            let paid = state.players[to].keys.note(&mut state.rng, amount);
            let change = state.players[from]
                .keys
                .note(&mut state.rng, total - amount);
            let id = state.next_id;
            state.next_id += 1;
            for (player, direction, with) in
                [(from, Direction::Sent, to), (to, Direction::Received, from)]
            {
                let with = state.players[with].handle.clone();
                let message = message.clone();
                state.add_receipt(
                    player,
                    Receipt {
                        id,
                        direction,
                        with,
                        amount,
                        message,
                        status: Status::Queued,
                        block: None,
                        txid: None,
                    },
                );
            }
            state.transfers.push(Transfer {
                id,
                from,
                to,
                inputs,
                paid,
                change,
            });
            self.wake.notify_all();
            Ok(())
        })
    }

    /// Queue `count` test payments between two house wallets.
    pub fn run(&self, count: usize) -> Result<(), Refusal> {
        if count == 0 || count > self.max_run {
            return Err(format!("Pick between 1 and {} payments.", self.max_run));
        }
        self.update(|state| {
            if state.closed {
                return Err("This chain is full. The host needs to restart it.".into());
            }
            if state.run > 0 || state.running {
                return Err("A run is already going. Watch it, then start yours.".into());
            }
            state.run = count;
            self.wake.notify_all();
            Ok(())
        })
    }

    /// Build blocks forever. Runs on its own thread.
    pub fn play(&self, machine: &Machine) -> Result<(), Error> {
        let app = &*tachyon::new_app()?;
        let mut rng = tachyon::new_rng();
        let mut chain = Chain::new();
        loop {
            self.fund_wallets(&mut rng, app, &mut chain)?;
            if chain.is_full() {
                self.update(|state| {
                    state.closed = true;
                    state.phase(Phase::Idle);
                });
                return Ok(());
            }
            let (transfers, run) = self.wait_for_payments();
            if let Err(error) = self.block(&mut rng, app, machine, &mut chain, &transfers, run) {
                eprintln!("block failed: {error}");
                self.refund(transfers);
            }
        }
    }

    fn fund_wallets(
        &self,
        rng: &mut StdRng,
        app: &App<'_>,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        if self.lock().ready.len() > READY_WALLETS / 2 || chain.is_full() {
            return Ok(());
        }
        let wallets: Vec<(Keys, Vec<Note>)> = (0..READY_WALLETS)
            .map(|_| {
                let keys = Keys::random(rng);
                let notes = (0..STARTING_NOTES)
                    .map(|_| keys.note(rng, NOTE_CREDITS))
                    .collect();
                (keys, notes)
            })
            .collect();
        let minted: Vec<_> = wallets
            .iter()
            .flat_map(|(_, notes)| notes.clone())
            .collect();
        let stamp = chain.mint(rng, app, &minted)?;
        self.update(|state| {
            state.ready.extend(wallets.into_iter().map(|(keys, notes)| {
                let notes = notes.into_iter().map(|note| OwnedNote { note, stamp });
                (keys, notes.collect())
            }));
        });
        Ok(())
    }

    /// Sleep until someone pays, then hold the block open for a moment.
    fn wait_for_payments(&self) -> (Vec<Transfer>, usize) {
        let mut state = self.lock();
        if state.transfers.is_empty() && state.run == 0 {
            state.phase(Phase::Idle);
            self.announce(&mut state);
        }
        while state.transfers.is_empty() && state.run == 0 {
            state = self.wake.wait(state).unwrap();
        }
        let number = state.blocks.len() + 1;
        state.current = Current {
            block: number,
            ..Current::default()
        };
        state.error = None;
        state.phase(Phase::Filling);
        let opened = Instant::now();
        loop {
            let queued = state.transfers.len() + state.run;
            state.current.payments = queued.min(MAX_BLOCK_PAYMENTS);
            self.announce(&mut state);
            let left = BLOCK_WINDOW.saturating_sub(opened.elapsed());
            // A run asked for a race now; it doesn't wait for company.
            if left.is_zero() || state.run > 0 || queued >= MAX_BLOCK_PAYMENTS {
                break;
            }
            state = self.wake.wait_timeout(state, left).unwrap().0;
        }
        let take = state.transfers.len().min(MAX_BLOCK_PAYMENTS);
        let transfers: Vec<_> = state.transfers.drain(..take).collect();
        let run = state.run.min(MAX_BLOCK_PAYMENTS - take);
        state.run -= run;
        state.running = run > 0;
        state.active.clone_from(&transfers);
        for transfer in &transfers {
            for player in [transfer.from, transfer.to] {
                state.receipt(player, transfer.id, |receipt| {
                    receipt.status = Status::Proving
                });
            }
        }
        state.current.payments = take + run;
        state.phase(Phase::Proving);
        self.announce(&mut state);
        (transfers, run)
    }

    fn block(
        &self,
        rng: &mut StdRng,
        app: &App<'_>,
        machine: &Machine,
        chain: &mut Chain,
        transfers: &[Transfer],
        run: usize,
    ) -> Result<(), Error> {
        let mut orders: Vec<Order> = {
            let state = self.lock();
            transfers
                .iter()
                .map(|transfer| Order {
                    keys: state.players[transfer.from].keys.clone(),
                    inputs: transfer.inputs.clone(),
                    outputs: vec![transfer.paid, transfer.change],
                })
                .collect()
        };
        orders.extend(house_payments(rng, app, chain, run)?);
        let count = orders.len();

        let start = Instant::now();
        let (payments, whole) =
            machine
                .prover
                .run(chain.snapshot(), orders, |proved, merged| {
                    self.update(|state| {
                        state.current.proved = proved;
                        state.current.merged = merged;
                    });
                })?;
        let block = Block::seal(rng, app, whole, &payments)?;
        let proving = start.elapsed();

        self.update(|state| state.phase(Phase::Racing));
        let start = Instant::now();
        block.verify(rng, app)?;
        let aggregate = start.elapsed();
        let stamp = chain.settle(rng, app, &block)?;
        self.settle(transfers, &payments, stamp, count, aggregate);

        // The payments are settled. What follows is only the comparison.
        let payments = Arc::new(payments);
        let mut separate = Duration::ZERO;
        let mut shown = Instant::now();
        for (index, payment) in payments.iter().enumerate() {
            let start = Instant::now();
            payment.verify(rng, app)?;
            separate += start.elapsed();
            if shown.elapsed() > Duration::from_millis(100) || index + 1 == count {
                shown = Instant::now();
                self.update(|state| {
                    state.current.checked = index + 1;
                    state.current.separate_ms = millis(separate);
                });
            }
        }
        let parallel = machine.checkers.verify(&payments)?;

        let ours = block.bytes()?;
        let (mut proofs, mut total) = (0, 0);
        for payment in payments.iter() {
            let bytes = payment.bytes()?;
            proofs += bytes.proofs;
            total += bytes.total;
        }
        self.update(|state| {
            state.running = false;
            state.blocks.push(Showdown {
                block: state.current.block,
                payments: count,
                finished_at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |now| now.as_secs()),
                aggregate_ms: millis(aggregate),
                separate_ms: millis(separate),
                separate_parallel_ms: millis(parallel),
                cores: machine.checkers.count(),
                aggregate_proof_bytes: ours.proofs,
                separate_proof_bytes: proofs,
                aggregate_total_bytes: ours.total,
                separate_total_bytes: total,
                proving_ms: millis(proving),
            });
        });
        Ok(())
    }

    fn settle(
        &self,
        transfers: &[Transfer],
        payments: &[Payment],
        stamp: usize,
        count: usize,
        aggregate: Duration,
    ) {
        self.update(|state| {
            let block = state.current.block;
            // The prover keeps payments in order, players' payments first.
            for (transfer, payment) in transfers.iter().zip(payments) {
                for (player, note) in [
                    (transfer.to, transfer.paid),
                    (transfer.from, transfer.change),
                ] {
                    if u64::from(note.value) > 0 {
                        state.players[player]
                            .spendable
                            .push(OwnedNote { note, stamp });
                    }
                    let txid = hex(&payment.txid);
                    state.receipt(player, transfer.id, |receipt| {
                        receipt.status = Status::Settled;
                        receipt.block = Some(block);
                        receipt.txid = Some(txid);
                    });
                }
            }
            state.active.clear();
            state.settled += count;
            state.current.aggregate_ms = Some(millis(aggregate));
        });
    }

    /// Give the inputs of a failed block back to their owners.
    fn refund(&self, transfers: Vec<Transfer>) {
        self.update(|state| {
            // A block that settled and then failed its comparison owes nothing.
            if !state.active.is_empty() {
                for transfer in transfers {
                    for player in [transfer.from, transfer.to] {
                        state.receipt(player, transfer.id, |receipt| {
                            receipt.status = Status::Failed
                        });
                    }
                    state.players[transfer.from]
                        .spendable
                        .extend(transfer.inputs);
                }
                state.active.clear();
            }
            state.running = false;
            state.error = Some("The last block failed. Its payments were returned.".into());
        });
    }
}

/// `count` real payments between two throwaway wallets.
fn house_payments(
    rng: &mut StdRng,
    app: &App<'_>,
    chain: &mut Chain,
    count: usize,
) -> Result<Vec<Order>, Error> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let (payer, payee) = (Keys::random(rng), Keys::random(rng));
    let notes: Vec<_> = (0..count).map(|_| payer.note(rng, NOTE_CREDITS)).collect();
    let stamp = chain.mint(rng, app, &notes)?;
    Ok(notes
        .into_iter()
        .enumerate()
        .map(|(index, note)| {
            let amount = 1 + index as u64 % NOTE_CREDITS;
            Order {
                keys: payer.clone(),
                inputs: vec![OwnedNote { note, stamp }],
                outputs: vec![
                    payee.note(rng, amount),
                    payer.note(rng, NOTE_CREDITS - amount),
                ],
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_chosen_to_cover_the_amount() {
        let mut rng = tachyon::new_rng();
        let keys = Keys::random(&mut rng);
        let notes: Vec<_> = [20, 5, 20, 20, 9, 20]
            .map(|amount| OwnedNote {
                note: keys.note(&mut rng, amount),
                stamp: 0,
            })
            .into();
        let total = |amount| -> Option<u64> {
            let chosen = choose(&notes, amount)?;
            assert!(chosen.len() <= MAX_INPUTS);
            Some(chosen.into_iter().map(|index| notes[index].amount()).sum())
        };
        assert_eq!(total(5), Some(5));
        assert_eq!(total(6), Some(9));
        assert_eq!(total(21), Some(40));
        assert_eq!(total(80), Some(80));
        assert_eq!(total(81), None);
        assert_eq!(sendable(&notes), 80);
    }

    /// Two players, one payment, and the credits still add up afterwards.
    #[test]
    fn a_payment_between_players_settles() {
        let game = Game::new(4);
        let machine = Machine {
            prover: Prover::start(2, 3).unwrap(),
            checkers: Checkers::start(2).unwrap(),
        };
        let player = Arc::clone(&game);
        std::thread::spawn(move || player.play(&machine));
        let join = |handle| loop {
            match game.join(handle) {
                Ok(token) => break token,
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        let (alice, bob) = (join("alice"), join("@Bob"));
        assert!(game.join("alice").is_err());
        assert!(game.send("nobody", "bob", 1, "").is_err());
        assert!(game.send(&alice, "alice", 1, "").is_err());
        assert!(game.send(&alice, "bob", 81, "").is_err());
        game.send(&alice, "bob", 30, "gm").unwrap();
        let before = game.me(&alice).unwrap();
        assert_eq!((before.spendable, before.settling), (60, 10));

        while game.me(&bob).unwrap().spendable != 130 {
            std::thread::sleep(Duration::from_millis(50));
        }
        let after = game.me(&alice).unwrap();
        assert_eq!((after.spendable, after.settling), (70, 0));
        let receipt = &game.me(&bob).unwrap().receipts[0];
        assert!(receipt.status == Status::Settled && receipt.with == "alice");
        // The public view says a payment settled, not whose it was.
        let public = game.updates().borrow().clone();
        assert!(public.contains("\"settled\":1"));
        assert!(!public.contains("alice") && !public.contains("bob"));
    }
}
