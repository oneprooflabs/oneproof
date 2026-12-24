// The hero: a curved wall of 1,000 proofs that folds into one, and back.

const COLUMNS = 50;
const ROWS = 20;
const TOTAL = COLUMNS * ROWS;
const MERGE_MS = 2600;
const WALL_MS = 3200;
const ONE_MS = 4200;

const VERTEX = `#version 300 es
in vec2 corner;
uniform float time, merged, aspect, zoom, ghost;
uniform vec2 pointer;
out vec2 at;
out float shade, fade, fine;

float hash(float n) { return fract(sin(n * 127.1) * 43758.5453); }

void main() {
  float id = float(gl_InstanceID);
  float column = mod(id, ${COLUMNS}.0);
  float row = floor(id / ${COLUMNS}.0);

  // The wall is the inside of a cylinder that turns slowly around the viewer.
  float around = fract(column / ${COLUMNS}.0 + time * 0.004) - 0.5;
  float angle = around * 2.75;
  float height = (row - ${(ROWS - 1) / 2}) * 0.262;
  const float R = 8.0;
  vec3 home = vec3(sin(angle) * R, height, -cos(angle) * R);
  vec2 size = vec2(0.385, 0.215);

  // The middle leaves first; the last ones come from the far ends.
  float start = min(abs(around) * 1.1 + hash(id) * 0.18, 0.6);
  float gone = ghost > 0.5 ? 0.0 : smoothstep(0.0, 1.0, (merged - start) / 0.4);

  float turn = angle * (1.0 - gone);
  vec3 across = vec3(cos(turn), 0.0, sin(turn));
  vec3 place = mix(home, vec3(0.0, 0.0, -5.0), gone);
  place.y += sin(gone * 3.14159) * (hash(id + 7.0) - 0.5) * 2.4;
  place += across * corner.x * size.x * 0.5 + vec3(0.0, corner.y * size.y * 0.5, 0.0);

  place.x -= pointer.x * 0.16;
  place.y += pointer.y * 0.1;
  float depth = 1.0 - place.z;
  gl_Position = vec4(place.x * zoom / aspect, place.y * zoom, (depth / 12.0 * 2.0 - 1.0) * depth, depth);

  // One soft light sweeps along the wall.
  float sweep = exp(-pow((angle - sin(time * 0.35) * 1.3) * 1.5, 2.0));
  shade = 0.115 + hash(id + 3.0) * 0.085 + sweep * (0.16 + hash(id + 5.0) * 0.22) + gone * 0.5;
  if (ghost > 0.5) shade = 0.08;
  fade = 1.0 - smoothstep(0.93, 1.0, gone);
  at = corner;
  fine = id;
}`;

const FRAGMENT = `#version 300 es
precision highp float;
in vec2 at;
in float shade, fade, fine;
uniform float ghost;
out vec4 color;

float hash(vec2 p) { return fract(sin(dot(p, vec2(41.7, 289.3))) * 43758.5453); }

void main() {
  const vec2 half_size = vec2(1.79, 1.0);
  vec2 p = at * half_size;
  vec2 q = abs(p) - half_size + 0.26;
  float edge = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - 0.26;
  float soft = fwidth(edge);
  float cover = 1.0 - smoothstep(-soft, 0.0, edge);

  // Each face carries its own few lines of proof. They blur out when small.
  vec2 cell = vec2((p.x + 1.4) / 0.2, (p.y + 0.6) / 0.3);
  vec2 inside = step(vec2(0.0), cell) * step(cell, vec2(14.0, 4.0));
  vec2 dot_at = abs(fract(cell) - 0.5);
  float ink = step(0.42, hash(floor(cell) + fine)) * step(dot_at.x, 0.34) * step(dot_at.y, 0.24);
  ink *= inside.x * inside.y * (1.0 - smoothstep(0.04, 0.12, soft)) * (1.0 - ghost);

  float rim = smoothstep(-0.09 - soft, -0.02, edge);
  float light = shade * (1.0 + at.y * 0.16) + rim * shade * 0.55 + ink * (0.05 + shade * 0.6);
  color = vec4(vec3(light * 0.985, light * 0.99, light * 1.03), 1.0) * cover * fade;
}`;

