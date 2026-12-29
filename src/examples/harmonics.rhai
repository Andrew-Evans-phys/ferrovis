// Every spherical harmonic up to l = 4, as lobes, while the camera goes around.
new_scene();
clear();
let ball = add("Sphere");
ball.radius = 8;
look.preset = "Density";
look.points = 60000;
look.edges = 0;
scene.handles = false;
camera.pitch = 20;

for l in 0..=4 {
    print(`l = ${l}: ${l} planes or cones without any color`);
    for m in 0..=l {
        // How far a lobe reaches is how strong the harmonic is that way.
        scene.f = `sign(ylm(${l}, ${m})) step(11abs(ylm(${l}, ${m})) - r)`;
        print(`    m = ${m}`);
        let start = camera.yaw;
        animate(2, |k| {
            // From -180 to 180.
            camera.yaw = (start + 60 * k + 540) % 360 - 180;
        });
    }
}
