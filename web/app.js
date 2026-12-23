import { ignite } from "/fire.js";

const $ = (id) => document.getElementById(id);
const count = (n) => n.toLocaleString("en-US");
const plural = (n, word) => `${count(n)} ${word}${n === 1 ? "" : "s"}`;
const seconds = (ms) => (ms / 1000).toFixed(ms < 100_000 ? 2 : 1);
const times = (block) => block.separate_ms / block.aggregate_ms;
const factor = (x) => `${x < 10 ? x.toFixed(1) : count(Math.round(x))}×`;
const size = (bytes) => (bytes < 1e6 ? `${(bytes / 1e3).toFixed(1)} KB` : `${(bytes / 1e6).toFixed(2)} MB`);
const duration = (ms) => {
  const s = Math.round(ms / 1000);
  return s < 90 ? `${Math.max(1, s)} seconds` : `${Math.round(s / 60)} minutes`;
};

const storage = {
  get token() {
    try { return localStorage.getItem("token"); } catch { return this.fallback ?? null; }
  },
  set token(value) {
    this.fallback = value;
    try {
      if (value) localStorage.setItem("token", value);
      else localStorage.removeItem("token");
    } catch { /* Private windows keep it for this visit only. */ }
  },
};

const { ConvexClient, anyApi } = globalThis.convex;
const { game } = anyApi;
const server = new ConvexClient(document.body.dataset.convex);

/** Run a mutation. The server's own refusals are written for the player. */
async function call(mutation, args) {
  if (!server.connectionState().isWebSocketConnected) {
    throw new Error("Can’t reach the server. Check your connection and try again.");
  }
  try {
    return await server.mutation(mutation, args);
  } catch (error) {
    throw new Error(typeof error.data === "string" ? error.data : "That didn’t work. Try again.");
  }
}

function say(element, text, bad = false) {
  element.textContent = text;
  element.classList.toggle("bad", bad);
}

/* ── Fire ── */

const mark = $("mark");
const setOff = ignite($("hero-fire"), (aspect) => ({
  y: 0.06, radius: Math.min(0.6, aspect * 0.84) * 0.95, wall: -0.42, ground: 0.75,
}));
mark.addEventListener("click", () => {
  setOff();
  mark.classList.remove("hit");
  void mark.offsetWidth;
  mark.classList.add("hit");
});
setOff();

// An ember while the block is proved, a blast once its one proof checks out.
let burning = false;
let ember = 1;
const detonate = ignite($("race-fire"), () => {
  ember += ((burning ? 0 : 1) - ember) * (burning ? 0.35 : 0.06);
  return { radius: 0.72, wall: -0.35, ember, sky: 0.6, light: 0.85 };
});

// The name at the foot of the page burns too.
ignite($("end-fire"), (aspect) => ({ x: aspect * 0.1, y: -0.1, radius: 0.75, wall: 0.35 }));

/* ── The wall: one cell per proof, all of them slices of one fire ── */

const wall = $("wall");
const flames = new Image();
flames.src = "/fire.webp";
flames.onload = () => paint();
let cells = { total: 0, proved: 0, checked: 0 };

/** Close to square cells, and as few holes in the last row as possible. */
function columnsFor(total, aspect) {
  let best = [1, Infinity];
  for (let columns = 1; columns <= total; columns++) {
    const rows = Math.ceil(total / columns);
    const stretch = Math.abs(Math.log((aspect * rows) / columns));
    const holes = (rows * columns - total) / total;
    if (stretch + holes * 2 < best[1]) best = [columns, stretch + holes * 2];
  }
  return best[0];
}

function paint() {
  const scale = Math.min(devicePixelRatio, 2);
  const width = Math.round(wall.clientWidth * scale);
  const height = Math.round(wall.clientHeight * scale);
  if (!width) return;
  wall.width = width;
  wall.height = height;
  const ctx = wall.getContext("2d");
  const total = Math.max(1, cells.total);
  const columns = columnsFor(total, width / height);
  const rows = Math.ceil(total / columns);
  const gap = Math.max(scale, Math.min(width / columns, height / rows) * 0.08);
  const [w, h] = [(width + gap) / columns, (height + gap) / rows];
  const zoom = Math.max(width / (flames.width || 1), height / (flames.height || 1));
  for (let i = 0; i < cells.total; i++) {
    const [x, y] = [(i % columns) * w, Math.floor(i / columns) * h];
    if (i < cells.checked && flames.complete) {
      ctx.drawImage(flames, x / zoom, y / zoom, (w - gap) / zoom, (h - gap) / zoom, x, y, w - gap, h - gap);
      ctx.fillStyle = "rgb(255 110 40 / 0.28)";
      ctx.fillRect(x, y, w - gap, h - gap);
    } else {
      ctx.fillStyle = i < cells.proved ? "#4a5562" : "#1d2126";
      ctx.fillRect(x, y, w - gap, h - gap);
    }
  }
}
new ResizeObserver(paint).observe(wall);

