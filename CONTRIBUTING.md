# Contributing

Bug reports, fixes and measurements from other machines are welcome. For anything
large, open an issue first so the approach is agreed before you build it.

## Set up

You need Git, [Rust](https://rustup.rs) 1.97 or newer and [Bun](https://bun.sh) 1.4
or newer.

```sh
git clone https://github.com/oneprooflabs/oneproof
cd oneproof
bun install
cargo run --release -- bench 10      # check that the engine works
```

To run the whole site, follow [Hosting](docs/hosting.md).

## Make a change

Put each file in the folder that owns it, match the code around it, and update the
docs in the same commit. A bug fix comes with a test that fails without it.

Before you commit, run the checks for what you changed. CI runs all of them.

| Changed | Run |
| --- | --- |
| `engine/` | `cargo fmt --check` |
| | `cargo clippy --release --locked --all-targets -- -D warnings` |
| | `cargo test --release --locked` |
| `convex/`, `web/`, `scripts/` | `bun run check` |
| `web/`, `scripts/` | `bun run site`, then look at the page with `bun dev` |

## Commit messages

```
type(scope): summary in the imperative

Why the change is needed and what it does, if the summary does not say so.
```

- **Type:** `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`
  or `revert`.
- **Scope:** `engine`, `convex` or `web`. Leave it out when a change covers several
  or none.
- **First line:** at most 72 characters, a lowercase verb first, no final period.
- **Body:** after a blank line, wrapped at 80 characters.

CI checks the format. To check it as you commit, run
`git config core.hooksPath .githooks` once in your clone.

## License

Contributions are released under the [MIT license](LICENSE).
