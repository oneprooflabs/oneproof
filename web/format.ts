// How numbers read on every page.

/** Both ways of checking one block, as the engine reports them. */
export interface Block {
  payments: number;
  aggregate_ms: number;
  separate_ms: number;
}

export const count = (n: number) => n.toLocaleString("en-US");
export const plural = (n: number, word: string) => `${count(n)} ${word}${n === 1 ? "" : "s"}`;
export const seconds = (ms: number) => (ms / 1000).toFixed(ms < 100_000 ? 2 : 1);
export const times = (block: Block) => block.separate_ms / block.aggregate_ms;
export const factor = (x: number) => `${x < 10 ? x.toFixed(1) : count(Math.round(x))}×`;
export const size = (bytes: number) => (bytes < 1e6 ? `${(bytes / 1e3).toFixed(1)} KB` : `${(bytes / 1e6).toFixed(2)} MB`);
export const duration = (ms: number) => {
  const s = Math.max(5, Math.round(ms / 5000) * 5);
  return s < 60 ? `${s} seconds` : plural(Math.round(s / 60), "minute");
};
