// A ring of balls that melt together.
let count = 6;
new_scene();
clear();
let balls = [];
for i in 0..count {
    let angle = TAU * i / count;
    let ball = add("Sphere").at(6 * cos(angle), 6 * sin(angle), 0);
    ball.radius = 2;
    balls.push(ball);
}

for ball in balls {
    if ball != balls[0] {
        ball.glide(#{ smooth: 3 }, 0.6);
    }
}
camera.glide(#{ pitch: 60 }, 2);
