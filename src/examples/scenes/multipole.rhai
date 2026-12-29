// The potential of a multipole: a harmonic that gets weaker outward.
clear();
let ball = add("Sphere");
ball.radius = 8;
scene.f = "ylm(3, 2) r^3/(1 + (r/2.5)^7)";
look.preset = "Density";
look.density = "Fog";
look.density_of = "Square of f";
look.palette = "Ice and fire";
look.edges = 0;
scene.handles = false;
