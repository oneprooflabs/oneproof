/** What the page can see and do. */

import { ConvexError, v } from "convex/values";
import type { Doc, Id } from "./_generated/dataModel";
import { mutation, query, type QueryCtx } from "./_generated/server";
import {
  BLOCK_WINDOW_MS, GOAL, MAX_INPUTS, MAX_PLAYERS, MAX_QUEUED, MAX_RACE, closed, paymentsClosed,
} from "./limits";
import { load, queued, wake } from "./state";

const BLOCKS_SHOWN = 12;
const RECEIPTS_SHOWN = 30;

type Note = Doc<"players">["notes"][number];

const sum = (notes: Note[]) => notes.reduce((total, note) => total + note.amount, 0);

/** The most one payment can send: the wallet's few largest notes. */
function sendable(notes: Note[]): number {
  return sum([...notes].sort((a, b) => b.amount - a.amount).slice(0, MAX_INPUTS));
}

/** The smallest single note that covers `amount`, or the largest few together. */
function choose(notes: Note[], amount: number): Note[] | null {
  const order = [...notes].sort((a, b) => a.amount - b.amount);
  const single = order.find((note) => note.amount >= amount);
  if (single) return [single];
  const chosen: Note[] = [];
  for (const note of order.reverse().slice(0, MAX_INPUTS)) {
    chosen.push(note);
    if (sum(chosen) >= amount) return chosen;
  }
  return null;
}

const tidy = (handle: string) => handle.trim().replace(/^@/, "").toLowerCase();

