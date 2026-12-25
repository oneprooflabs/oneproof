// A drifting field of proofs in color, behind a heading.
import { colorAt } from "./colors.js";

const WIDTH = 38;
const HEIGHT = 22;
const GAP = 5;
const calm = matchMedia("(prefers-reduced-motion: reduce)");

function drawMosaic(canvas: HTMLCanvasElement) {
  const pen = canvas.getContext("2d")!;
  const hand = { x: -1e4, y: -1e4 };
  let frame = 0;

  function draw(now: number) {
    const ratio = Math.min(devicePixelRatio, 2);
    const [width, height] = [canvas.clientWidth, canvas.clientHeight];
    if (!width) return;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      [canvas.width, canvas.height] = [Math.round(width * ratio), Math.round(height * ratio)];
    }
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    pen.clearRect(0, 0, width, height);
    const [columns, rows] = [Math.ceil(width / (WIDTH + GAP)), Math.ceil(height / (HEIGHT + GAP))];
    for (let index = 0; index < columns * rows; index++) {
      const [column, row] = [index % columns, Math.floor(index / columns)];
      const [x, y] = [column * (WIDTH + GAP), row * (HEIGHT + GAP)];
      const wave = Math.sin(column * 0.42 - row * 0.55 - now / 1100) * 0.5 + 0.5;
      const near = Math.exp(-((x + WIDTH / 2 - hand.x) ** 2 + (y + HEIGHT / 2 - hand.y) ** 2) / 9000);
      const light = Math.min(1, 0.12 + wave * wave * 0.8 + near);
      const grow = 0.8 + light * 0.2;
      pen.globalAlpha = light;
      pen.fillStyle = colorAt(column / columns, row / rows, index);
      pen.beginPath();
      pen.roundRect(x + (WIDTH * (1 - grow)) / 2, y + (HEIGHT * (1 - grow)) / 2, WIDTH * grow, HEIGHT * grow, 5);
      pen.fill();
    }
  }

  function step(now: number) {
    draw(now);
    if (!calm.matches) frame = requestAnimationFrame(step);
  }

  new ResizeObserver(() => draw(performance.now())).observe(canvas);
  new IntersectionObserver(([entry]) => {
    cancelAnimationFrame(frame);
    if (entry.isIntersecting) frame = requestAnimationFrame(step);
  }).observe(canvas);
  canvas.parentElement!.addEventListener("pointermove", (event) => {
    const box = canvas.getBoundingClientRect();
    [hand.x, hand.y] = [event.clientX - box.left, event.clientY - box.top];
  }, { passive: true });
  canvas.parentElement!.addEventListener("pointerleave", () => (hand.x = -1e4));
}

document.querySelectorAll<HTMLCanvasElement>("canvas.mosaic").forEach(drawMosaic);
