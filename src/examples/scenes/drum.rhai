// A ringing sphere: harmonics with a larger l swing faster.
clear();
let ball = add("Sphere");
ball.radius = 6;
scene.f = "ylm(3, 2) cos(1.5t) + ylm(5, -4) cos(2.7t) + ylm(6, 0) cos(3.2t)";
look.preset = "Curvature";
look.edges = 0.2;
scene.playing = true;
scene.handles = false;
