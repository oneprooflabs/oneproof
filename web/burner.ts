// What every fire shares: its noise, its colours and the loop that draws it.

const VERTEX = `#version 300 es
in vec2 a;
void main() { gl_Position = vec4(a, 0.0, 1.0); }`;

/** The start of every fragment shader. A scene adds its own uniforms and `main`. */
const COMMON = `#version 300 es
precision highp float;
precision highp sampler3D;

uniform sampler3D uNoise;
uniform vec2 uRes;
uniform float uTime;
out vec4 frag;

float hash(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
// Smoothed lattice coordinates, so creases curve instead of running in straight lines.
float n3(vec3 p) {
  vec3 i = floor(p), f = p - i;
  f = f * f * (3.0 - 2.0 * f);
  return texture(uNoise, (i + f + 0.5) / 32.0).r;
}
const mat3 TURN = mat3(0.0, 0.8, 0.6, -0.8, 0.36, -0.48, -0.6, -0.48, 0.64);

float billow(vec3 p) {
  float s = 0.0, a = 0.54;
  for (int i = 0; i < 6; i++) {
    float n = n3(p) * 2.0 - 1.0;
    s += a * sqrt(n * n + 0.0012);
    p = TURN * p * 2.03 + vec3(3.1, 7.7, 1.3);
    a *= 0.52;
  }
  return s;
}

vec3 fire(float t) {
  t = clamp(t, 0.0, 1.35);
  vec3 c = mix(vec3(0.035, 0.012, 0.008), vec3(0.42, 0.07, 0.012), smoothstep(0.02, 0.32, t));
  c = mix(c, vec3(1.0, 0.31, 0.035), smoothstep(0.26, 0.58, t));
  c = mix(c, vec3(1.0, 0.63, 0.2), smoothstep(0.52, 0.86, t));
  return mix(c, vec3(1.0, 0.9, 0.72), smoothstep(0.82, 1.25, t));
}

// Too bright goes to white, not to the yellow that clipping one channel gives.
vec3 develop(vec3 col) {
  float peak = max(col.r, max(col.g, col.b));
  if (peak > 1.0) col = mix(col / peak, vec3(1.0, 0.97, 0.9), clamp((peak - 1.0) * 0.8, 0.0, 1.0));
  return col + (hash(gl_FragCoord.xy + fract(uTime)) - 0.5) * 0.035;
}
`;

const MAX_PIXELS = 1_300_000;
const MIN_SCALE = 0.3;
const NOISE = 32;

/** What a scene is drawn with. Each name gets a `u` in front of it in the shader. */
export type Uniforms = Record<string, number | [number, number]>;

function build(gl: WebGL2RenderingContext, scene: string) {
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, COMMON + scene]] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.error(gl.getProgramInfoLog(program));
    return null;
  }
  gl.useProgram(program);

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const corner = gl.getAttribLocation(program, "a");
  gl.enableVertexAttribArray(corner);
  gl.vertexAttribPointer(corner, 2, gl.FLOAT, false, 0, 0);

  // Seeded, so the fire has the same character on every visit.
  const data = new Uint8Array(NOISE ** 3);
  let seed = 1337;
  for (let i = 0; i < data.length; i++) {
    seed = (seed * 16807) % 2147483647;
    data[i] = (seed / 2147483647) * 256;
  }
  gl.bindTexture(gl.TEXTURE_3D, gl.createTexture());
  gl.texImage3D(gl.TEXTURE_3D, 0, gl.R8, NOISE, NOISE, NOISE, 0, gl.RED, gl.UNSIGNED_BYTE, data);
  for (const wrap of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T, gl.TEXTURE_WRAP_R]) {
    gl.texParameteri(gl.TEXTURE_3D, wrap, gl.REPEAT);
  }
  gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  const known = new Map<string, WebGLUniformLocation | null>();
  return (name: string, value: Uniforms[string]) => {
    if (!known.has(name)) known.set(name, gl.getUniformLocation(program, `u${name}`));
    if (Array.isArray(value)) gl.uniform2f(known.get(name)!, ...value);
    else gl.uniform1f(known.get(name)!, value);
  };
}

/**
 * Burn a scene on `canvas`. `frame(aspect, seconds)` returns the scene's uniforms,
 * given the time since the last frame, which is endless when nothing should move.
 * Draws only while on screen, sheds resolution on slow GPUs and holds still for
 * reduced motion. Without WebGL the canvas stays transparent.
 */
export function burn(
  canvas: HTMLCanvasElement, scene: string, frame: (aspect: number, seconds: number) => Uniforms,
) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false });
  if (!gl) return;
  const set = build(gl, scene);
  if (!set) return;
  const calm = window.matchMedia("(prefers-reduced-motion: reduce)");
  let raf = 0;
  let last = 0;
  let time = 14;
  let quality = 1;
  let slow = 0;
  let quick = 0;

  const resize = () => {
    const { clientWidth: w, clientHeight: h } = canvas;
    const wanted = w * h * Math.min(devicePixelRatio, 1.5) ** 2;
    const scale = Math.sqrt(Math.min(wanted, MAX_PIXELS) / Math.max(1, w * h)) * quality;
    const width = Math.max(1, Math.round(w * scale));
    const height = Math.max(1, Math.round(h * scale));
    if (canvas.width === width && canvas.height === height) return;
    canvas.width = width;
    canvas.height = height;
    gl.viewport(0, 0, width, height);
  };

  const draw = (now: number) => {
    raf = requestAnimationFrame(draw);
    const dt = Math.min(100, now - last);
    last = now;
    // Drop resolution after a run of slow frames; never flip-flop back up.
    if (dt > 24 && dt < 100) slow++;
    else if (++quick > 120) slow = quick = 0;
    if (slow > 20 && quality > MIN_SCALE) {
      quality = Math.max(MIN_SCALE, quality * 0.78);
      slow = quick = 0;
      resize();
    }
    if (!calm.matches) time += dt / 1000;
    set("Res", [canvas.width, canvas.height]);
    set("Time", time);
    const uniforms = frame(canvas.width / canvas.height, calm.matches ? Infinity : dt / 1000);
    for (const [name, value] of Object.entries(uniforms)) set(name, value);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    canvas.style.opacity = "1";
  };

  new ResizeObserver(resize).observe(canvas);
  new IntersectionObserver(([entry]) => {
    cancelAnimationFrame(raf);
    if (!entry.isIntersecting) return;
    last = performance.now();
    raf = requestAnimationFrame(draw);
  }).observe(canvas);
  canvas.addEventListener("webglcontextlost", () => {
    cancelAnimationFrame(raf);
    canvas.style.opacity = "0";
  });
}
