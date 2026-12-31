# Ferrovis

Type a function of x, y, z and time, and see it in three dimensions: on blocks,
spheres and cylinders that you can cut and combine, as a cloud of points or fog, or
as a vector field with its arrows and streamlines.

![A gyroid on a block, with a ball cut out](docs/images/window.jpg)

- **Functions** with contours and twelve palettes, including spherical harmonics and
  the states of hydrogen
- **Densities** as points or fog, for wave functions and anything else that fills
  space
- **Vector fields:** arrows, flowing streamlines, gradient, divergence and curl
- **Shapes** to stretch, turn, cut out of each other and melt together
- **Scripts** for animations, with a built-in editor and a terminal
- **Export** to MP4 and GIF
- Dozens of **examples** to start from

![A state of hydrogen, a smoke ring, four charges, a molecular bond, a Chmutov surface and an onion](docs/images/gallery.jpg)

## Install

There is no download yet. To build it, install Rust from <https://rustup.rs>, then:

```sh
cargo run --release --locked
```

The first build takes a while, later ones only seconds. On a Mac, `package/mac.sh`
makes an app for the Applications folder, in `target/package`.

Ferrovis is made and tested on macOS. Windows and Linux are untested, and have no MP4
export.

## First steps

1. Pick something from the **Examples** menu.
2. Drag to look around it, and scroll to come closer.
3. Change the function at the top: try `sin(x) cos(y) + z/4`.
4. Drag the blue squares to stretch the shape, and the cross to move it.
5. Choose **Export…** in the **Scene** menu to make a movie of it.

## Documentation

- **[User guide](docs/guide.md):** everything in the window
- **[Scripting](docs/scripting.md):** animations, and the terminal
- **[Reference](docs/reference.md):** every setting, function and command
- **[How the code works](docs/code.md):** for changing it

## License

[MIT](LICENSE)
