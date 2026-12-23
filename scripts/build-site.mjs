// Collect the page into dist/. It is plain files, so there is nothing to bundle.
import { cpSync, mkdirSync, rmSync } from "node:fs";

process.chdir(new URL("..", import.meta.url).pathname);
rmSync("dist", { recursive: true, force: true });
mkdirSync("dist");
for (const file of ["index.html", "app.js", "fire.js", "style.css", "fire.webp", "icon.svg", "og.png"]) {
  cpSync(`web/${file}`, `dist/${file}`);
}
cpSync("web/fonts/google-sans.woff2", "dist/google-sans.woff2");
cpSync("results/challenge-1000.json", "dist/record.json");
cpSync("node_modules/convex/dist/browser.bundle.js", "dist/convex.js");
