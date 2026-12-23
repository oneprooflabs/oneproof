// Collect the page into dist/. It is plain files, so there is nothing to bundle.
import { cpSync, mkdirSync, rmSync } from "node:fs";
import { files } from "./site-files.mjs";

process.chdir(new URL("..", import.meta.url).pathname);
rmSync("dist", { recursive: true, force: true });
mkdirSync("dist");
for (const [to, from] of Object.entries(files)) cpSync(from, `dist/${to}`);
