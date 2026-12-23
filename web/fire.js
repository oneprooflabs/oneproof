// The live fire. A ray-marched petrol blast on WebGL2, steered once per frame.

const VERTEX = `#version 300 es
in vec2 a;
void main() { gl_Position = vec4(a, 0.0, 1.0); }`;

/**
 * A wall of fire with one big fireball rising out of it, marched front to back.
 * Puffs come from billow noise: soot settles on the bulges and the creases
 * between them stay white-hot, which is what a petrol blast does.
 */
const FRAGMENT = `#version 300 es
precision highp float;
precision highp sampler3D;

uniform sampler3D uNoise;
uniform vec2 uRes;
uniform float uTime;
uniform vec2 uCenter;   // fireball centre, in units of half the height
uniform float uRadius;  // fireball size
uniform float uWall;    // height of the fire along the ground
uniform float uShock;   // seconds since the last detonation
uniform float uEmber;   // 0 burning, 1 down to one ember in the middle
uniform float uInside;  // 0 looking at it, 1 standing in it
uniform float uCore;    // white-hot middle for things to fall into
uniform float uSky;     // how much night sky to paint behind
uniform float uGround;  // how far the flames cool toward the bottom edge
uniform float uLight;   // exposure, turned down when words sit on top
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

float kick;

// x: distance, y: billow height here
vec2 map(vec3 p) {
  vec3 flow = vec3(0.0, uTime * 0.34, uTime * 0.16);
  float warp = n3(p * 1.7 - flow * 0.6) - 0.5;
  vec3 q = p + vec3(warp, warp * 0.6, -warp) * 0.42;
  float b = billow(q * 3.4 - flow);

  vec3 c = p - vec3(uCenter, 0.0);
  float ball = length(c * vec3(0.94, 1.0, 1.0)) - uRadius * (1.0 + kick * 0.32);
  float ridge = n3(vec3(p.x * 1.4 + 9.0, uTime * 0.1, 4.0)) - 0.5;
  float wall = max(p.y - uWall - ridge * 0.75, abs(p.z) - 0.55);
  float k = 0.34;
  float h = clamp(0.5 + 0.5 * (wall - ball) / k, 0.0, 1.0);
  float d = mix(wall, ball, h) - k * h * (1.0 - h);
  d = mix(d, -0.3 + 0.35 * n3(p * 1.3 - flow), uInside);
  return vec2(d - (b - 0.4) * 0.66, b);
}

vec3 fire(float t) {
  t = clamp(t, 0.0, 1.35);
  vec3 c = mix(vec3(0.035, 0.012, 0.008), vec3(0.42, 0.07, 0.012), smoothstep(0.02, 0.32, t));
  c = mix(c, vec3(1.0, 0.31, 0.035), smoothstep(0.26, 0.58, t));
  c = mix(c, vec3(1.0, 0.63, 0.2), smoothstep(0.52, 0.86, t));
  return mix(c, vec3(1.0, 0.9, 0.72), smoothstep(0.82, 1.25, t));
}

void main() {
  vec2 uv = (gl_FragCoord.xy * 2.0 - uRes) / uRes.y;
  kick = exp(-uShock * 2.6) * smoothstep(0.0, 0.07, uShock);

  // The shock ring bends whatever is behind it.
  vec2 fromC = uv - uCenter;
  float ringR = uShock * 2.5;
  float ring = exp(-pow((length(fromC) - ringR) * 7.0, 2.0)) * exp(-uShock * 1.7);
  uv -= normalize(fromC + 1e-4) * ring * 0.13;

  vec3 ro = vec3(uv * 0.94, 1.5);
  vec3 rd = normalize(vec3(uv * 0.12, -1.0));
  float z = 0.42 + hash(gl_FragCoord.xy) * 0.012;
  vec3 col = vec3(0.0);
  float alpha = 0.0;
  float cool = uGround * smoothstep(-0.1, -0.85, uv.y);
  float reach = mix(2.6, 0.5, uEmber);
  float dying = smoothstep(0.0, 0.25, uEmber);
  float breath = 0.5 + 0.5 * sin(uTime * 1.9);

  for (int i = 0; i < 96; i++) {
    vec3 p = ro + rd * z;
    vec2 m = map(p);
    if (m.x < 0.0) {
      float dens = clamp(-m.x * 22.0, 0.0, 1.0);
      // Creases are hot. So is anything near the core or low on the ground.
      float core = 1.0 - smoothstep(0.0, uRadius * 1.25, length(p.xy - uCenter));
      float patchy = n3(p * 1.25 - vec3(0.0, uTime * 0.22, 5.0));
      float t = 1.22 - m.y * 1.9 + (patchy - 0.5) * 1.5 + core * 0.12 + kick * 0.55;
      t -= cool;
      t -= uInside * 0.2; // deep reds, so white type stays readable
      float r = length(p.xy - uCenter);
      t += uCore * exp(-3.4 * r) * 0.75;
      t -= dying * 1.1 * smoothstep(reach * 0.1, reach, r);
      t += uEmber * exp(-r * r * 26.0) * (0.12 + 0.2 * breath);
      vec3 e = fire(t);
      // A little cold skylight on the soot, from above.
      float up = clamp(map(p + vec3(0.02, 0.07, 0.04)).x - m.x, 0.0, 0.09) * 11.0;
      e *= mix(0.62 + up * 0.55, 1.08, smoothstep(0.45, 0.95, t));
      e += vec3(0.11, 0.1, 0.11) * up * (1.0 - smoothstep(0.1, 0.5, t));
      float a = dens * 0.55;
      col += (1.0 - alpha) * a * e;
      alpha += (1.0 - alpha) * a;
      z += 0.015 + 0.01 * alpha;
    } else {
      z += max(m.x * 0.55, 0.02);
    }
    if (alpha > 0.97 || z > 2.7) break;
  }

  // Night sky, lit from below by the blast.
  float y = uv.y * 0.5 + 0.5;
  vec3 sky = mix(vec3(0.21, 0.29, 0.44), vec3(0.016, 0.022, 0.038), smoothstep(0.22, 0.96, y));
  float glow = exp(-1.7 * max(0.0, length((uv - uCenter) * vec2(0.62, 1.0)) - uRadius * 0.7));
  sky += vec3(0.5, 0.17, 0.05) * glow * (0.2 + kick);
  col += (1.0 - alpha) * sky * uSky;

  col += ring * vec3(1.0, 0.72, 0.45) * 0.5;
  col += exp(-uShock * 9.0) * smoothstep(0.0, 0.03, uShock) * vec3(1.0, 0.85, 0.66) * 0.75;

  // Died down: the dark closes in around the last of the heat.
  col *= mix(1.0, 0.06 + 0.94 * exp(-dot(fromC, fromC) * 3.2), uEmber);

  col *= uLight;
  // Too bright goes to white, not to the yellow that clipping one channel gives.
  float peak = max(col.r, max(col.g, col.b));
  if (peak > 1.0) col = mix(col / peak, vec3(1.0, 0.97, 0.9), clamp((peak - 1.0) * 0.8, 0.0, 1.0));
  col += (hash(gl_FragCoord.xy + fract(uTime)) - 0.5) * 0.035;
  frag = vec4(col, 1.0);
}`;

