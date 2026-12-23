# Architecture

oneproof has three parts. The **page** shows the race and holds no secrets but the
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

The engine has two commands. `bench` makes test payments, proves them on every core
and prints one result. `round` handles one block for the backend and exits.

| File in [`engine/src`](../engine/src) | What is in it |
| --- | --- |
| [`main.rs`](../engine/src/main.rs) | The command line |
| [`bench.rs`](../engine/src/bench.rs) | The `bench` command |
| [`round.rs`](../engine/src/round.rs) | The `round` command and its JSON |
| [`race.rs`](../engine/src/race.rs) | Test payments and the comparison both commands report |
| [`prover.rs`](../engine/src/prover.rs) | The bench's proving threads |
| [`checker.rs`](../engine/src/checker.rs) | The bench's checking threads |
| [`tachyon/`](../engine/src/tachyon) | Everything that calls the Tachyon library |

Inside `tachyon/`:

| File | What is in it |
| --- | --- |
| [`keys.rs`](../engine/src/tachyon/keys.rs) | Wallet keys and notes |
| [`payment.rs`](../engine/src/tachyon/payment.rs) | Proving one payment and merging proofs |
| [`block.rs`](../engine/src/tachyon/block.rs) | Sealing and verifying a block |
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

The backend runs `oneproof round <folder>`. The folder holds two files, which the
engine updates before it reports a block as settled:

- `chain`: every stamp and what it published.
- `link`: the proof that connects past stamps to the newest one. It is large, and is
  only needed to spend older notes, so it is kept apart.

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

A round that only mints wallets ends after `settled`. A non-zero exit code means the
round failed, and standard error says why.

## Page

The site is plain files with no bundler. [`site-files.mjs`](../scripts/site-files.mjs)
lists each one and the address it is served at, and puts each page inside the shared
layout. The local server and the site build both use it.
[`icon-sprite.mjs`](../scripts/icon-sprite.mjs) picks the icons the site uses out of the
Rune Icons package and serves them as one file, `/icons.svg`.

| File in [`web`](../web) | What is in it |
| --- | --- |
| [`layout.html`](../web/layout.html) | The header, the footer and the deployment's URL |
| [`pages/`](../web/pages) | One file per address: `/`, `/transfer` and `/docs` |
| `home.js`, `transfer.js`, `docs.js` | What each page does |
| [`benchmark.js`](../web/benchmark.js) | The benchmark on the home page: the recorded run, its replay or a live block |
| [`merge-tree.js`](../web/merge-tree.js), [`speed-chart.js`](../web/speed-chart.js) | The two pictures in the docs |
| [`squares.js`](../web/squares.js) | The field of squares, one for each proof or payment |
| [`scramble.js`](../web/scramble.js) | The scramble between your view of a transfer and the chain's |
| [`icons.js`](../web/icons.js), [`copy.js`](../web/copy.js) | Icons drawn by a script, and the button that copies text |
| [`server.js`](../web/server.js) | The connection to the backend |
| [`burner.js`](../web/burner.js) | The WebGL loop, noise and colours that every fire shares |
| [`fire.js`](../web/fire.js) | The big fire on the home page and in the footer |
