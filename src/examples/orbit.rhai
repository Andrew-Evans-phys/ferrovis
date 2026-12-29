// A ball that circles a block and cuts into it.
new_scene();
let ball = add("Sphere");
ball.op = "Subtract";
ball.radius = 3;

// Called on every frame, with the seconds since the start.
// It can use the variables above.
fn frame(t) {
    ball.at(6 * cos(t), 5 * sin(t), 2 * sin(2 * t));
}