/* ── Race ── */

let record = null;
let view = null;
let shown = null; // The finished block the result row describes.

function fact(name, value) {
  const group = document.createElement("div");
  const [dt, dd] = [document.createElement("dt"), document.createElement("dd")];
  dt.textContent = name;
  dd.textContent = value;
  group.append(dt, dd);
  return group;
}

function drawResult(block) {
  shown = block;
  $("result").hidden = !block;
  if (!block) return;
  $("facts").replaceChildren(
    fact("Proofs to check", `${count(block.payments)} → 1`),
    fact("Proof data", `${size(block.separate_proof_bytes)} → ${size(block.aggregate_proof_bytes)}`),
    fact("Whole block", `${size(block.separate_total_bytes)} → ${size(block.aggregate_total_bytes)}`),
    ...(block.separate_parallel_ms
      ? [fact(`One by one on all ${block.cores} cores`, `${seconds(block.separate_parallel_ms)} s`)]
      : []),
  );
  const text = `${plural(block.payments, "private payment")}, one proof. Checked in ${seconds(block.aggregate_ms)}s instead of ${seconds(block.separate_ms)}s, ${factor(times(block))} faster. Tachyon proof merging, open source: https://one-proof.vercel.app`;
  $("copy").onclick = async () => {
    await navigator.clipboard.writeText(text);
    $("copy").textContent = "Copied";
    setTimeout(() => ($("copy").textContent = "Copy result"), 1500);
  };
  $("post").href = `https://x.com/intent/post?text=${encodeURIComponent(text)}`;
}

function boom(ratio, note) {
  const label = document.createElement("small");
  label.textContent = note;
  $("boom").replaceChildren(ratio, label);
}

function drawRace() {
  const { current, blocks } = view;
  const latest = blocks.at(-1);
  const finished = current.block > 0 && latest?.block === current.block ? latest : null;
  // Before this chain has a block of its own, show the record run.
  const replay = current.block === 0 && record?.payments ? record : null;
  const done = finished ?? replay;
  const total = done?.payments ?? current.payments;
  const checked = done ? total : current.checked;
  const aggregate = done?.aggregate_ms ?? current.aggregate_ms;
  const separate = done?.separate_ms ?? current.separate_ms;

  cells = { total, proved: done ? total : current.proved, checked };
  paint();
  $("separate-time").textContent = seconds(separate);
  $("one-time").textContent = seconds(aggregate ?? 0);
  if (aggregate && !burning && !replay) detonate();
  burning = Boolean(aggregate);

  const { phase } = current;
  const elapsed = Date.now() - current.phase_at;
  let stage = "";
  if (replay) stage = `Record run: ${plural(total, "payment")}. Start a race to make your own.`;
  else if (finished) stage = `Block ${current.block}: ${plural(total, "payment")} checked both ways.`;
  else if (phase === "filling") stage = `Block ${current.block} is open with ${plural(total, "payment")}. It closes in a few seconds.`;
  else if (phase === "proving") {
    const left = current.proved >= 2 ? ` About ${duration((elapsed / current.proved) * (total - current.proved))} left.` : "";
    stage = `Block ${current.block}: proving and merging ${plural(total, "payment")}.${total > current.proved ? left : ""}`;
  } else if (phase === "racing") stage = `Block ${current.block} is racing. One proof goes first, then ${plural(total, "proof")} one by one.`;
  else stage = "Start a race to make the first block.";
  if (view.error && phase === "idle") stage = view.error;
  if (playing) stage = `Recorded run: ${plural(total, "payment")}. Both clocks start together here; they were measured one after the other.`;
  $("stage").textContent = stage;

  $("separate-caption").textContent = done || phase === "racing"
    ? `${count(checked)} of ${plural(total, "proof")} checked`
    : total ? `${count(current.proved)} of ${plural(total, "payment")} proved` : "";
  $("one-caption").textContent = aggregate
    ? `1 proof checked, covering ${plural(total, "payment")}`
    : phase === "proving" ? `${count(current.merged)} of ${plural(Math.max(0, total - 1), "merge")} done` : "";

  if (done?.payments === 1) boom("1 = 1", "one payment, nothing to merge");
  else if (done) boom(factor(times(done)), "faster to check");
  else if (aggregate) boom("Checked", `${factor(Math.max(separate, aggregate) / aggregate)} faster and counting`);
  else $("boom").replaceChildren();
  if (shown !== done) drawResult(done);
}

