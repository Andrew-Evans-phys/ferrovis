// Every spherical harmonic up to l = 4, as lobes.
new_scene();
clear();
let ball = add("Sphere");
ball.radius = 8;
look.preset = "Density";
look.edges = 0;
scene.handles = false;

for l in 0..=4 {
    for m in 0..=l {
        scene.f = `sign(ylm(${l}, ${m})) step(8abs(ylm(${l}, ${m})) - r)`;
        print(`l = ${l}, m = ${m}`);
        wait(1);
    }
}
