// Two balls circle an onion and bite into it, which shows its layers.
new_scene();
clear();
let onion = add("Sphere").at(0, 0, 0);
onion.radius = 6;
let bites = [];
for i in 0..2 {
    let ball = add("Sphere");
    ball.op = "Subtract";
    ball.radius = 4;
    bites.push(ball);
}
scene.f = "cos(3r) + z/6";
look.preset = "Solid";
look.palette = "Plasma";
look.contours = 0;
look.edges = 0;
scene.handles = false;

// Called on every frame, with the seconds since the start.
// It can use the variables above.
fn frame(t) {
    bites[0].at(5 * cos(t), 5 * sin(t), 3 * sin(t / 2));
    bites[1].at(-5 * cos(t), -5 * sin(t), 3 * cos(t / 2));
}
