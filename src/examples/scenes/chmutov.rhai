// Chmutov's surface, from Chebyshev polynomials: balls joined at their corners.
clear();
let block = add("Block");
block.size_x = 12;
block.size_y = 12;
block.size_z = 12;
let u = "(8(x/5)^4 - 8(x/5)^2 + 8(y/5)^4 - 8(y/5)^2 + 8(z/5)^4 - 8(z/5)^2 + 3)";
scene.f = `gauss(6${u}) (1 + z/8)`;
look.preset = "Density";
look.palette = "Viridis";
look.points = 120000;
look.point_size = 0.8;
look.edges = 0;
scene.range = 1.7;
scene.handles = false;
