// One small file with the icons the site uses, out of the whole Rune Icons library.
import { getIconById } from "runeicons";

/** What the site calls each icon, and its name in the library. */
const ICONS = {
  "arrow-in": "arrows-arrow-down-left",
  "arrow-out": "arrows-arrow-up-right",
  "arrow-right": "arrows-arrow-right",
  check: "indicators-check",
  "chevron-down": "arrows-chevron-down",
  claim: "identity-user-plus",
  clock: "schedule-clock",
  copy: "code-copy",
  eye: "senses-eye",
  "eye-off": "senses-eye-off",
  live: "other-zap",
  play: "playback-play",
  proof: "identity-shield-check",
  send: "messaging-send",
  stop: "indicators-circle-stop",
  undo: "arrows-rotate-ccw",
};

/** Pages draw one with `<svg class="icon"><use href="/icons.svg#copy"/></svg>`. */
export function sprite(): string {
  const symbols = Object.entries(ICONS).map(([name, id]) => {
    const icon = getIconById(id)?.variants.normal;
    if (!icon) throw new Error(`Rune Icons has no icon called ${id}`);
    const { viewBox, markup } = icon;
    return `<symbol id="${name}" viewBox="${viewBox}">${markup}</symbol>`;
  });
  return `<!-- Rune Icons, Apache-2.0: https://github.com/Runeicons/runeicons -->
<svg xmlns="http://www.w3.org/2000/svg">
${symbols.join("\n")}
</svg>
`;
}
