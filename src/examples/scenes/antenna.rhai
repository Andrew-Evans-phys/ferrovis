// Waves from a short upright antenna: strongest sideways, none straight up.
clear();
let ball = add("Sphere");
ball.radius = 9;
let cut = add("Block");
cut.op = "Subtract";
cut.at(5, -5, 5);
cut.size_x = 10;
cut.size_y = 10;
cut.size_z = 10;
scene.f = "(x^2 + y^2)/(r^2 + 0.1) cos(2r - 3t)/(1 + 0.4r)";
look.preset = "Solid";
look.palette = "Ice and fire";
look.contours = 0;
look.edges = 0.2;
scene.playing = true;
scene.handles = false;
