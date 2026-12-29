// Shapes can be joined softly. The bands are the distance from the origin.
clear();
let core = add("Sphere");
core.radius = 3;
for p in [[4, 0, 0], [-4, 0, 0], [0, 4, 0], [0, -4, 0], [0, 0, 4], [0, 0, -4]] {
    let ball = add("Sphere");
    ball.radius = 1.8;
    ball.at(p);
    ball.smooth = 1.5;
}
scene.f = "sin(3r)";
look.preset = "Solid";
look.palette = "Neon";
look.contours = 0;
look.edges = 0;
scene.handles = false;
