//! One shape: a box, cylinder or sphere, its surfaces, distances and handles.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::camera::{dot, sub};
use crate::surface::Surface;

/// A box thinner than twice this along an axis is one slice there.
pub const THIN: f64 = 0.75;

/// What the slice is shaped like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Solid {
    Box,
    /// Upright along the third axis; the first two half sizes are its radius.
    Cylinder,
    /// All three half sizes are its radius.
    Sphere,
}

impl Solid {
    /// How many of the half sizes, from the first, are its radius.
    pub fn round_axes(self) -> usize {
        match self {
            Solid::Box => 0,
            Solid::Cylinder => 2,
            Solid::Sphere => 3,
        }
    }
}

/// The slice: a shape that fills a box, given by a center, three half sizes along its own axes, a turn about the
/// vertical and a tilt about its first axis (radians).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliceBox {
    pub solid: Solid,
    pub center: [f64; 3],
    pub half: [f64; 3],
    pub turn: f64,
    pub tilt: f64,
}

/// Starting shapes for the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// A solid block about the origin.
    Block,
    /// An upright cylinder about the origin.
    Cylinder,
    /// A sphere about the origin.
    Sphere,
    /// The plane z = 0.
    Flat,
    /// The plane y = 0.
    Upright,
}

impl Preset {
    pub const ALL: [Preset; 5] = [
        Preset::Block,
        Preset::Cylinder,
        Preset::Sphere,
        Preset::Flat,
        Preset::Upright,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Preset::Block => "Block",
            Preset::Cylinder => "Cylinder",
            Preset::Sphere => "Sphere",
            Preset::Flat => "Flat slice",
            Preset::Upright => "Upright slice",
        }
    }

    /// The one with that name; "flat" and "upright" will do for the slices.
    pub fn named(name: &str) -> Result<Preset, String> {
        let same = |p: &Preset| {
            let full = p.name().to_lowercase();
            let name = name.trim().to_lowercase();
            name == full || full.strip_suffix(" slice") == Some(&name)
        };
        (Preset::ALL.into_iter()).find(same).ok_or_else(|| {
            let all = Preset::ALL.map(Preset::name).join(", ");
            format!("there is no shape called {name}, only: {all}")
        })
    }

    pub fn slice_box(self) -> SliceBox {
        let (solid, half) = match self {
            Preset::Block => (Solid::Box, [6.0, 4.5, 3.5]),
            Preset::Cylinder => (Solid::Cylinder, [4.5, 4.5, 4.0]),
            Preset::Sphere => (Solid::Sphere, [5.0, 5.0, 5.0]),
            Preset::Flat => (Solid::Box, [7.0, 7.0, 0.0]),
            Preset::Upright => (Solid::Box, [7.0, 0.0, 5.0]),
        };
        SliceBox {
            solid,
            center: [0.0; 3],
            half,
            turn: 0.0,
            tilt: 0.0,
        }
    }
}

fn add(p: [f64; 3], q: [f64; 3], k: f64) -> [f64; 3] {
    [p[0] + k * q[0], p[1] + k * q[1], p[2] + k * q[2]]
}

impl SliceBox {
    /// Turns it into another kind of shape of about the same size.
    pub fn change(&mut self, solid: Solid) {
        self.solid = solid;
        let round = solid.round_axes();
        if round > 0 {
            let mean = self.half[..round].iter().sum::<f64>() / round as f64;
            self.half[..round].fill(mean.max(MIN_RADIUS));
        }
    }

    /// The box's own axes: its width, depth and height directions.
    pub fn axes(&self) -> [[f64; 3]; 3] {
        let (sa, ca) = self.turn.sin_cos();
        let (sb, cb) = self.tilt.sin_cos();
        [
            [ca, sa, 0.0],
            [-sa * cb, ca * cb, sb],
            [sa * sb, -ca * sb, cb],
        ]
    }

