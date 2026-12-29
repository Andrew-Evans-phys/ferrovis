// What divergence and curl measure, on a field with four landmarks:
//
//     whirl (left turn)     sink
//     source                whirl (right turn)
new_scene();
clear();
let sheet = add("Flat slice").at(0, 0, 0);
sheet.size_x = 16;
sheet.size_y = 16;
look.preset = "Solid";
look.palette = "Ice and fire";
look.contours = 0;
look.edges = 0.3;
scene.handles = false;

// A flow straight away from a landmark, with x and y measured from there. Dividing
// by the square of the distance lets it fade farther out.
fn away(x, y) {
    [`(${x}) / ((${x})^2 + (${y})^2 + 1)`, `(${y}) / ((${x})^2 + (${y})^2 + 1)`]
}
let source = away("x + 4", "y + 4");
let sink = away("x - 4", "y - 4");
// Turned to the left by a quarter, (x, y) is (-y, x): that flow goes around.
let left = away("x + 4", "y - 4");
let right = away("x - 4", "y + 4");
vectors.x = `${source[0]} - ${sink[0]} - ${left[1]} + ${right[1]}`;
vectors.y = `${source[1]} - ${sink[1]} + ${left[0]} - ${right[0]}`;
vectors.z = "0";
vectors.source = "Typed F";
vectors.inside = "Nothing";
vectors.surface = "Streamlines";
vectors.palette = "Gray";
vectors.spacing = 1;
vectors.flow = true;
vectors.color = "Nothing";
vectors.on = true;
camera.yaw = -90;
camera.pitch = 80;

print("1. The flow. It starts at a source, ends in a sink, and turns in two whirls");
wait(6);

print("2. Divergence: orange where flow starts, blue where it ends. The whirls stay dark");
vectors.color = "Divergence";
scene.range = 1.5;
wait(6);

print("3. Size of the curl: bright where the flow turns. Now source and sink stay dark");
vectors.color = "Curl";
scene.range = 1.5;
wait(6);

print("4. The curl is a vector. It points up for a left turn, and down for a right turn");
vectors.source = "Curl of F";
vectors.surface = "Arrows";
// To see the arrows below the sheet, too.
look.opacity = 0.35;
vectors.width = 3;
vectors.spacing = 0.7;
vectors.by_strength = 0.8;
vectors.arrow_size = 3;
camera.glide(#{ yaw: -60, pitch: 8, distance: 27 }, 3);
