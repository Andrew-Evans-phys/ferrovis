// One slice after the other through a field.
new_scene();
clear();
let slice = add("Flat slice");
slice.z = -6;
look.preset = "Solid";

slice.move_to(0, 0, 6, 3);
slice.move_to(0, 0, 0, 1.5);
wait(0.5);

// Several things at once.
slice.glide(#{ tilt: 60, turn: 180 }, 3);
slice.glide(#{ tilt: 0, turn: 0 }, 1.5);