/**
 * Draw the wall on a canvas. `onChange(merged, left)` hears how far the merge is,
 * from 0 to 1, and how many separate proofs are left. Returns a function that
 * starts the next merge or split now, or null where WebGL is missing.
 */
export function foldProofs(canvas: HTMLCanvasElement, onChange: (merged: number, left: number) => void): (() => void) | null {
  const context = canvas.getContext("webgl2", { alpha: true, antialias: true, premultipliedAlpha: true });
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  if (!context) {
    onChange(1, 1);
    return null;
  }
  const gl = context;

  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    onChange(1, 1);
    return null;
  }
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
  const corner = gl.getAttribLocation(program, "corner");
  gl.enableVertexAttribArray(corner);
  gl.vertexAttribPointer(corner, 2, gl.FLOAT, false, 0, 0);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  const uniform = Object.fromEntries(
    ["time", "merged", "aspect", "zoom", "ghost", "pointer"].map((name) => [name, gl.getUniformLocation(program, name)]),
  );

  let target = 0;
  let merged = 0;
  let changed = performance.now();
  let last = changed;
  let clock = 0;
  let frame = 0;
  let visible = true;
  const pointer = { x: 0, y: 0, toX: 0, toY: 0 };

  function resize() {
    const scale = Math.min(devicePixelRatio, 2);
    canvas.width = Math.round(canvas.clientWidth * scale);
    canvas.height = Math.round(canvas.clientHeight * scale);
    gl.viewport(0, 0, canvas.width, canvas.height);
  }

  function draw() {
    if (!canvas.height) return;
    const aspect = canvas.width / canvas.height;
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform1f(uniform.time, clock / 1000);
    gl.uniform1f(uniform.merged, merged);
    gl.uniform1f(uniform.aspect, aspect);
    gl.uniform1f(uniform.zoom, 1.9);
    gl.uniform2f(uniform.pointer, pointer.x, pointer.y);
    for (const ghost of [1, 0]) {
      gl.uniform1f(uniform.ghost, ghost);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, TOTAL);
    }
    // Merging n proofs into one leaves n − 1 fewer.
    onChange(merged, Math.max(1, Math.round(TOTAL - (TOTAL - 1) * Math.min(1, Math.max(0, (merged - 0.15) / 0.8)))));
  }

  function step(now: number) {
    const passed = Math.min(50, now - last);
    last = now;
    clock += passed;
    if (now - changed > MERGE_MS + (target ? ONE_MS : WALL_MS)) flip(now);
    const pace = passed / MERGE_MS;
    merged = target ? Math.min(1, merged + pace) : Math.max(0, merged - pace * 1.25);
    pointer.x += (pointer.toX - pointer.x) * 0.05;
    pointer.y += (pointer.toY - pointer.y) * 0.05;
    draw();
    frame = requestAnimationFrame(step);
  }

  function flip(now = performance.now()) {
    target = target ? 0 : 1;
    changed = now;
  }

  function start() {
    cancelAnimationFrame(frame);
    if (still.matches) {
      merged = target;
      draw();
    } else if (visible) {
      last = performance.now();
      frame = requestAnimationFrame(step);
    }
  }

  new ResizeObserver(() => (resize(), draw())).observe(canvas);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    // Fold soon after the wall comes into view.
    changed = performance.now() - (target ? 0 : MERGE_MS + WALL_MS - 1300);
    start();
  }).observe(canvas);
  still.addEventListener("change", start);
  addEventListener("pointermove", (event) => {
    pointer.toX = (event.clientX / innerWidth) * 2 - 1;
    pointer.toY = (event.clientY / innerHeight) * 2 - 1;
  }, { passive: true });
  resize();
  start();

  return () => {
    flip();
    if (still.matches) start();
  };
}
