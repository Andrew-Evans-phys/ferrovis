// Scans something hidden with a slice, the way a hospital scanner does.
new_scene();
clear();
let slice = add("Flat slice").at(0, 0, -7);
slice.size_x = 14;
slice.size_y = 14;
scene.f = "hydrogen(4, 3, 2, 0.225)";
look.preset = "Solid";
look.palette = "Ice and fire";
look.edges = 0.4;
scene.handles = false;

print("What is hidden here? Scanning from the bottom to the top");
slice.move_to(0, 0, 7, 6);
print("Once more, tilted");
slice.move_to(0, 0, 0, 1.5);
// Several things at once.
slice.glide(#{ tilt: 90, turn: 180 }, 5);
wait(0.5);

print("It was an orbital of hydrogen, with eight lobes");
clear();
let ball = add("Sphere").at(0, 0, 0);
ball.radius = 9;
look.preset = "Density";
look.density_of = "Square of f";
look.points = 60000;
look.edges = 0;
camera.glide(#{ yaw: camera.yaw + 90 }, 5);
