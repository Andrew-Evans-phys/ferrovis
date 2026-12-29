// Four of these hold a carbon atom's neighbors: 2s and the three 2p mixed (sp3).
clear();
let ball = add("Sphere");
ball.radius = 7;
scene.f = "(hydrogen(2,0,0,0.6) + hydrogen(2,1,0,0.6) + hydrogen(2,1,1,0.6) + hydrogen(2,1,-1,0.6))/2";
look.preset = "Density";
look.density_of = "Square of f";
look.edges = 0;
scene.handles = false;
