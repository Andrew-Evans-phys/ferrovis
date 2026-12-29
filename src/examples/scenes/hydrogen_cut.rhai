// The 3s state, cut open: shells with opposite signs, and none between them.
clear();
let ball = add("Sphere");
ball.radius = 7;
let cut = add("Block");
cut.op = "Subtract";
cut.at(5, -5, 5);
cut.size_x = 10;
cut.size_y = 10;
cut.size_z = 10;
scene.f = "hydrogen(3, 0, 0, 0.4)";
scene.range = 0.05;
look.preset = "Density";
look.density_of = "Square of f";
look.points = 90000;
look.edges = 0.3;
scene.handles = false;
