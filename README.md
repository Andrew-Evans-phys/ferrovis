# Ferrovis

Type any function f(x, y, z, t) and see it on boxes, cylinders and spheres
that you can stretch, move, turn and combine. Built from the block starter, which is the slicing
block from ferrodesic's Curvature and River tabs. Two dependencies: eframe,
which brings egui and wgpu, and rhai, which runs scripts.

![A sphere cut out of a block, in the River look](looks.png)

## Run it

Install Rust from <https://rustup.rs> if this machine doesn't have it, then:

```sh
cargo run                    # the first build takes longer
cargo run -- "sin(x*y) + z"  # start with a function
cargo test
```

Keep `Cargo.lock`: egui and wgpu change their APIs between versions, and the
lock file pins the ones this code was built against (egui 0.38.1).

Drag: orbit. Right-drag or Shift-drag: pan. Scroll: zoom. Double-click: reset
the camera. Click a shape to select it. Squares stretch it, the cross moves it,
the ring turns it. Spheres and the sides of cylinders stay round: their squares
set the radius.

The bar at the top has the function, and an Examples menu with functions,
scenes and scripts. If something changes with time, it has the clock too. The panel on
the right has everything else, with the finer settings under "More". Hold the
pointer over a control to see what it does.

## Saving, and undo

The Scene menu saves the whole scene under a name, and lists the saved ones to
open. They are text files in the `Ferrovis` folder in your home folder, with one
setting per line. You can edit them: a mistake is reported with its line.

Undo is Cmd+Z and redo Shift+Cmd+Z (Ctrl on other systems). A drag, or typing a
formula, is one step. Opening a scene or starting a new one can be undone too.
Undo leaves the camera, the clock and the selection alone. While you type in a
field, it undoes the typing instead.

## The terminal

The Scripting button or Cmd+J opens it, with the script editor to its left. Drag
the border between them to give one more room. It takes short commands:

```
add sphere at 3 0 2 radius 2 op subtract
look glow 2
s2 move_to 0 0 0 1.5
f = x^2 - y
undo
```

