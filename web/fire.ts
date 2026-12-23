// The big fire: a wall of flame with one fireball rising out of it.
import { type Uniforms, burn } from "./burner.js";

/**
 * Marched front to back. Puffs come from billow noise: soot settles on the bulges
 * and the creases between them stay white-hot, which is what burning petrol does.
 */
const SCENE = `
uniform vec2 uCenter;   // fireball centre, in units of half the height
uniform float uRadius;  // fireball size
uniform float uWall;    // height of the fire along the ground
uniform float uGround;  // how far the flames cool toward the bottom edge

// x: distance, y: billow height here
vec2 map(vec3 p) {
  vec3 flow = vec3(0.0, uTime * 0.34, uTime * 0.16);
  float warp = n3(p * 1.7 - flow * 0.6) - 0.5;
  vec3 q = p + vec3(warp, warp * 0.6, -warp) * 0.42;
  float b = billow(q * 3.4 - flow);

  vec3 c = p - vec3(uCenter, 0.0);
  float ball = length(c * vec3(0.94, 1.0, 1.0)) - uRadius;
  float ridge = n3(vec3(p.x * 1.4 + 9.0, uTime * 0.1, 4.0)) - 0.5;
  float wall = max(p.y - uWall - ridge * 0.75, abs(p.z) - 0.55);
  float k = 0.34;
  float h = clamp(0.5 + 0.5 * (wall - ball) / k, 0.0, 1.0);
  float d = mix(wall, ball, h) - k * h * (1.0 - h);
  return vec2(d - (b - 0.4) * 0.66, b);
}

void main() {
  vec2 uv = (gl_FragCoord.xy * 2.0 - uRes) / uRes.y;
  vec3 ro = vec3(uv * 0.94, 1.5);
  // Rays fan out a little, but not so far that a long strip smears at its ends.
  vec3 rd = normalize(vec3(uv * 0.12 * min(1.0, 2.0 * uRes.y / uRes.x), -1.0));
  float z = 0.42 + hash(gl_FragCoord.xy) * 0.012;
  vec3 col = vec3(0.0);
  float alpha = 0.0;
  float cool = uGround * smoothstep(-0.1, -0.85, uv.y);

  for (int i = 0; i < 96; i++) {
    vec3 p = ro + rd * z;
    vec2 m = map(p);
    if (m.x < 0.0) {
      float dens = clamp(-m.x * 22.0, 0.0, 1.0);
      // Creases are hot. So is anything near the core or low on the ground.
      float core = 1.0 - smoothstep(0.0, uRadius * 1.25, length(p.xy - uCenter));
      float patchy = n3(p * 1.25 - vec3(0.0, uTime * 0.22, 5.0));
      float t = 1.22 - m.y * 1.9 + (patchy - 0.5) * 1.5 + core * 0.12 - cool;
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

  // Night sky, lit from below by the fire.
  float y = uv.y * 0.5 + 0.5;
  vec3 sky = mix(vec3(0.21, 0.29, 0.44), vec3(0.016, 0.022, 0.038), smoothstep(0.22, 0.96, y));
  float glow = exp(-1.7 * max(0.0, length((uv - uCenter) * vec2(0.62, 1.0)) - uRadius * 0.7));
  sky += vec3(0.5, 0.17, 0.05) * glow * 0.2;
  col += (1.0 - alpha) * sky;
  frag = vec4(develop(col), 1.0);
}`;

const REST: Uniforms = { Center: [0, 0], Radius: 0.6, Wall: -0.6, Ground: 0 };

/** Set `canvas` alight. `place(aspect)` says where the fire is and how big. */
export function ignite(canvas: HTMLCanvasElement, place: (aspect: number) => Uniforms) {
  burn(canvas, SCENE, (aspect) => ({ ...REST, ...place(aspect) }));
}
