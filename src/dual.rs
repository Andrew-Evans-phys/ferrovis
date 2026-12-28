//! A mesh of the surface where a distance function is zero, for shapes that
//! have no formula of their own (dual contouring).
//!
//! Space is divided into cubes. Every cube the surface passes through gets one
//! vertex, placed where the tangent planes at the cube's edges meet, so flat
//! faces stay flat and sharp edges stay sharp. Every edge that the surface
//! crosses joins the four cubes around it.

use std::collections::HashMap;

use crate::camera::{cross, sub};
use crate::mesh::{Mesh, Point, between};
use crate::parallel;

/// Cubes along the longest side. The cost grows with the square.
const CUBES: f64 = 96.0;
/// The grid is searched in blocks of this many cubes, most of which are empty.
const BLOCK: usize = 6;

/// What a cube has collected: the planes n·x = d that touch the surface at its
/// edges, as the sums that least squares needs.
#[derive(Clone, Copy, Default)]
struct Cube {
    /// Σ n nᵀ: xx, xy, xz, yy, yz, zz.
    nn: [f64; 6],
    /// Σ n (n·p).
    nd: Point,
    sum: Point,
    count: f64,
}

/// An edge of the mesh and the faces on both sides of it. Seen from where one
/// faces the eye and the other doesn't, it is part of the outline.
#[derive(Debug, Clone, Copy)]
pub struct Fold {
    pub ends: [u32; 2],
    pub normals: [Point; 2],
}

/// `f` gives the distance and its gradient. It must not grow faster than the
/// distance itself, or parts of the surface are missed.
pub fn mesh([lo, hi]: [Point; 2], f: impl Fn(Point) -> (f64, Point) + Sync) -> (Mesh, Vec<Fold>) {
    let size: Point = std::array::from_fn(|k| hi[k] - lo[k]);
    let h = size[0].max(size[1]).max(size[2]) / CUBES;
    // A little off the shapes' own planes, which then never pass exactly
    // through grid points, with room for a cube all around.
    let lo: Point = std::array::from_fn(|k| lo[k] - 1.37 * h);
    let blocks = size.map(|s| ((s / h + 3.0) / BLOCK as f64).ceil() as usize);
    let n = blocks.map(|b| b * BLOCK + 1);
    let index = |i: [usize; 3]| (i[0] * n[1] + i[1]) * n[2] + i[2];
    let at = |i: [usize; 3]| -> Point { std::array::from_fn(|k| lo[k] + h * i[k] as f64) };

    // The blocks the surface may pass through: it can't be nearer than the
    // distance says.
    let reach = h * BLOCK as f64 * 3.0_f64.sqrt() / 2.0;
    let near: Vec<[usize; 3]> = each([0; 3], blocks)
        .map(|b| b.map(|c| c * BLOCK))
        .filter(|&first| f(at(first).map(|c| c + h * BLOCK as f64 / 2.0)).0.abs() <= reach)
        .collect();

    // Where it crosses the edges of their cubes: the edge, whether that leads
    // out of the shape, the point and the normal.
    let crossings = parallel::map(&near, |&first| {
        const N: usize = BLOCK + 1;
        let local = |i: [usize; 3]| (i[0] * N + i[1]) * N + i[2];
        let d: Vec<f64> = each([0; 3], [N; 3])
            .map(|i| f(at(std::array::from_fn(|k| first[k] + i[k]))).0)
            .collect();
        let mut out = Vec::new();
        for i in each([0; 3], [BLOCK; 3]) {
            for axis in 0..3 {
                let mut j = i;
                j[axis] += 1;
                let (di, dj) = (d[local(i)], d[local(j)]);
                if (di < 0.0) != (dj < 0.0) {
                    let i = std::array::from_fn(|k| first[k] + i[k]);
                    let j = std::array::from_fn(|k| first[k] + j[k]);
                    out.push((i, axis, di < 0.0, crossing((at(i), di), (at(j), dj), &f)));
                }
            }
        }
        out
    });

    let mut slots: Vec<u32> = vec![u32::MAX; n[0] * n[1] * n[2]];
    let mut cubes: Vec<([usize; 3], Cube)> = Vec::new();
    let mut quads: Vec<[u32; 4]> = Vec::new();
    for (i, axis, outwards, (p, normal)) in crossings.into_iter().flatten() {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        if i[u] == 0 || i[v] == 0 {
            continue;
        }
        let mut around = [(1, 1), (0, 1), (0, 0), (1, 0)].map(|(a, b)| {
            let mut c = i;
            c[u] -= a;
            c[v] -= b;
            let slot = &mut slots[index(c)];
            if *slot == u32::MAX {
                *slot = cubes.len() as u32;
                cubes.push((c, Cube::default()));
            }
            cubes[*slot as usize].1.add(p, normal);
            *slot
        });
        // All faces go round the same way, seen from outside.
        if !outwards {
            around.reverse();
        }
        quads.push(around);
    }

    let mut out = Mesh::default();
    (out.points, out.normals) = parallel::map(&cubes, |(c, cube)| {
        let corner = at(*c);
        let p = cube.vertex();
        let p = std::array::from_fn(|k| p[k].clamp(corner[k], corner[k] + h));
        // On a curved surface the planes meet slightly off it.
        let (d, g) = f(p);
        let p = std::array::from_fn(|k| p[k] - d * g[k]);
        (p, f(p).1)
    })
    .into_iter()
    .unzip();

    let mut sides: HashMap<(u32, u32), Point> = HashMap::with_capacity(quads.len());
    let mut folds = Vec::with_capacity(2 * quads.len());
    for q in &quads {
        let [a, b, c, d] = *q;
        out.triangles.extend([[a, b, c], [a, c, d]]);
        let p = q.map(|i| out.points[i as usize]);
        let normal = cross(sub(p[2], p[0]), sub(p[3], p[1]));
        for k in 0..4 {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            // The face on the other side goes along this edge backwards.
            match sides.remove(&(b, a)) {
                Some(other) => folds.push(Fold {
                    ends: [a, b],
                    normals: [normal, other],
                }),
                None => {
                    sides.insert((a, b), normal);
                }
            }
        }
    }
    (out, folds)
}

