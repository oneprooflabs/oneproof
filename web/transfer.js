// The transfer page: one payment to fill in, the wallet behind it and every payment sent.
import { copies } from "/copy.js";
import { $, say } from "/dom.js";
import { count, plural } from "/format.js";
import { dress, icon } from "/icons.js";
import { scramble } from "/scramble.js";
import { call, game, server } from "/server.js";
import { drawSquares } from "/squares.js";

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

const AMOUNTS = [5, 10, 25];
const PEOPLE_SHOWN = 2;
const SENT_SHOWN = 1400;
const CHAIN_HINT = "The chain never sees who paid, who got it or how much. Our server holds these demo wallets, so it does.";
const READY = "A transfer settles with the next block, in a few minutes.";

let me = null;
let current = null; // The block being built, for payments waiting on it.
let hint = $("desk-hint").textContent;
let sent = false; // For the moment after a payment goes, while the button says so.
let listed = null; // The payments already in the list, so a new one can slide in.

const make = (tag, text = "", className = "") => Object.assign(document.createElement(tag), { textContent: text, className });
const waiting = ({ status }) => status === "queued" || status === "proving";
const name = (id) => $(id).value.trim().replace(/^@/, "").toLowerCase();
const invited = () => /^[a-z0-9_]{2,16}$/.exec(new URLSearchParams(location.search).get("to")?.toLowerCase() ?? "")?.[0];

const calm = matchMedia("(prefers-reduced-motion: reduce)");
const move = (element, frames, easing, duration = 320) =>
  calm.matches ? null : element.animate(frames, { duration, easing, fill: "backwards" }).finished;

/* ── The panel ── */

const chainSide = () => $("desk").elements.side.value === "chain";

/** The chain gets the same rows, with every value on them scrambled away. */
function drawSide() {
  const hidden = chainSide();
  const { classList } = $("desk");
  $("sheet").inert = $("send").inert = hidden;
  $("proof").ariaHidden = String(!hidden);
  if (hidden) say($("desk-hint"), CHAIN_HINT);
  else say($("desk-hint"), hint);

  const values = [...$("sheet").querySelectorAll(".value")].map((value) => {
    const input = value.querySelector("input");
    const mask = value.querySelector(".mask");
    const text = input.value && value.classList.contains("at") ? `@${name(input.id)}` : input.value;
    if (hidden && !classList.contains("masked")) mask.textContent = text;
    return scramble(mask, hidden ? "•".repeat(input.id === "amount" ? 3 : 8) : text);
  });
  classList.toggle("private", hidden);
  if (hidden) classList.add("masked");
  else Promise.all(values).then((done) => done.every(Boolean) && classList.remove("masked"));
}

function tell(text, bad = false) {
  hint = bad ? "" : text;
  if (!chainSide() || bad) say($("desk-hint"), text, bad);
}

/** The button says exactly what it will do. */
function drawSend() {
  const amount = Number($("amount").value);
  if (sent) dress($("send"), "check", "Sent");
  else if (!me) dress($("send"), "claim", "Claim 100 credits");
  else dress($("send"), "send", name("to") && amount > 0 ? `Send ${count(amount)} to @${name("to")}` : "Send");
}

function pick(label, id, value) {
  const button = make("button", label);
  button.type = "button";
  button.addEventListener("click", () => {
    $(id).value = value;
    drawSend();
  });
  return button;
}

function drawPicks() {
  const people = [...new Set(me?.receipts.map((receipt) => receipt.with))].slice(0, PEOPLE_SHOWN);
  const amounts = AMOUNTS.filter((amount) => !me || amount < me.sendable);
  $("people").replaceChildren(...people.map((person) => pick(`@${person}`, "to", person)));
  $("amounts").replaceChildren(
    ...amounts.map((amount) => pick(count(amount), "amount", amount)),
    ...(me?.sendable ? [pick("Max", "amount", me.sendable)] : []),
  );
}

/** The amount flies off, and the panel is ready for the next one. */
async function clear() {
  sent = true;
  drawSend();
  setTimeout(() => {
    sent = false;
    drawSend();
  }, SENT_SHOWN);
  await move($("sum"), [{}, { transform: "translateY(-3rem) scale(0.9)", opacity: 0 }], "cubic-bezier(0.5, 0, 0.9, 0.4)");
  $("to").value = $("amount").value = $("message").value = "";
  await move($("sum"), [{ transform: "translateY(1.5rem)", opacity: 0 }, {}], "cubic-bezier(0.1, 0.7, 0.2, 1)");
}

/* ── The wallet ── */

let unwatch = () => {};
function watchWallet() {
  unwatch();
  const { token } = storage;
  if (token) unwatch = server.onUpdate(game.me, { token }, drawWallet);
  else drawWallet(null);
}

