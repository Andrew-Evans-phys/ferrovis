//! The surfaces a slice is made of. Each is a rectangle of parameters (u, v)
//! bent into place, so washes and contours are worked out in (u, v) and the
//! same code draws a flat face, a disc, a cylinder's side and a sphere.

use std::f64::consts::{FRAC_PI_2, TAU};

use crate::camera::{dot, sub};

/// How a surface shows the function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Turned towards the viewer (or the one plane of a thin slice).
    Face,
    /// Turned away: seen through the slice, faint.
    Back,
    /// A plane through the origin, inside the slice.
    Middle,
    /// Curved: partly turned towards the viewer and partly away.
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// u and v are distances along the first two axes.
    Flat,
    /// u is the angle, v the distance from the centre.
    Disc,
    /// The side of a cylinder: u is the angle, v the height.
    Tube,
    /// u is the longitude, v the latitude.
    Ball,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    form: Form,
    pub kind: Kind,
    center: [f64; 3],
    /// Two axes in the plane and the one across it.
    axes: [[f64; 3]; 3],
    /// Of a tube or ball.
    radius: f64,
    pub range_u: [f64; 2],
    pub range_v: [f64; 2],
}

impl Surface {
    /// A rectangle `2 half[0] × 2 half[1]` about `center`.
    pub fn flat(kind: Kind, center: [f64; 3], axes: [[f64; 3]; 3], half: [f64; 2]) -> Self {
        Surface {
            form: Form::Flat,
            kind,
            center,
            axes,
            radius: 0.0,
            range_u: [-half[0], half[0]],
            range_v: [-half[1], half[1]],
        }
    }

    pub fn disc(kind: Kind, center: [f64; 3], axes: [[f64; 3]; 3], radius: f64) -> Self {
        Surface {
            form: Form::Disc,
            kind,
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
            kind: Kind::Round,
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
            kind: Kind::Round,
            center,
            axes,
            radius,
            range_u: [0.0, TAU],
            range_v: [-FRAC_PI_2, FRAC_PI_2],
        }
    }

    /// The point in space at parameters (u, v).
    pub fn at(&self, [u, v]: [f64; 2]) -> [f64; 3] {
        // How far to go along each axis.
        let k = match self.form {
            Form::Flat => [u, v, 0.0],
            Form::Disc => [v * u.cos(), v * u.sin(), 0.0],
            Form::Tube => [self.radius * u.cos(), self.radius * u.sin(), v],
            Form::Ball => {
                let across = self.radius * v.cos();
                [across * u.cos(), across * u.sin(), self.radius * v.sin()]
            }
        };
        let a = &self.axes;
        std::array::from_fn(|i| self.center[i] + k[0] * a[0][i] + k[1] * a[1][i] + k[2] * a[2][i])
    }

    /// Positive where a round surface is turned towards `eye`, negative where
    /// it is turned away, and zero on its outline.
    pub fn facing(&self, [u, v]: [f64; 2], eye: [f64; 3]) -> f64 {
        let k = match self.form {
            Form::Flat | Form::Disc => [0.0, 0.0, 1.0],
            Form::Tube => [u.cos(), u.sin(), 0.0],
            Form::Ball => [v.cos() * u.cos(), v.cos() * u.sin(), v.sin()],
        };
        let e = sub(eye, self.center);
        (0..3).map(|i| k[i] * dot(e, self.axes[i])).sum::<f64>() - self.radius
    }

    /// Cells along u and v that are about as fine as `n × n` on a box face.
    pub fn cells(&self, n: usize) -> [usize; 2] {
        match self.form {
            Form::Flat => [n, n],
            Form::Disc => [2 * n, n / 2],
            Form::Tube | Form::Ball => [2 * n, n],
        }
    }
}
