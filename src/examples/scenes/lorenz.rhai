// The Lorenz system: from anywhere, everything is drawn onto the two wings of a
// butterfly, and never goes the same way twice.
clear();
let space = add("Block");
space.size_x = 10;
space.size_y = 12;
space.size_z = 10;
vectors.x = "10(y - x)";
vectors.y = "x(3 - 3z) - y";
vectors.z = "3x y - 8/3 (z + 25/3)";
vectors.on = true;
vectors.source = "Typed F";
vectors.inside = "Streamlines";
vectors.surface = "Nothing";
vectors.color = "Nothing";
vectors.palette = "Neon";
vectors.spacing = 3;
vectors.line_length = 80;
vectors.width = 1.5;
vectors.flow = true;
look.edges = 0;
scene.handles = false;
