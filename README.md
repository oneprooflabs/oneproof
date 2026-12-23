# One Proof

**1,000 private payments. One proof.**

![The One Proof home page: a white disc with a burning 1 cut out of it](docs/hero.png)

One Proof is a live challenge for [Tachyon](https://tachyon.z.cash/), the
proposed Zcash scaling upgrade. People join from a browser, get test credits and
pay each other privately. The server proves every payment, merges all the proofs
in a block into one, and then races the two ways of checking that block:

- **One by one:** check every payment's own proof.
- **One proof:** check a single proof that covers all of them.

[**Watch the record run**](https://one-proof.vercel.app) as a replay, or run the app
yourself to make new proofs.

## The record run

1,000 payments in one block, on an Apple M5 Pro with 15 cores
([raw result](results/challenge-1000.json)):

| | One by one | One proof | |
| --- | ---: | ---: | ---: |
| Time to check | 106.9 s | 1.67 s | **64× faster** |
| Time to check, separate proofs on all 15 cores | 13.0 s | 1.67 s | **7.8× faster** |
| Proof data | 6.2 MB | 6.2 KB | **1,000× smaller** |
| Whole block | 7.0 MB | 0.76 MB | **9.2× smaller** |

![The record run: 106.9 seconds one by one, 1.67 seconds with one proof](docs/race.png)

Proving and merging the block took 40 minutes. That is a single run, so expect
some variation.

## Run it

You need Git and [Rust](https://rustup.rs) 1.97 or newer.

```sh
git clone https://github.com/oneprooflabs/one-proof
cd one-proof
cargo run --release
```

Open <http://127.0.0.1:4100>. The first build takes a few minutes.

To race one block without the website and get the result as JSON:

```sh
cargo run --release -- bench 10
```

| Setting | Default | What it does |
| --- | --- | --- |
| `ONE_PROOF_ADDR` | `127.0.0.1:4100` | Address to listen on |
| `ONE_PROOF_MAX_RUN` | `1000` | Most test payments a visitor can start at once |
| `ONE_PROOF_WORKERS` | cores / 3 | Payments proved at the same time, three threads each |

### Publish the replay

`sh scripts/build-site.sh` writes a static site to `dist/`. It plays back
`results/challenge-1000.json` and needs no server; `vercel.json` uses it. Nothing
is proved there, so racing and paying need the app itself.

### Host it for other people

```sh
docker build -t one-proof .
docker run -p 4100:4100 -e ONE_PROOF_MAX_RUN=50 one-proof
```

Lower `ONE_PROOF_MAX_RUN` on a public server: a race of 1,000 keeps every core
busy for a long time, and other payments wait for it. Put HTTPS in front, since
the page sends each player's wallet token with their requests.

## How it works

1. **Pay.** A payment spends up to four shielded notes and creates two: one for
   the recipient, one for change. It gets its own Tachyon proof.
2. **Merge.** Workers merge proofs in pairs until one covers the whole block.
3. **Check.** The block passes only if every signature, the list of covered
   payments and the aggregate proof all check out. The chain then rejects any
   payment that spends a note twice, and settles the rest.
4. **Race.** The same payments are checked again, one by one, with their own
   proofs. Then once more with one thread per core, which is the best case for
   checking them separately.

| File | What is in it |
| --- | --- |
| [`src/tachyon.rs`](src/tachyon.rs) | Notes, payments, merging, blocks and the chain |
| [`src/prover.rs`](src/prover.rs) | The threads that prove and merge |
| [`src/checker.rs`](src/checker.rs) | The threads that check separate proofs on every core |
| [`src/engine.rs`](src/engine.rs) | Players, credits and the block loop |
| [`src/web.rs`](src/web.rs), [`web/`](web) | The API and the page |

## What the numbers mean

- Both sides use the same payments, library and machine. Times include signature
  checks. They exclude proving, merging, networking and disk.
- "One by one" is Tachyon without merging. It is not a benchmark of Zcash today,
  whose proof system is different.
- Merging moves work from every checker to one prover. Making the proofs takes
  far longer than checking them, and each result reports that time as
  `proving_ms`.

## What this is not

- **Not a network.** It is one server with its own in-memory chain. Restarting
  it wipes every wallet and block.
- **Not private from the host.** The server holds the demo wallets, so whoever
  runs it can see payments. A real wallet keeps its own keys.
- **Not money.** Test credits come from a faucet and have no value.
- **Not audited.** Tachyon is still in development, and so is this.

## License

[MIT](LICENSE). Google Sans is used under the
[SIL Open Font License](web/fonts/OFL.txt). Tachyon and its dependencies keep
their own licenses.

One Proof is independent. It is not affiliated with Project Tachyon, Zcash or
Electric Coin Co.
