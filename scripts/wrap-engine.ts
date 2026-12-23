// Pack the engine into a module that Convex deploys with the functions.
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const [from, to] = process.argv.slice(2);
if (!from || !to) throw new Error("Usage: bun scripts/wrap-engine.ts <engine> <module>");
const bytes = readFileSync(from);
const sha256 = createHash("sha256").update(bytes).digest("hex").slice(0, 16);
const gzip = gzipSync(bytes, { level: 9 }).toString("base64");
writeFileSync(to, `"use node";\nexport default ${JSON.stringify({ sha256, gzip })};\n`);
console.log(`${to}: engine ${sha256}, ${(gzip.length / 1e6).toFixed(1)} MB`);
