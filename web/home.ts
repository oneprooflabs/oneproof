// The home page: 1,000 proofs that fold into one.
import { $ } from "./dom.js";
import { count } from "./format.js";
import "./mosaic.js";
import { foldProofs } from "./proofs.js";
import { drawSquares } from "./squares.js";

// The site was once a single page, and shared links still point at its sections.
const MOVED: Record<string, string> = { "#pay": "/transfer", "#real": "/docs#limits" };
if (Object.hasOwn(MOVED, location.hash)) {
  const page = new URL(MOVED[location.hash], location.origin);
  page.search = location.search;
  location.replace(page);
}

// The one proof holds a square for each payment, lit as it arrives.
const PAYMENTS = 1_000;
const inside = drawSquares($<HTMLCanvasElement>("inside"), { columns: 50, rows: 20 });
let held = -1;

const fold = foldProofs($<HTMLCanvasElement>("proofs"), (merged, left) => {
  const arrived = Math.max(0, (merged - 0.35) / 0.65);
  $("one").style.setProperty("--arrived", String(arrived * arrived * (3 - 2 * arrived)));
  const arriving = left === 1 ? PAYMENTS : PAYMENTS - left;
  if (arriving !== held) inside({ count: PAYMENTS, lit: (held = arriving) });
  $("one").classList.toggle("whole", left === 1);
  $("tally").textContent = count(left);
  $("tally-word").textContent = left === 1 ? "proof" : "proofs";
});

// The one proof leans toward the pointer and catches the light.
addEventListener("pointermove", (event) => {
  $("one").style.setProperty("--tilt", String((event.clientX / innerWidth) * 2 - 1));
  $("one").style.setProperty("--lean", String((event.clientY / innerHeight) * 2 - 1));
}, { passive: true });

if (fold) $("fold").addEventListener("click", fold);
else $<HTMLButtonElement>("fold").disabled = true;
