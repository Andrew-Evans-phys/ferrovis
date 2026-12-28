//! The slice: a box, cylinder or sphere, its surfaces and its handles.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::camera::{dot, sub};
use crate::surface::{Kind, Surface};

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

impl Default for SliceBox {
    fn default() -> Self {
        Preset::Block.slice_box()
    }
}

fn add(p: [f64; 3], q: [f64; 3], k: f64) -> [f64; 3] {
    [p[0] + k * q[0], p[1] + k * q[1], p[2] + k * q[2]]
}

impl SliceBox {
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
        let a = self.axes();
        match self.solid {
            Solid::Box => {}
            Solid::Cylinder => {
                const N: usize = 192;
                let rim = |h: f64| {
                    let d = Surface::disc(Kind::Face, add(self.center, a[2], h), a, self.half[0]);
                    (0..=N)
                        .map(|i| d.at([TAU * i as f64 / N as f64, self.half[0]]))
                        .collect()
                };
                return vec![rim(-self.half[2]), rim(self.half[2])];
            }
            Solid::Sphere => return Vec::new(),
        }
        let corner = |s: [f64; 3]| {
            let mut p = self.center;
            for i in 0..3 {
                p = add(p, a[i], s[i] * self.half[i]);
            }
            p
        };
        let mut out = Vec::new();
        for i in 0..3 {
            let (u, v) = ((i + 1) % 3, (i + 2) % 3);
            for su in [-1.0, 1.0] {
                for sv in [-1.0, 1.0] {
                    let mut lo = [0.0; 3];
                    lo[i] = -1.0;
                    lo[u] = su;
                    lo[v] = sv;
                    let mut hi = lo;
                    hi[i] = 1.0;
                    out.push(vec![corner(lo), corner(hi)]);
                }
            }
        }
        out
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
const MOVE_LIMIT: f64 = 9.0;
/// The smallest a cylinder or sphere can get.
const MIN_RADIUS: f64 = 0.5;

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
        let round = match self.solid {
            Solid::Box => 0,
            Solid::Cylinder => 2,
            Solid::Sphere => 3,
        };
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

/// The surfaces that show the function, seen from `eye`: the outside, and the
/// planes through the origin where they lie inside. A box or cylinder thinner
/// than 2 [`THIN`] along an axis is a single slice.
pub fn surfaces(b: &SliceBox, eye: [f64; 3]) -> Vec<Surface> {
    match b.solid {
        Solid::Box => box_surfaces(b, eye),
        Solid::Cylinder => cylinder_surfaces(b, eye),
        Solid::Sphere => sphere_surfaces(b),
    }
}

/// How far inside the slice a plane through the origin must be to show.
const MARGIN: f64 = 0.6;

/// Axis `i` last, after the two across it.
fn across(a: &[[f64; 3]; 3], i: usize) -> [[f64; 3]; 3] {
    [a[(i + 1) % 3], a[(i + 2) % 3], a[i]]
}

/// A flat side at `d` from the centre along `axis`: towards `eye` or away?
fn side(b: &SliceBox, axis: [f64; 3], d: f64, eye: [f64; 3]) -> Kind {
    if d.signum() * (dot(sub(eye, b.center), axis) - d) > 0.0 {
        Kind::Face
    } else {
        Kind::Back
    }
}

fn box_surfaces(b: &SliceBox, eye: [f64; 3]) -> Vec<Surface> {
    let a = b.axes();
    let thin = b.half.map(|h| h < THIN);
    let mut out = Vec::new();
    for i in 0..3 {
        let (u, v) = ((i + 1) % 3, (i + 2) % 3);
        if thin[u] || thin[v] {
            continue;
        }
        let plane = |d: f64, kind| {
            let c = add(b.center, a[i], d);
            Surface::flat(kind, c, across(&a, i), [b.half[u], b.half[v]])
        };
        if thin[i] {
            out.push(plane(0.0, Kind::Face));
            continue;
        }
        for d in [-b.half[i], b.half[i]] {
            out.push(plane(d, side(b, a[i], d, eye)));
        }
        let origin = -dot(b.center, a[i]);
        if origin.abs() < b.half[i] - MARGIN {
            out.push(plane(origin, Kind::Middle));
        }
    }
    out
}

fn cylinder_surfaces(b: &SliceBox, eye: [f64; 3]) -> Vec<Surface> {
    let a = b.axes();
    let (radius, h) = (b.half[0], b.half[2]);
    let disc = |d: f64, kind| Surface::disc(kind, add(b.center, a[2], d), a, radius);
    if h < THIN {
        return vec![disc(0.0, Kind::Face)];
    }
    let mut out = vec![Surface::tube(b.center, a, radius, h)];
    for d in [-h, h] {
        out.push(disc(d, side(b, a[2], d, eye)));
    }
    let origin = a.map(|axis| -dot(b.center, axis));
    if origin[2].abs() < h - MARGIN {
        out.push(disc(origin[2], Kind::Middle));
    }
    // The two planes along the axis cut the cylinder in rectangles.
    for i in 0..2 {
        if origin[i].abs() < radius - MARGIN {
            let c = add(b.center, a[i], origin[i]);
            let w = (radius * radius - origin[i] * origin[i]).sqrt();
            let axes = [a[1 - i], a[2], a[i]];
            out.push(Surface::flat(Kind::Middle, c, axes, [w, h]));
        }
    }
    out
}

fn sphere_surfaces(b: &SliceBox) -> Vec<Surface> {
    let a = b.axes();
    let radius = b.half[0];
    let mut out = vec![Surface::ball(b.center, a, radius)];
    for i in 0..3 {
        let d = -dot(b.center, a[i]);
        if d.abs() < radius - MARGIN {
            let r = (radius * radius - d * d).sqrt();
            let c = add(b.center, a[i], d);
            out.push(Surface::disc(Kind::Middle, c, across(&a, i), r));
        }
    }
    out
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
        let mut b = SliceBox::default();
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

        let mut b = Preset::Cylinder.slice_box();
        b.push(0, 1.0, 1.0);
        assert_eq!(b.half, [5.5, 5.5, 4.0]);
        // Its ends move one at a time, like a box's.
        b.push(2, 1.0, 1.0);
        assert_eq!((b.half, b.center), ([5.5, 5.5, 4.5], [0.0, 0.0, 0.5]));
    }

