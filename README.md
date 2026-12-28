# Ferrovis

Type any function f(x, y, z, t) and see it on boxes, cylinders and spheres
that you can stretch, move, turn and combine. Built from the block starter, which is the slicing
block from ferrodesic's Curvature and River tabs. One dependency (eframe,
which brings egui and wgpu).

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

The bar at the top has the function, and an Examples menu with functions and
vector fields. If something changes with time, it has the clock too. The panel on
the right has everything else, with the finer settings under "More". Hold the
pointer over a control to see what it does.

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

Tick **Vector field** in the panel, or pick one from the Examples menu. The field
is either three components that you type (x, y and z), in the same notation as
`f`, or the gradient of `f`.

- **Inside** and **On surface** each take arrows, streamlines or nothing, so the
  two can be combined. On the surface, arrows start there and point where the
  field does; streamlines follow the part of the field that lies in it, and end
  at sharp edges. Flat slices have no inside: with nothing on the surface, what
  is set for Inside goes there.
- **Surface color** shows nothing, `f`, or the field's strength, divergence or
  curl (its size). With Nothing, you look straight into the shapes.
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

The looks (River, Curvature, Solid, Wire, Cloud) are starting points. Each sets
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

While the text has a mistake, the message says what is wrong and the last
working function stays on screen. Undefined values (1/0, the square root of a
negative) are left blank.

To add an example, add a line to `EXAMPLES` in `src/field.rs` or
`src/vectors.rs`.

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
- **Bloom.** The picture is drawn offscreen. What is brighter than 27% is
  blurred at two sizes and added back. Pale lines on a dark wash glow, and the
  wash mostly doesn't.

| File | Job | Compared with ferrodesic |
| --- | --- | --- |
| `expr.rs` | typed text to a function | new |
| `field.rs` | the examples, the value range | new |
| `vectors.rs` | vector fields: arrows, streamlines, divergence, curl | new |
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
