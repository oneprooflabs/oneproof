// The docs page: where you are in it, commands to copy, and a picture of the merges.
import { copies } from "/copy.js";
import { $ } from "/dom.js";
import { drawTree } from "/merge-tree.js";

/* ── Contents ── */

// On a phone the list starts closed, and closes again once it has been used.
const narrow = matchMedia("(width < 56rem)");
const fold = () => ($("contents").open = !narrow.matches);
narrow.addEventListener("change", fold);
fold();

const links = [...$("contents").querySelectorAll("a")];
const sections = links.map((link) => $(link.hash.slice(1)));
function mark() {
  const atEnd = innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
  const passed = sections.filter((section) => section.getBoundingClientRect().top < innerHeight * 0.3);
  const here = atEnd ? sections.at(-1) : passed.at(-1) ?? sections[0];
  for (const link of links) {
    if (link.hash === `#${here.id}`) link.setAttribute("aria-current", "location");
    else link.removeAttribute("aria-current");
  }
}
addEventListener("scroll", mark, { passive: true });
$("contents").addEventListener("click", (event) => {
  if (narrow.matches && event.target.closest("a")) $("contents").open = false;
});
mark();

/* ── Commands ── */

for (const command of document.querySelectorAll(".command")) {
  const button = document.createElement("button");
  button.type = "button";
  button.setAttribute("aria-label", `Copy ${command.textContent}`);
  copies(button, () => command.querySelector("code").textContent);
  command.append(button);
}

drawTree();
