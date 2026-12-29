// The orbitals of hydrogen, with a corner cut out to see the shells inside.
new_scene();
clear();
let ball = add("Sphere").at(0, 0, 0);
ball.radius = 9;
let corner = add("Block");
corner.op = "Subtract";
corner.size_x = 10;
corner.size_y = 10;
corner.size_z = 10;
corner.at(5, -5, 5);
look.preset = "Density";
look.density_of = "Square of f";
look.points = 60000;
look.edges = 0;
scene.handles = false;

let letters = ["s", "p", "d", "f"];
for n in 1..=4 {
    print(`Shell ${n}`);
    for l in 0..n {
        for m in 0..=l {
            // Those with a larger n are wider: about as n squared.
            scene.f = `hydrogen(${n}, ${l}, ${m}, ${4.5 / (n * (n + 1))})`;
            print(`    ${n}${letters[l]}, m = ${m}`);
            wait(1.5);
        }
    }
}
