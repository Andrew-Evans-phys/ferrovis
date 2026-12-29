// The Hopf fibration: every line is a circle, and any two of them are linked like
// those of a chain. They fill rings inside of rings.
clear();
let ball = add("Sphere");
ball.radius = 8;
// Nothing outside of a ring, where the circles would be too large to show.
let ring = "step(5sqrt(x^2 + y^2) / (r^2 + 6.25) - 0.62) / sqrt(r^2 + 6.25)";
vectors.x = `(2x z - 5y) ${ring}`;
vectors.y = `(2y z + 5x) ${ring}`;
vectors.z = `(6.25 + z^2 - x^2 - y^2) ${ring}`;
vectors.on = true;
vectors.source = "Typed F";
vectors.inside = "Streamlines";
vectors.surface = "Nothing";
vectors.color = "Nothing";
vectors.palette = "Neon";
vectors.spacing = 2;
vectors.line_length = 60;
vectors.width = 2.5;
vectors.flow = true;
look.edges = 0;
scene.handles = false;
