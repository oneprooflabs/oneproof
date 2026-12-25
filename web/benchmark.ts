// The benchmark on the home page: the recorded run, its replay, or a block being proved now.
import { $, say } from "./dom.js";
import { type Block, type Recorded, count, duration, factor, onEveryCore, plural, seconds, size, times } from "./format.js";
import { dress } from "./icons.js";
import { type View, call, game, server } from "./server.js";
import { drawSquares } from "./squares.js";

const LIVE_PAYMENTS = 3;
const PROOF_BYTES = 6208;
const FILL_MS = 1400;
// Both fields are the same size, so the empty squares are the proofs nobody has to check.
const FIELD = { columns: 50, rows: 20 };

const separateSquares = drawSquares($<HTMLCanvasElement>("separate-squares"), FIELD);
const oneSquares = drawSquares($<HTMLCanvasElement>("one-squares"), { ...FIELD, color: "#fff" });

let record: Block | null = null;
let view: View | null = null;
let mode: "record" | "replay" | "live" = "record";
let frame = 0;

interface Progress {
  payments: number;
  /** Milliseconds on each clock. */
  separate: number;
  one: number;
  /** How many separate proofs are done. */
  checked: number;
  /** How much of the merged proof is done, from 0 to 1. */
  sealed: number;
  /** How many payments are proved, before any checking. */
  proved?: number;
}

function draw({ payments, separate, one, checked, sealed, proved = 0 }: Progress) {
  $("separate-name").textContent = plural(payments, "separate proof");
  $("separate-time").textContent = seconds(separate);
  $("one-time").textContent = seconds(one);
  $("separate-size").textContent = size(payments * PROOF_BYTES);
  separateSquares({ count: payments, lit: checked, ready: proved });
  oneSquares({ count: payments, lit: sealed });
}

/** The status is read aloud when it changes, and the replay draws every frame. */
function tell(text: string, bad = false) {
  if ($("stage").textContent !== text) say($("stage"), text, bad);
}

const drawResult = (block: Block) =>
  draw({ payments: block.payments, separate: block.separate_ms, one: block.aggregate_ms, checked: block.payments, sealed: 1 });

const inProgress = () => ["filling", "proving", "racing"].includes(view?.current?.phase ?? "idle");

function drawButtons() {
  $<HTMLButtonElement>("replay").disabled = !record;
  const [icon, text] = { record: ["play", "Play at real speed"], replay: ["stop", "Stop"], live: ["undo", "Back to the recorded run"] }[mode];
  dress($("replay"), icon, text);
  $("live").hidden = !view?.current || (mode === "live" && view.current.phase !== "idle");
  if (inProgress()) dress($("live"), "eye", `Watch block ${view!.current!.block} live`);
  else dress($("live"), "live", mode === "live" ? "Run another block" : "Run a live block");
}

/* ── The recorded run ── */

function showRecord() {
  cancelAnimationFrame(frame);
  mode = "record";
  if (record) drawResult(record);
  tell("A recorded run of 1,000 payments, with both sides on all 15 cores.");
  drawButtons();
}

function replay() {
  if (!record) return;
  const run = record;
  mode = "replay";
  drawButtons();
  const start = performance.now();
  const tick = (now: number) => {
    const ms = Math.max(0, now - start);
    if (ms >= run.separate_ms) {
      showRecord();
      return tell(`The merged proof was ${factor(times(run))} faster.`);
    }
    frame = requestAnimationFrame(tick);
    const done = ms >= run.aggregate_ms;
    draw({
      payments: run.payments,
      separate: ms,
      one: Math.min(ms, run.aggregate_ms),
      checked: (ms / run.separate_ms) * run.payments,
      sealed: Math.min(1, ms / run.aggregate_ms),
    });
    tell(done ? "The merged proof is done. The separate proofs are still going." : "Both clocks are running.");
  };
  frame = requestAnimationFrame(tick);
}

/* ── A block being proved now ── */

function showLive() {
  if (!view?.current) return;
  const { current, blocks, error } = view;
  const { phase, payments, proved, checked } = current;
  const last = blocks.at(-1);
  const result = phase === "idle" && last?.block === current.block ? last : null;
  drawButtons();
  if (result) {
    drawResult(result);
    return tell(`Block ${result.block} is settled. The merged proof was ${factor(times(result))} faster.`);
  }

  draw({
    payments,
    separate: current.separate_ms,
    one: current.aggregate_ms ?? 0,
    checked,
    sealed: current.aggregate_ms ? 1 : 0,
    proved: phase === "racing" ? payments : proved,
  });
  if (phase === "minting") tell("Preparing test credits. Your block is next.");
  else if (phase === "filling") tell(`Block ${current.block} is open. It closes in a few seconds.`);
  else if (phase === "racing") tell("The proofs are merged. Checking the block both ways.");
  else if (phase === "proving") {
    const left = ((Date.now() - current.phase_at) / Math.max(1, proved)) * (payments - proved);
    const wait = proved && proved < payments ? ` About ${duration(left)} left.` : " This takes a few minutes.";
    tell(`${count(proved)} of ${plural(payments, "payment")} proved.${proved < payments ? wait : " Merging them now."}`);
  } else tell(error ?? "This block did not finish. Try another.", Boolean(error));
}

function watchLive() {
  cancelAnimationFrame(frame);
  mode = "live";
  showLive();
}

$("replay").addEventListener("click", () => (mode === "record" ? replay() : showRecord()));
const live = $<HTMLButtonElement>("live");
live.addEventListener("click", async () => {
  if (!view) return;
  if (inProgress()) return watchLive();
  live.disabled = true;
  try {
    await call(game.race, { count: Math.min(LIVE_PAYMENTS, view.max_race) });
    watchLive();
  } catch (error) {
    if (mode === "replay") showRecord();
    tell((error as Error).message, true);
  } finally {
    live.disabled = false;
  }
});

server.onUpdate(game.view, {}, (next) => {
  view = next;
  if (mode === "live") showLive();
  else drawButtons();
}, () => {
  // Without a backend there is still the recorded run.
  view = null;
  if (mode === "live") showRecord();
  else drawButtons();
});

/** The first time the result comes into view, its squares fill in. The times stay as measured. */
function fillIn(run: Block) {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  separateSquares({ count: run.payments, lit: 0 });
  new IntersectionObserver(([entry], watch) => {
    if (!entry.isIntersecting) return;
    watch.disconnect();
    const start = performance.now();
    const tick = (now: number) => {
      if (mode !== "record") return;
      const part = Math.min(1, Math.max(0, now - start) / FILL_MS);
      separateSquares({ count: run.payments, lit: run.payments * (1 - (1 - part) ** 3) });
      if (part < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
  }, { threshold: 0.4 }).observe($("separate-squares"));
}

record = await fetch("/record.json").then((response) => response.json())
  .then((block: Recorded) => onEveryCore(block)).catch(() => null);
if (mode === "record") {
  showRecord();
  if (record) fillIn(record);
}
