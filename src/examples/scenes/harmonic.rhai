// The spherical harmonic with l = 4, m = 3, on a sphere. Try other numbers.
clear();
let ball = add("Sphere");
ball.radius = 6;
scene.f = "ylm(4, 3)";
look.preset = "Solid";
look.palette = "Cool to warm";
look.edges = 0;
scene.handles = false;
