// Making SVG shapes.

const SVG = "http://www.w3.org/2000/svg";

export type Attributes = Record<string, string | number>;

export function shape<Tag extends keyof SVGElementTagNameMap>(
  parent: Element | null, tag: Tag, attributes: Attributes = {}, text = "",
): SVGElementTagNameMap[Tag] {
  const element = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, String(value));
  if (text) element.textContent = text;
  parent?.append(element);
  return element;
}
