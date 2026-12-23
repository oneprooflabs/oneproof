// Every file of the page: the path it is served at, and where it comes from.
import { sprite } from "./icon-sprite.mjs";

const pages = ["index.html", "app.js", "dom.js", "fire.js", "format.js", "icons.js", "server.js", "svg.js", "style.css"];
const images = ["fire.webp", "icon.svg", "apple-icon.png", "og.png"];
const fonts = ["google-sans.woff2", "chelsea-market.woff2"];

export const files = {
  ...Object.fromEntries(pages.map((file) => [file, `web/${file}`])),
  ...Object.fromEntries(images.map((image) => [image, `web/images/${image}`])),
  ...Object.fromEntries(fonts.map((font) => [font, `web/fonts/${font}`])),
  "record.json": "benchmarks/challenge-1000.json",
  "convex.js": "node_modules/convex/dist/browser.bundle.js",
};

/** Made by the build. */
export const made = { "icons.svg": sprite() };
