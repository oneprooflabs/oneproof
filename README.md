<img src="web/images/icon.svg" alt="oneproof logo" width="96">

# oneproof

**1,000 private payments. One proof.**

oneproof is a live challenge for [Tachyon](https://tachyon.z.cash/), the
proposed Zcash scaling upgrade. People join from a browser, get test credits and
pay each other privately. The backend proves every payment, merges all the proofs
in a block into one, and then races the two ways of checking that block:

- **One by one:** check every payment's own proof.
- **One proof:** check a single proof that covers all of them.

[**Try it live**](https://one-proof.vercel.app), or replay the record run there.

## The record run

1,000 payments in one block, on an Apple M5 Pro with 15 cores
([raw result](benchmarks/challenge-1000.json)):

| | One by one | One proof | |
| --- | ---: | ---: | ---: |
| Time to check | 106.9 s | 1.67 s | **64× faster** |
| Time to check, separate proofs on all 15 cores | 13.0 s | 1.67 s | **7.8× faster** |
| Proof data | 6.2 MB | 6.2 KB | **1,000× smaller** |
| Whole block | 7.0 MB | 0.76 MB | **9.2× smaller** |

Proving and merging the block took 40 minutes. That is a single run, so expect
some variation.

## Race on your own computer

You need Git and [Rust](https://rustup.rs) 1.97 or newer. The first build takes a
few minutes.

```sh
git clone https://github.com/oneprooflabs/oneproof
cd oneproof
cargo run --release -- bench 10
```

This proves 10 payments, races them and prints the result as JSON. Any size up to
1,000 works.

## Host the live site

The backend is a [Convex](https://convex.dev) project and the page is static.
Besides Rust, you need [Bun](https://bun.sh) 1.4 or newer and
[cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild), which builds the
engine for Convex's Linux machines.

```sh
bun install
bun run engine               # build the engine into convex/engine_binary.js
bun run push                 # deploy the functions
bunx convex run rounds:start # mint the first wallets
bun run site                 # write the page to dist/
```

To work on it, run these in two terminals. The page reloads when you edit `web/`
and uses the deployment `convex dev` wrote to `.env.local`. Build the engine
first, because the functions import it.

```sh
bunx convex dev              # push the functions as you edit them
bun dev                      # serve the page on http://localhost:3000
```

To wipe everything and start a new chain, run `bunx convex run rounds:restart`.

Set `data-convex` in [`web/index.html`](web/index.html) to your deployment's URL,
then host `dist/` anywhere. `vercel.json` does that on Vercel.

The limits in [`convex/limits.ts`](convex/limits.ts) keep a public site inside
Convex's free plan: races of up to 5 payments and 16 minutes of proving a day.
Raise them on a paid plan. Proving a payment there has taken between 25 seconds
and 3 minutes, because Convex runs on faster and slower machines.

## How it works

1. **Pay.** A payment spends up to four shielded notes and creates two: one for
   the recipient, one for change. It gets its own Tachyon proof.
2. **Merge.** Proofs are merged in pairs until one covers the whole block.
3. **Check.** The block passes only if every signature, the list of covered
   payments and the aggregate proof all check out. The chain then rejects any
   payment that spends a note twice, and settles the rest.
4. **Race.** The same payments are checked again, one by one, with their own
   proofs. The bench does it once more with one thread per core, which is the
   best case for checking them separately.

Convex stores the wallets, payments and chain, and pushes every change to the
page. For each block it starts the Rust engine, which reads the chain and the
payments, prints its progress as JSON lines and exits. New notes, balances and
the new chain are saved in one transaction, so a failed block changes nothing and
returns its payments.

| File | What is in it |
| --- | --- |
| [`engine/src/tachyon`](engine/src/tachyon) | Notes, payments, merging, blocks and the chain |
| [`engine/src/round.rs`](engine/src/round.rs) | One block for the backend |
| [`engine/src/race.rs`](engine/src/race.rs) | Test payments and the comparison |
| [`engine/src/prover.rs`](engine/src/prover.rs), [`engine/src/checker.rs`](engine/src/checker.rs) | The bench's threads |
| [`convex/game.ts`](convex/game.ts) | What the page can see and do |
| [`convex/rounds.ts`](convex/rounds.ts), [`convex/engine.ts`](convex/engine.ts) | The steps of a block, and running the engine |
| [`web/`](web) | The page |

## What the numbers mean

- Both sides use the same payments, library and machine. Times include signature
  checks. They exclude proving, merging, networking and disk.
- "One by one" is Tachyon without merging. It is not a benchmark of Zcash today,
  whose proof system is different.
- Merging moves work from every checker to one prover. Making the proofs takes
  far longer than checking them, and each result reports that time as
  `proving_ms`.

## What this is not

- **Not a network.** It is one backend with its own small chain, not Zcash.
- **Not private from the host.** The backend holds the demo wallets, so whoever
  runs it can see payments. A real wallet keeps its own keys.
- **Not money.** Test credits come from a faucet and have no value.
- **Not audited.** Tachyon is still in development, and so is this.

## License

[MIT](LICENSE). Google Sans and Chelsea Market are used
under the SIL Open Font License; see [`web/fonts`](web/fonts). Tachyon and its dependencies keep
their own licenses.

oneproof is independent. It is not affiliated with Project Tachyon, Zcash or
Electric Coin Co.
