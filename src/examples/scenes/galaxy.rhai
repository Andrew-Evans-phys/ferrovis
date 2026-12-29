// A spiral galaxy: a bright middle, and two arms that turn.
clear();
let disc = add("Cylinder");
disc.radius = 10;
disc.height = 4;
let flat = "sqrt(x^2 + y^2 + 0.05)";
scene.f = `exp(-${flat}/3 - 2.5abs(z)) (0.15 + gauss(1.6sin(atan2(y, x) - 2.2ln(${flat}) + t/2))) + 2exp(-2.5r)`;
look.preset = "Density";
look.palette = "Inferno";
look.points = 60000;
look.point_size = 0.8;
look.edges = 0;
scene.range = 0.5;
scene.playing = true;
scene.handles = false;
