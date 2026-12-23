import type { Doc } from "./_generated/dataModel";
import type { MutationCtx, QueryCtx } from "./_generated/server";
import { internal } from "./_generated/api";
import { BLOCK_WINDOW_MS, WALLETS_READY, closed, usageNow } from "./limits";

const IDLE = {
  phase: "idle",
  block: 0,
  payments: 0,
  proved: 0,
  merged: 0,
  aggregate_ms: null,
  checked: 0,
  separate_ms: 0,
  error: null,
} as const;

/** The two single rows. The first write creates them. */
export async function load(ctx: MutationCtx): Promise<{ game: Doc<"game">; race: Doc<"race"> }> {
  const now = Date.now();
  let game = await ctx.db.query("game").first();
  if (!game) {
    const usage = usageNow(null, now);
    const id = await ctx.db.insert("game", {
      settled: 0, players: 0, blocks: 0, house: 0, round: 0, stamps: 0, usage,
    });
    game = (await ctx.db.get(id))!;
  }
  let race = await ctx.db.query("race").first();
  if (!race) {
    const id = await ctx.db.insert("race", { ...IDLE, phase_at: now });
    race = (await ctx.db.get(id))!;
  }
  return { game, race };
}

export async function walletsRunLow(ctx: QueryCtx): Promise<boolean> {
  const half = WALLETS_READY / 2;
  return (await ctx.db.query("wallets").take(half)).length < half;
}

/** Queued payments, oldest first, up to `most`. */
export function queued(ctx: QueryCtx, most: number) {
  return ctx.db
    .query("transfers")
    .withIndex("by_status", (q) => q.eq("status", "queued"))
    .take(most);
}

/**
 * Start a round if there is something to do and none is running. A race starts
 * at once; payments hold the block open for company.
 */
export async function wake(ctx: MutationCtx): Promise<void> {
  const { game, race } = await load(ctx);
  const now = Date.now();
  const racing = game.house > 0;
  if (race.phase === "filling" && racing) {
    await ctx.scheduler.runAfter(0, internal.engine.round, { round: game.round });
    return;
  }
  if (race.phase !== "idle" || closed(game, now)) return;
  const round = game.round + 1;
  if (racing || (await queued(ctx, 1)).length > 0) {
    await ctx.db.patch(game._id, { round });
    await ctx.db.patch(race._id, { ...IDLE, phase: "filling", phase_at: now, block: game.blocks + 1 });
    await ctx.scheduler.runAfter(racing ? 0 : BLOCK_WINDOW_MS, internal.engine.round, { round });
  } else if (await walletsRunLow(ctx)) {
    // The last block stays on screen while credits are minted.
    await ctx.db.patch(game._id, { round });
    await ctx.db.patch(race._id, { phase: "minting", phase_at: now });
    await ctx.scheduler.runAfter(0, internal.engine.round, { round });
  }
}
