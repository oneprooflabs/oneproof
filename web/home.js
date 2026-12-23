// The home page: the fire behind the mark.
import { ignite } from "/fire.js";

ignite(document.getElementById("hero-fire"), (aspect) => ({
  Center: [0, 0.06], Radius: Math.min(0.6, aspect * 0.84) * 0.95, Wall: -0.42, Ground: 0.75,
}));
