# Function viewer

Type any function f(x, y, z, t) and see it on a box, cylinder or sphere that
you can stretch, move and turn. Built from the block starter, which is the slicing
block from ferrodesic's Curvature and River tabs. One dependency (eframe,
which brings egui and wgpu).

![The gyroid in the River look](looks.png)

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
the camera. Squares stretch the shape, the cross moves it, the ring turns it.
Spheres and the sides of cylinders stay round: their squares set the radius.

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

To add an example button, add a line to `EXAMPLES` in `src/field.rs`.

## How it works

```text
text -> f(x, y, z, t) -> surfaces         -> washes + contours -> 2D shapes -> triangles -> GPU + bloom
expr.rs   field.rs        slicebox.rs         block.rs             draw.rs      stage.rs     stage.wgsl
                                              contour.rs           camera.rs
```

- **Text.** It is parsed once per edit into a short stack program (`expr.rs`),
  because one redraw evaluates the function about a hundred thousand times.
- **Surfaces.** Each is a rectangle of parameters (u, v) bent into place, so
  one piece of code draws flat faces, discs, cylinder sides and spheres. To add
  a convex shape, add a `Solid` in `slicebox.rs` and list its surfaces.
- **Wash.** Each face towards you is a 48 × 48 mesh, or 96 around a curve. The function is
  evaluated at every vertex, and the GPU blends the colours between them.
- **Contours.** Marching squares finds the lines where f equals each level.
  Faces turned away get the same lines, faintly, which gives the see-through
  effect.
- **No depth buffer.** The shapes are convex, so the parts towards you never
  overlap on screen. Washes first, lines on top is always the right order.
- **Bloom.** The picture is drawn offscreen. What is brighter than 27% is
  blurred at two sizes and added back. Pale lines on a dark wash glow, and the
  wash mostly doesn't.

| File | Job | Compared with ferrodesic |
| --- | --- | --- |
| `expr.rs` | typed text to a function | new |
| `field.rs` | the examples, the value range, the colours | new; colours from `curvature.rs`, `kerr.rs`, `river.rs` |
| `block.rs` | puts the block together; the two looks | new; condensed from the scene functions |
| `slicebox.rs` | the box, cylinder and sphere, and their limits | physics removed; round shapes new |
| `surface.rs` | flat, disc, tube and ball surfaces | new |
| `contour.rs` | marching squares | copied from `kerr.rs` |
| `camera.rs` | orbit camera and projection | black hole parts removed |
| `draw.rs` | 3D lines and washed surfaces to 2D shapes | rewritten without hiding behind the hole |
| `handles.rs` | drag handles | nearly unchanged |
| `stage.rs`, `stage.wgsl` | GPU drawing and bloom | image export removed; submits its own commands, so a covered window doesn't leave the block blank |
| `palette.rs` | colours | shortened |
| `main.rs` | window, controls, mouse | new |

The biggest change: in ferrodesic a wash is an enum with one case per physics
field (`Wash::Beta`, `Wash::Kretschmann`). Here it is any
`Fn([f64; 3]) -> f64`, so a new function needs no change to the renderer.

## Things to change first

- **The look:** `Look` in `block.rs` sets wash opacity, number of contours and
  line widths. Functions with many ups and downs need fewer contours.
- **Fine detail:** raise `WASH_CELLS` and `CONTOUR_CELLS` in `block.rs`. Cost
  grows with the square of each.
- **Value range:** `Scale::measure` samples the function when it changes, over
  the whole reach of the box, and at five moments if it uses `t`. Colours
  therefore keep their meaning while you drag the box. A function that keeps
  growing needs a range you set: drag or click the "Colours" value. The colours
  are symmetric about zero.
- **Size of the world:** `REACH`, `MOVE_LIMIT`, `THIN` and the presets in
  `slicebox.rs`, and the camera's `distance` in `camera.rs`.

## Left out on purpose

Look in ferrodesic if you want them: contour labels (`contour_labels` in the
app's `curvature.rs`), reading the value under the pointer (`pick_face` in the
scene's `curvature.rs`), solid objects that hide what is behind them (`Hole3`),
the draw-on animations (`anim.rs`), and saving images (`render_to_rgba` in the
render crate's `stage.rs`).
