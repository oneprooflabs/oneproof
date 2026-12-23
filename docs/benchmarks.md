# Benchmarks

## The record run

1,000 payments in one block, on an Apple M5 Pro with 15 cores. The raw result is in
[`benchmarks/challenge-1000.json`](../benchmarks/challenge-1000.json).

| | One by one | One proof | |
| --- | ---: | ---: | ---: |
| Time to check | 106.9 s | 1.67 s | **64× faster** |
| Time to check, separate proofs on all 15 cores | 13.0 s | 1.67 s | **7.8× faster** |
| Proof data | 6.2 MB | 6.2 KB | **1,000× smaller** |
| Whole block | 7.0 MB | 0.76 MB | **9.2× smaller** |

Proving and merging the block took 40 minutes. That is a single run, so expect some
variation.

## The faster check

That run used the Tachyon library's own check, which builds the block's commitments
one member at a time and works on one thread. The engine now builds them with FFTs
and checks the bundles on every core. On a second block of 1,000 payments, on the
same machine ([raw result](../benchmarks/verify-1000.json)):

| | Separate proofs | One proof | |
| --- | ---: | ---: | ---: |
| One by one | 109.5 s | 0.18 s | **610× faster** |
| Separate proofs on all 15 cores | 13.3 s | 0.18 s | **74× faster** |

The second row is the fair comparison. In the first, the one proof uses every core
and the separate proofs use one.

The library's check takes 1.56 s for this block. The engine's takes 0.96 s when held
to one thread. A test runs both checks on the same blocks and expects the same answer.

## The speed limit

Smaller blocks, one run each on the same machine. The raw results are in
[`benchmarks/block-sizes.json`](../benchmarks/block-sizes.json).

| Payments | One by one | One proof | Gain |
| ---: | ---: | ---: | ---: |
| 1 | 0.10 s | 0.10 s | 1.0× |
| 2 | 0.21 s | 0.11 s | 2.0× |
| 5 | 0.53 s | 0.11 s | 4.8× |
| 10 | 1.06 s | 0.12 s | 9.1× |
| 20 | 2.10 s | 0.13 s | 17× |
| 50 | 5.43 s | 0.17 s | 31× |
| 100 | 10.79 s | 0.22 s | 48× |
| 1,000 | 106.9 s | 1.67 s | 64× |

Checking a block with one proof has three costs: the proof itself (about 0.1 s), a
little over a millisecond a payment, mostly signatures, and rebuilding the block's
commitments, which grows with the square of the block. A curve with those three
parts, fitted to the blocks of 1, 100 and 1,000 payments, is within 1% of the other
blocks except the one of 50, where it is 7% too fast. It peaks at about 68× near 500
payments. The site's docs page draws it. The peak is a fit, not a measurement.

These runs also used the library's check. The engine's own no longer grows with the
square of the block, so this peak does not apply to it.

A block also has a size limit. One Tachyon stamp covers at most 16,383 tachygrams and
a payment publishes up to 13, so the engine stops at 1,000 payments.

To repeat the runs:

```sh
for n in 1 2 5 10 20 50 100; do cargo run --release -- bench $n; done | jq -s . > benchmarks/block-sizes.json
```

## Run it yourself

```sh
cargo run --release -- bench 1000
```

Any size from 1 to 1,000 works. Progress goes to standard error and the result to
standard output, so `> result.json` saves just the result. Set `ONEPROOF_WORKERS` to
change how many payments are proved at once. Fewer workers need less memory.

To check a block without proving it again, save it and use `verify`:

```sh
cargo run --release -- bench 100 hundred.block
cargo run --release -- verify hundred.block
```

`verify` prints the same fields without `proving_ms`. It checks the block nine times
and reports the median, because one check is short enough for the scheduler to matter.

## What each number is

| Field | Meaning |
| --- | --- |
| `payments` | Payments in the block |
| `aggregate_ms` | Checking the block with its one proof |
| `separate_ms` | Checking every payment's own proof, one after another |
| `separate_parallel_ms` | The same, with one thread per core |
| `cores` | Cores on the machine |
| `aggregate_proof_bytes`, `separate_proof_bytes` | Size of the proofs alone |
| `aggregate_total_bytes`, `separate_total_bytes` | Size of everything a node receives |
| `proving_ms` | Proving every payment and merging the proofs |

## How to read them

- Both sides use the same payments, library and machine. Times include signature
  checks. They exclude proving, merging, networking and disk.
- "One by one" is Tachyon without merging. It is not a benchmark of Zcash today,
  whose proof system is different.
- One thread per core is the best case for checking payments separately.
- Merging moves work from every checker to one prover. Making the proofs takes far
  longer than checking them, which is why `proving_ms` is always reported.