async function sha256(text: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function playerFor(ctx: QueryCtx, token: string) {
  const hash = await sha256(token);
  return ctx.db.query("players").withIndex("by_token", (q) => q.eq("token", hash)).unique();
}

const byHandle = (ctx: QueryCtx, handle: string) =>
  ctx.db.query("players").withIndex("by_handle", (q) => q.eq("handle", handle)).unique();

/** What everyone sees. It never names a player or an amount. */
export const view = query({
  args: {},
  handler: async (ctx) => {
    const game = await ctx.db.query("game").first();
    const race = await ctx.db.query("race").first();
    const blocks = await ctx.db.query("blocks").withIndex("by_block").order("desc").take(BLOCKS_SHOWN);
    const waiting = (await queued(ctx, MAX_QUEUED)).length + (game?.house ?? 0);
    return {
      goal: GOAL,
      max_race: MAX_RACE,
      window_ms: BLOCK_WINDOW_MS,
      settled: game?.settled ?? 0,
      players: game?.players ?? 0,
      queued: waiting,
      current: race && {
        phase: race.phase,
        phase_at: race.phase_at,
        block: race.block,
        payments: race.phase === "filling" ? waiting : race.payments,
        proved: race.proved,
        merged: race.merged,
        aggregate_ms: race.aggregate_ms,
        checked: race.checked,
        separate_ms: race.separate_ms,
      },
      blocks: blocks.reverse().map(({ block, result }) => ({ block, ...result })),
      error: race?.error ?? null,
    };
  },
});

/** One player's wallet and history, for whoever holds its token. */
export const me = query({
  args: { token: v.string() },
  handler: async (ctx, { token }) => {
    const player = await playerFor(ctx, token);
    if (!player) return null;
    // One status at a time, which is how the index is ordered. Payments that are
    // over only ever grow in number, so read just the ones that can be shown.
    const sentAs = (status: Doc<"transfers">["status"]) => ctx.db.query("transfers")
      .withIndex("by_from", (q) => q.eq("from", player._id).eq("status", status)).order("desc");
    const pending = [...await sentAs("queued").collect(), ...await sentAs("proving").collect()];
    const over = [
      ...await sentAs("settled").take(RECEIPTS_SHOWN), ...await sentAs("failed").take(RECEIPTS_SHOWN),
    ];
    const received = await ctx.db.query("transfers")
      .withIndex("by_to", (q) => q.eq("to", player._id)).order("desc").take(RECEIPTS_SHOWN);
    const recent = [...pending, ...over, ...received]
      .sort((a, b) => b._creationTime - a._creationTime)
      .slice(0, RECEIPTS_SHOWN);
    const handles = new Map<Id<"players">, string>();
    const handle = async (id: Id<"players">) => {
      if (!handles.has(id)) handles.set(id, (await ctx.db.get(id))?.handle ?? "unknown");
      return handles.get(id)!;
    };
    return {
      handle: player.handle,
      spendable: sum(player.notes),
      /** Change on its way back from payments that have not settled. */
      settling: pending.reduce((total, { inputs, amount }) => total + sum(inputs) - amount, 0),
      sendable: sendable(player.notes),
      receipts: await Promise.all(recent.map(async (transfer) => {
        const outgoing = transfer.from === player._id;
        return {
          id: transfer._id,
          direction: outgoing ? ("sent" as const) : ("received" as const),
          with: await handle(outgoing ? transfer.to : transfer.from),
          amount: transfer.amount,
          message: transfer.message,
          status: transfer.status,
          block: transfer.block ?? null,
          txid: transfer.txid ?? null,
        };
      })),
    };
  },
});

/** Claim a handle and a funded wallet. The browser makes the secret `token`. */
export const join = mutation({
  args: { handle: v.string(), token: v.string() },
  handler: async (ctx, args) => {
    const handle = tidy(args.handle);
    if (!/^[a-z0-9_]{2,16}$/.test(handle)) {
      throw new ConvexError("Use 2 to 16 letters, numbers or underscores.");
    }
    if (!/^[0-9a-f]{64}$/.test(args.token) || (await playerFor(ctx, args.token))) {
      throw new ConvexError("Reload the page and try again.");
    }
    if (await byHandle(ctx, handle)) throw new ConvexError(`@${handle} is taken. Try another handle.`);
    const { game } = await load(ctx);
    if (game.players >= MAX_PLAYERS) throw new ConvexError("Every seat is taken for this event.");
    const wallet = await ctx.db.query("wallets").first();
    if (!wallet) {
      const reason = closed(game, Date.now());
      throw new ConvexError(reason ?? "Test credits are being minted. Try again in a minute.");
    }
    await ctx.db.delete(wallet._id);
    const token = await sha256(args.token);
    await ctx.db.insert("players", { handle, token, key: wallet.key, notes: wallet.notes });
    await ctx.db.patch(game._id, { players: game.players + 1 });
    await wake(ctx);
    return null;
  },
});

/** Queue a private payment between two players. */
export const send = mutation({
  args: { token: v.string(), to: v.string(), amount: v.number(), message: v.string() },
  handler: async (ctx, args) => {
    const from = await playerFor(ctx, args.token);
    if (!from) throw new ConvexError("Join first to send credits.");
    const { game } = await load(ctx);
    const reason = paymentsClosed(game, Date.now());
    if (reason) throw new ConvexError(reason);
    const handle = tidy(args.to);
    const to = await byHandle(ctx, handle);
    if (!to) throw new ConvexError(`Nobody called @${handle.slice(0, 16)} has joined yet.`);
    if (to._id === from._id) {
      throw new ConvexError("Send to someone else. You already have your own credits.");
    }
    const { amount } = args;
    if (!Number.isSafeInteger(amount) || amount < 1) throw new ConvexError("Send at least 1 credit.");
    if ((await queued(ctx, MAX_QUEUED)).length >= MAX_QUEUED) {
      throw new ConvexError("The queue is full. Try again after this block.");
    }
    const inputs = choose(from.notes, amount);
    if (!inputs) {
      const most = sendable(from.notes);
      throw new ConvexError(most
        ? `You can send up to ${most} credits right now.`
        : "You have no credits to send until your last payment settles.");
    }
    await ctx.db.patch(from._id, { notes: from.notes.filter((note) => !inputs.includes(note)) });
    await ctx.db.insert("transfers", {
      from: from._id,
      to: to._id,
      amount,
      message: [...args.message.trim()].slice(0, 80).join(""),
      inputs,
      status: "queued",
    });
    await wake(ctx);
    return null;
  },
});

/** Race `count` test payments between two throwaway wallets. */
export const race = mutation({
  args: { count: v.number() },
  handler: async (ctx, { count }) => {
    if (!Number.isSafeInteger(count) || count < 1 || count > MAX_RACE) {
      throw new ConvexError(`Pick between 1 and ${MAX_RACE} payments.`);
    }
    const { game, race } = await load(ctx);
    const reason = closed(game, Date.now());
    if (reason) throw new ConvexError(reason);
    if (game.house > 0 || race.phase === "proving" || race.phase === "racing") {
      throw new ConvexError("A block is already going. Watch it, then start yours.");
    }
    await ctx.db.patch(game._id, { house: count });
    await wake(ctx);
    return null;
  },
});
