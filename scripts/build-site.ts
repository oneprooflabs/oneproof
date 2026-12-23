// Collect the site into dist/. Each script stays a module of its own, so nothing is bundled.
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { compile, files, made, pages, render, scripts } from "./site-files.ts";

process.chdir(new URL("..", import.meta.url).pathname);
rmSync("dist", { recursive: true, force: true });
mkdirSync("dist");
for (const [to, from] of Object.entries(files)) cpSync(from, `dist/${to}`);
for (const to of Object.keys(scripts)) writeFileSync(`dist/${to}`, compile(to));
for (const [to, text] of Object.entries(made)) writeFileSync(`dist/${to}`, text);
// A folder for each page, so any host serves it without ".html" in the address.
for (const path of Object.keys(pages)) {
  mkdirSync(`dist${path}`, { recursive: true });
  writeFileSync(`dist${path}/index.html`, render(path));
}
