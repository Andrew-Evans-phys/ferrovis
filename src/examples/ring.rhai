// Balls in a ring that melt together, and then a wave that runs around it.
let count = 6;
new_scene();
clear();
let balls = [];
for i in 0..count {
    let angle = TAU * i / count;
    let ball = add("Sphere").at(6 * cos(angle), 6 * sin(angle), 0);
    ball.radius = 2.4;
    balls.push(ball);
}
scene.f = "z + sin(x) + sin(y)";
look.preset = "Solid";
look.palette = "Plasma";
look.contours = 0;
look.edges = 0;
scene.handles = false;
wait(1);

print("Melting: a larger smooth lets each ball flow into the others");
for ball in balls {
    if ball != balls[0] {
        ball.glide(#{ smooth: 4 }, 0.6);
    }
}

print("A wave, until you press Stop");
fn frame(t) {
    for i in 0..count {
        balls[i].z = 1.2 * sin(2 * t) * cos(2 * TAU * i / count)
            + 0.6 * (1 - cos(2 * t)) * sin(2 * TAU * i / count);
    }
}
