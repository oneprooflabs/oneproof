// Finding elements and telling the visitor what happened.

export const $ = (id) => document.getElementById(id);

export function say(element, text, bad = false) {
  element.textContent = text;
  element.classList.toggle("bad", bad);
}
