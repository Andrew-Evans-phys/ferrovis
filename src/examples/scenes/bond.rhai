// The electron of a hydrogen molecule ion, shared by two nuclei, as fog.
clear();
let ball = add("Sphere");
ball.radius = 9;
scene.f = "exp(-sqrt((x-2.6)^2+y^2+z^2)/1.4) + exp(-sqrt((x+2.6)^2+y^2+z^2)/1.4)";
look.preset = "Density";
look.density = "Fog";
look.density_of = "Square of f";
look.palette = "Ice and fire";
look.edges = 0;
scene.handles = false;
