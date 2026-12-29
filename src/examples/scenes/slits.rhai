// Waves from two slits at the left. More points: more particles arrive there.
clear();
let box = add("Block");
box.size_x = 14;
box.size_y = 14;
box.size_z = 3;
// How far it is from each slit.
let a = "sqrt((x+8)^2 + (y-1.5)^2)";
let b = "sqrt((x+8)^2 + (y+1.5)^2)";
scene.f = `1/${a}^2 + 1/${b}^2 + 2cos(4(${a} - ${b}))/(${a} ${b})`;
look.preset = "Density";
look.palette = "Plasma";
look.points = 80000;
scene.handles = false;
