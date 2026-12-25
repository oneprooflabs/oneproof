// The six colors a payment can have, and which one falls where in a field of them.

/** Neighbors here sit next to each other in a field, and the last one meets the first. */
export const COLORS = ["#3b5bff", "#7cc4ff", "#fff0d9", "#ffb627", "#ff5b3a", "#ff9ccb"] as const;

const noise = (seed: number) => {
  const value = Math.sin(seed * 127.1) * 43758.5453;
  return value - Math.floor(value);
};

/** The color at `across` and `down`, both from 0 to 1. They drift in bands with loose edges. */
export function colorAt(across: number, down: number, seed: number): string {
  const drift = across * 2 + Math.sin(down * 3.1 + across * Math.PI * 2) * 0.22 + (noise(seed) - 0.5) * 0.34;
  return COLORS[Math.floor((drift - Math.floor(drift)) * COLORS.length)];
}

/** Everyone keeps one color, picked from their name. */
export function colorOf(name: string): string {
  let sum = 7;
  for (const letter of name) sum = (sum * 31 + letter.charCodeAt(0)) >>> 0;
  return COLORS[sum % COLORS.length];
}

/** The same colors for a shader, as red, green and blue from 0 to 1. */
export const channels = COLORS.flatMap((color) => [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16) / 255));
