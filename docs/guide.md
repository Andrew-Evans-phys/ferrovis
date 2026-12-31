# User guide

How to use Ferrovis, from the first function to a finished movie. For scripts and
the terminal see [Scripting](scripting.md), and for every setting with its limits
the [Reference](reference.md).

- [The window](#the-window)
- [Functions](#functions)
- [Shapes](#shapes)
- [Appearance](#appearance)
- [Density: points and fog](#density-points-and-fog)
- [Vector fields](#vector-fields)
- [Time](#time)
- [Exporting a GIF or an MP4](#exporting-a-gif-or-an-mp4)
- [Saving, and undo](#saving-and-undo)
- [Keyboard and mouse](#keyboard-and-mouse)
- [When something looks wrong](#when-something-looks-wrong)

## The window

![The window](images/window.jpg)

- **The bar at the top** has the Scene and Examples menus, the function `f`, and a
  clock if something changes with time.
- **The panel on the right** has the shapes and the appearance. What you need less
  often is under More in each part. Hold the pointer over a control to see what it
  does.
- **Scripting** opens the script editor and the terminal under the picture.

The quickest start is the Examples menu. Pick one, then change it: every example is
an ordinary scene.

## Functions

Type a function of `x`, `y`, `z` and `t` into the field at the top. Its value
decides the color at each place on the surface, from the low end of the palette to
the high end, with 0 in the middle. The lines are contours: `f` is the same all
along each one.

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

### The color range

Colors reach their ends at the value that 99% of the space around the shapes stays
below, so a single spike doesn't flatten the rest. It is measured when you change
the function, not when you move a shape, so a color keeps its meaning. For a
function that keeps growing, set it yourself: **Color range**, under Appearance,
More.

## Shapes

A function fills all of space. Shapes decide where you see it. Add blocks,
cylinders, spheres and slices with **Add shape**, and click one in the picture or in
the list to select it.

- **Squares** stretch the shape. Spheres and the sides of cylinders stay round:
  their squares set the radius.
- **The cross** moves it, and **the ring** turns it.

For a clean picture, untick **Handles** at the top of the panel. That hides these
and the thin guide lines. The white edges have a setting of their own: **Edges**,
under Appearance, More.

### Combining shapes

Each shape in the list joins the result of all the ones above it:

- **Union:** both.
- **Intersect:** only where they overlap.
- **Subtract:** the ones above, with this shape cut out.
- **Smooth** rounds the join (a quadratic smooth minimum). 0 is a sharp edge.

Move up and Move down (under More) change the order, which matters: cutting a hole
and then adding a shape is not the same as adding it first. Faint blue lines show where the
selected shape is, also when it only cuts. To select a shape that cuts, click
inside the hole it makes.

Flat slices have a surface but no inside. They can be added and cut, and
intersecting a solid with one leaves the cross-section, but they don't blend or
cut anything themselves.

## Appearance

The looks (River, Curvature, Solid, Wire, Cloud and Density) are starting points.
Each sets everything else under Appearance, where you can go on from there:

- **Palette:** twelve, any of them reversed. The bar below it is the picture's
  legend. Curvature, Ice and fire, and Cool to warm have a neutral middle, which
  suits functions where the sign matters. Cyclic has the same color at both
  ends, for angles such as `atan2(y, x)`.
- **Opacity**, separately for the surface, contours, contours hidden behind a
  surface, contours on the planes inside, and edges. "Fade at 0" makes the
  surface clearer where the function is near zero.
- **Contours:** their color, number and width.
- **Glow:** strength of the bloom.

## Density: points and fog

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
faint outskirts; less than 1 spreads it out. At 1 nothing changes, so with the
square that is the true probability. The number of points stays the same.

The number of points and their size are under More too, and the opacity of the
points or the fog. In scripts: `look.density = "Points"`,
`look.density_of = "Square of f"`, `look.density_power = 2`, `look.points`,
`look.point_size` and `look.point_opacity`.

Cut the shapes to look inside. Flat slices have no inside, so they stay empty.

## Vector fields

**Function** and **Vector field**, at the top of the panel, switch each on or off.
Tick both to see them together, such as `f` with its gradient.

The field is one of these:

- **Typed F:** three components that you type (x, y and z), in the same notation
  as `f`.
- **Gradient of f:** where `f` rises fastest, and how fast.
- **Curl of F:** the curl of the components that you typed. Its arrows lie along
  the axis that the field turns around.

What you see of it:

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

## Time

A function or field with `t` in it changes with time. **Play** starts the clock,
**Reset** sets it to 0, and you can drag or type `t`. Pulses along streamlines and
scripts have clocks of their own, so they move without it.

## Exporting a GIF or an MP4

**Export…** in the Scene menu makes a movie of the scene, seen from where you are
now, in the shape of the picture on screen. Handles and messages are not in it.

- **Format:** MP4 is smaller and has all colors, for talks and videos. A GIF plays
  by itself on web pages and in chats, but is several times as large and has at
  most 256 colors in each frame. MP4 needs macOS; elsewhere there is only GIF.
- **Height:** in pixels. The width follows from the shape of the picture, so make
  the window wider or narrower first if you need another shape.
- **Length:** up to 60 seconds.
- **Turn around the scene once:** the camera goes full circle. If nothing else
  moves, the movie repeats without a jump.
- **Run the script from its start:** plays the script in the editor for the movie.
  It starts from the scene in which you started it, and runs by the movie's clock,
  so the movie is smooth even if the script is slow on screen.
- **Let time run:** starts at the `t` on screen and goes on from there. Untick it to
  keep that moment.

You can go on working while it exports. The file goes to `Ferrovis/Exports` in your
home folder. In the terminal, `export Name` opens the same window.

A long GIF gets large, easily tens of megabytes. For a smaller one choose a height
of 480 and fewer seconds.

## Saving, and undo

The Scene menu saves the whole scene under a name, and lists the saved ones to
open. They are text files in the `Ferrovis` folder in your home folder, with one
setting per line. You can edit them: a mistake is reported with its line.

Undo is Cmd+Z and redo Shift+Cmd+Z (Ctrl on other systems). A drag, or typing a
formula, is one step. Opening a scene or starting a new one can be undone too.
Undo leaves the camera, the clock and the selection alone. While you type in a
field, it undoes the typing instead.

Everything is in the `Ferrovis` folder in your home folder: scenes in the folder
itself, scripts in `Scripts` and movies in `Exports`. A scene is a script too, so
**Edit as script** can turn any of them into the start of an animation.

## Keyboard and mouse

On Windows and Linux use Ctrl in place of Cmd.

| | |
| --- | --- |
| Drag | Look from another side |
| Right-drag, or Shift-drag | Move the picture |
| Scroll or pinch | Closer or farther |
| Double-click | Back to the first view |
| Click a shape | Select it |
| Cmd+Z, Shift+Cmd+Z | Undo, redo |
| Cmd+S | Save the scene, or the script if you are typing in it |
| Cmd+B | Show or hide the panel |
| Cmd+J | Show or hide the script editor and the terminal |
| Cmd+E | Edit the scene as a script |
| Cmd+Enter | Run the script |

## When something looks wrong

- **One flat color:** `f` hardly changes there compared with its range. Lower
  **Color range**, under Appearance, More.
- **Nothing on the surface:** `f` may be undefined there, such as the square root of
  a negative number. Or the opacity is 0.
- **No points, fog or arrows inside:** flat slices have no inside. A block thinner
  than 1.5 counts as one.
- **An empty picture:** double-click to reset the camera. If a shape is subtracted
  from everything, change how it joins.
- **"The curl is 0 everywhere":** that is the answer, not a fault. Fields such as the
  one of a charge have none.
- **Slow with many points or smooth joins:** these cost the most. Fewer points, or
  less smoothing, help.
