#!/bin/sh
# Build the engine for Convex's Node.js actions (Linux on ARM) and wrap it in a
# module, so it deploys together with the functions that run it.
# Needs cargo-zigbuild and Zig: https://github.com/rust-cross/cargo-zigbuild
set -eu
cd "$(dirname "$0")/.."
target=aarch64-unknown-linux-gnu
rustup target add "$target"
cargo zigbuild --release --locked --target "$target.2.34"
node scripts/wrap-engine.mjs "target/$target/release/one-proof" convex/engine_binary.js
