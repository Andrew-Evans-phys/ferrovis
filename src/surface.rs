//! The surfaces a shape is made of. Each is a rectangle of parameters (u, v)
//! bent into place and turned into a mesh, so the same code makes a flat face,
//! a disc, a cylinder's side and a sphere.

use std::f64::consts::{FRAC_PI_2, TAU};

use crate::mesh::Mesh;

/// Cells along each side of a flat face; round ones have twice as many around.
/// Raise it for functions with fine detail; the cost grows with the square.
const CELLS: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// u and v are distances along the first two axes.
    Flat,
    /// u is the angle, v the distance from the center.
    Disc,
    /// The side of a cylinder: u is the angle, v the height.
    Tube,
    /// u is the longitude, v the latitude.
    Ball,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    form: Form,
    center: [f64; 3],
    /// Two axes in the plane and the one across it.
    axes: [[f64; 3]; 3],
    /// Of a tube or ball.
    radius: f64,
    range_u: [f64; 2],
    range_v: [f64; 2],
}

impl Surface {
    /// A rectangle `2 half[0] × 2 half[1]` about `center`.
    pub fn flat(center: [f64; 3], axes: [[f64; 3]; 3], half: [f64; 2]) -> Self {
        Surface {
            form: Form::Flat,
            center,
            axes,
            radius: 0.0,
            range_u: [-half[0], half[0]],
            range_v: [-half[1], half[1]],
        }
    }

    pub fn disc(center: [f64; 3], axes: [[f64; 3]; 3], radius: f64) -> Self {
        Surface {
            form: Form::Disc,
            center,
            axes,
            radius,
            range_u: [0.0, TAU],
            range_v: [0.0, radius],
        }
    }

    pub fn tube(center: [f64; 3], axes: [[f64; 3]; 3], radius: f64, half_height: f64) -> Self {
        Surface {
            form: Form::Tube,
            center,
            axes,
            radius,
            range_u: [0.0, TAU],
            range_v: [-half_height, half_height],
        }
    }

    pub fn ball(center: [f64; 3], axes: [[f64; 3]; 3], radius: f64) -> Self {
        Surface {
            form: Form::Ball,
            center,
            axes,
            radius,
            range_u: [0.0, TAU],
            range_v: [-FRAC_PI_2, FRAC_PI_2],
        }
    }

    /// The vector with components `k` along the surface's axes.
    fn along(&self, k: [f64; 3]) -> [f64; 3] {
        let a = &self.axes;
        std::array::from_fn(|i| k[0] * a[0][i] + k[1] * a[1][i] + k[2] * a[2][i])
    }

    /// The point in space at parameters (u, v), and the direction across the
    /// surface there.
    pub fn at(&self, [u, v]: [f64; 2]) -> ([f64; 3], [f64; 3]) {
        let r = self.radius;
        let ((su, cu), up) = (u.sin_cos(), [0.0, 0.0, 1.0]);
        let (place, normal) = match self.form {
            Form::Flat => ([u, v, 0.0], up),
            Form::Disc => ([v * cu, v * su, 0.0], up),
            Form::Tube => ([r * cu, r * su, v], [cu, su, 0.0]),
            Form::Ball => {
                let (sv, cv) = v.sin_cos();
                let n = [cv * cu, cv * su, sv];
                (n.map(|c| r * c), n)
            }
        };
        let offset = self.along(place);
        (
            std::array::from_fn(|i| self.center[i] + offset[i]),
            self.along(normal),
        )
    }

    /// Points about `spacing` apart, each with a name and how much it counts,
    /// from 0 to 1. They belong to the surface: they move along with it, and
    /// when it grows, new ones come in gradually, at the border of a flat one
    /// or anywhere on a round one.
    pub fn spots(&self, spacing: f64) -> Vec<([i32; 2], [f64; 2], f64)> {
        let [half_u, half_v] = [self.range_u, self.range_v].map(|[lo, hi]| (hi - lo) / 2.0);
        let r = self.radius;
        let soft = spacing.min(1.0) * 0.3;
        if matches!(self.form, Form::Flat | Form::Disc) {
            // A square grid from the center.
            let flat = self.form == Form::Flat;
            let most = if flat { [half_u, half_v] } else { [r, r] };
            let [m, n] = most.map(|h| (h / spacing) as i32);
            return (-m..=m)
                .flat_map(|i| (-n..=n).map(move |j| [i, j]))
                .filter_map(|name| {
                    let [x, y] = name.map(|i| i as f64 * spacing);
                    let (inside, uv) = if flat {
                        ((half_u - x.abs()).min(half_v - y.abs()), [x, y])
                    } else {
                        (r - x.hypot(y), [y.atan2(x), x.hypot(y)])
                    };
                    (inside > 0.0).then(|| (name, uv, (inside / soft).min(1.0)))
                })
                .collect();
        }
        // A sequence that spreads evenly, however long it is.
        let height = if self.form == Form::Tube {
            2.0 * half_v
        } else {
            2.0 * r
        };
        let count = (TAU * r * height / (spacing * spacing)).max(1.0);
        (0..count.ceil() as i32)
            .map(|n| {
                let [a, b] = [0.754_877_666_246_69, 0.569_840_290_998_05]
                    .map(|step| (0.5 + n as f64 * step).fract());
                let v = match self.form {
                    Form::Tube => (b - 0.5) * height,
                    _ => (2.0 * b - 1.0).asin(),
                };
                let weight = ((count - n as f64) / 4.0).min(1.0);
                ([n, 0], [TAU * a, v], if count < 4.0 { 1.0 } else { weight })
            })
            .collect()
    }

    pub fn mesh(&self) -> Mesh {
        let [nu, nv] = match self.form {
            Form::Flat => [CELLS, CELLS],
            Form::Disc => [2 * CELLS, CELLS / 2],
            Form::Tube | Form::Ball => [2 * CELLS, CELLS],
        };
        // Round surfaces close up: the last column is the first one again.
        let columns = if self.form == Form::Flat { nu + 1 } else { nu };
        let mix = |[lo, hi]: [f64; 2], i: usize, n: usize| lo + (hi - lo) * i as f64 / n as f64;
        let mut mesh = Mesh::default();
        for i in 0..columns {
            for j in 0..=nv {
                let (p, n) = self.at([mix(self.range_u, i, nu), mix(self.range_v, j, nv)]);
                mesh.points.push(p);
                mesh.normals.push(n);
            }
        }
        let node = |i: usize, j: usize| ((i % columns) * (nv + 1) + j) as u32;
        for i in 0..nu {
            for j in 0..nv {
                let (a, b) = (node(i, j), node(i + 1, j));
                let (c, d) = (node(i + 1, j + 1), node(i, j + 1));
                mesh.triangles.push([a, b, c]);
                mesh.triangles.push([a, c, d]);
            }
        }
        mesh
    }
}
