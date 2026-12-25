// The speed limit: how much faster a block is to check as it grows.
import { $ } from "./dom.js";
import { COLORS } from "./colors.js";
import { type Block, count, factor, plural, seconds, times } from "./format.js";
import { shape } from "./svg.js";

const TOP = 78;
const SNAP = 12; // Pixels within which the pointer settles on a measured block.

export function drawSpeed(blocks: Block[]) {
  const large = blocks.at(-1)!;
  const most = large.payments;
  // The proof costs the same in every block and the rest is per payment, so a line
  // through the smallest and largest blocks splits the time between the two.
  const each = (large.aggregate_ms - blocks[0].aggregate_ms) / (most - blocks[0].payments);
  const fixed = blocks[0].aggregate_ms - each * blocks[0].payments;

  /** The block of this size if it was measured, or else one evenly between its neighbors. */
  function blockOf(payments: number): Block {
    const next = Math.max(1, blocks.findIndex((block) => block.payments >= payments));
    const [below, above] = [blocks[next - 1], blocks[next]];
    const part = (payments - below.payments) / (above.payments - below.payments);
    const between = (from: number, to: number) => from + (to - from) * part;
    return {
      payments,
      aggregate_ms: between(below.aggregate_ms, above.aggregate_ms),
      separate_ms: between(below.separate_ms, above.separate_ms),
    };
  }

  const holder = $("chart");
  let chosen = most;
  let axes: { x: (payments: number) => number; y: (value: number) => number; left: number; right: number };
  let cursor: { line: SVGLineElement; halo: SVGCircleElement; dot: SVGCircleElement };

  function draw() {
    const width = holder.clientWidth;
    const height = Math.max(240, Math.min(340, width * 0.5));
    const [left, right, top, bottom] = [2, width - 8, 14, height - 30];
    const x = (payments: number) => left + (Math.log10(payments) / Math.log10(most)) * (right - left);
    const y = (value: number) => bottom - (value / TOP) * (bottom - top);
    axes = { x, y, left, right };

    const svg = shape(null, "svg", { viewBox: `0 0 ${width} ${height}`, "aria-hidden": "true" });
    const fade = shape(shape(svg, "defs"), "linearGradient", { id: "fade", x1: 0, y1: 0, x2: 0, y2: 1 });
    shape(fade, "stop", { offset: 0, "stop-color": COLORS[0], "stop-opacity": 0.55 });
    shape(fade, "stop", { offset: 1, "stop-color": COLORS[0], "stop-opacity": 0 });

    for (const value of [0, 25, 50, 75]) {
      shape(svg, "line", { x1: left, x2: right, y1: y(value), y2: y(value), class: "grid" });
      if (value) shape(svg, "text", { x: left, y: y(value) - 6 }, `${value}×`);
    }
    for (const payments of [1, 10, 100, 1000]) {
      const anchor = payments === 1 ? "start" : payments === most ? "end" : "middle";
      shape(svg, "text", { x: x(payments), y: height - 6, "text-anchor": anchor }, payments === 1 ? "1 payment" : count(payments));
    }

    const curve = Array.from({ length: 161 }, (_, step) => {
      const payments = Math.min(most, most ** (step / 160));
      return `${step ? "L" : "M"}${x(payments).toFixed(1)} ${y(times(blockOf(payments))).toFixed(1)}`;
    }).join("");
    shape(svg, "path", { d: `${curve}L${right} ${bottom}L${left} ${bottom}Z`, fill: "url(#fade)" });
    shape(svg, "path", { d: curve, class: "curve" });

    const line = shape(svg, "line", { class: "cursor", y2: bottom });
    for (const block of blocks) shape(svg, "circle", { cx: x(block.payments), cy: y(times(block)), r: 4, class: "dot" });
    cursor = {
      line,
      halo: shape(svg, "circle", { r: 13, class: "halo" }),
      dot: shape(svg, "circle", { r: 6, class: "final" }),
    };
    holder.replaceChildren(svg);
    choose(chosen);
  }

  /** Read the chart at `payments`: from the block itself if it was measured, or else the fit. */
  function choose(payments: number) {
    chosen = payments;
    const measured = blocks.some((block) => block.payments === payments);
    const block = blockOf(payments);
    const value = times(block);
    const [cx, cy] = [String(axes.x(payments)), String(axes.y(value))];
    for (const dot of [cursor.halo, cursor.dot]) {
      dot.setAttribute("cx", cx);
      dot.setAttribute("cy", cy);
    }
    cursor.line.setAttribute("x1", cx);
    cursor.line.setAttribute("x2", cx);
    cursor.line.setAttribute("y1", cy);

    $("at-gain").textContent = factor(value);
    $("at-size").textContent = `faster at ${plural(payments, "payment")}${measured ? "" : ", estimated"}`;
    $("at-separate").textContent = `${seconds(block.separate_ms)} s`;
    $("at-one").textContent = `${seconds(block.aggregate_ms)} s`;
    const parts = { fixed, each: each * payments };
    const total = fixed + each * payments;
    for (const [part, ms] of Object.entries(parts)) {
      $(`part-${part}`).style.flexGrow = String(ms / total);
      $(`share-${part}`).textContent = `${Math.round((ms / total) * 100)}%`;
    }
    holder.setAttribute("aria-valuenow", String(payments));
    holder.setAttribute("aria-valuetext", `${plural(payments, "payment")}: ${factor(value)} faster`);
  }

  function point(event: PointerEvent) {
    const at = event.clientX - holder.getBoundingClientRect().left;
    const near = blocks.find((block) => Math.abs(axes.x(block.payments) - at) < SNAP);
    const along = Math.max(0, Math.min(1, (at - axes.left) / (axes.right - axes.left)));
    choose(near?.payments ?? Math.max(1, Math.round(most ** along)));
  }
  holder.addEventListener("pointermove", point);
  holder.addEventListener("pointerdown", point);
  holder.addEventListener("keydown", (event) => {
    const steps: Record<string, number> = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 };
    const step = steps[event.key];
    if (!step) return;
    event.preventDefault();
    const sizes = blocks.map((block) => block.payments);
    const next = step > 0 ? sizes.find((size) => size > chosen) : sizes.findLast((size) => size < chosen);
    if (next) choose(next);
  });
  new ResizeObserver(draw).observe(holder);
}
