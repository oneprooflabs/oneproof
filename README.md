# One Proof

The same private payments, checked one by one and all at once.

One Proof uses the [Tachyon](https://tachyon.z.cash/) shielded transaction
library, Zcash's proposed scaling upgrade, to merge the proofs of a whole block
of payments into a single proof. Then it races the two ways of checking them.

Work in progress. See `one-proof --help`.
