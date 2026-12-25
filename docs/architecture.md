# Architecture

Oneproof has three parts. The **page** shows the race and holds no secrets but the
player's own token. The **backend** stores everything. The **engine** does the
cryptography and remembers nothing.

```
 web/                      convex/                         engine/
┌────────────┐  queries   ┌──────────────────┐  job JSON  ┌──────────────────┐
│    page    │ ─────────► │     backend      │ ─────────► │  oneproof round  │
│            │ ◄───────── │ wallets, chain,  │ ◄───────── │  prove, merge,   │
└────────────┘  updates   │ payments, blocks │ JSON lines │  check, settle   │
                          └──────────────────┘            └──────────────────┘
```

## A block, step by step

1. **Pay.** A payment spends up to four shielded notes and creates two: one for the
   recipient, one for change. It gets its own Tachyon proof.
2. **Merge.** Proofs are merged in pairs until one covers the whole block.
3. **Check.** The block passes only if every signature, the list of covered payments
   and the aggregate proof all check out. The chain then rejects any payment that
   spends a note twice, and settles the rest.
4. **Race.** The same payments are checked again, one by one, with their own proofs.
   The bench does it once more with one thread per core.

Step 4 is only the comparison. The payments have already settled by then.

## Engine

The engine has four commands. `bench` makes test payments, proves them on every core,
prints one result and can save the block. `verify` checks a saved block and repeats the
comparison. `round` handles one block for the backend and exits. `audit` checks the
chain that `round` keeps in a folder.

| File in [`engine/src`](../engine/src) | What is in it |
| --- | --- |
| [`main.rs`](../engine/src/main.rs) | The command line |
| [`bench.rs`](../engine/src/bench.rs) | The `bench` command |
| [`verify.rs`](../engine/src/verify.rs) | The `verify` command |
| [`archive.rs`](../engine/src/archive.rs) | The file a block is saved in, with its payments' own proofs |
| [`audit.rs`](../engine/src/audit.rs) | The `audit` command |
| [`round.rs`](../engine/src/round.rs) | The `round` command and its JSON |
| [`hex.rs`](../engine/src/hex.rs) | Keys and note secrets as text in that JSON |
| [`store.rs`](../engine/src/store.rs) | The two files a round keeps the chain in |
| [`race.rs`](../engine/src/race.rs) | Test payments and the comparison every command reports |
| [`prover.rs`](../engine/src/prover.rs) | The bench's proving threads |
| [`checker.rs`](../engine/src/checker.rs) | The bench's checking threads |
| [`tachyon/`](../engine/src/tachyon) | Everything that calls the Tachyon library |

Inside `tachyon/`:

| File | What is in it |
| --- | --- |
| [`keys.rs`](../engine/src/tachyon/keys.rs) | Wallet keys and notes |
| [`payment.rs`](../engine/src/tachyon/payment.rs) | Proving one payment and merging proofs |
| [`block.rs`](../engine/src/tachyon/block.rs) | Sealing and verifying a block |
| [`coverage.rs`](../engine/src/tachyon/coverage.rs) | Checking that one stamp covers exactly the block's payments |
| [`set_poly.rs`](../engine/src/tachyon/set_poly.rs) | The set commitments a stamp is checked against, built with FFTs |
| [`chain.rs`](../engine/src/tachyon/chain.rs) | The chain: settling, double spends, saving and loading |

## Backend

| File in [`convex`](../convex) | What is in it |
| --- | --- |
| [`game.ts`](../convex/game.ts) | What the page can see and do |
| [`rounds.ts`](../convex/rounds.ts) | The steps of a round, each one a transaction |
| [`engine.ts`](../convex/engine.ts) | The action that runs the engine |
| [`state.ts`](../convex/state.ts) | Loading the shared rows and deciding when to start a round |
| [`limits.ts`](../convex/limits.ts) | Sizes, timeouts and daily budgets |
| [`schema.ts`](../convex/schema.ts) | The tables |
| [`crons.ts`](../convex/crons.ts) | Resuming payments when the daily limit resets |

New notes, balances and the new chain are saved in one transaction, so a block that
fails before it settles changes nothing and returns its payments. Rounds are numbered,
so a late one cannot touch a newer one, and a watchdog gives up on a round whose
action has died.

## How the backend talks to the engine

The backend runs `oneproof round <folder>`. The folder holds two files. The engine
replaces them after a block settles and before it reports so, and leaves them alone
if the round fails:

- `chain`: every stamp and what it published.
- `link`: the proof that connects past stamps to the newest one. It is large, and is
  only needed to spend older notes, so it is kept apart.

`oneproof audit <folder>` works both out again. It derives every anchor from the one
before it and what the stamp published, refuses a tachygram that appears twice, and
checks that the link's proof is for these anchors.

The job arrives as JSON on standard input: how many wallets to mint, how many test
payments to add, and the player payments to prove. Progress comes back on standard
output, one JSON object per line:

| `event` | Meaning |
| --- | --- |
| `proving` | How many payments are proved and merged |
| `racing` | The block is sealed and its checks have started |
| `settled` | The chain is saved. Carries the new notes and transaction ids |
| `checked` | How many separate proofs have been checked |
| `done` | The measured result |

The engine refuses a job before proving anything if a note is not on the chain, is
spent twice in the job or does not cover its payment.

A round that only mints wallets ends after `settled`. A non-zero exit code means the
round failed, and standard error says why.

## Page

The site is HTML, CSS and TypeScript with no bundler and no framework.
[`site-files.ts`](../scripts/site-files.ts) lists each file and the address it is served
at, puts each page inside the shared layout, and turns each script into one JavaScript
module of the same name. The local server and the site build both use it. `bun run check`
types the calls to the backend against [`game.ts`](../convex/game.ts).
[`icon-sprite.ts`](../scripts/icon-sprite.ts) picks the icons the site uses out of the
Rune Icons package and serves them as one file, `/icons.svg`.

| File in [`web`](../web) | What is in it |
| --- | --- |
| [`layout.html`](../web/layout.html) | The header, the footer and the deployment's URL |
| [`pages/`](../web/pages) | One file per address: `/`, `/transfer` and `/docs` |
| `home.ts`, `transfer.ts`, `docs.ts` | What each page does |
| [`benchmark.ts`](../web/benchmark.ts) | The benchmark on the home page: the recorded run, its replay or a live block |
| [`merge-tree.ts`](../web/merge-tree.ts), [`speed-chart.ts`](../web/speed-chart.ts) | The two pictures in the docs |
| [`squares.ts`](../web/squares.ts) | The field of squares, one for each proof or payment |
| [`scramble.ts`](../web/scramble.ts) | The scramble between your view of a transfer and the chain's |
| [`icons.ts`](../web/icons.ts), [`copy.ts`](../web/copy.ts) | Icons drawn by a script, and the button that copies text |
| [`server.ts`](../web/server.ts) | The connection to the backend |
| [`colors.ts`](../web/colors.ts) | The six colors of the payments, and which one falls where |
| [`mosaic.ts`](../web/mosaic.ts) | The drifting field of colored proofs behind a heading |
| [`proofs.ts`](../web/proofs.ts) | The wall of 1,000 proofs on the home page that folds into one |
