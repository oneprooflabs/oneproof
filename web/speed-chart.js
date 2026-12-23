// The speed limit: how much faster a block is to check as it grows, and why it stops.
import { $ } from "/dom.js";
import { count, factor, plural, seconds, times } from "/format.js";
import { shape } from "/svg.js";

const TOP = 78;
const SNAP = 12; // Pixels within which the pointer settles on a measured block.

export function drawSpeed(blocks) {
  const large = blocks.at(-1);
  const most = large.payments;
  // A fixed cost, a cost per payment and one that grows with the square of the block:
  // the curve through three measured blocks that has exactly those three parts.
  const anchors = [blocks[0], blocks.at(-2), large];
  const merged = (payments) => anchors.reduce((total, block) => total + anchors.reduce(
    (part, other) => (other === block ? part : (part * (payments - other.payments)) / (block.payments - other.payments)),
    block.aggregate_ms,
  ), 0);
  const fixed = merged(0);
  const square = (merged(2) - 2 * merged(1) + fixed) / 2;
  const each = merged(1) - fixed - square;
  const separate = (payments) => (large.separate_ms / most) * payments;
  const gain = (payments) => separate(payments) / merged(payments);
  const best = Math.sqrt(fixed / square);

  for (const element of document.querySelectorAll(".peak")) element.textContent = factor(gain(best));
  $("best").textContent = count(Math.round(best / 100) * 100);

  const holder = $("chart");
  let chosen = most;
  let axes;
  let cursor;

  function draw() {
    const width = holder.clientWidth;
    const height = Math.max(240, Math.min(340, width * 0.5));
    const [left, right, top, bottom] = [2, width - 8, 14, height - 30];
    const x = (payments) => left + (Math.log10(payments) / Math.log10(most)) * (right - left);
    const y = (value) => bottom - (value / TOP) * (bottom - top);
    axes = { x, y, left, right };

    const svg = shape(null, "svg", { viewBox: `0 0 ${width} ${height}`, "aria-hidden": "true" });
    const fade = shape(shape(svg, "defs"), "linearGradient", { id: "fade", x1: 0, y1: 0, x2: 0, y2: 1 });
    shape(fade, "stop", { offset: 0, "stop-color": "#fff", "stop-opacity": 0.22 });
    shape(fade, "stop", { offset: 1, "stop-color": "#fff", "stop-opacity": 0 });

    for (const value of [0, 25, 50, 75]) {
      shape(svg, "line", { x1: left, x2: right, y1: y(value), y2: y(value), class: "grid" });
      if (value) shape(svg, "text", { x: left, y: y(value) - 6 }, `${value}×`);
    }
    for (const payments of [1, 10, 100, 1000]) {
      const anchor = payments === 1 ? "start" : payments === most ? "end" : "middle";
      shape(svg, "text", { x: x(payments), y: height - 6, "text-anchor": anchor }, payments === 1 ? "1 payment" : count(payments));
    }

    const line = Array.from({ length: 161 }, (_, step) => {
      const payments = most ** (step / 160);
      return `${step ? "L" : "M"}${x(payments).toFixed(1)} ${y(gain(payments)).toFixed(1)}`;
    }).join("");
    shape(svg, "path", { d: `${line}L${right} ${bottom}L${left} ${bottom}Z`, fill: "url(#fade)" });
    shape(svg, "path", { d: line, class: "curve" });

    cursor = shape(svg, "g");
    cursor.line = shape(cursor, "line", { class: "cursor", y2: bottom });
    for (const block of blocks) shape(svg, "circle", { cx: x(block.payments), cy: y(times(block)), r: 4, class: "dot" });
    cursor.halo = shape(svg, "circle", { r: 13, class: "halo" });
    cursor.dot = shape(svg, "circle", { r: 6, class: "final" });
    holder.replaceChildren(svg);
    choose(chosen);
  }

  /** Read the chart at `payments`: from the block itself if it was measured, or else the fit. */
  function choose(payments) {
    chosen = payments;
    const block = blocks.find((each) => each.payments === payments);
    const value = block ? times(block) : gain(payments);
    const [cx, cy] = [axes.x(payments), axes.y(value)];
    for (const dot of [cursor.halo, cursor.dot]) (dot.setAttribute("cx", cx), dot.setAttribute("cy", cy));
    cursor.line.setAttribute("x1", cx);
    cursor.line.setAttribute("x2", cx);
    cursor.line.setAttribute("y1", cy);

    $("at-gain").textContent = factor(value);
    $("at-size").textContent = `faster at ${plural(payments, "payment")}${block ? "" : ", estimated"}`;
    $("at-separate").textContent = `${seconds(block?.separate_ms ?? separate(payments))} s`;
    $("at-one").textContent = `${seconds(block?.aggregate_ms ?? merged(payments))} s`;
    const parts = { fixed, each: each * payments, square: square * payments ** 2 };
    const total = merged(payments);
    for (const [part, ms] of Object.entries(parts)) {
      $(`part-${part}`).style.flexGrow = ms / total;
      $(`share-${part}`).textContent = `${Math.round((ms / total) * 100)}%`;
    }
    holder.setAttribute("aria-valuenow", payments);
    holder.setAttribute("aria-valuetext", `${plural(payments, "payment")}: ${factor(value)} faster`);
  }

  function point(event) {
    const at = event.clientX - holder.getBoundingClientRect().left;
    const near = blocks.find((block) => Math.abs(axes.x(block.payments) - at) < SNAP);
    const along = Math.max(0, Math.min(1, (at - axes.left) / (axes.right - axes.left)));
    choose(near?.payments ?? Math.max(1, Math.round(most ** along)));
  }
  holder.addEventListener("pointermove", point);
  holder.addEventListener("pointerdown", point);
  holder.addEventListener("keydown", (event) => {
    const step = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const sizes = blocks.map((block) => block.payments);
    const next = step > 0 ? sizes.find((size) => size > chosen) : sizes.findLast((size) => size < chosen);
    if (next) choose(next);
  });
  new ResizeObserver(draw).observe(holder);
}
