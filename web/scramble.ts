// Text that turns into other text through a blur of random digits.

const LASTS = 480;
const STEP = 35;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const latest = new WeakMap<Element, number>();

/** Resolves to true once `element` reads `to`, or to false if a later call took over. */
export function scramble(element: Element, to: string): Promise<boolean> {
  const from = element.textContent ?? "";
  const start = performance.now();
  latest.set(element, start);
  if (calm.matches) {
    element.textContent = to;
    return Promise.resolve(true);
  }
  return new Promise<boolean>((finished) => {
    let drawn = -STEP;
    const tick = (now: number) => {
      if (latest.get(element) !== start) return finished(false);
      const passed = Math.max(0, now - start);
      const done = Math.min(1, passed / LASTS);
      if (done === 1) {
        element.textContent = to;
        return finished(true);
      }
      if (passed - drawn >= STEP) {
        drawn = passed;
        const length = Math.round(from.length + (to.length - from.length) * done);
        const settled = Math.floor(length * done);
        element.textContent = to.slice(0, settled)
          + Array.from({ length: Math.max(0, length - settled) }, () => Math.floor(Math.random() * 10)).join("");
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
}
