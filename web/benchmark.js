// The benchmark on the home page: the recorded run, its replay, or a block being proved now.
import { $, say } from "/dom.js";
import { count, duration, factor, plural, seconds, size, times } from "/format.js";
import { dress } from "/icons.js";
import { call, game, server } from "/server.js";
import { drawSquares } from "/squares.js";

const LIVE_PAYMENTS = 3;
const PROOF_BYTES = 6208;
// Both fields are the same size, so the empty squares are the proofs nobody has to check.
const FIELD = { columns: 50, rows: 20 };

const separateSquares = drawSquares($("separate-squares"), { ...FIELD, shade: 0.62 });
const oneSquares = drawSquares($("one-squares"), FIELD);

let record = null;
let view = null;
let mode = "record"; // or "replay", or "live"
let frame = 0;

/**
 * `checked` is how many separate proofs are done and `sealed` how much of the merged
 * one, from 0 to 1. `proved` is how many payments are proved, before any checking.
 */
function draw({ payments, separate, one, checked, sealed, proved = 0 }) {
  $("separate-name").textContent = plural(payments, "separate proof");
  $("separate-time").textContent = seconds(separate);
  $("one-time").textContent = seconds(one);
  $("separate-size").textContent = size(payments * PROOF_BYTES);
  separateSquares({ count: payments, lit: checked, ready: proved });
  oneSquares({ count: payments, lit: sealed });
}

/** The status is read aloud when it changes, and the replay draws every frame. */
function tell(text, bad = false) {
  if ($("stage").textContent !== text) say($("stage"), text, bad);
}

const drawResult = (block) =>
  draw({ payments: block.payments, separate: block.separate_ms, one: block.aggregate_ms, checked: block.payments, sealed: 1 });

const inProgress = () => ["filling", "proving", "racing"].includes(view?.current?.phase);

function drawButtons() {
  $("replay").disabled = !record;
  const [icon, text] = { record: ["play", "Play at real speed"], replay: ["stop", "Stop"], live: ["undo", "Back to the recorded run"] }[mode];
  dress($("replay"), icon, text);
  $("live").hidden = !view?.current || (mode === "live" && view.current.phase !== "idle");
  if (inProgress()) dress($("live"), "eye", `Watch block ${view.current.block} live`);
  else dress($("live"), "live", mode === "live" ? "Run another block" : "Run a live block");
}

/* ── The recorded run ── */

function showRecord() {
  cancelAnimationFrame(frame);
  mode = "record";
  if (record) drawResult(record);
  tell("A recorded run of 1,000 payments.");
  drawButtons();
}

function replay() {
  mode = "replay";
  drawButtons();
  const start = performance.now();
  const tick = (now) => {
    const ms = Math.max(0, now - start);
    if (ms >= record.separate_ms) {
      showRecord();
      return tell(`The merged proof was ${factor(times(record))} faster.`);
    }
    frame = requestAnimationFrame(tick);
    const done = ms >= record.aggregate_ms;
    draw({
      payments: record.payments,
      separate: ms,
      one: Math.min(ms, record.aggregate_ms),
      checked: (ms / record.separate_ms) * record.payments,
      sealed: Math.min(1, ms / record.aggregate_ms),
    });
    tell(done ? "The merged proof is done. The separate proofs are still going." : "Both clocks are running.");
  };
  frame = requestAnimationFrame(tick);
}

/* ── A block being proved now ── */

function showLive() {
  const { current, blocks, error } = view;
  const { phase, payments, proved, checked } = current;
  const result = phase === "idle" && blocks.at(-1)?.block === current.block ? blocks.at(-1) : null;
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
$("live").addEventListener("click", async () => {
  if (inProgress()) return watchLive();
  $("live").disabled = true;
  try {
    await call(game.race, { count: Math.min(LIVE_PAYMENTS, view.max_race) });
    watchLive();
  } catch (error) {
    if (mode === "replay") showRecord();
    tell(error.message, true);
  } finally {
    $("live").disabled = false;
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

record = await fetch("/record.json").then((response) => response.json()).catch(() => null);
if (mode === "record") showRecord();
