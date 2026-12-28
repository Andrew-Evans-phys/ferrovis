//! The orbit camera and its projection. World space has z up.

use std::f64::consts::PI;

/// An orbit camera: it looks at `target` from `distance` away, at angle `yaw`
/// around the vertical axis and `pitch` above the horizontal plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub target: [f64; 3],
    pub distance: f64,
    /// Radians around +z, measured from +x.
    pub yaw: f64,
    /// Radians above the x–y plane, kept inside (−π/2, π/2).
    pub pitch: f64,
    /// Vertical field of view, radians.
    pub fov_y: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            target: [0.0, 0.0, 0.0],
            distance: 28.0,
            yaw: -0.6,
            pitch: 0.45,
            fov_y: 0.7,
        }
    }
}

const NEAR: f64 = 0.05;
const FAR: f64 = 1000.0;
const MAX_PITCH: f64 = PI / 2.0 - 0.02;

impl Camera {
    pub fn eye(&self) -> [f64; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let t = self.target;
        let d = self.distance;
        [t[0] + d * cp * cy, t[1] + d * cp * sy, t[2] + d * sp]
    }

    /// Orbit by pixel deltas: dragging right turns the scene right, dragging
    /// up looks down from higher.
    pub fn orbit(&mut self, dx_px: f64, dy_px: f64) {
        self.yaw -= dx_px * 0.008;
        self.pitch = (self.pitch + dy_px * 0.008).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Zooms towards the target: `factor` > 1 comes closer.
    pub fn zoom(&mut self, factor: f64) {
        self.distance = (self.distance / factor).clamp(0.5, 500.0);
    }

    /// Moves the target in the view plane, so the scene follows the pointer.
    pub fn pan(&mut self, dx_px: f64, dy_px: f64, height_px: f64) {
        let (right, up, _) = self.basis();
        let per_px = 2.0 * self.distance * (self.fov_y / 2.0).tan() / height_px;
        for i in 0..3 {
            self.target[i] += (-dx_px * right[i] + dy_px * up[i]) * per_px;
        }
    }

    /// Unit vectors: right, up and forward (from the eye towards the target).
    fn basis(&self) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let e = self.eye();
        let f = normalize(sub(self.target, e));
        let right = normalize(cross(f, [0.0, 0.0, 1.0]));
        let up = cross(right, f);
        (right, up, f)
    }

    /// The combined view and projection matrix (column-major, as WGSL wants),
    /// mapping world points to wgpu clip space (depth 0..1).
    pub fn view_proj(&self, aspect: f64) -> [[f32; 4]; 4] {
        let (r, u, f) = self.basis();
        let e = self.eye();
        // View: rows are the camera axes; the camera looks down −z.
        let view = [
            [r[0], u[0], -f[0], 0.0],
            [r[1], u[1], -f[1], 0.0],
            [r[2], u[2], -f[2], 0.0],
            [-dot(r, e), -dot(u, e), dot(f, e), 1.0],
        ];
        let t = 1.0 / (self.fov_y / 2.0).tan();
        let proj = [
            [t / aspect, 0.0, 0.0, 0.0],
            [0.0, t, 0.0, 0.0],
            [0.0, 0.0, FAR / (NEAR - FAR), -1.0],
            [0.0, 0.0, NEAR * FAR / (NEAR - FAR), 0.0],
        ];
        let mut m = [[0.0_f32; 4]; 4];
        for (c, col) in m.iter_mut().enumerate() {
            for (row, out) in col.iter_mut().enumerate() {
                *out = (0..4).map(|k| proj[k][row] * view[c][k]).sum::<f64>() as f32;
            }
        }
        m
    }

    /// Precomputes the projection for a view `size` pixels wide and tall.
    pub fn projector(&self, size: [f64; 2]) -> Projector {
        Projector {
            m: self.view_proj(size[0] / size[1]),
            size,
        }
    }
}

/// A camera's projection for one view size.
#[derive(Debug, Clone, Copy)]
pub struct Projector {
    m: [[f32; 4]; 4],
    size: [f64; 2],
}

impl Projector {
    /// Screen position (pixels, y down) and depth (0 near … 1 far) of `p`;
    /// `None` in front of the near plane or behind the camera.
    pub fn project(&self, p: [f64; 3]) -> Option<([f64; 2], f64)> {
        let m = &self.m;
        let row = |r: usize| (0..3).map(|c| m[c][r] as f64 * p[c]).sum::<f64>() + m[3][r] as f64;
        let w = row(3);
        if w < NEAR {
            return None;
        }
        let (x, y, z) = (row(0) / w, row(1) / w, row(2) / w);
        Some((
            [
                (x + 1.0) / 2.0 * self.size[0],
                (1.0 - y) / 2.0 * self.size[1],
            ],
            z,
        ))
    }

    /// How far in front of the near plane `p` is (positive where it can be
    /// drawn), for clipping lines and polygons in world space.
    pub fn clearance(&self, p: [f64; 3]) -> f64 {
        let m = &self.m;
        (0..3).map(|c| m[c][3] as f64 * p[c]).sum::<f64>() + m[3][3] as f64 - NEAR * 1.001
    }
}

pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn normalize(a: [f64; 3]) -> [f64; 3] {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}
