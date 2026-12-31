# How the code works

For those who want to change Ferrovis, or just to know how it is done. Every file
in `src` also starts with what it is for, and `cargo doc --open
--document-private-items` shows those texts as pages.

- [Building and testing](#building-and-testing)
- [From a formula to the screen](#from-a-formula-to-the-screen)
- [One list of settings](#one-list-of-settings)
- [How scripts run](#how-scripts-run)
- [How a movie is made](#how-a-movie-is-made)
- [Making the Mac app](#making-the-mac-app)
- [Checks and releases](#checks-and-releases)
- [The files](#the-files)
- [Common changes](#common-changes)

## Building and testing

```sh
cargo run                    # optimized enough to be smooth
cargo test
cargo fmt --check && cargo clippy --all-targets
cargo build --release        # makes target/release/ferrovis
```

`rust-toolchain.toml` picks the stable Rust with the formatter and the linter. Keep
`Cargo.lock`: egui and wgpu change their interfaces between versions, and the lock
file has the ones that this code was built with. `unsafe` code is forbidden in
`Cargo.toml`.

The libraries: **eframe** for the window (it brings egui for the controls and wgpu
for the GPU), **rhai** for scripts, and **gif** and **jpeg-encoder** for exports.

## From a formula to the screen

```text
shapes -> surfaces, cut or blended -> washes + contours -> triangles -> GPU + bloom
          scene.rs  mesh.rs           block.rs             draw.rs     stage.rs
          slicebox.rs  dual.rs        values.rs  expr.rs   camera.rs   stage.wgsl
```

A **wash** is the color on a surface.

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
- **Fog.** `f` is measured on a grid, with how much light reaches each place. The
  GPU walks through that along the ray of every pixel (`fog.rs`, `fs_fog` in
  `stage.wgsl`).

The renderer needs only some `Fn([f64; 3]) -> f64`. It doesn't know about formulas.

## One list of settings

`command.rs` has a list of everything that can be set: its name, label, help and
limits, and how to read and write it. The panel, saved scenes, the terminal,
scripts, completion, help and the [Reference](reference.md) all come from it.

`Document` in `document.rs` is a whole scene. Undo keeps copies of it, saving writes
it through the list, and a test (`everything_is_saved`) lists its fields one by one,
so that none can be forgotten.

## How scripts run

A script runs on a thread of its own, with its own copy of the scene. When it waits,
and when it ends, `Shared::exchange` brings its changes together with yours: only
what each side has changed since the last time is taken over (`change.rs`). So the
window never waits for a script, and you never see half a change.

`Host` in `script.rs` is what a script works with. It has one of three clocks:

- on screen, the real one;
- in tests and for opening scenes, none: waiting takes no time;
- for a movie, one that moves in even steps, and gives away a frame at each.

Scripts cannot reach files or the network. Rhai has nothing for it, and nothing here
adds it.

## How a movie is made

`export.rs` asks for the scene of each frame: from a script by the clock above, or
else the scene on screen with a later `t`. `Studio` then draws it with a renderer of
its own into a texture, and reads that back. It uses the same `Picture` and the same
shaders as the window, so the two can't differ.

`movie.rs` writes the file, with the frames encoded on several cores:

- **GIF:** each frame gets the 256 colors that suit it best.
- **MP4:** the frames go into a QuickTime movie of JPEG pictures, written by hand
  in `Mov`. `avconvert`, a part of macOS, turns it into H.264. That needs no video
  encoder in the app, but it is why MP4 is only there on macOS.

An unfinished file is hidden and called `.name.draft`. It gets its real name when it
is complete, and is removed if you cancel.

## Making the Mac app

```sh
package/mac.sh
```

This builds `Ferrovis.app`, and a zip of it to hand out, in `target/package`. The
version comes from `Cargo.toml`. It needs macOS 11 or later and is for the kind of Mac
it was built on; the script says how to build for both kinds.

`package/licenses.py` collects the license notices of every library that is built in,
which have to go with the app. It stops if it finds a license without a text.

The app has no Apple certificate, so macOS refuses to open a downloaded copy at first.
To open it anyway: try once, then go to System Settings, Privacy & Security, and
choose Open Anyway. A copy that you built yourself opens right away.

## Checks and releases

GitHub runs the formatter, the linter and the tests for every pull request, on Linux
and Windows (`.github/workflows/checks.yml`). While the repository is private, the Mac
is left out, because its minutes cost the most. To include it, start **Checks** by
hand under Actions. Once the repository is public, it is always included.

To release a version:

1. Set `version` in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, and
   merge that into `main`.
2. Tag it: `git switch main && git pull && git tag v0.1.0 && git push origin v0.1.0`.
3. GitHub tests it, builds the Mac app and makes a draft of the release
   (`.github/workflows/release.yml`). If the tag and `Cargo.toml` disagree, it stops.
4. Read the draft under Releases, download the zip and try it, then publish it.

## The files

| File | Job |
| --- | --- |
| `expr.rs` | typed text to a function |
| `document.rs` | everything in a scene; undo and redo |
| `values.rs` | what a document's texts mean: functions and their ranges |
| `command.rs` | every setting and action by name, with limits and help |
| `files.rs` | saving and opening scenes |
| `export.rs` | draws every frame of a movie, on a thread of its own |
| `movie.rs` | writes GIF and MP4 files |
| `script.rs` | runs scripts, and all that they can call |
| `change.rs` | joins your changes and a script's; tells a change as commands |
| `terminal.rs` | the terminal: short commands, completion, help |
| `editor.rs`, `examples/` | the script editor and its examples |
| `field.rs` | the examples, the value range |
| `vectors.rs` | vector fields: arrows, streamlines, divergence, curl |
| `density.rs` | f as points |
| `fog.rs` | f as fog, on a grid that the GPU walks through |
| `waves.rs` | spherical harmonics and hydrogen states |
| `fade.rs` | lets arrows and streamlines come and go gradually (`TIME`) |
| `style.rs` | palettes, looks and opacities |
| `block.rs` | paints the shapes |
| `scene.rs` | combines the shapes |
| `slicebox.rs` | one shape: surfaces, distances, limits |
| `surface.rs` | flat, disc, tube and ball surfaces |
| `mesh.rs` | cutting meshes, contour lines on them |
| `dual.rs` | the surface of smooth joins |
| `parallel.rs` | spreads work over the cores |
| `camera.rs` | orbit camera and projection |
| `draw.rs` | meshes and lines to triangles on screen |
| `handles.rs` | drag handles and guide lines |
| `panel.rs` | the panel on the right |
| `stage.rs`, `stage.wgsl` | GPU drawing and bloom |
| `palette.rs` | colors |
| `main.rs` | window, controls, mouse |

## Common changes

**A setting**

1. Add the field to `Document`, or to `Style`, `Vectors` or `Part`.
2. Add a line to `SETTINGS` or `SHAPE` in `command.rs`: name, label, help, limits.
3. Show it in the panel: `control(ui, SETTINGS, "look.shine", d)` in `panel.rs`.
4. Run `UPDATE_REFERENCE=1 cargo test reference`, which writes it into the
   Reference.

It is then saved, and undone, by itself. If step 2 is forgotten, the tests say so:
`everything_is_saved` lists every field there is. The terminal and scripts have it
at once too, with its help and completion.

**An example:** add a function to `EXAMPLES` in `src/field.rs`. Scenes are in
`src/examples/scenes` and listed in `src/files.rs`; one that you saved in the app
will do. Scripts are in `src/examples` and listed in `src/editor.rs`. Tests run all
of them.

**A look or a palette:** add it to `Style::PRESETS` or `PALETTES` in `style.rs`. The
app starts with `Style::RIVER`, set in `document.rs`.

**Finer detail:** raise `CELLS` in `surface.rs`, and `CUBES` in `dual.rs` for smooth
joins. The cost grows with the square of each.

**The size of the world:** `REACH`, `MOVE_LIMIT`, `THIN` and the presets in
`slicebox.rs`, and the camera's `distance` in `camera.rs`.

**The icon:** `icon/icon.py` draws `icon/icon.png` for the window and `icon/icon.icns`
for the Mac app.

## Where it comes from

Ferrovis began as the slicing block of ferrodesic, an app about black holes. The
bloom, the camera and the first two palettes still come from there.
