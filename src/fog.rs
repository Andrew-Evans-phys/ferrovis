//! f as fog: a volume that is more opaque where f is stronger, with light from
//! above. Here f is measured on a grid, with how much of the light gets to each
//! place. The GPU walks along the ray of every pixel through it (`fs_fog` in
//! `stage.wgsl`).

use std::sync::Arc;

use crate::camera::{Camera, NEAR};
use crate::field::Scale;
use crate::mesh::Point;
use crate::parallel;
use crate::scene::{Field, Part, bounds};
use crate::stage::StageFog;
use crate::style::{Density, Style};

/// Voxels along the longest side, and fewer if f changes with time.
const VOXELS: f64 = 96.0;
const MOVING: f64 = 64.0;
/// Toward the light: this much to the side for every step up.
const SLANT: [f64; 2] = [0.1, -0.6];
/// Half floats only reach so far.
const MOST: f64 = 1000.0;

/// Where f is measured. It stays the same while time passes.
pub struct Grid {
    low: Point,
    side: f64,
    size: [usize; 3],
    /// To the surface of the shapes, in voxels; less than 0 inside.
    distances: Vec<f32>,
    exponent: f64,
    /// The size of f where fog is nearly as thick as it gets.
    full: f64,
}

/// Fog for one moment, as the GPU takes it: four half floats for each voxel.
#[derive(Debug)]
pub struct Volume {
    pub size: [u32; 3],
    pub texels: Vec<u8>,
    corners: [Point; 2],
    side: f64,
    exponent: f64,
    full: f64,
}

impl Grid {
    /// Measures `f` at each of `times`. `None` if there is nothing to show.
    pub fn new(
        parts: &[Part],
        style: &Style,
        times: &[f64],
        f: impl Fn(Point, f64) -> f64 + Sync,
    ) -> Option<Grid> {
        let [lo, hi] = bounds(parts)?;
        let longest = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
        if style.density != Density::Fog || longest <= 0.0 {
            return None;
        }
        let side = longest / if times.len() > 1 { MOVING } else { VOXELS };
        let mut grid = Grid {
            // One more all around, so that the surface is inside the grid.
            low: lo.map(|c| c - side),
            side,
            size: std::array::from_fn(|k| ((hi[k] - lo[k]) / side).ceil() as usize + 2),
            distances: Vec::new(),
            exponent: style.exponent(),
            full: 1.0,
        };
        let field = Field::new(parts);
        grid.distances = grid.measure(|p| (field.solid(p).0 / side).clamp(-4.0, 4.0) as f32);

        // Every fifth voxel will do; that is not in line with the grid.
        let some: Vec<usize> = (0..grid.distances.len())
            .step_by(5)
            .filter(|&i| grid.distances[i] < 0.0)
            .collect();
        let mut strengths = parallel::map(&some, |&i| {
            let p = grid.at(i);
            let sum: f64 = times.iter().map(|&t| style.strength(f(p, t))).sum();
            sum / times.len() as f64
        });
        let total: f64 = strengths.iter().sum();
        if total <= 0.0 || !total.is_finite() {
            return None;
        }
        strengths.sort_by(f64::total_cmp);
        // Two fifths of everything are where f is stronger than this, if the
        // strengths are raised to `power`.
        let strong = |power: f64| {
            let total: f64 = strengths.iter().map(|w| w.powf(power)).sum();
            let mut sum = 0.0;
            let found = strengths.iter().find(|w| {
                sum += w.powf(power);
                sum >= 0.6 * total
            });
            found.map_or(1.0, |w| w.powf(1.0 / grid.exponent))
        };
        // Halfway between with and without the style's power. With it alone, a
        // large one would leave little more than a dim spot, and without it the
        // fog would only get a harder edge.
        grid.full = (strong(1.0) * strong(1.0 / f64::from(style.power))).sqrt();
        Some(grid)
    }

    /// The middle of voxel `i`. They follow each other along x, then y, then z.
    fn at(&self, i: usize) -> Point {
        let [nx, ny, _] = self.size;
        let cell = [i % nx, i / nx % ny, i / nx / ny];
        std::array::from_fn(|k| self.low[k] + (cell[k] as f64 + 0.5) * self.side)
    }

    /// `of` for every voxel.
    fn measure<T: Send>(&self, of: impl Fn(Point) -> T + Sync) -> Vec<T> {
        let [nx, ny, nz] = self.size;
        let rows: Vec<usize> = (0..ny * nz).collect();
        let row = |&r: &usize| -> Vec<T> { (r * nx..).take(nx).map(|i| of(self.at(i))).collect() };
        parallel::map(&rows, row).into_iter().flatten().collect()
    }

