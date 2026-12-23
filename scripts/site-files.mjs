// Every file of the page: the path it is served at, and where it comes from.
const web = ["index.html", "app.js", "fire.js", "style.css", "fire.webp", "icon.svg", "apple-icon.png", "og.png"];
const fonts = ["google-sans.woff2", "chelsea-market.woff2"];

export const files = {
  ...Object.fromEntries(web.map((file) => [file, `web/${file}`])),
  ...Object.fromEntries(fonts.map((font) => [font, `web/fonts/${font}`])),
  "record.json": "results/challenge-1000.json",
  "convex.js": "node_modules/convex/dist/browser.bundle.js",
};
