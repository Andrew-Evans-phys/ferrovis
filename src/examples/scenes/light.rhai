// The electric field along a ray of light that is circularly polarized: it turns
// like a corkscrew while the wave goes by.
clear();
let ray = add("Block");
// Just wide enough for one row of arrows.
ray.at(0, 0.5, 0.5);
ray.size_x = 20;
ray.size_y = 1.5;
ray.size_z = 1.5;
vectors.x = "0";
vectors.y = "cos(0.4x - 2t)";
vectors.z = "sin(0.4x - 2t)";
vectors.on = true;
vectors.source = "Typed F";
vectors.inside = "Arrows";
vectors.surface = "Nothing";
vectors.color = "Nothing";
vectors.palette = "Plasma";
vectors.spacing = 1;
vectors.arrow_size = 3;
vectors.width = 4;
look.edges = 0;
scene.handles = false;
scene.playing = true;
