// A ball that circles a block and cuts into it.
clear();
add("Block");
let ball = add("Sphere");
ball.op = "Subtract";
ball.radius = 3;

// Called on every frame, with the seconds since the start.
// The variables above are in `this`.
fn frame(t) {
    this.ball.at(6 * cos(t), 5 * sin(t), 2 * sin(2 * t));
}
