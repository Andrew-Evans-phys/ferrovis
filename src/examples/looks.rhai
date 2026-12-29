// Every look in turn, while the camera goes around once.
new_scene();
scene.f = "sin(x)cos(y) + sin(y)cos(z) + sin(z)cos(x)";
scene.handles = false;
// A bite, to see how each look shows a hollow.
let bite = add("Sphere").at(5, -4, 3);
bite.op = "Subtract";
bite.radius = 4;

let looks = ["River", "Curvature", "Solid", "Wire", "Cloud", "Density"];
for i in 0..looks.len() {
    look.preset = looks[i];
    print(looks[i]);
    let start = camera.yaw;
    animate(2.5, |k| {
        // From -180 to 180.
        camera.yaw = (start + 60 * k + 540) % 360 - 180;
    });
}
look.preset = "River";
