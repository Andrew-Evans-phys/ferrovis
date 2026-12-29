// A surface as a cloud of points: where g = 0, with gauss(5g) as the density.
// It divides space into two mazes that never meet.
clear();
let ball = add("Sphere");
ball.radius = 7;
scene.f = "gauss(5(sin(x)cos(y) + sin(y)cos(z) + sin(z)cos(x)))  (1 + z/8)";
look.preset = "Density";
look.palette = "Plasma";
look.points = 120000;
look.point_size = 0.8;
look.edges = 0;
scene.handles = false;
