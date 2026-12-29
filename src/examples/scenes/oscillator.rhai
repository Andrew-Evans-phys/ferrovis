// A particle in a bowl, with 2, 1 and 1 steps of energy along x, y and z.
clear();
let ball = add("Sphere");
ball.radius = 7;
scene.f = "(x^2 - 1) y z exp(-r^2/4)";
look.preset = "Density";
look.density_of = "Square of f";
look.edges = 0;
scene.handles = false;
