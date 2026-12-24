// The home page: 1,000 proofs that fold into one.
import { $ } from "./dom.js";
import { count } from "./format.js";
import { foldProofs } from "./proofs.js";

// The site was once a single page, and shared links still point at its sections.
const MOVED: Record<string, string> = { "#pay": "/transfer", "#real": "/docs#limits" };
if (Object.hasOwn(MOVED, location.hash)) {
  const page = new URL(MOVED[location.hash], location.origin);
  page.search = location.search;
  location.replace(page);
}

const fold = foldProofs($<HTMLCanvasElement>("proofs"), (merged, left) => {
  const arrived = Math.max(0, (merged - 0.35) / 0.65);
  $("one").style.setProperty("--arrived", String(arrived * arrived * (3 - 2 * arrived)));
  $("tally").textContent = count(left);
  $("tally-word").textContent = left === 1 ? "proof" : "proofs";
});
if (fold) $("fold").addEventListener("click", fold);
else $<HTMLButtonElement>("fold").disabled = true;
