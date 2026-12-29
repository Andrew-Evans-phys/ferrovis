// Four charges. f is minus their potential, so its gradient is the electric field.
clear();
let slab = add("Block");
slab.size_x = 13;
slab.size_y = 13;
slab.size_z = 5;
scene.f = "-1/sqrt((x-3)^2+(y-3)^2+z^2+0.2) - 1/sqrt((x+3)^2+(y+3)^2+z^2+0.2) + 1/sqrt((x-3)^2+(y+3)^2+z^2+0.2) + 1/sqrt((x+3)^2+(y-3)^2+z^2+0.2)";
vectors.on = true;
vectors.source = "Gradient of f";
vectors.inside = "Streamlines";
vectors.color = "f";
vectors.palette = "Gray";
look.palette = "Ice and fire";
look.opacity = 0.25;
scene.handles = false;
