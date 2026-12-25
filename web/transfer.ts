// The transfer page: one payment to fill in, the wallet behind it and every payment sent.
import { COLORS, colorOf } from "./colors.js";
import { copies } from "./copy.js";
import { $, say } from "./dom.js";
import { count, plural } from "./format.js";
import { dress, icon } from "./icons.js";
import { scramble } from "./scramble.js";
import { type View, type Wallet, call, game, server } from "./server.js";
import { drawSquares } from "./squares.js";

type Receipt = Wallet["receipts"][number];

const storage = {
  fallback: null as string | null,
  get token(): string | null {
    try { return localStorage.getItem("token"); } catch { return this.fallback; }
  },
  set token(value: string | null) {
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

const desk = $<HTMLFormElement>("desk");
const button = $<HTMLButtonElement>("send");
const field = (id: string) => $<HTMLInputElement>(id);

let me: Wallet | null = null;
let current: View["current"] = null; // The block being built, for payments waiting on it.
let hint = $("desk-hint").textContent;
let sent = false; // For the moment after a payment goes, while the button says so.
let listed: Set<string> | null = null; // The payments already in the list, so a new one can slide in.

const make = <Tag extends keyof HTMLElementTagNameMap>(tag: Tag, text = "", className = ""): HTMLElementTagNameMap[Tag] =>
  Object.assign(document.createElement(tag), { textContent: text, className });
const waiting = ({ status }: Receipt) => status === "queued" || status === "proving";
const name = (id: string) => field(id).value.trim().replace(/^@/, "").toLowerCase();
const invited = () => /^[a-z0-9_]{2,16}$/.exec(new URLSearchParams(location.search).get("to")?.toLowerCase() ?? "")?.[0];

const calm = matchMedia("(prefers-reduced-motion: reduce)");
const move = (element: Element, frames: Keyframe[], easing: string, duration = 320) =>
  calm.matches ? null : element.animate(frames, { duration, easing, fill: "backwards" }).finished;

/* ── The panel ── */

const sides = desk.elements.namedItem("side") as RadioNodeList;
const chainSide = () => sides.value === "chain";

/** The chain gets the same rows, with every value on them scrambled away. */
function drawSide() {
  const hidden = chainSide();
  const { classList } = desk;
  $("sheet").inert = button.inert = hidden;
  $("proof").ariaHidden = String(!hidden);
  if (hidden) say($("desk-hint"), CHAIN_HINT);
  else say($("desk-hint"), hint);

  const values = [...$("sheet").querySelectorAll(".value")].map((value) => {
    const input = value.querySelector("input")!;
    const mask = value.querySelector(".mask")!;
    const text = input.value && value.classList.contains("at") ? `@${name(input.id)}` : input.value;
    if (hidden && !classList.contains("masked")) mask.textContent = text;
    return scramble(mask, hidden ? "•".repeat(input.id === "amount" ? 3 : 8) : text);
  });
  classList.toggle("private", hidden);
  if (hidden) classList.add("masked");
  else Promise.all(values).then((done) => done.every(Boolean) && classList.remove("masked"));
}

function tell(text: string, bad = false) {
  hint = bad ? "" : text;
  if (!chainSide() || bad) say($("desk-hint"), text, bad);
}

/** The button says exactly what it will do, and the payment takes the color of whoever gets it. */
function drawSend() {
  $("sum").style.setProperty("--person", name("to") ? colorOf(name("to")) : "");
  $("sum").classList.toggle("blue", Boolean(name("to")) && colorOf(name("to")) === COLORS[0]);
  const amount = Number(field("amount").value);
  if (sent) dress(button, "check", "Sent");
  else if (!me) dress(button, "claim", "Claim 100 credits");
  else dress(button, "send", name("to") && amount > 0 ? `Send ${count(amount)} to @${name("to")}` : "Send");
}

function pick(label: string, id: string, value: string | number) {
  const choice = make("button", label);
  choice.type = "button";
  choice.addEventListener("click", () => {
    field(id).value = String(value);
    drawSend();
  });
  return choice;
}

function drawPicks() {
  const people = [...new Set(me?.receipts.map((receipt) => receipt.with))].slice(0, PEOPLE_SHOWN);
  const amounts = AMOUNTS.filter((amount) => !me || amount < me.sendable);
  $("people").replaceChildren(...people.map((person) => {
    const choice = pick(`@${person}`, "to", person);
    choice.style.setProperty("--person", colorOf(person));
    return choice;
  }));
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
  field("to").value = field("amount").value = field("message").value = "";
  await move($("sum"), [{ transform: "translateY(1.5rem)", opacity: 0 }, {}], "cubic-bezier(0.1, 0.7, 0.2, 1)");
}

/* ── The wallet ── */

let unwatch: () => void = () => {};
function watchWallet() {
  unwatch();
  const { token } = storage;
  if (token) unwatch = server.onUpdate(game.me, { token }, drawWallet);
  else drawWallet(null);
}

function drawWallet(next: Wallet | null) {
  const joined = !me && next;
  me = next;
  if (!me && storage.token) {
    storage.token = null;
    tell("The demo was restarted, so your old wallet is gone. Pick a name for a new one.");
  }
  $("history").hidden = !me;
  field("handle").readOnly = Boolean(me);
  field("to").required = field("amount").required = Boolean(me);
  drawOpening();
  drawPicks();
  drawSend();
  if (!me) {
    $("funds").textContent = "";
    listed = null;
    return;
  }
  if (joined) tell(READY);
  field("handle").value = me.handle;
  $("funds").textContent = `${count(me.spendable)} to spend`;
  $("funds").title = me.settling ? `${plural(me.settling, "more credit")} on the way back` : "";
  field("amount").max = String(Math.max(1, me.sendable));
  drawReceipts(me);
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
function progress({ status }: Receipt): [text: string, done: number] {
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
function standing(receipt: Receipt): [icon: string, text: string, done?: number] {
  const incoming = receipt.direction !== "sent";
  if (waiting(receipt)) return ["clock", ...progress(receipt)];
  if (receipt.status === "failed") return ["undo", incoming ? "Didn’t go through" : "Didn’t go through. Credits returned"];
  return [incoming ? "arrow-in" : "arrow-out", `Settled in block ${receipt.block}`];
}

function drawReceipts({ receipts }: Wallet) {
  $("no-receipts").hidden = receipts.length > 0;
  $("receipts").hidden = !receipts.length;
  $("receipts").replaceChildren(...receipts.map((receipt) => {
    const incoming = receipt.direction !== "sent";
    const [sign, text, done] = standing(receipt);
    const [item, who, status] = [make("li"), make("div"), make("span", text, "status")] as const;
    who.append(make("b", `${incoming ? "From" : "To"} @${receipt.with}`), make("p", receipt.message));
    if (receipt.txid) status.title = `Transaction ${receipt.txid}`;
    item.style.setProperty("--person", colorOf(receipt.with));
    item.classList.toggle("blue", colorOf(receipt.with) === COLORS[0]);
    item.append(icon(sign), who, status, make("strong", `${incoming ? "+" : "−"}${count(receipt.amount)}`));
    if (done !== undefined) {
      const [bar, fill] = [make("div", "", "bar"), make("i")] as const;
      fill.style.width = `${done * 100}%`;
      bar.append(fill);
      item.append(bar);
    }
    if (listed && !listed.has(receipt.id)) move(item, [{ transform: "translateY(-1rem)", opacity: 0 }, {}], "cubic-bezier(0.1, 0.7, 0.2, 1)", 450);
    return item;
  }));
  listed = new Set(receipts.map((receipt) => receipt.id));
}

/* ── Forms ── */

async function join() {
  const token = [...crypto.getRandomValues(new Uint8Array(32))]
    .map((byte) => byte.toString(16).padStart(2, "0")).join("");
  await call(game.join, { handle: name("handle"), token });
  storage.token = token;
  await new Promise<void>((shown) => {
    watchWallet();
    const stop = server.onUpdate(game.me, { token }, () => {
      stop();
      shown();
    });
  });
  $(field("to").value ? "amount" : "to").focus();
}

async function send(token: string) {
  await call(game.send, {
    token, to: name("to"), amount: Number(field("amount").value), message: field("message").value,
  });
  tell("Sent. You can follow it below.");
  await clear();
}

desk.addEventListener("submit", async (event) => {
  event.preventDefault();
  button.disabled = true;
  try {
    await (me ? send(storage.token!) : join());
  } catch (error) {
    tell((error as Error).message, true);
  } finally {
    button.disabled = false;
  }
});
desk.addEventListener("input", drawSend);
for (const side of sides) side.addEventListener("change", drawSide);

copies($("invite"), () => `${location.origin}/transfer?to=${me!.handle}`);

field("to").value = invited() ?? "";
drawOpening();
drawPicks();
watchWallet();

const wall = drawSquares($<HTMLCanvasElement>("wall-squares"), { columns: 40, rows: 25 });
wall({ count: 1000, lit: 0 });
server.onUpdate(game.view, {}, (view) => {
  current = view.current;
  if (me?.receipts.some(waiting)) drawReceipts(me);
  $("settled").textContent = `${count(view.settled)} of ${count(view.goal)} transfers settled. Everyone’s count.`;
  wall({ count: view.goal, lit: view.settled });
});
