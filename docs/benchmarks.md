# Benchmarks

## The record

1,000 payments in one block, on an Apple M5 Pro with 15 cores. The raw result is in
[`benchmarks/verify-1000.json`](../benchmarks/verify-1000.json).

| | Separate proofs | One proof | |
| --- | ---: | ---: | ---: |
| Time to check, on all 15 cores | 13.3 s | 0.18 s | **74× faster** |
| Time to check, separate proofs one by one | 109.5 s | 0.18 s | **610× faster** |
| Proof data | 6.2 MB | 6.2 KB | **1,000× smaller** |
| Whole block | 7.0 MB | 0.76 MB | **9.2× smaller** |

The first row is the fair comparison, and the one the site leads with. In the second,
the one proof uses every core and the separate proofs use one.

## The first run

An earlier block of 1,000 payments
([raw result](../benchmarks/challenge-1000.json)) was checked with the Tachyon
library's own check, which builds the block's commitments one member at a time and
works on one thread. It took 1.67 s, against 106.9 s for the separate proofs one by
one (64×) and 13.0 s on all 15 cores (7.8×). Proving and merging that block took 40
minutes.

The engine now builds the commitments with FFTs and checks the bundles on every core.
On the record block the library's check takes 1.56 s, and the engine's takes 0.96 s
when held to one thread. A test runs both checks on the same blocks and expects the
same answer.

## The speed limit

Smaller blocks on the same machine. The raw results are in
[`benchmarks/block-sizes.json`](../benchmarks/block-sizes.json).

| Payments | One by one | On all 15 cores | One proof | Gain on all cores |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 0.11 s | 0.16 s | 0.11 s | 1.0× |
| 2 | 0.22 s | 0.16 s | 0.11 s | 1.4× |
| 5 | 0.55 s | 0.16 s | 0.11 s | 1.5× |
| 10 | 1.10 s | 0.19 s | 0.11 s | 1.7× |
| 20 | 2.20 s | 0.36 s | 0.11 s | 3.2× |
| 50 | 5.51 s | 0.76 s | 0.11 s | 6.7× |
| 100 | 11.02 s | 1.38 s | 0.12 s | 12× |
| 1,000 | 109.5 s | 13.3 s | 0.18 s | 74× |

The gain compares the one proof with the faster way of checking the separate ones. For
a single payment that is one by one, because the other gives each proof one thread.

Checking a block with one proof has two costs: the proof itself (about 0.11 s) and
about 0.07 ms a payment for its signatures and commitments. A line through the blocks
of 1 and 1,000 payments is within 1% of the others. So the gain keeps rising with the
block, and the site's docs page draws it.

A block also has a size limit. One Tachyon stamp covers at most 16,383 tachygrams and
a payment publishes up to 13, so the engine stops at 1,000 payments.

To repeat the runs:

```sh
for n in 1 2 5 10 20 50 100; do
  cargo run --release -- bench $n $n.block > /dev/null
  cargo run --release -- verify $n.block
done | jq -s . > benchmarks/block-sizes.json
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
  longer than checking them, which is why `bench` always reports `proving_ms`.