    /// Planes through the origin go through it and stay inside the shape,
    /// also when the shape is moved and turned.
    #[test]
    fn surfaces_lie_on_or_inside_the_shape() {
        for preset in [Preset::Block, Preset::Cylinder, Preset::Sphere] {
            let mut b = preset.slice_box();
            b.shift([1.0, -2.0, 0.5]);
            b.rotate(0.7, 0.4);
            let a = b.axes();
            let all = surfaces(&b, [20.0, 5.0, 9.0]);
            let middles = all.iter().filter(|s| s.kind == Kind::Middle).count();
            assert_eq!(middles, 3, "{preset:?}");
            for s in &all {
                let mix = |[lo, hi]: [f64; 2], k: usize| lo + (hi - lo) * k as f64 / 12.0;
                for i in 0..=12 {
                    for j in 0..=12 {
                        let p = s.at([mix(s.range_u, i), mix(s.range_v, j)]);
                        let q = a.map(|axis| dot(sub(p, b.center), axis));
                        // 1 on the outside of the shape, less within.
                        let k: [f64; 3] = std::array::from_fn(|i| (q[i] / b.half[i]).abs());
                        let out = match b.solid {
                            Solid::Box => k[0].max(k[1]).max(k[2]),
                            Solid::Cylinder => k[0].hypot(k[1]).max(k[2]),
                            Solid::Sphere => dot(k, k).sqrt(),
                        };
                        assert!(out < 1.0 + 1e-9, "{preset:?} {s:?}");
                        if s.kind == Kind::Middle {
                            let nearest = a.iter().map(|n| dot(p, *n).abs());
                            assert!(nearest.fold(9.0, f64::min) < 1e-9);
                        } else {
                            assert!(out > 1.0 - 1e-9, "{preset:?} {s:?}");
                        }
                    }
                }
            }
        }
    }
}
