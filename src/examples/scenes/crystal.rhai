// Atoms in a crystal, each with eight neighbors at the corners of a cube.
clear();
let block = add("Block");
block.size_x = 11;
block.size_y = 11;
block.size_z = 11;
let one = "exp(4(cos(2pi x/5) + cos(2pi y/5) + cos(2pi z/5) - 3))";
let two = "exp(4(-cos(2pi x/5) - cos(2pi y/5) - cos(2pi z/5) - 3))";
scene.f = `${one} - ${two}`;
look.preset = "Density";
look.points = 60000;
scene.range = 0.6;
scene.handles = false;
