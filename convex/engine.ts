"use node";

/** Runs the Rust engine (engine/src/round.rs) for one round and reports what it says. */

import { spawn } from "node:child_process";
import { createReadStream, createWriteStream, existsSync } from "node:fs";
import { chmod, copyFile, mkdir, mkdtemp, readFile, rename, rm, writeFile } from "node:fs/promises";
import { cpus, tmpdir, totalmem } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { createGunzip, createGzip } from "node:zlib";
import { v } from "convex/values";
import { internal } from "./_generated/api";
import type { Id } from "./_generated/dataModel";
import { type ActionCtx, internalAction } from "./_generated/server";
import binary from "./engine_binary.js";
import { ROUND_LIMIT_MS } from "./limits";

/** Often enough to watch, rarely enough to stay cheap. */
const PROGRESS_MS = 400;

/** Convex may reuse this machine for the next round, so keep what is slow to get. */
const CACHE = join(tmpdir(), "one-proof");

async function engine(): Promise<string> {
  const path = join(CACHE, `engine-${binary.sha256}`);
  if (!existsSync(path)) {
    await mkdir(CACHE, { recursive: true });
    const partial = `${path}.${process.pid}`;
    await pipeline(Readable.from([Buffer.from(binary.gzip, "base64")]), createGunzip(), createWriteStream(partial));
    await chmod(partial, 0o755);
    await rename(partial, path);
  }
  return path;
}

async function download(ctx: ActionCtx, id: Id<"_storage">, path: string) {
  const file = await ctx.storage.get(id);
  if (!file) throw new Error(`the stored file ${id} is missing`);
  return pipeline(Readable.fromWeb(file.stream() as never), createGunzip(), createWriteStream(path));
}

async function upload(ctx: ActionCtx, path: string) {
  const chunks: Buffer<ArrayBuffer>[] = [];
  for await (const chunk of createReadStream(path).pipe(createGzip({ level: 1 }))) chunks.push(chunk);
  return ctx.storage.store(new Blob(chunks, { type: "application/gzip" }));
}

export const round = internalAction({
  args: { round: v.number() },
  handler: async (ctx, { round }) => {
    const start = performance.now();
    const spent = () => Math.round(performance.now() - start);
    const work = await ctx.runMutation(internal.rounds.open, { round });
    if (!work) return;
    await mkdir(CACHE, { recursive: true });
    const folder = await mkdtemp(join(CACHE, "round-"));
    const [chain, link] = [join(folder, "chain"), join(folder, "link")];
    const savedLink = join(CACHE, "link");
    try {
      if (work.chain) await download(ctx, work.chain, chain);
      if (work.link && work.job.payments.length) {
        const name = join(CACHE, "link-id");
        const saved = existsSync(name) && (await readFile(name, "utf8")) === work.link;
        if (saved) await copyFile(savedLink, link);
        else {
          await ctx.runMutation(internal.rounds.countLoad, {});
          await download(ctx, work.link, link);
        }
      }
      let result = null;
      let shown = 0;
      for await (const event of run(await engine(), folder, work.job)) {
        if (event.event === "proving") {
          await ctx.runMutation(internal.rounds.progress, {
            round, proved: event.proved, merged: event.merged,
          });
        } else if (event.event === "racing") {
          await ctx.runMutation(internal.rounds.progress, { round, phase: "racing" });
        } else if (event.event === "settled") {
          const files = {
            chain: await upload(ctx, chain),
            link: event.linked ? await upload(ctx, link) : null,
          };
          const settled = await ctx.runMutation(internal.rounds.settle, {
            round, transfers: work.transfers, ...files, stamps: event.stamps,
            aggregate_ms: event.aggregate_ms, wallets: event.wallets, payments: event.payments,
          });
          if (!settled) throw new Error("the round was given up on before it settled");
          if (files.link) {
            await rm(join(CACHE, "link-id"), { force: true });
            await rename(link, savedLink);
            await writeFile(join(CACHE, "link-id"), files.link);
          }
        } else if (event.event === "checked") {
          const last = event.checked === work.job.house + work.job.payments.length;
          if (!last && performance.now() - shown < PROGRESS_MS) continue;
          shown = performance.now();
          await ctx.runMutation(internal.rounds.progress, {
            round, checked: event.checked, separate_ms: event.separate_ms,
          });
        } else if (event.event === "done") result = event.result;
      }
      // Rounds take up to five times longer on some machines than on others.
      const machine = `${(totalmem() / 1e9).toFixed(1)} GB ${cpus().length}-core machine`;
      console.log(`round ${round}: ${work.job.payments.length + work.job.house} payments in ${spent()} ms on a ${machine}`);
      await ctx.runMutation(internal.rounds.finish, { round, spent_ms: spent(), result });
    } catch (error) {
      console.error(`round ${round} failed:`, error);
      await ctx.runMutation(internal.rounds.fail, { round, spent_ms: spent() });
    } finally {
      await rm(folder, { recursive: true, force: true });
    }
  },
});

/** Start the engine and yield each line it prints. Throws if it fails. */
async function* run(path: string, folder: string, job: object) {
  const child = spawn(path, ["round", folder], {
    env: {}, stdio: ["pipe", "pipe", "pipe"], timeout: ROUND_LIMIT_MS, killSignal: "SIGKILL",
  });
  let complaint = "";
  child.stderr.on("data", (text) => (complaint = (complaint + text).slice(-2_000)));
  const closed = new Promise<string | null>((resolve) => {
    child.on("error", (error) => resolve(error.message));
    child.on("close", (code, signal) => resolve(code === 0 ? null : `${signal ?? code}: ${complaint}`));
  });
  child.stdin.on("error", () => {}); // The exit code says more.
  child.stdin.end(JSON.stringify(job));
  try {
    for await (const line of createInterface({ input: child.stdout })) yield JSON.parse(line);
    const failure = await closed;
    if (failure) throw new Error(`the engine stopped: ${failure}`);
  } finally {
    child.kill("SIGKILL");
  }
}