    /// The fog for `f`.
    pub fn fill(&self, f: impl Fn(Point) -> f64 + Sync) -> Volume {
        let values = self.measure(|p| {
            let v = f(p) / self.full;
            if v.is_finite() {
                v.clamp(-MOST, MOST) as f32
            } else {
                0.0
            }
        });
        let strengths: Vec<f32> = (values.iter().zip(&self.distances))
            .map(|(&v, &d)| {
                let inside = (0.5 - d).clamp(0.0, 1.0);
                // Full strength is approached, not cut off, as in the shader.
                inside * (1.0 - (-1.5 * f64::from(v).abs().powf(self.exponent)).exp()) as f32
            })
            .collect();
        let shade = self.shade(&strengths);
        let turned = self.turned(&strengths);
        let mut texels = Vec::with_capacity(8 * values.len());
        for (i, &v) in values.iter().enumerate() {
            for x in [v, self.distances[i], shade[i], turned[i]] {
                texels.extend_from_slice(&half(x).to_ne_bytes());
            }
        }
        Volume {
            size: self.size.map(|n| n as u32),
            texels,
            corners: [
                self.low,
                std::array::from_fn(|k| self.low[k] + self.size[k] as f64 * self.side),
            ],
            side: self.side,
            exponent: self.exponent,
            full: self.full,
        }
    }

    /// How much fog there is between each voxel and the light, as the length of
    /// a way through fog of full strength. Goes down layer by layer, each adding
    /// to what is above it.
    fn shade(&self, strengths: &[f32]) -> Vec<f32> {
        let [nx, ny, nz] = self.size;
        let step = (self.side * (1.0 + SLANT[0].powi(2) + SLANT[1].powi(2)).sqrt()) as f32;
        let slant = SLANT.map(|s| s as f32);
        let mut shade = vec![0.0; strengths.len()];
        for z in (0..nz - 1).rev() {
            let (below, above) = shade.split_at_mut((z + 1) * nx * ny);
            let from = (z + 1) * nx * ny;
            // What is above a place in the layer, 0 beside the grid.
            let get = |x: i32, y: i32| {
                if x < 0 || y < 0 || x >= nx as i32 || y >= ny as i32 {
                    return 0.0;
                }
                let i = y as usize * nx + x as usize;
                above[i] + step * strengths[from + i]
            };
            for (i, out) in below[z * nx * ny..].iter_mut().enumerate() {
                let (x, y) = ((i % nx) as f32 + slant[0], (i / nx) as f32 + slant[1]);
                let (a, b) = (x.floor(), y.floor());
                let (u, v) = (x - a, y - b);
                let (a, b) = (a as i32, b as i32);
                let near = get(a, b) * (1.0 - u) + get(a + 1, b) * u;
                let far = get(a, b + 1) * (1.0 - u) + get(a + 1, b + 1) * u;
                *out = near * (1.0 - v) + far * v;
            }
        }
        shade
    }

    /// How far the outside of the fog is turned to the light at each voxel: 1
    /// is toward it, -1 away from it. The outside is where the fog gets thinner.
    fn turned(&self, strengths: &[f32]) -> Vec<f32> {
        let [nx, ny, nz] = self.size;
        let long = (1.0 + SLANT[0].powi(2) + SLANT[1].powi(2)).sqrt();
        let light = [SLANT[0], SLANT[1], 1.0].map(|c| (c / long) as f32);
        let layers: Vec<usize> = (0..nz).collect();
        let layer = |&z: &usize| -> Vec<f32> {
            (z * nx * ny..(z + 1) * nx * ny)
                .map(|i| {
                    let cell = [i % nx, i / nx % ny, z];
                    let slope: [f32; 3] = std::array::from_fn(|k| {
                        let stride = [1, nx, nx * ny][k];
                        if cell[k] == 0 || cell[k] + 1 == self.size[k] {
                            return 0.0;
                        }
                        strengths[i - stride] - strengths[i + stride]
                    });
                    let size = slope.iter().map(|c| c * c).sum::<f32>().sqrt();
                    let along: f32 = (0..3).map(|k| slope[k] * light[k]).sum();
                    // Where it hardly changes there is no outside.
                    along / (size + 0.003)
                })
                .collect()
        };
        parallel::map(&layers, layer)
            .into_iter()
            .flatten()
            .collect()
    }
}

/// `volume` as `camera` sees it. `painted` and `through` are how much shows of
/// all of it, and of what is behind a surface.
pub fn seen(
    volume: &Arc<Volume>,
    camera: &Camera,
    aspect: f64,
    style: &Style,
    scale: Scale,
    [painted, through]: [f32; 2],
) -> StageFog {
    let [right, up, forward] = camera.rays(aspect);
    let [low, high] = volume.corners;
    let longest = (0..3).map(|k| high[k] - low[k]).fold(0.0, f64::max);
    // Fog of full strength that is a twelfth as deep as everything lets this
    // much through. At an opacity of 1 that is almost nothing.
    let clear = 1.0 - 0.995 * f64::from(style.point_opacity);
    let thickness = -clear.ln() / (longest / 12.0);
    let mut params: Vec<f32> = Vec::with_capacity(4 * (7 + 65));
    for (v, last) in [
        (camera.eye(), f64::from(through)),
        (right, thickness),
        (up, volume.exponent),
        (forward, volume.full / scale.max),
        (low, volume.side),
        (high, f64::from(painted)),
        ([NEAR, 0.0, 0.0], 0.0),
    ] {
        params.extend(v.iter().chain([&last]).map(|&x| x as f32));
    }
    for i in 0..=64 {
        let c = style.color(f64::from(i) / 32.0 - 1.0);
        params.extend([c.0, c.1, c.2].map(|x| f32::from(x) / 255.0));
        params.push(1.0);
    }
    StageFog {
        volume: Arc::clone(volume),
        params,
    }
}

