// The 3d state of hydrogen, m = 0. A point is where the electron may be found;
// its color is the sign of the wave function.
clear();
let ball = add("Sphere");
ball.radius = 8;
scene.f = "hydrogen(3, 2, 0, 0.45)";
look.preset = "Density";
look.density_of = "Square of f";
look.edges = 0;
scene.handles = false;
