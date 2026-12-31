# Reference

Every setting, function and command. This page is made from the same lists as the
app's own help, so it is complete. In the terminal, `help look` or `help animate`
shows the same.

Settings can be set in a script (`look.glow = 2;`) or in the terminal
(`look glow 2`). Texts and formulas go in quotes in a script.

## scene

| Setting | Values | What it does |
| --- | --- | --- |
| `scene.f` | a formula in quotes | The function f(x, y, z, t) |
| `scene.range` | from 0.000000001 | The value at the ends of the palette |
| `scene.auto_range` | true or false | Measure the color range |
| `scene.time` | any number | The time t |
| `scene.playing` | true or false | Let time pass |
| `scene.function` | true or false | Color the surface by f. Turned off without a vector field, the field comes on |
| `scene.handles` | true or false | Draw the points for dragging the selected shape, and its guide lines |
| `scene.selected` | 1 to 8, whole | The shape that has the handles, counted from 1 |

## vectors

| Setting | Values | What it does |
| --- | --- | --- |
| `vectors.x` | a formula in quotes | The x component of F |
| `vectors.y` | a formula in quotes | The y component of F |
| `vectors.z` | a formula in quotes | The z component of F |
| `vectors.on` | true or false | Draw a vector field |
| `vectors.source` | Typed F, Gradient of f, Curl of F | Three typed components, their curl, or the gradient of f |
| `vectors.inside` | Nothing, Arrows, Streamlines | What to draw throughout the shapes |
| `vectors.surface` | Nothing, Arrows, Streamlines | What to draw on the surface of the shapes |
| `vectors.color` | Nothing, f, Strength, Divergence, Curl | What the surface shows: nothing, f, the strength of what is drawn, or the divergence of F or the size of its curl. With the gradient, F is the gradient |
| `vectors.flow` | true or false | Pulses run along the lines, faster where the field is stronger |
| `vectors.spacing` | 0.5 to 4 | Between arrows, or between the starts of streamlines |
| `vectors.arrow_size` | 0.2 to 3 | Length of the longest arrows |
| `vectors.by_strength` | 0 to 1 | 0: all arrows equally long. 1: length is proportional to strength |
| `vectors.line_length` | 2 to 80 | Of the longest streamlines |
| `vectors.width` | 0.5 to 6 | Of arrows and streamlines |
| `vectors.opacity` | 0 to 1 | Inside a shape, the surface's own opacity dims them too |
| `vectors.palette` | River, Curvature, Viridis, Magma, Inferno, Plasma, Cividis, Ice and fire, Cool to warm, Neon, Cyclic, Gray | Colors from weak to strong |

## look

| Setting | Values | What it does |
| --- | --- | --- |
| `look.preset` | River, Curvature, Solid, Wire, Cloud, Density | Sets everything else about the look |
| `look.palette` | River, Curvature, Viridis, Magma, Inferno, Plasma, Cividis, Ice and fire, Cool to warm, Neon, Cyclic, Gray | Colors from low to high |
| `look.reversed` | true or false | Swap the ends of the palette |
| `look.opacity` | 0 to 1 | 0 is clear, 100% is solid |
| `look.fade` | 0 to 1 | Make the surface clearer where the function is near zero |
| `look.contours` | 0 to 1 | Opacity of contours in plain view |
| `look.hidden` | 0 to 1 | Opacity of contours behind a surface |
| `look.inner` | 0 to 1 | Opacity of contours on the planes through the origin, inside the shapes |
| `look.edges` | 0 to 1 | Opacity of the edges and outlines of the shapes |
| `look.ink` | Palette, Pale, White, Black | Color of the contours |
| `look.contour_count` | 0 to 12, whole | Contours on each side of 0 |
| `look.line_width` | 0.5 to 5 | Width of the contours |
| `look.glow` | 0 to 3 | Strength of the glow around bright lines |
| `look.density` | Off, Points, Fog | Fill the shapes with f: points, more where f is stronger, or fog, thicker there |
| `look.density_of` | Size of f, Square of f | How f counts: its size, or its square, which for a wave function is the probability |
| `look.density_power` | 0.2 to 8 | The strength is raised to this: more than 1 draws the density together where f is strongest, less than 1 spreads it |
| `look.points` | 1000 to 200000, whole | How many points; fog has none |
| `look.point_size` | 0.3 to 5 | Of the points |
| `look.point_opacity` | 0 to 1 | Opacity of the points or the fog |

