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

1,000 payments in one block, on one machine with 15 cores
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

## How it works

Every payment gets its own Tachyon proof. Proofs are merged in pairs until one covers
the whole block. A block settles only if its signatures, its list of payments and its
one proof all check out, and no note is spent twice.

| Folder | What is in it |
| --- | --- |
| [`engine/`](engine) | The Rust engine that proves, merges and checks payments |
| [`convex/`](convex) | The backend that stores wallets, payments and the chain |
| [`web/`](web) | The page |
| [`benchmarks/`](benchmarks) | Recorded results |
| [`scripts/`](scripts) | Builds, the local server and repository checks |
| [`docs/`](docs) | Everything below |

- [Architecture](docs/architecture.md): how a block is made and how the parts talk
- [Benchmarks](docs/benchmarks.md): what the numbers mean and what they leave out
- [Hosting](docs/hosting.md): run the live site yourself

## What this is not

- **Not a network.** It is one backend with its own small chain, not Zcash.
- **Not private from the host.** The backend holds the demo wallets, so whoever
  runs it can see payments. A real wallet keeps its own keys.
- **Not money.** Test credits come from a faucet and have no value.
- **Not audited.** Tachyon is still in development, and so is this.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md) to set up a clone, and

## License

[MIT](LICENSE). Google Sans and Chelsea Market are used
under the SIL Open Font License; see [`web/fonts`](web/fonts). The icons are
[Rune Icons](https://www.runeicons.com/), under Apache 2.0. Tachyon and its dependencies
keep their own licenses.

oneproof is independent. It is not affiliated with Project Tachyon, Zcash or
Electric Coin Co.
