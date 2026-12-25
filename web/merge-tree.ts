// The picture of a thousand proofs merging into one, drawn from the real tree.
import { $ } from "./dom.js";
import { COLORS } from "./colors.js";
import { count } from "./format.js";
import { shape } from "./svg.js";

const PAYMENTS = 1_000;
const LABELS = 52;

// How many proofs are left after each round. An odd one out waits for the next round.
const rounds = [PAYMENTS];
while (rounds.at(-1)! > 1) rounds.push(Math.ceil(rounds.at(-1)! / 2));

const holder = $("tree");
let followed = 288;
let trail: SVGPathElement;
let place: (round: number, index: number) => [number, number];

function draw() {
  const width = holder.clientWidth;
  const height = Math.max(380, Math.min(560, width * 0.76));
  const svg = shape(null, "svg", { viewBox: `0 0 ${width} ${height}`, "aria-hidden": "true" });
  const [top, bottom] = [10, height - 14];
  // Every payment starts in its own color, and the branches carry them down.
  const spectrum = shape(shape(svg, "defs"), "linearGradient", { id: "spectrum", gradientUnits: "userSpaceOnUse", x1: LABELS, x2: width - 8, y1: 0, y2: 0 });
  COLORS.forEach((color, index) => shape(spectrum, "stop", { offset: index / (COLORS.length - 1), "stop-color": color }));

  // Rounds sit further apart as the gaps they have to cross grow.
  const share = rounds.map((_, round) => (round * (round + 7)) / ((rounds.length - 1) * (rounds.length + 6)));
  const spots = [Array.from({ length: PAYMENTS }, (_, index) => LABELS + ((index + 0.5) / PAYMENTS) * (width - LABELS - 8))];
  for (let round = 1; round < rounds.length; round++) {
    const before = spots[round - 1];
    spots.push(Array.from({ length: rounds[round] }, (_, index) => (before[index * 2] + (before[index * 2 + 1] ?? before[index * 2])) / 2));
  }
  place = (round, index) => [spots[round][index], top + share[round] * (bottom - top)];

  for (let round = 0; round < rounds.length; round++) {
    const depth = round / (rounds.length - 1);
    if (round < rounds.length - 1) {
      let path = "";
      for (let index = 0; index < rounds[round]; index++) path += branch(round, index);
      shape(svg, "path", { d: path, class: "branch", "stroke-width": 0.5 + depth, "stroke-opacity": 0.4 + depth * 0.5 });
    }
    // The first rounds are too close together to name each one.
    if (round > 3 || round === 0) {
      shape(svg, "text", { x: 0, y: place(round, 0)[1] + 4 }, count(rounds[round]));
    }
    if (rounds[round] < 40) {
      for (let index = 0; index < rounds[round]; index++) {
        const [cx, cy] = place(round, index);
        shape(svg, "circle", { cx, cy, r: 1.5 + depth * 2, class: "joint" });
      }
    }
  }
  const [cx, cy] = place(rounds.length - 1, 0);
  shape(svg, "circle", { cx, cy, r: 12, class: "halo" });
  shape(svg, "circle", { cx, cy, r: 6, class: "final" });
  trail = shape(svg, "path", { class: "trail" });
  holder.replaceChildren(svg);
  follow(followed);
}

/** The line from one proof to the one it is merged into. */
function branch(round: number, index: number): string {
  const [x, y] = place(round, index);
  const [toX, toY] = place(round + 1, index >> 1);
  const half = (y + toY) / 2;
  return `M${x.toFixed(1)} ${y.toFixed(1)}C${x.toFixed(1)} ${half.toFixed(1)} ${toX.toFixed(1)} ${half.toFixed(1)} ${toX.toFixed(1)} ${toY.toFixed(1)}`;
}

function follow(payment: number) {
  followed = payment;
  let path = "";
  for (let round = 0; round < rounds.length - 1; round++) path += branch(round, payment >> round);
  trail.setAttribute("d", path);
  $("followed").textContent = count(payment + 1);
}

export function drawTree() {
  new ResizeObserver(draw).observe(holder);
  holder.addEventListener("pointermove", (event) => {
    const box = holder.getBoundingClientRect();
    const across = (event.clientX - box.left - LABELS) / (box.width - LABELS - 8);
    follow(Math.max(0, Math.min(PAYMENTS - 1, Math.floor(across * PAYMENTS))));
  });
}
