import { defineSchema, defineTable } from "convex/server";
import { v } from "convex/values";

/** A note as the engine saves it. `stamp` is where the chain published it. */
export const note = v.object({
  amount: v.number(),
  psi: v.string(),
  rcm: v.string(),
  stamp: v.number(),
});

/** Both ways of checking one block. The engine measures it; see engine/src/race.rs. */
export const showdown = v.object({
  payments: v.number(),
  aggregate_ms: v.number(),
  separate_ms: v.number(),
  cores: v.number(),
  aggregate_proof_bytes: v.number(),
  separate_proof_bytes: v.number(),
  aggregate_total_bytes: v.number(),
  separate_total_bytes: v.number(),
  proving_ms: v.number(),
});

export const phase = v.union(
  v.literal("idle"),
  v.literal("minting"),
  v.literal("filling"),
  v.literal("proving"),
  v.literal("racing"),
);

export default defineSchema({
  /** One row: the chain and the running totals. */
  game: defineTable({
    settled: v.number(),
    players: v.number(),
    blocks: v.number(),
    /** Test payments asked for and not yet in a block. */
    house: v.number(),
    /** Goes up by one each round, so a late round cannot touch a newer one. */
    round: v.number(),
    /** Gives up on the running round if its action dies. */
    watchdog: v.optional(v.id("_scheduled_functions")),
    stamps: v.number(),
    chain: v.optional(v.id("_storage")),
    link: v.optional(v.id("_storage")),
    /** What the free plan has been charged; see limits.ts. */
    usage: v.object({
      day: v.string(),
      proving_ms: v.number(),
      loads: v.number(),
      month: v.string(),
      month_loads: v.number(),
    }),
  }),

  /** One row: the block being built or raced, for everyone to watch. */
  race: defineTable({
    phase,
    phase_at: v.number(),
    block: v.number(),
    payments: v.number(),
    proved: v.number(),
    merged: v.number(),
    aggregate_ms: v.union(v.number(), v.null()),
    checked: v.number(),
    separate_ms: v.number(),
    error: v.union(v.string(), v.null()),
  }),

  /** Wallets funded ahead of time, so joining never waits for a proof. */
  wallets: defineTable({ key: v.string(), notes: v.array(note) }),

  players: defineTable({
    handle: v.string(),
    /** SHA-256 of the secret the player's browser keeps. */
    token: v.string(),
    key: v.string(),
    notes: v.array(note),
  })
    .index("by_handle", ["handle"])
    .index("by_token", ["token"]),

  transfers: defineTable({
    from: v.id("players"),
    to: v.id("players"),
    amount: v.number(),
    message: v.string(),
    /** Taken out of the sender's wallet until the payment settles or fails. */
    inputs: v.array(note),
    status: v.union(
      v.literal("queued"),
      v.literal("proving"),
      v.literal("settled"),
      v.literal("failed"),
    ),
    block: v.optional(v.number()),
    txid: v.optional(v.string()),
  })
    .index("by_status", ["status"])
    .index("by_from", ["from", "status"])
    .index("by_to", ["to"]),

  blocks: defineTable({ block: v.number(), result: showdown }).index("by_block", ["block"]),
});
