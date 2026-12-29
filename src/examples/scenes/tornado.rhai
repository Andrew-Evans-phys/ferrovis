// Air spirals in along the ground and up, fastest a little off the middle.
clear();
let funnel = add("Cylinder");
funnel.radius = 6;
funnel.height = 13;
vectors.x = "(-4y - x) / (1 + (x^2+y^2)/3)";
vectors.y = "(4x - y) / (1 + (x^2+y^2)/3)";
vectors.z = "3 / (1 + (x^2+y^2)/3)";
vectors.on = true;
vectors.source = "Typed F";
vectors.inside = "Streamlines";
vectors.color = "Nothing";
vectors.palette = "Viridis";
vectors.line_length = 40;
vectors.flow = true;
look.edges = 0.3;
scene.handles = false;
