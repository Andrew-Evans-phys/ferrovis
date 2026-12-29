// A particle in a box: the state with 3, 2 and 2 half waves along the sides.
clear();
let box = add("Block");
box.size_x = 12;
box.size_y = 9;
box.size_z = 7;
scene.f = "cos(3pi x/12) sin(2pi y/9) sin(2pi z/7)";
look.preset = "Density";
look.density_of = "Square of f";
look.edges = 0.6;
scene.handles = false;
