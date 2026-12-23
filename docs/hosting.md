# Hosting

The backend is a [Convex](https://convex.dev) project and the page is static.

You need [Rust](https://rustup.rs) 1.97 or newer, [Bun](https://bun.sh) 1.4 or newer
and [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild), which builds the
engine for Convex's Linux machines.

## Deploy

```sh
bun install
bun run engine               # build the engine into convex/engine_binary.js
bun run push                 # deploy the functions
bunx convex run rounds:start # mint the first wallets
bun run site                 # write the page to dist/
```

Set `data-convex` in [`web/layout.html`](../web/layout.html) to your deployment's URL
before you build the page, then host `dist/` anywhere. [`vercel.json`](../vercel.json)
does that on Vercel.

## Work on it locally

Build the engine first, because the functions import it. Then run these in two
terminals:

```sh
bunx convex dev              # push the functions as you edit them
bun dev                      # serve the page on http://localhost:3000
```

The page reloads when you edit `web/` and uses the deployment that `convex dev` wrote
to `.env.local`.

## Limits

[`convex/limits.ts`](../convex/limits.ts) keeps a public site inside Convex's free
plan: races of up to 5 payments and 16 minutes of proving a day. Raise them on a paid
plan. Proving a payment there has taken between 25 seconds and 3 minutes, because
Convex runs on faster and slower machines.

## Start over

```sh
bunx convex run rounds:restart
```

This wipes every wallet, payment and block, and starts a new chain.
