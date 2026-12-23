// The name at the foot of every page burns.
import { ignite } from "/fire.js";

ignite(document.getElementById("end-fire"), (aspect) => ({ Center: [aspect * 0.1, -0.1], Radius: 0.75, Wall: 0.35 }));