It also takes scripts in [Rhai](https://rhai.rs), a small language for programs
like this one, and remembers your variables: `let b = add("Sphere"); b.x = 3;`.

- Tab completes, and the up arrow brings back earlier lines.
- `help` lists everything; `help look`, `help shape` and `help animate` say more.
- `look` or `s2` alone shows those settings as they are.
- What you change in the panel appears as the command for it, to copy.

## Scripts

**Edit as script** in the Scene menu, or Cmd+E, writes the scene on screen into a new
script with all of its settings under headings, to go on from there in code. A script of your own
that you have not saved is asked about first.

The editor is beside the terminal. Cmd+Enter runs the script, a mistake is marked
on its line, and what the script prints appears in the terminal. The Examples menu has eight scripts to start from. Your own are
kept in `Ferrovis/Scripts`, and the functions in them can be used in the terminal
and in other scripts.

```rust
let ball = add("Sphere");
ball.op = "Subtract";
ball.move_to(3, 0, 2, 1.5);              // smoothly, in 1.5 seconds
look.glide(#{ glow: 2, opacity: 1 }, 1); // several numbers at once
wait(0.5);

fn frame(t) {                            // on every frame, until you stop it
    ball.x = 3 * cos(t);                 // it can use the variables above
}
```

- A script runs beside the picture, so you can go on working, and stop it at any
  time. Undo takes back the whole run.
- Changes appear when the script waits or ends. If it fails, those that had not
  appeared yet are dropped.
- `new_scene()` starts over with one block and every setting as in a new scene, so
  that a script does the same whatever was there before. `clear()` removes only
  the shapes.
- A position can be a list: `ball.move_to([3, 0, 2], 1.5)`, `ball.at(p)`, or
  `ball.position = other.position`.
- Only `frame` sees the variables of the script. Pass other functions what they
  need: `fn grow(shape, by) { shape.radius += by; }`.
- Formulas stay in quotes: `scene.f = "sin(x)"`.
- Scripts cannot reach files or the network.

## Combining shapes

The panel lists the shapes. Each one joins the result of all the
ones above it:

- **Union:** both.
- **Intersect:** only where they overlap.
- **Subtract:** the ones above, with this shape cut out.
- **Smooth** rounds the join (a quadratic smooth minimum). 0 is a sharp edge.

Move up and Move down (under More) change the order, which matters: cutting a hole and then adding a
shape is not the same as adding it first. Faint blue lines show where the
selected shape is, also when it only cuts. To select a shape that cuts, click
inside the hole it makes.

Flat slices have a surface but no inside. They can be added and cut, and
intersecting a solid with one leaves the cross-section, but they don't blend or
cut anything themselves.

## Vector fields

**Function** and **Vector field**, at the top of the panel, switch each on or off.
Tick both to see them together, such as `f` with its gradient. An example takes the
place of what is shown, and never switches on both by itself.
In scripts the switches are `scene.function` and `vectors.on`.

The Panel button or Cmd+B hides the panel, to give the picture all the room.

For a clean picture, untick **Handles** next to them. That hides the points for
dragging and the thin guide lines; in scripts it is `scene.handles = false`. The
white edges have their own setting: **Edges** under Appearance, More.

The field is one of these:

- **Typed F:** three components that you type (x, y and z), in the same notation
  as `f`.
- **Gradient of f:** where `f` rises fastest, and how fast.
- **Curl of F:** the curl of the components that you typed. Its arrows lie along
  the axis that the field turns around.

- **Inside** and **On surface** each take arrows, streamlines or nothing, so the
  two can be combined. On the surface, arrows start there and point where the
  field does; streamlines follow the part of the field that lies in it, and end
  at sharp edges. Flat slices have no inside: with nothing on the surface, what
  is set for Inside goes there.
- **Surface color** shows nothing, `f`, or the strength, the divergence or the
  size of the curl of the field. With Curl of F, divergence and curl are still
  those of F, so you can compare. With Gradient of f, the divergence is the
  Laplacian of `f`. With Nothing, you look straight into the shapes.
- If a divergence or curl is 0 everywhere, the picture says so.
- **Animate flow:** pulses run along the streamlines, faster where the field is
  stronger.
- **By strength** (under More): at 0 all arrows are equally long, at 1 their
  length is proportional to the strength. Colors show the strength in any case.

Arrows and streamlines on the surface belong to their shape and move with it.
Those inside stay where they are in space. Near an edge they fade.

Colors reach their end at the strength that 99% of the space within 5 of the
origin stays below. Divergence, curl and gradient are computed numerically, so
expect small errors where a function changes abruptly.

## Appearance

The looks (River, Curvature, Solid, Wire, Cloud, Density) are starting points. Each sets
everything else under Appearance, where you can go on from there:

- **Palette:** twelve, any of them reversed. The bar below it is the picture's
  legend. Curvature, Ice and fire, and Cool to warm have a neutral middle, which
  suits functions where the sign matters. Cyclic has the same color at both
  ends, for angles such as `atan2(y, x)`.
- **Opacity**, separately for the surface, contours, contours hidden behind a
  surface, contours on the planes inside, and edges. "Fade at 0" makes the
  surface clearer where the function is near zero.
- **Contours:** their color, number and width.
- **Glow:** strength of the bloom.
- **Density** fills the shapes with `f`, see below.

## Density

**Density**, under Appearance, shows `f` throughout the shapes and not only on
their surface. The look called Density switches it on and the surface off.

- **Points:** the chance of a point is proportional to the strength of `f`
  there, the way the electron in an atom is usually drawn.
- **Fog:** a cloud that is thicker where `f` is stronger, with light from above, so
  that it has bright and dark sides and shadows. It is nearly as thick as it gets
  where the strongest two fifths of `f` are.

Under More, **By** chooses what counts as strength: the size of `f`, or its
square. For a wave function choose the square, which is the probability. The color
still shows the sign.

**Power** raises that strength to a power, which sets how far the density
spreads. More than 1 draws it together where `f` is strongest and clears away the
faint outskirts; less than 1 spreads it out. At 1 it is the true probability. The
number of points stays the same.

The number of points and their size are under More too, and the opacity of the
points or the fog. In scripts: `look.density = "Points"`,
`look.density_of = "Square of f"`, `look.density_power = 2`, `look.points`,
`look.point_size` and `look.point_opacity`.

Cut the shapes to look inside. Flat slices have no inside, so they stay empty.

## What you can type

- **Variables:** `x`, `y`, `z` (up), `t` (time), and `r`, the distance from
  the origin. The box can reach 11 units from the origin.
- **Constants:** `pi`, `tau`, `e`.
- **Operators:** `+ - * / ^`. The `*` is optional: `2x sin(y)`, `xy`.
  `-x^2` is −(x²), and `1/2x` is (1/2)·x.
- **One value:** `sin cos tan asin acos atan sinh cosh tanh exp ln log log2
  sqrt cbrt abs sign step floor ceil round gauss`. `log` is base 10, `step(a)`
  is 1 from a = 0 up and 0 below, `gauss(a)` is exp(−a²).
- **Two values:** `min max mod atan2 pow`.
- **Spherical harmonics:** `ylm(l, m)`, the real ones: m > 0 goes with cos(mφ)
  and m < 0 with sin(|m|φ). They depend only on the direction from the origin.
- **Hydrogen:** `hydrogen(n, l, m, a)`, the wave function with Bohr radius `a`,
  which is 1 if you leave it out. A state reaches out to about 2n²a, so with a
  larger `n` choose a smaller `a`.

The numbers in the last two have to be constants, with `l` and `n` up to 12.

While the text has a mistake, the message says what is wrong and the last
working function stays on screen. Undefined values (1/0, the square root of a
negative) are left blank.

To add an example function, add a line to `EXAMPLES` in `src/field.rs`. The other
examples, from wave functions to vector fields, are whole scenes in
`src/examples/scenes`, listed in `src/files.rs`; a scene you saved will do.

## How it works

```text
shapes -> surfaces, cut or blended -> washes + contours -> triangles -> GPU + bloom
          scene.rs  mesh.rs           block.rs             draw.rs     stage.rs
          slicebox.rs  dual.rs        field.rs  expr.rs    camera.rs   stage.wgsl
```

- **Text.** It is parsed once per edit into a short stack program (`expr.rs`),
  because one redraw evaluates the function about a hundred thousand times.
- **Shapes.** Each shape has surfaces of its own and says how far any point is
  from it. Combining shapes combines those distances: minimum for a union,
  maximum for an intersection.
- **Sharp joins** are exact. Every surface is cut where the combined distance
  says it is no longer on the outside (`scene.rs`, `mesh.rs`).
- **Smooth joins** have a surface with no formula. `dual.rs` finds it on a grid
  of 96 cubes along the longest side, by dual contouring, which keeps the
  remaining edges sharp. Details thinner than a cube get ragged.
- **Wash.** The function is evaluated at every vertex, and the GPU blends the
  colors between them.
- **Contours.** Marching triangles finds the lines where f equals each level.
- **Depth.** The GPU keeps the nearest wash at each pixel. Lines are drawn
  twice: faintly where a wash is in front, which gives the see-through effect,
  and brightly where none is.
- **Caching.** Moving the camera only projects again. Time and the function
  also repaint, and only a changed shape rebuilds the surface.
- **Density.** Space is divided into cells, each with a fixed series of places at
  increasing heights. A point is there while `f`, times a constant, is above its
  height. So points keep their places while a shape moves, and come and go one by
  one when `f` changes with time (`density.rs`).
- **Bloom.** The picture is drawn offscreen. What is brighter than 27% is
  blurred at two sizes and added back. Pale lines on a dark wash glow, and the
  wash mostly doesn't.

| File | Job | Compared with ferrodesic |
| --- | --- | --- |
| `expr.rs` | typed text to a function | new |
| `document.rs` | everything in a scene; undo and redo | new |
| `command.rs` | every setting and action by name, with limits and help | new |
| `files.rs` | saving and opening scenes | new |
| `script.rs` | runs scripts, and all that they can call | new |
| `change.rs` | joins your changes and a script's; tells a change as commands | new |
| `terminal.rs` | the terminal: short commands, completion, help | new |
| `editor.rs`, `examples/` | the script editor and its examples | new |
| `field.rs` | the examples, the value range | new |
| `vectors.rs` | vector fields: arrows, streamlines, divergence, curl | new |
| `density.rs` | f as points | new |
| `fog.rs` | f as fog, on a grid that the GPU walks through | new |
| `waves.rs` | spherical harmonics and hydrogen states | new |
| `fade.rs` | lets arrows and streamlines come and go gradually (`TIME`) | new |
| `style.rs` | palettes, looks and opacities | new; first two palettes from `curvature.rs`, `kerr.rs`, `river.rs` |
| `block.rs` | paints the shapes | new; condensed from the scene functions |
| `scene.rs` | combines the shapes | new |
| `slicebox.rs` | one shape: surfaces, distances, limits | physics removed; round shapes new |
| `surface.rs` | flat, disc, tube and ball surfaces | new |
| `mesh.rs` | cutting meshes, contour lines on them | new; joins lines as in `kerr.rs` |
| `dual.rs` | the surface of smooth joins | new |
| `parallel.rs` | spreads work over the cores | new |
| `camera.rs` | orbit camera and projection | black hole parts removed |
| `draw.rs` | meshes and lines to triangles on screen | new |
| `handles.rs` | drag handles and guide lines | guide lines new |
| `panel.rs` | the panel on the right | new |
| `stage.rs`, `stage.wgsl` | GPU drawing and bloom | depth added; image export removed; submits its own commands, so a covered window doesn't leave the picture blank |
| `palette.rs` | colors | shortened |
| `main.rs` | window, controls, mouse | new |

The biggest change: in ferrodesic a wash is an enum with one case per physics
field (`Wash::Beta`, `Wash::Kretschmann`). Here it is any
`Fn([f64; 3]) -> f64`, so a new function needs no change to the renderer.

## Adding a setting

1. Add the field to `Document`, or to `Style`, `Vectors` or `Part`.
2. Add a line to `SETTINGS` or `SHAPE` in `command.rs`: name, label, help, limits.
3. Show it in the panel: `control(ui, SETTINGS, "look.shine", d)` in `panel.rs`.

It is then saved, and undone, by itself. If step 2 is forgotten, the tests say so:
`everything_is_saved` lists every field there is. The terminal and scripts have it
at once too, with its help and completion.

## Things to change first

- **The look:** add palettes to `PALETTES` and looks to `Style::PRESETS`, both
  in `style.rs`. The app starts with `Style::RIVER`, set in `main.rs`.
- **Fine detail:** raise `CELLS` in `surface.rs`, and `CUBES` in `dual.rs` for
  smooth joins. Cost grows with the square of each.
- **Value range:** `Scale::measure` samples the function when it changes, over
  the whole reach of the box, and at five moments if it uses `t`. Colors
  therefore keep their meaning while you drag the box. A function that keeps
  growing needs a range you set: drag or click "Color range" under
  Appearance, More. The colors
  are symmetric about zero.
- **Size of the world:** `REACH`, `MOVE_LIMIT`, `THIN` and the presets in
  `slicebox.rs`, and the camera's `distance` in `camera.rs`.

## Left out on purpose

Look in ferrodesic if you want them: contour labels (`contour_labels` in the
app's `curvature.rs`), reading the value under the pointer (`pick_face` in the
scene's `curvature.rs`), solid objects that hide what is behind them (`Hole3`),
the draw-on animations (`anim.rs`), and saving images (`render_to_rgba` in the
render crate's `stage.rs`).
