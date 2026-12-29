// A flow that mixes: some of its streamlines are orderly, and others are chaos.
// The color is the speed.
clear();
let block = add("Block");
block.size_x = 12.56;
block.size_y = 12.56;
block.size_z = 9;
vectors.x = "sin(z) + cos(y)";
vectors.y = "sin(x) + cos(z)";
vectors.z = "sin(y) + cos(x)";
vectors.on = true;
vectors.source = "Typed F";
vectors.inside = "Nothing";
vectors.surface = "Streamlines";
vectors.color = "Strength";
vectors.palette = "Gray";
vectors.spacing = 0.7;
vectors.line_length = 20;
vectors.flow = true;
look.preset = "Solid";
look.palette = "Ice and fire";
look.contours = 0;
look.edges = 0.3;
scene.handles = false;
