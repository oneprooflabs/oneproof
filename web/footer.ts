// The name at the foot of every page burns.
import { $ } from "./dom.js";
import { ignite } from "./fire.js";

ignite($<HTMLCanvasElement>("end-fire"), (aspect) => ({ Center: [aspect * 0.1, -0.1], Radius: 0.75, Wall: 0.35 }));
