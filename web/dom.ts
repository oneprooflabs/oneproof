// Finding elements and telling the visitor what happened.

/** The element with this id. The pages are ours, so it is there and the type is known. */
export const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

export function say(element: HTMLElement, text: string, bad = false) {
  element.textContent = text;
  element.classList.toggle("bad", bad);
}