function drawWallet(next) {
  const joined = !me && next;
  me = next;
  if (!me && storage.token) {
    storage.token = null;
    tell("The demo was restarted, so your old wallet is gone. Pick a name for a new one.");
  }
  $("history").hidden = !me;
  $("handle").readOnly = Boolean(me);
  $("to").required = $("amount").required = Boolean(me);
  drawOpening();
  drawPicks();
  drawSend();
  if (!me) {
    $("funds").textContent = "";
    listed = null;
    return;
  }
  if (joined) tell(READY);
  $("handle").value = me.handle;
  $("funds").textContent = `${count(me.spendable)} to spend`;
  $("funds").title = me.settling ? `${plural(me.settling, "more credit")} on the way back` : "";
  $("amount").max = Math.max(1, me.sendable);
  drawReceipts();
}

/** Someone who followed a friend's link came to pay that friend. */
function drawOpening() {
  const friend = invited();
  $("transfer-title").textContent = friend ? `Send @${friend} a private transfer` : "Make a private transfer";
  $("transfer-intro").textContent = me
    ? "Send some credits, then switch sides to see how little everyone else learns."
    : "Pick a name and you get 100 test credits to spend.";
}

/* ── Payments ── */

/** What a payment is waiting for, and how far along it is from 0 to 1. */
function progress({ status }) {
  if (status === "queued") {
    return current?.phase === "filling" ? ["Block closes in a few seconds", 0.12] : ["Waiting for the next block", 0.06];
  }
  if (current?.phase !== "proving" || !current.proved) return ["Proving. Takes a few minutes", 0.2];
  const { proved, payments } = current;
  return proved < payments
    ? [`${count(proved)} of ${plural(payments, "payment")} proved`, 0.2 + (0.6 * proved) / payments]
    : ["Merging the block’s proofs", 0.9];
}

/** How a payment stands: its icon, what to say, and how far along it is if it is waiting. */
function standing(receipt) {
  const incoming = receipt.direction !== "sent";
  if (waiting(receipt)) return ["clock", ...progress(receipt)];
  if (receipt.status === "failed") return ["undo", incoming ? "Didn’t go through" : "Didn’t go through. Credits returned"];
  return [incoming ? "arrow-in" : "arrow-out", `Settled in block ${receipt.block}`];
}

function drawReceipts() {
  $("no-receipts").hidden = me.receipts.length > 0;
  $("receipts").hidden = !me.receipts.length;
  $("receipts").replaceChildren(...me.receipts.map((receipt) => {
    const incoming = receipt.direction !== "sent";
    const [sign, text, done] = standing(receipt);
    const [item, who, status] = [make("li"), make("div"), make("span", text, "status")];
    who.append(make("b", `${incoming ? "From" : "To"} @${receipt.with}`), make("p", receipt.message));
    if (receipt.txid) status.title = `Transaction ${receipt.txid}`;
    item.append(icon(sign), who, status, make("strong", `${incoming ? "+" : "−"}${count(receipt.amount)}`));
    if (done !== undefined) {
      const [bar, fill] = [make("div", "", "bar"), make("i")];
      fill.style.width = `${done * 100}%`;
      bar.append(fill);
      item.append(bar);
    }
    if (listed && !listed.has(receipt.id)) move(item, [{ transform: "translateY(-1rem)", opacity: 0 }, {}], "cubic-bezier(0.1, 0.7, 0.2, 1)", 450);
    return item;
  }));
  listed = new Set(me.receipts.map((receipt) => receipt.id));
}

/* ── Forms ── */

async function join() {
  const token = [...crypto.getRandomValues(new Uint8Array(32))]
    .map((byte) => byte.toString(16).padStart(2, "0")).join("");
  await call(game.join, { handle: name("handle"), token });
  storage.token = token;
  await new Promise((shown) => {
    watchWallet();
    const stop = server.onUpdate(game.me, { token }, () => (stop(), shown()));
  });
  $($("to").value ? "amount" : "to").focus();
}

async function send() {
  await call(game.send, {
    token: storage.token, to: name("to"), amount: Number($("amount").value), message: $("message").value,
  });
  tell("Sent. You can follow it below.");
  await clear();
}

$("desk").addEventListener("submit", async (event) => {
  event.preventDefault();
  $("send").disabled = true;
  try {
    await (me ? send() : join());
  } catch (error) {
    tell(error.message, true);
  } finally {
    $("send").disabled = false;
  }
});
$("desk").addEventListener("input", drawSend);
for (const side of $("desk").elements.side) side.addEventListener("change", drawSide);

copies($("invite"), () => `${location.origin}/transfer?to=${me.handle}`);

$("to").value = invited() ?? "";
drawOpening();
drawPicks();
watchWallet();

const wall = drawSquares($("wall-squares"), { columns: 40, rows: 25 });
wall({ count: 1000, lit: 0 });
server.onUpdate(game.view, {}, (view) => {
  current = view.current;
  if (me?.receipts.some(waiting)) drawReceipts();
  $("settled").textContent = `${count(view.settled)} of ${count(view.goal)} transfers settled. Everyone’s count.`;
  wall({ count: view.goal, lit: view.settled });
});