## camera

| Setting | Values | What it does |
| --- | --- | --- |
| `camera.yaw` | any number | Degrees around the vertical |
| `camera.pitch` | -89 to 89 | Degrees above the horizon |
| `camera.distance` | 0.5 to 500 | From the point it looks at |
| `camera.x` | any number | Where it looks |
| `camera.y` | any number | Where it looks |
| `camera.z` | any number | Where it looks |
| `camera.view_angle` | 1 to 150 | Degrees from the bottom to the top of the picture |

## Shapes

Of `s1`, `s2` and so on, or of a variable: `ball.radius = 2;`.

| Setting | Values | What it does |
| --- | --- | --- |
| `kind` | Block, Cylinder, Sphere | What it is shaped like |
| `op` | Union, Intersect, Subtract | Union: both this shape and the ones above it. Intersect: only where they overlap. Subtract: the ones above, with this shape cut out |
| `smooth` | 0 to 5 | How wide the rounded join is. 0 is a sharp edge |
| `x` | -22 to 22 | Position |
| `y` | -22 to 22 | Position |
| `z` | -22 to 22 | Position |
| `size_x` | 0 to 44 | The whole width. Thinner than 1.5 is a flat slice |
| `size_y` | 0 to 44 | The whole depth. Thinner than 1.5 is a flat slice |
| `size_z` | 0 to 44 | The whole height. Thinner than 1.5 is a flat slice |
| `radius` | 0.5 to 22 | Of a cylinder or sphere |
| `height` | 0 to 44 | Of a block or cylinder |
| `turn` | -180 to 180 | Degrees about the vertical |
| `tilt` | -90 to 90 | Degrees about its first axis |
| `position` | three numbers | Where a shape is, as a list: s1.position = [3, 0, 2], or s1.position = s2.position |

What a shape can do: `ball.remove();`.

| | |
| --- | --- |
| `at(3, 0, 2)` | Puts it there. Gives the shape back. Also takes a list: at([3, 0, 2]) |
| `move_to(3, 0, 2, 1.5)` | Moves there smoothly in 1.5 seconds. Also takes a list: move_to([3, 0, 2], 1.5) |
| `glide(#{ radius: 2, z: 1 }, 1.5)` | Changes numbers smoothly, all at once, in 1.5 seconds. Also for look, vectors, camera and scene |
| `copy()` | Adds a copy and gives it back |
| `remove()` | Removes it |
| `select()` | Gives it the handles |
| `move_up()` | One place up in the list |
| `move_down()` | One place down in the list |

## Functions in scripts

| | |
| --- | --- |
| `add("Sphere")` | Adds a shape and gives it back: Block, Cylinder, Sphere, Flat slice or Upright slice |
| `shape(2)` | The second shape in the list. s2 is the same |
| `shapes()` | All shapes, as a list |
| `clear()` | Removes all shapes. Add one before the script waits or ends |
| `new_scene()` | Starts over: one block, and every setting as in a new scene. Only the camera stays |
| `reset_camera()` | Looks from where the app starts |
| `wait(0.5)` | Shows the changes so far and waits, in seconds |
| `animate(2, \|k\| look.glow = 3 * k)` | Calls a function on every frame for 2 seconds, with k going from 0 to 1 |
| `frame(t)` | Not to call, but to write: fn frame(t) { s1.x = cos(t); } runs on every frame, with the seconds since the start. It can use and change the variables of the script |
| `time()` | Seconds since the script started |
| `random(0, 1)` | A random number between the two |
| `print("hello")` | Writes to the terminal |

## Commands in the terminal

| | |
| --- | --- |
| `help look` | All about a group, a setting or a command |
| `look` | The settings of a group now. Also s1, s2 and so on |
| `f = x^2 - y` | Another function |
| `undo` | Takes back the last step. redo brings it back |
| `new` | Starts a new scene |
| `open Name` | Opens a saved scene |
| `save Name` | Saves the scene |
| `export Name` | Makes an MP4 or a GIF of the scene |
| `edit Name` | Opens a script in the editor |
| `run Name` | Runs a script. Without a name, the one in the editor |
| `stop` | Stops what is running |
| `files` | Your scenes and scripts |
| `clear` | Empties the terminal. clear() removes all shapes |
