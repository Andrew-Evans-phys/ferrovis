// Waves from two points meet. The farther apart these are, the more beams.
new_scene();
clear();
let water = add("Flat slice").at(0, 0, 0);
water.size_x = 15;
water.size_y = 15;
look.preset = "Solid";
look.palette = "Ice and fire";
look.contours = 0;
look.edges = 0.3;
scene.handles = false;
scene.playing = true;
camera.pitch = 60;
camera.distance = 32;

// A wave with a length of 2 that runs out from a point. x is measured from there.
fn wave(x) {
    let d = `sqrt((${x})^2 + y^2 + 0.1)`;
    `sin(PI ${d} - 4t) / sqrt(${d} + 1)`
}

print("One point: rings");
scene.f = wave("x");
scene.range = 0.8;
wait(4);

for apart in [2, 4, 8] {
    print(`Two points, ${apart} apart: dark lines where the waves cancel`);
    scene.f = wave(`x - ${apart / 2}`) + " + " + wave(`x + ${apart / 2}`);
    wait(4);
}
