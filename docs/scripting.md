# Scripting

Everything in the panel can also be done in words: one command at a time in the
terminal, or as a script that moves things. Both use
[Rhai](https://rhai.rs/book/), a small language made for this. The
[Reference](reference.md) lists every setting and function.

![Two balls circle an onion and bite into it](images/orbit.gif)

- [A first script](#a-first-script)
- [The terminal](#the-terminal)
- [The script editor](#the-script-editor)
- [Shapes](#shapes)
- [Settings](#settings)
- [Movement](#movement)
- [Rhai in short](#rhai-in-short)
- [Good to know](#good-to-know)

## A first script

Open **Scripting** (Cmd+J), type this into the editor on the left, and press
Cmd+Enter:

```rust
new_scene();
scene.f = "sin(x) cos(y) + z/4";
scene.handles = false;

let ball = add("Sphere").at(0, 0, 4);
ball.radius = 4;
ball.op = "Subtract";

fn frame(t) {
    ball.x = 4 * cos(t);
    ball.y = 4 * sin(t);
}
```

The first part sets the scene. `frame` then runs on every frame, with the seconds
since the start, until you press Stop. To make a movie of it, choose Export… in the
Scene menu while it runs.

The Examples menu has eight more to read and change.

## The terminal

It is beside the editor. Drag the border between them to give one more room. It
takes short commands:

```
add sphere at 3 0 2 radius 2 op subtract
look glow 2
s2 move_to 0 0 0 1.5
f = x^2 - y
undo
```

It takes lines of script too, and remembers your variables:
`let b = add("Sphere"); b.x = 3;`.

- Tab completes, and the up arrow brings back earlier lines.
- `help` lists everything; `help look`, `help shape` and `help animate` say more.
- `look` or `s2` alone shows those settings as they are.
- What you change in the panel appears as the command for it, to copy.

## The script editor

Cmd+Enter runs the script. A mistake is marked on its line, and what the script
prints appears in the terminal. Scripts that you save are kept in
`Ferrovis/Scripts`, and the functions in them can be used in the terminal and in
other scripts.

**Edit as script** in the Scene menu, or Cmd+E, writes the scene on screen into
a new script, with all of its settings under headings, to go on from there in code.
If your own script has changes that are not saved, you are asked first.

## Shapes

`add` makes a shape and gives it back, to keep in a variable. The kinds are Block,
Cylinder, Sphere, Flat slice and Upright slice.

```rust
let a = add("Block").at(3, 0, 0);
a.size_x = 2;
a.op = "Union";
a.smooth = 1.5;              // melts into the shapes above it
let b = a.copy();
b.at([-3, 0, 0]);            // a list works too
b.position = a.position;
a.remove();
```

Shapes that are there already are `s1`, `s2` and so on, in the order of the list, or
`shape(n)` with a number that you work out. `shapes()` gives all of them.

A new shape may not be where you expect it: give it a place with `at`.

## Settings

They are in four groups, `scene`, `look`, `vectors` and `camera`, and have the names
that the terminal shows when you change something in the panel. So to find out how
something is called, do it by hand and read the line.

```rust
scene.f = "x y - z";
scene.range = 5;
look.preset = "Solid";       // first the look, then what differs from it
look.palette = "Plasma";
look.density = "Points";
vectors.on = true;
vectors.source = "Gradient of f";
vectors.inside = "Arrows";
camera.distance = 20;
```

## Movement

There are three ways, from simple to free:

```rust
// 1. Go there smoothly. Each waits until it is done.
ball.move_to(3, 0, 2, 1.5);                    // in 1.5 seconds
ball.glide(#{ radius: 2, z: 1 }, 1);           // several numbers at once
look.glide(#{ glow: 2, opacity: 1 }, 1);       // settings can do it too

// 2. Anything, for a while: k goes from 0 to 1 in 2 seconds.
animate(2, |k| {
    ball.radius = 2 + k;
    camera.yaw = 360 * k;
});

// 3. Without an end: t is the seconds since the start.
fn frame(t) {
    ball.x = 3 * cos(t);
}
```

`wait(0.5)` shows what has changed so far and waits. For functions with a `t`, set
`scene.playing = true`.

## Rhai in short

```rust
let n = 3;                              // a variable
let list = [1, 2, 3];                   // list[0] is 1
for i in 0..5 { print(i); }             // 0 to 4
if n > 2 { print("big"); } else { print("small"); }
fn double(x) { 2 * x }                  // a function; the last value is its result
print(`n is ${n}`);                     // a number inside a text
```

## Good to know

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
