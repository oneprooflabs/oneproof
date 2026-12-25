// A field of squares, one for each proof or payment, that light up as they are done.
import { colorAt } from "./colors.js";

const OFF = 0.22;
const READY = 0.5;

interface Field {
  columns: number;
  rows: number;
  /** How bright a square gets once it is done. */
  shade?: number;
  /** One color for all of them. Without it every square has its own. */
  color?: string;
}

interface State {
  count: number;
  lit: number;
  ready?: number;
}

/**
 * Draws on `canvas` and returns a function that changes it. `count` squares are
 * laid out `columns` wide, or in one row when there are only a few. The first
 * `lit` are done, and may end in a fraction. The first `ready` are half way there.
 */
export function drawSquares(canvas: HTMLCanvasElement, { columns, rows, shade = 1, color }: Field) {
  const pen = canvas.getContext("2d")!;
  let state: Required<State> = { count: 0, lit: 0, ready: 0 };
  canvas.style.aspectRatio = `${columns} / ${rows}`;

  function draw() {
    const { count, lit, ready } = state;
    const ratio = Math.min(devicePixelRatio, 2);
    const [width, height] = [canvas.clientWidth * ratio, canvas.clientHeight * ratio];
    if (!width) return;
    if (canvas.width !== Math.round(width)) [canvas.width, canvas.height] = [Math.round(width), Math.round(height)];
    pen.clearRect(0, 0, canvas.width, canvas.height);
    const across = count > 10 ? columns : Math.max(1, count);
    const pitch = Math.min(width / across, height);
    // Whole pixels, so every square and every gap comes out the same.
    const side = Math.round(pitch * (count > 10 ? 0.7 : 0.94));
    for (let index = 0; index < count; index++) {
      const done = Math.max(0, Math.min(1, lit - index));
      const rest = index < ready ? READY : OFF;
      pen.fillStyle = color ?? colorAt((index % across) / across, Math.floor(index / across) / rows, index);
      pen.globalAlpha = rest + (shade - rest) * done;
      pen.beginPath();
      pen.roundRect(Math.round((index % across) * pitch), Math.round(Math.floor(index / across) * pitch), side, side, Math.min(side * 0.14, 5 * ratio));
      pen.fill();
    }
  }

  new ResizeObserver(draw).observe(canvas);
  return (next: State) => {
    state = { ready: 0, ...next };
    draw();
  };
}
