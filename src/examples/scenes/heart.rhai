// A formula with a heart: full where Taubin's polynomial is below 0. It beats.
clear();
let ball = add("Sphere");
ball.radius = 7;
let s = "(4 + 0.25sin(3t))";
let u = `(((y/${s})^2 + 2.25(x/${s})^2 + (z/${s})^2 - 1)^3 - (y/${s})^2 (z/${s})^3 - 0.1125(x/${s})^2 (z/${s})^3)`;
scene.f = `step(-${u}) (1 + z/6)`;
look.preset = "Density";
look.palette = "Magma";
look.points = 60000;
look.edges = 0;
scene.range = 2.5;
scene.playing = true;
scene.handles = false;
