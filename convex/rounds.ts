/** The steps of a round, called by the action in engine.ts. */

import { v } from "convex/values";
import { internal } from "./_generated/api";
import { internalMutation, type MutationCtx } from "./_generated/server";
import {
  MAX_RACE, NOTES_PER_WALLET, NOTE_CREDITS, ROUND_LIMIT_MS, WALLETS_READY, usageNow,
} from "./limits";
import { note, showdown } from "./schema";
import { load, queued, wake, walletsRunLow } from "./state";

const FAILED = "The last block failed. Its payments were returned.";

const proving = (ctx: MutationCtx) =>
  ctx.db.query("transfers").withIndex("by_status", (q) => q.eq("status", "proving")).collect();

/** Close the block and hand the engine its work, or null if it is taken. */
export const open = internalMutation({
  args: { round: v.number() },
  handler: async (ctx, { round }) => {
    const { game, race } = await load(ctx);
    const minting = race.phase === "minting";
    if (game.round !== round || !(minting || race.phase === "filling")) return null;
    const transfers = minting ? [] : await queued(ctx, MAX_RACE);
    const house = minting ? 0 : Math.min(game.house, MAX_RACE - transfers.length);
    const payments = [];
    for (const transfer of transfers) {
      const [from, to] = [await ctx.db.get(transfer.from), await ctx.db.get(transfer.to)];
      payments.push({
        from: from!.key, to: to!.key, amount: transfer.amount, inputs: transfer.inputs,
      });
      await ctx.db.patch(transfer._id, { status: "proving" });
    }
    if (!minting) {
      await ctx.db.patch(race._id, {
        phase: "proving", phase_at: Date.now(), payments: transfers.length + house,
      });
    }
    // If the action dies without a word, this returns its payments.
    const watchdog = await ctx.scheduler.runAfter(
      ROUND_LIMIT_MS + 3 * 60_000, internal.rounds.fail, { round, spent_ms: ROUND_LIMIT_MS },
    );
    await ctx.db.patch(game._id, { watchdog, ...(minting ? {} : { house: 0 }) });
    return {
      transfers: transfers.map(({ _id }) => _id),
      chain: game.chain ?? null,
      link: game.link ?? null,
      job: {
        wallets: (await walletsRunLow(ctx)) ? WALLETS_READY : 0,
        notes_per_wallet: NOTES_PER_WALLET,
        note_credits: NOTE_CREDITS,
        house,
        payments,
      },
    };
  },
});

/** Count a download of the link proof against the free plan. */
export const countLoad = internalMutation({
  args: {},
  handler: async (ctx) => {
    const { game } = await load(ctx);
    const usage = usageNow(game.usage, Date.now());
    usage.loads += 1;
    usage.month_loads += 1;
    await ctx.db.patch(game._id, { usage });
  },
});

export const progress = internalMutation({
  args: {
    round: v.number(),
    phase: v.optional(v.literal("racing")),
    proved: v.optional(v.number()),
    merged: v.optional(v.number()),
    checked: v.optional(v.number()),
    separate_ms: v.optional(v.number()),
  },
  handler: async (ctx, { round, ...change }) => {
    const { game, race } = await load(ctx);
    if (game.round !== round || race.phase === "idle") return;
    await ctx.db.patch(race._id, change.phase ? { ...change, phase_at: Date.now() } : change);
  },
});

/**
 * The block checked out. Save the chain, hand out the new notes and settle the
 * payments, all in one transaction. Returns false if the round was given up on.
 */