function drawStatus() {
  const { phase, block, payments, proved, checked } = view.current;
  const text = {
    idle: "Ready to race",
    minting: "Minting test credits",
    filling: `Block ${block} is open`,
    proving: `Proving ${count(proved)}/${count(payments)}`,
    racing: `Racing ${count(checked)}/${count(payments)}`,
  }[phase];
  $("status").textContent = text;
  $("status").classList.toggle("live", phase !== "idle");
}

function drawBlocks() {
  $("history").hidden = view.blocks.length === 0;
  $("blocks").replaceChildren(...[...view.blocks].reverse().map((block) => {
    const row = document.createElement("tr");
    for (const value of [
      block.block, count(block.payments), `${seconds(block.separate_ms)} s`, `${seconds(block.aggregate_ms)} s`,
      factor(times(block)), `${size(block.separate_proof_bytes)} → ${size(block.aggregate_proof_bytes)}`,
    ]) row.insertCell().textContent = value;
    return row;
  }));
}

function drawRecord() {
  if (!record?.payments) return ($("record").querySelector(".head").hidden = true);
  $("record-title").textContent = `${plural(record.payments, "payment")}, checked ${factor(times(record))} faster`;
  const bar = (label, ms, second) => {
    const row = document.createElement("div");
    const [text, value, line] = [document.createElement("p"), document.createElement("b"), document.createElement("i")];
    row.className = second ? "second" : "";
    text.append(label);
    value.textContent = `${seconds(ms)} s`;
    text.append(value);
    line.style.width = `${(ms / record.separate_ms) * 100}%`;
    row.append(text, line);
    return row;
  };
  $("scale").replaceChildren(
    bar("One by one", record.separate_ms),
    bar(`One by one, on all ${record.cores} cores`, record.separate_parallel_ms),
    bar("One proof", record.aggregate_ms, true),
  );
  $("record-note").textContent = `Bars are to scale. Measured on an Apple M5 Pro. Making and merging the ${count(record.payments)} proofs took ${duration(record.proving_ms)} beforehand.`;
}

const SIZES = [2, 3, 5, 10, 50, 100, 1000];
function drawSizes() {
  const holder = $("run-form").querySelector(".sizes");
  if (holder.querySelector("label")) return;
  const allowed = SIZES.filter((n) => n <= view.max_race);
  for (const n of allowed) {
    const [label, input] = [document.createElement("label"), document.createElement("input")];
    Object.assign(input, { type: "radio", name: "count", value: n, className: "hidden", checked: n === Math.min(3, allowed.at(-1)) });
    label.append(input, count(n));
    holder.append(label);
  }
  estimate();
}

/** The host has a fast and a slow kind of machine: about 0.5 and 2.5 minutes a payment. */
function estimate() {
  const n = Number(new FormData($("run-form")).get("count"));
  say($("run-hint"), `Takes ${Math.ceil(n * 0.5)} to ${Math.ceil(n * 2.5)} minutes. Some servers are faster.`);
}
$("run-form").addEventListener("change", estimate);
$("run-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    stopReplay();
    await call(game.race, { count: Number(new FormData(event.target).get("count")) });
    say($("run-hint"), "Race started.");
  } catch (error) {
    say($("run-hint"), error.message, true);
  }
});

/* ── Wallet ── */

const STATUS = { queued: "Waiting for the next block", proving: "Proving", failed: "Returned" };

let unwatch = () => {};
function watchWallet() {
  unwatch();
  const { token } = storage;
  if (token) unwatch = server.onUpdate(game.me, { token }, drawWallet);
  else drawWallet(null);
}

