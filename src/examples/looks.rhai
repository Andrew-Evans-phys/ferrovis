// Every look in turn, while the camera goes around once.
let looks = ["River", "Curvature", "Solid", "Wire", "Cloud"];
let start = camera.yaw;

animate(10, |k| {
    let i = (k * looks.len()).to_int();
    if i < looks.len() && look.preset != looks[i] {
        look.preset = looks[i];
    }
    // From -180 to 180.
    camera.yaw = (start + 360 * k + 540) % 360 - 180;
});
look.preset = "River";
