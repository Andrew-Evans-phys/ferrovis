// The 4f state of hydrogen with m = 2: eight lobes.
clear();
let ball = add("Sphere");
ball.radius = 9;
scene.f = "hydrogen(4, 3, 2, 0.35)";
look.preset = "Density";
look.density_of = "Square of f";
look.edges = 0;
scene.handles = false;
