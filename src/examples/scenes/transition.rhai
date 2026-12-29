// Between two states of hydrogen, 1s and 2p, the electron swings to and fro.
// f is the probability itself, |1s + 2p|²/2.
clear();
let ball = add("Sphere");
ball.radius = 6;
scene.f = "(hydrogen(1,0,0)^2 + hydrogen(2,1,0)^2)/2 + hydrogen(1,0,0) hydrogen(2,1,0) cos(2t)";
look.preset = "Density";
look.palette = "Inferno";
look.edges = 0;
scene.range = 0.05;
scene.playing = true;
scene.handles = false;