export const settle = internalMutation({
  args: {
    round: v.number(),
    transfers: v.array(v.id("transfers")),
    chain: v.id("_storage"),
    link: v.union(v.id("_storage"), v.null()),
    stamps: v.number(),
    aggregate_ms: v.number(),
    wallets: v.array(v.object({ key: v.string(), notes: v.array(note) })),
    payments: v.array(v.object({ paid: note, change: note, txid: v.string() })),
  },
  handler: async (ctx, args) => {
    const { game, race } = await load(ctx);
    if (game.round !== args.round || race.phase === "idle") return false;
    if (game.chain) await ctx.storage.delete(game.chain);
    if (args.link && game.link) await ctx.storage.delete(game.link);
    for (const wallet of args.wallets) await ctx.db.insert("wallets", wallet);
    for (const [index, id] of args.transfers.entries()) {
      const transfer = (await ctx.db.get(id))!;
      const { paid, change, txid } = args.payments[index];
      for (const [player, received] of [[transfer.to, paid], [transfer.from, change]] as const) {
        if (received.amount === 0) continue;
        const { notes } = (await ctx.db.get(player))!;
        await ctx.db.patch(player, { notes: [...notes, received] });
      }
      await ctx.db.patch(id, { status: "settled", block: race.block, txid });
    }
    const count = race.phase === "minting" ? 0 : race.payments;
    await ctx.db.patch(game._id, {
      chain: args.chain,
      link: args.link ?? game.link,
      stamps: args.stamps,
      settled: game.settled + count,
    });
    if (count) await ctx.db.patch(race._id, { aggregate_ms: args.aggregate_ms });
    return true;
  },
});

/** The round is over. `result` is null when it only minted credits. */
export const finish = internalMutation({
  args: { round: v.number(), spent_ms: v.number(), result: v.union(showdown, v.null()) },
  handler: async (ctx, { round, spent_ms, result }) => {
    const { game, race } = await load(ctx);
    if (game.round !== round || race.phase === "idle") return;
    const usage = usageNow(game.usage, Date.now());
    usage.proving_ms += spent_ms;
    if (game.watchdog) await ctx.scheduler.cancel(game.watchdog);
    await ctx.db.patch(game._id, {
      usage, watchdog: undefined, blocks: game.blocks + (result ? 1 : 0),
    });
    if (result) await ctx.db.insert("blocks", { block: race.block, result });
    await ctx.db.patch(race._id, { phase: "idle", phase_at: Date.now() });
    await wake(ctx);
  },
});

/** Give up on a round. Payments that have not settled go back to their owners. */
export const fail = internalMutation({
  args: { round: v.number(), spent_ms: v.number() },
  handler: async (ctx, { round, spent_ms }) => {
    const { game, race } = await load(ctx);
    if (game.round !== round || race.phase === "idle") return;
    const usage = usageNow(game.usage, Date.now());
    usage.proving_ms += spent_ms;
    // A block that settled and then failed its comparison still counts.
    const settled = race.aggregate_ms !== null && race.phase !== "minting";
    // Does nothing when the watchdog itself is what called this.
    if (game.watchdog) await ctx.scheduler.cancel(game.watchdog);
    await ctx.db.patch(game._id, {
      usage, watchdog: undefined, blocks: game.blocks + (settled ? 1 : 0),
    });
    for (const transfer of await proving(ctx)) {
      const { notes } = (await ctx.db.get(transfer.from))!;
      await ctx.db.patch(transfer.from, { notes: [...notes, ...transfer.inputs] });
      await ctx.db.patch(transfer._id, { status: "failed" });
    }
    const error = settled ? "The last block settled, but its race did not finish." : FAILED;
    await ctx.db.patch(race._id, {
      phase: "idle", phase_at: Date.now(), ...(race.phase === "minting" ? {} : { error }),
    });
    // Leave a failed mint for the next visitor instead of retrying in a loop.
    if (race.phase !== "minting") await wake(ctx);
  },
});

/** Mint the first wallets, or pick up payments left waiting by a daily limit. */
export const start = internalMutation({ args: {}, handler: wake });

/** Wipe every wallet, payment and block, and start a new chain. */
export const restart = internalMutation({
  args: {},
  handler: async (ctx) => {
    const { game } = await load(ctx);
    if (game.watchdog) await ctx.scheduler.cancel(game.watchdog);
    for (const file of [game.chain, game.link]) if (file) await ctx.storage.delete(file);
    for (const table of ["race", "wallets", "players", "transfers", "blocks"] as const) {
      for (const row of await ctx.db.query(table).collect()) await ctx.db.delete(row._id);
    }
    // The round number and usage carry on, so an old round cannot touch the
    // new chain and a restart cannot get around the free plan's limits.
    await ctx.db.replace(game._id, {
      settled: 0, players: 0, blocks: 0, house: 0, stamps: 0,
      round: game.round + 1, usage: game.usage,
    });
    await wake(ctx);
  },
});