    /// The sharp edges: a box's twelve, a cylinder's two rims, none on a
    /// sphere.
    pub fn edges(&self) -> Vec<Vec<[f64; 3]>> {
        match self.solid {
            Solid::Box => (0..12)
                .map(|k| {
                    let (i, u, v) = (k / 4, (k / 4 + 1) % 3, (k / 4 + 2) % 3);
                    let mut s = [0.0; 3];
                    s[u] = if k & 1 == 0 { -1.0 } else { 1.0 };
                    s[v] = if k & 2 == 0 { -1.0 } else { 1.0 };
                    self.curve(|t| {
                        s[i] = 2.0 * t - 1.0;
                        s
                    })
                })
                .collect(),
            Solid::Cylinder => [-1.0, 1.0].map(|z| self.ring(2, 1.0, z)).into(),
            Solid::Sphere => Vec::new(),
        }
    }

    /// A few lines that show where the shape is, also when most of it has been
    /// cut away.
    pub fn guides(&self) -> Vec<Vec<[f64; 3]>> {
        let mut out = self.edges();
        match self.solid {
            Solid::Box => {}
            Solid::Cylinder => out.extend((0..4).map(|k| {
                let (y, x) = (k as f64 * FRAC_PI_2).sin_cos();
                self.curve(|t| [x, y, 2.0 * t - 1.0])
            })),
            Solid::Sphere => out.extend((0..3).map(|i| self.ring(i, 1.0, 0.0))),
        }
        out
    }

    /// A curve through points given in units of the half sizes, for t in 0..1.
    fn curve(&self, mut at: impl FnMut(f64) -> [f64; 3]) -> Vec<[f64; 3]> {
        const N: usize = 192;
        let a = self.axes();
        (0..=N)
            .map(|i| {
                let s = at(i as f64 / N as f64);
                (0..3).fold(self.center, |p, k| add(p, a[k], s[k] * self.half[k]))
            })
            .collect()
    }

    /// A ring about `axis`, at height `z` along it.
    fn ring(&self, axis: usize, radius: f64, z: f64) -> Vec<[f64; 3]> {
        self.curve(|t| {
            let (sin, cos) = (t * TAU).sin_cos();
            let mut s = [z; 3];
            s[(axis + 1) % 3] = radius * cos;
            s[(axis + 2) % 3] = radius * sin;
            s
        })
    }
}

/// A grip on the box: a square on each face stretches it, one
/// corner moves it, and another turns and tilts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Handle {
    /// The face on side `sign` (±1) of axis `axis`.
    Face {
        axis: usize,
        sign: f64,
    },
    Move,
    Turn,
}

/// How far from the origin the box may reach or move.
pub const REACH: f64 = 11.0;
pub const MOVE_LIMIT: f64 = 9.0;
/// The smallest a cylinder or sphere can get.
pub const MIN_RADIUS: f64 = 0.5;

impl SliceBox {
    /// Where each handle sits (world units): face handles just outside the
    /// middle of their faces, the move and turn handles on two lower corners
    /// (or where a round shape comes nearest to them). A sphere has no turn
    /// handle, because turning it changes nothing.
    pub fn handles(&self) -> Vec<(Handle, [f64; 3])> {
        let a = self.axes();
        let c = self.center;
        let diagonal = match self.solid {
            Solid::Box => [1.0; 3],
            Solid::Cylinder => [0.5_f64.sqrt(), 0.5_f64.sqrt(), 1.0],
            Solid::Sphere => [(1.0_f64 / 3.0).sqrt(); 3],
        };
        let corner = |s: [f64; 3]| {
            let s: [f64; 3] = std::array::from_fn(|i| s[i] * diagonal[i]);
            let mut p = c;
            for i in 0..3 {
                p = add(p, a[i], s[i] * self.half[i]);
            }
            p
        };
        let mut out = Vec::new();
        for (axis, dir) in a.iter().enumerate() {
            for sign in [-1.0, 1.0] {
                let p = add(c, *dir, sign * (self.half[axis] + 0.55));
                out.push((Handle::Face { axis, sign }, p));
            }
        }
        out.push((Handle::Move, corner([1.0, -1.0, -1.0])));
        if self.solid != Solid::Sphere {
            out.push((Handle::Turn, corner([-1.0, -1.0, -1.0])));
        }
        out
    }

