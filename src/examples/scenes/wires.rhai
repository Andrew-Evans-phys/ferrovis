// The magnetic field around two wires with currents in opposite directions.
clear();
let block = add("Block");
block.size_x = 14;
block.size_y = 9;
block.size_z = 5;
for x in [-3, 3] {
    let wire = add("Cylinder");
    wire.op = "Subtract";
    wire.radius = 0.8;
    wire.height = 6;
    wire.at(x, 0, 0);
}
vectors.x = "-y/((x+3)^2+y^2) + y/((x-3)^2+y^2)";
vectors.y = "(x+3)/((x+3)^2+y^2) - (x-3)/((x-3)^2+y^2)";
vectors.z = "0";
vectors.on = true;
vectors.source = "Typed F";
vectors.inside = "Streamlines";
vectors.color = "Nothing";
vectors.palette = "River";
vectors.width = 2.5;
vectors.flow = true;
scene.handles = false;
