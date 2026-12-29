// The states of hydrogen, one after the other.
new_scene();
clear();
let ball = add("Sphere");
ball.radius = 9;
look.preset = "Density";
look.density_of = "Square of f";
look.edges = 0;
scene.handles = false;

for n in 1..=4 {
    for l in 0..n {
        for m in 0..=l {
            // Those with a larger n are wider: about as n squared.
            scene.f = `hydrogen(${n}, ${l}, ${m}, ${4.5 / (n * (n + 1))})`;
            print(`n = ${n}, l = ${l}, m = ${m}`);
            wait(1);
        }
    }
}