function drawWallet(me) {
  if (!me && storage.token) {
    storage.token = null;
    say($("join-hint"), "The chain restarted, so your old wallet is gone. Join again.");
  }
  $("join-form").hidden = Boolean(me);
  $("wallet").hidden = !me;
  if (!me) return;
  $("me").textContent = `@${me.handle}`;
  $("balance").textContent = count(me.spendable);
  say($("settling"), me.settling ? `${count(me.settling)} more in change after this block` : "");
  if (!me.receipts.some((receipt) => ["queued", "proving"].includes(receipt.status))) say($("send-hint"), "");
  $("amount").max = Math.max(1, me.sendable);
  $("invite").onclick = async () => {
    await navigator.clipboard.writeText(`${location.origin}/?to=${me.handle}#pay`);
    $("invite").textContent = "Copied";
    setTimeout(() => ($("invite").textContent = "Copy invite link"), 1500);
  };
  $("no-receipts").hidden = me.receipts.length > 0;
  $("receipts").replaceChildren(...me.receipts.map((receipt) => {
    const sent = receipt.direction === "sent";
    const item = document.createElement("li");
    const [who, amount, note, status] = ["span", "b", "small", "small"].map((tag) => document.createElement(tag));
    who.textContent = sent ? `To @${receipt.with}` : `From @${receipt.with}`;
    amount.textContent = `${sent ? "−" : "+"}${count(receipt.amount)}`;
    note.textContent = receipt.message;
    status.textContent = STATUS[receipt.status] ?? `Settled in block ${receipt.block}`;
    if (receipt.txid) status.title = `Transaction ${receipt.txid}`;
    item.append(who, amount, note, status);
    return item;
  }));
}

$("join-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    const token = [...crypto.getRandomValues(new Uint8Array(32))]
      .map((byte) => byte.toString(16).padStart(2, "0")).join("");
    await call(game.join, { handle: $("handle").value, token });
    storage.token = token;
    await new Promise((shown) => {
      watchWallet();
      const stop = server.onUpdate(game.me, { token }, () => (stop(), shown()));
    });
    ($("to").value ? $("amount") : $("to")).focus();
  } catch (error) {
    say($("join-hint"), error.message, true);
  }
});

$("send-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const button = event.target.querySelector("button");
  button.disabled = true;
  try {
    if (!storage.token) throw new Error("Join first to send credits.");
    await call(game.send, {
      token: storage.token, to: $("to").value, amount: Number($("amount").value), message: $("message").value,
    });
    say($("send-hint"), "Sent. It settles in the next block.");
    $("amount").value = $("message").value = "";
  } catch (error) {
    say($("send-hint"), error.message, true);
  } finally {
    button.disabled = false;
  }
});
$("to").value = new URLSearchParams(location.search).get("to") ?? "";

/* ── Live updates ── */

function update(next) {
  if (!next.current) return ($("status").textContent = "Warming up");
  view = next;
  drawSizes();
  drawStatus();
  if (!playing) drawRace();
  drawBlocks();
  $("settled").textContent = count(view.settled);
  $("goal-bar").style.width = `${Math.min(100, (view.settled / view.goal) * 100)}%`;
}

/* ── Replay: the same screens, driven by the recorded run ── */

let playing = 0;

function showRecording(ms) {
  const live = view;
  view = {
    blocks: [],
    current: {
      phase: "racing",
      phase_at: Date.now(),
      block: -1,
      payments: record.payments,
      proved: record.payments,
      checked: Math.floor(record.payments * (ms / record.separate_ms)),
      separate_ms: ms,
      aggregate_ms: ms >= record.aggregate_ms ? record.aggregate_ms : null,
    },
  };
  drawRace();
  $("one-time").textContent = seconds(Math.min(ms, record.aggregate_ms));
  view = live;
}

function replay() {
  if (playing) return stopReplay();
  $("replay").textContent = "Stop the replay";
  const start = performance.now();
  const tick = () => {
    const ms = performance.now() - start;
    if (ms >= record.separate_ms) return stopReplay(record);
    playing = requestAnimationFrame(tick);
    showRecording(ms);
  };
  tick();
}

/** Back to the live race, or stay on the finished record until the next one. */
function stopReplay(finished) {
  if (!playing) return;
  cancelAnimationFrame(playing);
  playing = 0;
  $("replay").textContent = "Replay the 1,000-payment race";
  if (finished && view?.current.phase === "idle") {
    const live = view;
    view = { blocks: [], current: { ...live.current, block: 0 } };
    drawRace();
    view = live;
  } else if (view) drawRace();
}
$("replay").addEventListener("click", replay);

/* ── Live updates ── */

record = await fetch("/record.json").then((response) => response.json()).catch(() => null);
$("replay").hidden = !record;
drawRecord();
watchWallet();
server.onUpdate(game.view, {}, update);
setInterval(() => {
  const { isWebSocketConnected, hasEverConnected } = server.connectionState();
  if (!isWebSocketConnected && hasEverConnected) {
    $("status").textContent = "Reconnecting";
    $("status").classList.remove("live");
  } else if (view) drawStatus();
}, 2_000);