    /// Moves the face on side `sign` of `axis` outwards by `d`,
    /// keeping the opposite face still. The box can't turn inside out or
    /// reach past [`REACH`]. On a round side this changes the radius instead,
    /// and the center stays.
    pub fn push(&mut self, axis: usize, sign: f64, d: f64) {
        let round = self.solid.round_axes();
        if axis < round {
            let radius = self.half[0];
            let room = self.axes()[..round]
                .iter()
                .map(|a| REACH - dot(self.center, *a).abs() - radius)
                .fold(f64::INFINITY, f64::min)
                .max(0.0);
            self.half[..round].fill((radius + d.min(room)).max(MIN_RADIUS));
            return;
        }
        let a = self.axes()[axis];
        let c0 = dot(self.center, a);
        let reach = (REACH - (sign * c0 + self.half[axis])).max(0.0);
        let d = d.clamp(-2.0 * self.half[axis], reach);
        self.half[axis] += d / 2.0;
        self.center = add(self.center, a, sign * d / 2.0);
    }

    /// Moves the box by `delta`, keeping its center near the origin.
    pub fn shift(&mut self, delta: [f64; 3]) {
        self.center = add(self.center, delta, 1.0).map(|v| v.clamp(-MOVE_LIMIT, MOVE_LIMIT));
    }

    /// Turns the box about the vertical and tilts it (radians); the tilt
    /// stays within ±90°.
    pub fn rotate(&mut self, d_turn: f64, d_tilt: f64) {
        self.turn = (self.turn + d_turn + PI).rem_euclid(TAU) - PI;
        self.tilt = (self.tilt + d_tilt).clamp(-FRAC_PI_2, FRAC_PI_2);
    }
}

/// What a shape draws.
#[derive(Debug, Default)]
pub struct Surfaces {
    pub outer: Vec<Surface>,
    /// The planes through the origin along the shape's axes, inside it.
    pub middle: Vec<Surface>,
}

/// How far inside the shape a plane through the origin must be to show.
const MARGIN: f64 = 0.6;

/// Axis `i` last, after the two across it.
fn across(a: &[[f64; 3]; 3], i: usize) -> [[f64; 3]; 3] {
    [a[(i + 1) % 3], a[(i + 2) % 3], a[i]]
}

impl SliceBox {
    /// Its half sizes, with 0 along an axis where it is so thin that it is a
    /// single slice.
    fn solid_half(&self) -> [f64; 3] {
        self.half.map(|h| if h < THIN { 0.0 } else { h })
    }

    /// Whether this is a flat slice, with a surface but no inside.
    pub fn is_sheet(&self) -> bool {
        match self.solid {
            Solid::Box => self.solid_half().contains(&0.0),
            Solid::Cylinder => self.solid_half()[2] == 0.0,
            Solid::Sphere => false,
        }
    }

    pub fn surfaces(&self) -> Surfaces {
        match self.solid {
            Solid::Box => self.box_surfaces(),
            Solid::Cylinder => self.cylinder_surfaces(),
            Solid::Sphere => self.sphere_surfaces(),
        }
    }

    fn box_surfaces(&self) -> Surfaces {
        let a = self.axes();
        let half = self.solid_half();
        let mut out = Surfaces::default();
        for i in 0..3 {
            let (u, v) = ((i + 1) % 3, (i + 2) % 3);
            if half[u] == 0.0 || half[v] == 0.0 {
                continue;
            }
            let plane = |d: f64| {
                let c = add(self.center, a[i], d);
                Surface::flat(c, across(&a, i), [half[u], half[v]])
            };
            if half[i] == 0.0 {
                out.outer.push(plane(0.0));
                continue;
            }
            out.outer.extend([plane(-half[i]), plane(half[i])]);
            let origin = -dot(self.center, a[i]);
            if origin.abs() < half[i] - MARGIN {
                out.middle.push(plane(origin));
            }
        }
        out
    }

