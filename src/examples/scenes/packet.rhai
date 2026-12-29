// A wave packet in a bowl (a harmonic oscillator). It swings without spreading,
// and has the most waves where it is fastest. f is the real part.
clear();
let box = add("Block");
box.size_x = 14;
box.size_y = 6;
box.size_z = 6;
scene.f = "exp(-((x - 4cos(t))^2 + y^2 + z^2)/2) cos(4x sin(t) - 4sin(2t) + 1.5t)";
look.preset = "Density";
look.density_of = "Square of f";
scene.range = 0.5;
scene.playing = true;
scene.handles = false;
