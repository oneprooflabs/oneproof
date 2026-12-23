// A button that copies some text, and turns its icon into a tick when it has.
import { icon } from "./icons.js";

const SHOWN = 1500;

/** Puts the icon first in `button`. `text` is called on each press. */
export function copies(button: HTMLElement, text: () => string) {
  const pair = document.createElement("span");
  pair.className = "copy-icon";
  pair.append(icon("copy"), icon("check"));
  button.prepend(pair);
  let timer: ReturnType<typeof setTimeout> | undefined;
  button.addEventListener("click", async () => {
    await navigator.clipboard.writeText(text());
    button.classList.add("copied");
    clearTimeout(timer);
    timer = setTimeout(() => button.classList.remove("copied"), SHOWN);
  });
}
