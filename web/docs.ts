// The docs page: where you are in it, commands to copy, and its two pictures.
import { copies } from "./copy.js";
import { $ } from "./dom.js";
import { type Recorded, onEveryCore } from "./format.js";
import { drawTree } from "./merge-tree.js";
import "./mosaic.js";
import { drawSpeed } from "./speed-chart.js";

/* ── Contents ── */

// On a phone the list starts closed, and closes again once it has been used.
const narrow = matchMedia("(width < 56rem)");
const contents = $<HTMLDetailsElement>("contents");
const fold = () => (contents.open = !narrow.matches);
narrow.addEventListener("change", fold);
fold();

const links = [...contents.querySelectorAll("a")];
const sections = links.map((link) => $(link.hash.slice(1)));
function mark() {
  const atEnd = innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
  const passed = sections.filter((section) => section.getBoundingClientRect().top < innerHeight * 0.3);
  const here = atEnd ? sections.at(-1)! : passed.at(-1) ?? sections[0];
  for (const link of links) {
    if (link.hash === `#${here.id}`) link.setAttribute("aria-current", "location");
    else link.removeAttribute("aria-current");
  }
}
addEventListener("scroll", mark, { passive: true });
contents.addEventListener("click", (event) => {
  if (narrow.matches && (event.target as Element).closest("a")) contents.open = false;
});
mark();

/* ── Commands ── */

for (const command of document.querySelectorAll(".command")) {
  const button = document.createElement("button");
  button.type = "button";
  button.setAttribute("aria-label", `Copy ${command.textContent}`);
  copies(button, () => command.querySelector("code")!.textContent);
  command.append(button);
}

/* ── Pictures ── */

drawTree();
const load = <T>(file: string): Promise<T> => fetch(file).then((response) => response.json());
const [sizes, record] = await Promise.all([load<Recorded[]>("/sizes.json"), load<Recorded>("/record.json")]);
drawSpeed([...sizes, record].map(onEveryCore).sort((a, b) => a.payments - b.payments));
