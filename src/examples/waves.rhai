// Tries out functions with more and more waves.
new_scene();
for n in 1..=5 {
    scene.f = `sin(${n} x / 2) cos(${n} y / 2) + z / 8`;
    print(`${n}: ${scene.f}`);
    wait(1);
}