const REST = {
  x: 0, y: 0, radius: 0.6, wall: -0.6, ember: 0, inside: 0, core: 0, sky: 1, ground: 0, light: 1,
};
const UNIFORMS = [
  "Res", "Time", "Center", "Radius", "Wall", "Shock",
  "Ember", "Inside", "Core", "Sky", "Ground", "Light",
];
const MAX_PIXELS = 1_300_000;
const MIN_SCALE = 0.3;
const NOISE = 32;

function build(gl) {
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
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
  return Object.fromEntries(UNIFORMS.map((name) => [name, gl.getUniformLocation(program, `u${name}`)]));
}

/**
 * Burn on `canvas`. `frame(aspect)` returns the scene for this frame. Returns a
 * function that sets off a blast. Draws only while on screen, sheds resolution
 * on slow GPUs and holds still for reduced motion. Without WebGL the canvas
 * stays transparent and the still behind it shows.
 */
export function ignite(canvas, frame) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false });
  const u = gl && build(gl);
  if (!u) return () => {};
  const calm = window.matchMedia("(prefers-reduced-motion: reduce)");
  let raf = 0;
  let last = 0;
  let time = 14;
  let lit = -1e6;
  let quality = 1;
  let slow = 0;
  let quick = 0;

  function resize() {
    const { clientWidth: w, clientHeight: h } = canvas;
    const wanted = w * h * Math.min(devicePixelRatio, 1.5) ** 2;
    const scale = Math.sqrt(Math.min(wanted, MAX_PIXELS) / Math.max(1, w * h)) * quality;
    const width = Math.max(1, Math.round(w * scale));
    const height = Math.max(1, Math.round(h * scale));
    if (canvas.width === width && canvas.height === height) return;
    canvas.width = width;
    canvas.height = height;
    gl.viewport(0, 0, width, height);
  }

  function draw(now) {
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
    const f = { ...REST, ...frame(canvas.width / canvas.height) };
    gl.uniform2f(u.Res, canvas.width, canvas.height);
    gl.uniform1f(u.Time, time);
    gl.uniform2f(u.Center, f.x, f.y);
    gl.uniform1f(u.Radius, f.radius);
    gl.uniform1f(u.Wall, f.wall);
    gl.uniform1f(u.Shock, calm.matches ? 9 : Math.min(9, (now - lit) / 1000));
    gl.uniform1f(u.Ember, f.ember);
    gl.uniform1f(u.Inside, f.inside);
    gl.uniform1f(u.Core, f.core);
    gl.uniform1f(u.Sky, f.sky);
    gl.uniform1f(u.Ground, f.ground);
    gl.uniform1f(u.Light, f.light);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    canvas.style.opacity = 1;
  }

  new ResizeObserver(resize).observe(canvas);
  new IntersectionObserver(([entry]) => {
    cancelAnimationFrame(raf);
    if (!entry.isIntersecting) return;
    last = performance.now();
    raf = requestAnimationFrame(draw);
  }).observe(canvas);
  canvas.addEventListener("webglcontextlost", () => {
    cancelAnimationFrame(raf);
    canvas.style.opacity = 0;
  });
  return () => {
    lit = performance.now();
  };
}