/// The bits of `x` as a half float. Too small ones become 0; none are too large.
fn half(x: f32) -> u16 {
    let bits = x.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    // Rounded to 10 bits after the first.
    let rest = (bits & 0x7fff_ffff) + 0x1000;
    let least = 113 << 23;
    if rest < least {
        return sign;
    }
    sign | ((rest - (112 << 23)) >> 13) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Op;
    use crate::slicebox::Preset;

    const FOG: Style = Style {
        density: Density::Fog,
        ..Style::DENSITY
    };

    fn block() -> Vec<Part> {
        vec![Part::new(Preset::Block.slice_box())]
    }

    /// The numbers of the voxel at `p`.
    fn texel(v: &Volume, p: Point) -> [f32; 3] {
        let cell: [usize; 3] =
            std::array::from_fn(|k| ((p[k] - v.corners[0][k]) / v.side) as usize);
        let [nx, ny, _] = v.size.map(|n| n as usize);
        let i = 8 * (cell[0] + nx * (cell[1] + ny * cell[2]));
        std::array::from_fn(|k| {
            let b = &v.texels[i + 2 * k..];
            unhalf(u16::from_ne_bytes([b[0], b[1]]))
        })
    }

    fn unhalf(h: u16) -> f32 {
        let size = if h & 0x7fff == 0 {
            0.0
        } else {
            f32::from_bits((u32::from(h & 0x7fff) << 13) + (112 << 23))
        };
        if h & 0x8000 == 0 { size } else { -size }
    }

    #[test]
    fn half_floats() {
        for x in [0.0, 1.0, -1.0, 0.1, -3.75, 1000.0, 0.001] {
            assert!((unhalf(half(x)) - x).abs() <= x.abs() / 2000.0, "{x}");
        }
        assert_eq!(half(1.0), 0x3c00);
        assert_eq!(half(-2.0), 0xc000);
        assert_eq!(half(1e-9), 0);
    }

    #[test]
    fn fog_follows_f_and_the_shapes() {
        let mut parts = block();
        let mut hole = Part::new(Preset::Sphere.slice_box());
        hole.op = Op::Subtract;
        hole.shape.center = [0.0; 3];
        parts.push(hole);
        let f = |p: Point| if p[0] > 0.0 { 2.0 } else { -1.0 };
        let grid = Grid::new(&parts, &FOG, &[0.0], |p, _| f(p)).unwrap();
        assert_eq!(grid.full, 2.0);
        let v = grid.fill(f);
        assert_eq!(v.texels.len(), 8 * v.size.iter().product::<u32>() as usize);
        let half = parts[0].shape.half;
        let corner = [half[0] - 0.5, half[1] - 0.5, 1.0 - half[2]];
        let [value, distance, below] = texel(&v, corner);
        assert_eq!(value, 1.0);
        assert!(distance < -1.0);
        assert_eq!(texel(&v, [-corner[0], corner[1], corner[2]])[0], -0.5);
        // Values, and where fog is thick, do not depend on the power here.
        let style = Style { power: 3.0, ..FOG };
        let grid = Grid::new(&parts, &style, &[0.0], |p, _| f(p)).unwrap();
        assert!((grid.full - 2.0).abs() < 1e-9 && grid.exponent == 3.0);
        assert!(texel(&v, [0.0; 3])[1] > 1.0);
        // Light comes from above.
        let above = texel(&v, [corner[0], corner[1], half[2] - 0.5])[2];
        assert!(above < below, "{above} {below}");
    }

    #[test]
    fn nothing_to_show() {
        let some = |parts: &[Part], style: &Style, v: f64| {
            Grid::new(parts, style, &[0.0], move |_, _| v).is_some()
        };
        assert!(some(&block(), &FOG, 1.0));
        assert!(!some(&block(), &Style::DENSITY, 1.0));
        assert!(!some(&block(), &FOG, 0.0));
        assert!(!some(&block(), &FOG, f64::NAN));
        assert!(!some(&[], &FOG, 1.0));
        // A flat slice has no inside.
        assert!(!some(&[Part::new(Preset::Flat.slice_box())], &FOG, 1.0));
    }
}