    fn cylinder_surfaces(&self) -> Surfaces {
        let a = self.axes();
        let (radius, h) = (self.half[0], self.solid_half()[2]);
        let disc = |d: f64| Surface::disc(add(self.center, a[2], d), a, radius);
        let mut out = Surfaces::default();
        if h == 0.0 {
            out.outer.push(disc(0.0));
            return out;
        }
        out.outer = vec![Surface::tube(self.center, a, radius, h), disc(-h), disc(h)];
        let origin = a.map(|axis| -dot(self.center, axis));
        if origin[2].abs() < h - MARGIN {
            out.middle.push(disc(origin[2]));
        }
        // The two planes along the axis cut the cylinder in rectangles.
        for i in 0..2 {
            if origin[i].abs() < radius - MARGIN {
                let c = add(self.center, a[i], origin[i]);
                let w = (radius * radius - origin[i] * origin[i]).sqrt();
                let axes = [a[1 - i], a[2], a[i]];
                out.middle.push(Surface::flat(c, axes, [w, h]));
            }
        }
        out
    }

    fn sphere_surfaces(&self) -> Surfaces {
        let a = self.axes();
        let radius = self.half[0];
        let mut out = Surfaces::default();
        out.outer.push(Surface::ball(self.center, a, radius));
        for i in 0..3 {
            let d = -dot(self.center, a[i]);
            if d.abs() < radius - MARGIN {
                let r = (radius * radius - d * d).sqrt();
                let c = add(self.center, a[i], d);
                out.middle.push(Surface::disc(c, across(&a, i), r));
            }
        }
        out
    }

    /// Its distance function, with the axes worked out once.
    pub fn distance(&self) -> Distance {
        Distance {
            solid: self.solid,
            center: self.center,
            axes: self.axes(),
            half: self.solid_half(),
        }
    }

    /// A box around it, along x, y and z.
    pub fn bounds(&self) -> [[f64; 3]; 2] {
        let a = self.axes();
        let reach: [f64; 3] =
            std::array::from_fn(|k| (0..3).map(|i| a[i][k].abs() * self.half[i]).sum());
        [add(self.center, reach, -1.0), add(self.center, reach, 1.0)]
    }
}

/// How far a point is from a shape: negative inside, positive outside.
#[derive(Debug, Clone, Copy)]
pub struct Distance {
    solid: Solid,
    center: [f64; 3],
    axes: [[f64; 3]; 3],
    half: [f64; 3],
}

impl Distance {
    /// The distance, and the direction in which it grows.
    pub fn at(&self, p: [f64; 3]) -> (f64, [f64; 3]) {
        let away = sub(p, self.center);
        let q = self.axes.map(|a| dot(a, away));
        let (d, g) = match self.solid {
            Solid::Box => {
                let (d, g) = block(q.map(f64::abs), self.half);
                (d, std::array::from_fn(|i| g[i].copysign(q[i])))
            }
            Solid::Cylinder => {
                // A box again, in (distance from the axis, height).
                let r = q[0].hypot(q[1]);
                let (d, g) = block([r, q[2].abs()], [self.half[0], self.half[2]]);
                let k = g[0] / r.max(1e-12);
                (d, [k * q[0], k * q[1], g[1].copysign(q[2])])
            }
            Solid::Sphere => {
                let r = dot(q, q).sqrt();
                (r - self.half[0], q.map(|c| c / r.max(1e-12)))
            }
        };
        let a = &self.axes;
        (
            d,
            std::array::from_fn(|i| g[0] * a[0][i] + g[1] * a[1][i] + g[2] * a[2][i]),
        )
    }
}

