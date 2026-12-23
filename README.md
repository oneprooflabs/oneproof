<picture>
  <source media="(prefers-color-scheme: dark)" srcset="web/images/logo-dark.svg">
  <img src="web/images/logo-light.svg" alt="Oneproof logo" width="96">
</picture>

# Oneproof

Oneproof proves shielded [Tachyon](https://tachyon.z.cash/) payments, recursively
aggregates their proofs into a single proof per block, and benchmarks aggregate
verification against verifying each payment's proof separately. Tachyon is a proposed
shielded transaction protocol for Zcash.

The repository contains the Rust engine, a Convex backend that maintains a demo chain,
and the site at [one-proof.vercel.app](https://one-proof.vercel.app), which runs live
blocks of up to 5 payments and replays the recorded 1,000-payment block.

## Protocol

Each payment is a Tachyon bundle that spends up to four notes and creates two, the
payment and the change. An action contributes two tachygrams (nullifiers or note
commitments) and the bundle's fee authorization one, for at most 13 per payment. The
bundle's stamp carries a [Ragu](https://github.com/tachyon-zcash/ragu) proof, a
recursive SNARK over the Pasta curves with no trusted setup.

Aggregation merges uncompressed stamps pairwise. A block of _n_ payments takes _n_ − 1
merges, after which the final stamp is rerandomized and compressed to 6,208 bytes,
independent of _n_. One bundle carries the aggregate stamp. The others are stripped of
theirs and become adjuncts, referenced by transaction id.

Block verification:

1. Match the adjunct transaction ids against the set listed in the aggregate stamp.
2. Verify the binding signature and all action signatures of every bundle.
3. Recompute the tachygram set commitment from the covered bundles.
4. Verify the aggregate proof.

Settlement then requires the stamp's anchor to equal the chain tip and rejects the
block if any tachygram has already been published.

A stamp covers at most 16,383 tachygrams, so the engine caps blocks at 1,000 payments.

## Benchmark

1,000 payments with one input and two outputs each, on an Apple M5 Pro with 15 cores
([raw result](benchmarks/challenge-1000.json)):

- Aggregate verification: 1.67 s
- Separate verification, sequential: 106.9 s (64×)
- Separate verification, one thread per core: 13.0 s (7.8×)
- Proof size: 6,208 bytes aggregated, 6.2 MB separate (1,000×)
- Block size: 0.76 MB aggregated, 7.0 MB separate (9.2×)
- Proving and aggregation: 40 min

Those figures use the Tachyon library's own check. The engine's check takes 0.18 s for
a block of that size, against 13.3 s for separate proofs on every core (74×,
[raw result](benchmarks/verify-1000.json)).

These are single-run figures. Verification times include signature checks and exclude
proving, networking and disk. The baseline is Tachyon without aggregation, not
Zcash's current proof system. [`docs/benchmarks.md`](docs/benchmarks.md) covers the
methodology, smaller block sizes and how verification cost scales.

To run it, with [Rust](https://rustup.rs) 1.97 or newer:

```sh
git clone https://github.com/oneprooflabs/oneproof
cd oneproof
cargo run --release -- bench 1000
```

`bench` accepts 1 to 1,000 payments and writes the result to stdout as JSON and
progress to stderr. `ONEPROOF_WORKERS` sets the number of concurrent proving workers
and defaults to one per three cores. Fewer workers use less memory.

Verifying takes far less than proving, so a block can be saved and checked elsewhere:

```sh
cargo run --release -- bench 10 ten.block   # prove, race and save the block
cargo run --release -- verify ten.block     # check it and repeat the comparison
```

`verify` trusts nothing in the file. It derives every transaction id and signature hash
from the bundles, requires the block and the separate proofs to be for the same
payments, and exits with an error if anything does not verify.

## Repository

- [`engine/`](engine): Rust crate for proving, aggregation, verification and the CLI
- [`convex/`](convex): backend for wallets, payments, chain state and round scheduling
- [`web/`](web): static site, without a bundler
- [`benchmarks/`](benchmarks): recorded results
- [`scripts/`](scripts): engine and site builds, local server, repository checks
- [`docs/`](docs): [architecture](docs/architecture.md),
  [benchmarks](docs/benchmarks.md) and [hosting](docs/hosting.md)

## Security model

- The chain is maintained by a single backend. There is no consensus or peer-to-peer
  network, and it does not connect to Zcash.
- The backend holds every wallet's spending key, so payments are not private from the
  host.
- Credits are minted by a faucet without a proof of issuance and have no value.
- Transaction ids and signature hashes are derived from the bundle commitment, because
  Tachyon does not specify a transaction format yet.
- Neither Oneproof nor Ragu has been audited. Tachyon is under development.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md).

## License

[MIT](LICENSE)

Oneproof is not affiliated with Project Tachyon, Zcash or Electric Coin Co.
