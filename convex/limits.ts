import type { Doc } from "./_generated/dataModel";

export const GOAL = 1_000;
/** The biggest race a visitor can start: about five minutes of proving. */
export const MAX_RACE = 5;
export const MAX_QUEUED = 100;
export const MAX_PLAYERS = 2_000;
export const MAX_INPUTS = 4;

export const WALLETS_READY = 40;
export const NOTES_PER_WALLET = 5;
export const NOTE_CREDITS = 20;

/** How long a block stays open for more payments after the first one. */
export const BLOCK_WINDOW_MS = 8_000;
/** Stop an engine that hangs before Convex stops the action at 25 minutes. */
export const ROUND_LIMIT_MS = 23 * 60_000;

/*
 * Convex's free plan allows 20 GB-hours of actions and 1 GB of file reads a
 * month. Rounds use 2 GB of memory, because Convex slows the CPU down with less,
 * and the link proof is an 8 MB file.
 */
const DAILY_PROVING_MS = 16 * 60_000;
const DAILY_LOADS = 10;
const MONTHLY_LOADS = 90;
/** The demo stays in Tachyon's first epoch, which is 4,096 stamps long. */
const MAX_STAMPS = 4_000;

type Usage = Doc<"game">["usage"];

/** The counters for today, starting over when the day or month has changed. */
export function usageNow(usage: Usage | null, now: number): Usage {
  const day = new Date(now).toISOString().slice(0, 10);
  const month = day.slice(0, 7);
  return {
    day,
    proving_ms: usage?.day === day ? usage.proving_ms : 0,
    loads: usage?.day === day ? usage.loads : 0,
    month,
    month_loads: usage?.month === month ? usage.month_loads : 0,
  };
}

/** Why no new round can start, in words for the player, or null. */
export function closed(game: Doc<"game">, now: number): string | null {
  if (game.stamps >= MAX_STAMPS) return "This chain is full. The host needs to restart it.";
  if (usageNow(game.usage, now).proving_ms >= DAILY_PROVING_MS) {
    return "Today’s proving time is used up. Come back tomorrow, or watch the 1,000-payment replay.";
  }
  return null;
}

/** Player payments also need the link proof, which has a budget of its own. */
export function paymentsClosed(game: Doc<"game">, now: number): string | null {
  const usage = usageNow(game.usage, now);
  if (usage.loads >= DAILY_LOADS || usage.month_loads >= MONTHLY_LOADS) {
    return "Payments are paused until tomorrow. You can still start a race.";
  }
  return closed(game, now);
}
