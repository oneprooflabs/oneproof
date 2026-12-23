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

## Run it yourself

```sh
cargo run --release -- bench 1000
```

Any size from 1 to 1,000 works. Progress goes to standard error and the result to
standard output, so `> result.json` saves just the result. Set `ONEPROOF_WORKERS` to
change how many payments are proved at once. Fewer workers need less memory.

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
