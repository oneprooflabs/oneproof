// Every address of the site, and where it comes from.
import { readFileSync } from "node:fs";
import { sprite } from "./icon-sprite.ts";

const scripts = ["benchmark.js", "burner.js", "copy.js", "docs.js", "dom.js", "fire.js", "footer.js", "format.js", "home.js", "icons.js", "merge-tree.js", "scramble.js", "server.js", "speed-chart.js", "squares.js", "svg.js", "transfer.js"];
const images = ["icon.png", "apple-icon.png", "og.jpg"];
const fonts = ["google-sans.woff2", "chelsea-market.woff2"];

/** Copied as they are. */
export const files: Record<string, string> = {
  "style.css": "web/style.css",
  ...Object.fromEntries(scripts.map((script) => [script, `web/${script}`])),
  ...Object.fromEntries(images.map((image) => [image, `web/images/${image}`])),
  ...Object.fromEntries(fonts.map((font) => [font, `web/fonts/${font}`])),
  "record.json": "benchmarks/challenge-1000.json",
  "sizes.json": "benchmarks/block-sizes.json",
  "convex.js": "node_modules/convex/dist/browser.bundle.js",
};

/** Made by the build. */
export const made: Record<string, string> = { "icons.svg": sprite() };

/** Drawn inside the layout. Each has its own address. */
export const layout = "web/layout.html";
export const pages: Record<string, string> = {
  "/": "web/pages/home.html",
  "/transfer": "web/pages/transfer.html",
  "/docs": "web/pages/docs.html",
};

/** The full HTML of the page at `path`. What comes before its `<main>` goes in the head. */
export function render(path: string): string {
  const page = readFileSync(pages[path], "utf8");
  const body = page.indexOf("<main");
  return readFileSync(layout, "utf8")
    .replace("<!-- head -->", () => page.slice(0, body).trim())
    .replace("<!-- main -->", () => page.slice(body).trim())
    .replaceAll(`<a href="${path}">`, `<a href="${path}" aria-current="page">`);
}
