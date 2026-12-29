// The same kind of function as lobes: they reach out as far as it is strong.
clear();
let ball = add("Sphere");
ball.radius = 8;
scene.f = "sign(ylm(3, 0)) step(9abs(ylm(3, 0)) - r)";
look.preset = "Density";
look.points = 60000;
look.edges = 0;
scene.handles = false;
