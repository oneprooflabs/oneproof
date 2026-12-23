// The home page: the fire behind the mark.
import { $ } from "./dom.js";
import { ignite } from "./fire.js";

// The site was once a single page, and shared links still point at its sections.
const MOVED: Record<string, string> = { "#pay": "/transfer", "#real": "/docs#limits" };
if (Object.hasOwn(MOVED, location.hash)) {
  const page = new URL(MOVED[location.hash], location.origin);
  page.search = location.search;
  location.replace(page);
}

ignite($<HTMLCanvasElement>("hero-fire"), (aspect) => ({
  Center: [0, 0.06], Radius: Math.min(0.6, aspect * 0.84) * 0.95, Wall: -0.42, Ground: 0.75,
}));
