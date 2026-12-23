// Icons from the sprite, for whatever is drawn by a script.
import { shape } from "/svg.js";

export function icon(name) {
  const svg = shape(null, "svg", { class: "icon", "aria-hidden": "true" });
  shape(svg, "use", { href: `/icons.svg#${name}` });
  return svg;
}

/** Changes the icon and the words on a button that already has both. */
export function dress(button, name, text) {
  const use = button.querySelector("use");
  const href = `/icons.svg#${name}`;
  if (use.getAttribute("href") !== href) use.setAttribute("href", href);
  const words = button.querySelector("span");
  if (words.textContent !== text) words.textContent = text;
}