fn each(from: [usize; 3], to: [usize; 3]) -> impl Iterator<Item = [usize; 3]> {
    (from[0]..to[0]).flat_map(move |x| {
        (from[1]..to[1]).flat_map(move |y| (from[2]..to[2]).map(move |z| [x, y, z]))
    })
}

/// Where the surface crosses between two points, given with their distances,
/// and its normal there.
fn crossing(
    (a, mut flo): (Point, f64),
    (b, mut fhi): (Point, f64),
    f: &impl Fn(Point) -> (f64, Point),
) -> (Point, Point) {
    let a_inside = flo < 0.0;
    let (mut lo, mut hi) = (0.0, 1.0);
    let mut best = (a, [0.0, 0.0, 1.0]);
    // Distances are nearly straight lines at this size, so a few steps of
    // false position are enough.
    for _ in 0..4 {
        let t = if flo == fhi {
            0.5
        } else {
            (lo + (hi - lo) * flo / (flo - fhi)).clamp(lo, hi)
        };
        let p = between(a, b, t);
        let (d, g) = f(p);
        best = (p, g);
        if d.abs() < 1e-6 {
            break;
        }
        if (d < 0.0) == a_inside {
            (lo, flo) = (t, d);
        } else {
            (hi, fhi) = (t, d);
        }
    }
    best
}

impl Cube {
    fn add(&mut self, p: Point, n: Point) {
        let [x, y, z] = n;
        let d = x * p[0] + y * p[1] + z * p[2];
        for (s, v) in self
            .nn
            .iter_mut()
            .zip([x * x, x * y, x * z, y * y, y * z, z * z])
        {
            *s += v;
        }
        for k in 0..3 {
            self.nd[k] += n[k] * d;
            self.sum[k] += p[k];
        }
        self.count += 1.0;
    }

    /// The point nearest to all the planes. Where they don't say (on a flat
    /// face), it stays at the middle of the crossings.
    fn vertex(&self) -> Point {
        const PULL: f64 = 0.02;
        let m = self.sum.map(|c| c / self.count);
        let [xx, xy, xz, yy, yz, zz] = self.nn;
        let rest = [
            self.nd[0] - (xx * m[0] + xy * m[1] + xz * m[2]),
            self.nd[1] - (xy * m[0] + yy * m[1] + yz * m[2]),
            self.nd[2] - (xz * m[0] + yz * m[1] + zz * m[2]),
        ];
        let (a, b, c) = (xx + PULL, yy + PULL, zz + PULL);
        // Solve the symmetric 3 × 3 system by cofactors.
        let co = [
            b * c - yz * yz,
            xz * yz - xy * c,
            xy * yz - xz * b,
            a * c - xz * xz,
            xy * xz - a * yz,
            a * b - xy * xy,
        ];
        let det = a * co[0] + xy * co[1] + xz * co[2];
        [
            m[0] + (co[0] * rest[0] + co[1] * rest[1] + co[2] * rest[2]) / det,
            m[1] + (co[1] * rest[0] + co[3] * rest[1] + co[4] * rest[2]) / det,
            m[2] + (co[2] * rest[0] + co[4] * rest[1] + co[5] * rest[2]) / det,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slicebox::Preset;

    #[test]
    fn meshes_are_closed_and_on_the_surface() {
        for preset in [Preset::Block, Preset::Cylinder, Preset::Sphere] {
            let mut b = preset.slice_box();
            b.rotate(0.5, 0.3);
            let d = b.distance();
            let (m, folds) = mesh(b.bounds(), |p| d.at(p));
            for p in &m.points {
                assert!(d.at(*p).0.abs() < 1e-2, "{preset:?}: {}", d.at(*p).0);
            }
            // Closed: every quad has four edges, each shared by two.
            assert_eq!(folds.len(), m.triangles.len(), "{preset:?}");
        }
    }

    #[test]
    fn faces_look_outwards() {
        let b = Preset::Sphere.slice_box();
        let d = b.distance();
        let (m, folds) = mesh(b.bounds(), |p| d.at(p));
        for f in folds {
            let p = m.points[f.ends[0] as usize];
            for n in f.normals {
                assert!(crate::camera::dot(n, p) > 0.0);
            }
        }
    }

    #[test]
    fn corners_stay_sharp() {
        let b = Preset::Block.slice_box();
        let d = b.distance();
        let (m, _) = mesh(b.bounds(), |p| d.at(p));
        let corner = [6.0, 4.5, 3.5];
        let miss = |p: &Point| (0..3).map(|k| (p[k] - corner[k]).powi(2)).sum::<f64>();
        let nearest = m.points.iter().map(miss).fold(9.0, f64::min).sqrt();
        assert!(nearest < 0.02, "{nearest}");
    }
}
