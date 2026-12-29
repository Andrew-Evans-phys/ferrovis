// Sources and sinks in turn, as in a crystal of salt. The color is the
// divergence: what flows out of the red places goes into the blue ones.
clear();
let block = add("Block");
block.size_x = 12.56;
block.size_y = 12.56;
block.size_z = 6.28;
vectors.x = "sin(x)cos(y)cos(z)";
vectors.y = "cos(x)sin(y)cos(z)";
vectors.z = "cos(x)cos(y)sin(z)";
vectors.on = true;
vectors.source = "Typed F";
vectors.inside = "Nothing";
vectors.surface = "Streamlines";
vectors.color = "Divergence";
vectors.palette = "Gray";
vectors.spacing = 0.7;
vectors.line_length = 10;
vectors.flow = true;
look.preset = "Solid";
look.palette = "Ice and fire";
look.contours = 0;
look.edges = 0.3;
scene.handles = false;