/// The distance from a box about the origin to `q`, in its positive corner.
fn block<const N: usize>(q: [f64; N], half: [f64; N]) -> (f64, [f64; N]) {
    let d: [f64; N] = std::array::from_fn(|i| q[i] - half[i]);
    let out = d.map(|c| c.max(0.0));
    let far = out.iter().map(|c| c * c).sum::<f64>().sqrt();
    if far > 0.0 {
        return (far, out.map(|c| c / far));
    }
    // Inside: the nearest face.
    let near = (0..N).max_by(|&i, &j| d[i].total_cmp(&d[j])).unwrap_or(0);
    let mut g = [0.0; N];
    g[near] = 1.0;
    (d[near], g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushing_a_face_moves_only_that_face() {
        let mut b = Preset::Block.slice_box();
        let (lo, hi) = (b.center[0] - b.half[0], b.center[0] + b.half[0]);
        b.push(0, 1.0, 1.0);
        assert!((b.center[0] + b.half[0] - (hi + 1.0)).abs() < 1e-12);
        assert!((b.center[0] - b.half[0] - lo).abs() < 1e-12);
        // It can't turn inside out, nor reach past 11M.
        b.push(0, -1.0, -100.0);
        assert!(b.half[0].abs() < 1e-12);
        b.push(2, 1.0, 100.0);
        assert!((b.center[2] + b.half[2] - REACH).abs() < 1e-9);
        // Handles sit outside their faces.
        let b = Preset::Block.slice_box();
        let hs = b.handles();
        assert_eq!(hs.len(), 8);
        let (_, top) = hs[5];
        assert!((top[2] - (b.center[2] + b.half[2] + 0.55)).abs() < 1e-12);
    }

    #[test]
    fn turning_wraps_and_tilting_stops_at_upright() {
        let mut b = Preset::Block.slice_box();
        b.rotate(4.0, 3.0);
        assert!(b.turn > -PI && b.turn <= PI);
        assert!((b.turn - (4.0 - TAU)).abs() < 1e-12);
        assert_eq!(b.tilt, FRAC_PI_2);
        b.shift([100.0, 0.0, 0.0]);
        assert_eq!(b.center[0], MOVE_LIMIT);
    }

    #[test]
    fn round_shapes_stay_round() {
        let mut b = Preset::Sphere.slice_box();
        b.push(1, -1.0, 2.0);
        assert_eq!((b.half, b.center), ([7.0; 3], [0.0; 3]));
        b.push(0, 1.0, 100.0);
        assert_eq!(b.half, [REACH; 3]);
        b.push(2, 1.0, -100.0);
        assert_eq!(b.half, [MIN_RADIUS; 3]);

        let mut b = Preset::Upright.slice_box();
        b.change(Solid::Cylinder);
        assert_eq!(b.half, [3.5, 3.5, 5.0]);
        b.change(Solid::Sphere);
        assert_eq!(b.half, [4.0; 3]);

        let mut b = Preset::Cylinder.slice_box();
        b.push(0, 1.0, 1.0);
        assert_eq!(b.half, [5.5, 5.5, 4.0]);
        // Its ends move one at a time, like a box's.
        b.push(2, 1.0, 1.0);
        assert_eq!((b.half, b.center), ([5.5, 5.5, 4.5], [0.0, 0.0, 0.5]));
    }

    /// Surfaces are where the distance is zero, planes through the origin go
    /// through it and stay inside; also when the shape is moved and turned.
    #[test]
    fn surfaces_and_distances_agree() {
        for preset in Preset::ALL {
            let mut b = preset.slice_box();
            b.shift([1.0, -2.0, 0.5]);
            b.rotate(0.7, 0.4);
            let (all, d, a) = (b.surfaces(), b.distance(), b.axes());
            assert_eq!(b.is_sheet(), all.middle.is_empty(), "{preset:?}");
            for p in all.outer.iter().flat_map(|s| s.mesh().points) {
                assert!(d.at(p).0.abs() < 1e-9, "{preset:?}");
            }
            for p in all.middle.iter().flat_map(|s| s.mesh().points) {
                assert!(d.at(p).0 < 1e-9, "{preset:?}");
                let nearest = a.iter().map(|n| dot(p, *n).abs());
                assert!(nearest.fold(9.0, f64::min) < 1e-9);
            }
            for p in b.edges().concat() {
                assert!(b.is_sheet() || d.at(p).0.abs() < 1e-9, "{preset:?}");
            }
        }
    }

    #[test]
    fn distances_grow_as_they_say() {
        for preset in Preset::ALL {
            let mut b = preset.slice_box();
            b.rotate(0.7, 0.4);
            let d = b.distance();
            for p in [
                [9.0, 7.0, 8.0],
                [1.0, 2.0, 0.7],
                [0.3, -6.5, 1.0],
                [2.0, 1.0, 9.0],
            ] {
                let (_, g) = d.at(p);
                assert!((dot(g, g) - 1.0).abs() < 1e-9, "{preset:?}");
                for k in 0..3 {
                    let mut q = p;
                    q[k] += 1e-6;
                    let slope = (d.at(q).0 - d.at(p).0) / 1e-6;
                    assert!((slope - g[k]).abs() < 1e-4, "{preset:?} {p:?}");
                }
            }
        }
    }
}
