//! f as a density: points throughout the shapes, more of them where f is
//! stronger, like the measured places of an electron. Or fog: evenly spread,
//! more opaque where f is stronger.
//!
//! Space is divided into cells, each with an endless series of places that is
//! always the same. The first place has a height between 0 and 1, the next one
//! between 1 and 2, and so on, and a point is there while f, times a factor that
//! is the same everywhere, is above its height. So the density follows f
//! exactly. In each cell only the places below its strongest value need a look.
//! The points stay where they are when a shape moves, and come and go one by one
//! when f changes with time.

use crate::mesh::Point;
use crate::parallel;
use crate::scene::{Field, Part, bounds};
use crate::style::{Density, Style};

/// Cells along the longest side, at least half and at most all of this.
const CELLS: f64 = 36.0;
/// Where f is measured in a cell: in the middle of its eighths.
const SAMPLES: usize = 8;
/// Between those f may be stronger by this much.
const HEADROOM: f64 = 1.4;
/// No more places than this are tried for each point asked for.
const TRIES: f64 = 12.0;
/// How gradually a point appears: it is all there when f is this much larger
/// than where it began to.
const SOFT: f64 = 0.3;

/// Where points may be. It stays the same while time passes.
pub struct Plan {
    /// The cells of a block of space, along x, y and z.
    cells: Vec<[i32; 3]>,
    size: [usize; 3],
    /// Side of a cell.
    side: f64,
    field: Field,
    style: Style,
    /// Points in a cell for each unit of f.
    factor: f64,
    /// Fog is as thick as it gets at this strength.
    full: f64,
    /// Puffs of fog in the whole block.
    puffs: usize,
    /// Radius of the points.
    pub radius: f64,
}

/// A point, or a puff of fog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub at: Point,
    /// f there, for the color.
    pub value: f64,
    /// Not counting the opacity they all have.
    pub alpha: f32,
}

/// Seemingly random numbers from 0 to 1, the same for the same start.
struct Chance(u64);

impl Chance {
    fn new([x, y, z]: [i32; 3]) -> Chance {
        let key = |c: i32| u64::from(c as u32 & 0x1f_ffff);
        Chance(key(x) << 42 | key(y) << 21 | key(z))
    }

    /// SplitMix64.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

impl Plan {
    /// Measures `f` at each of `times`. `None` if there is nothing to show.
    pub fn new(
        parts: &[Part],
        style: &Style,
        times: &[f64],
        f: impl Fn(Point, f64) -> f64 + Sync,
    ) -> Option<Plan> {
        let [lo, hi] = bounds(parts)?;
        let longest = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
        if style.density == Density::Off || longest <= 0.0 {
            return None;
        }
        // A power of 2, so that it rarely changes when a shape does.
        let side = (longest / CELLS).log2().ceil().exp2();
        let from = lo.map(|c| (c / side).floor() as i32);
        let to = hi.map(|c| (c / side).ceil() as i32);
        let cells: Vec<[i32; 3]> = (from[0]..to[0])
            .flat_map(|x| (from[1]..to[1]).map(move |y| (x, y)))
            .flat_map(|(x, y)| (from[2]..to[2]).map(move |z| [x, y, z]))
            .collect();
        let field = Field::new(parts);

        // The samples inside the shapes, averaged over time.
        let strengths: Vec<f64> = parallel::map(&cells, |&cell| {
            let inside = samples(cell, side).filter(|&p| field.solid(p).0 < 0.0);
            let average = |p| {
                let sum: f64 = times.iter().map(|&t| style.measure.of(f(p, t))).sum();
                sum / times.len() as f64
            };
            inside.map(average).collect::<Vec<_>>()
        })
        .into_iter()
        .flatten()
        .collect();
        let total: f64 = strengths.iter().sum();
        if total <= 0.0 || !total.is_finite() {
            return None;
        }
        // A tenth of everything is where f is stronger than this.
        let mut sorted = strengths;
        sorted.sort_by(f64::total_cmp);
        let mut sum = 0.0;
        let full = sorted.iter().find(|&&w| {
            sum += w;
            sum >= 0.9 * total
        });
        let full = full.copied().unwrap_or(1.0);

        let amount = f64::from(style.points);
        let filled = sorted.len() as f64 / SAMPLES as f64;
        let radius = f64::from(style.point_size)
            * match style.density {
                // Wide enough to run together.
                Density::Fog => 2.0 * side * (filled / amount).cbrt(),
                _ => 0.0032 * longest,
            };
        Some(Plan {
            size: std::array::from_fn(|k| (to[k] - from[k]) as usize),
            side,
            field,
            style: *style,
            factor: amount * SAMPLES as f64 / total,
            full,
            puffs: (amount * (cells.len() as f64 / filled).min(TRIES)) as usize,
            cells,
            radius,
        })
    }

    /// The points for `f`.
    pub fn dots(&self, f: impl Fn(Point) -> f64 + Sync) -> Vec<Dot> {
        let strength = |p| self.style.measure.of(f(p));
        if self.style.density == Density::Fog {
            return self.fog(f);
        }
        let tries: Vec<f64> = {
            let most = parallel::map(&self.cells, |&cell| {
                if self.outside(cell) {
                    return 0.0;
                }
                samples(cell, self.side).map(strength).fold(0.0, f64::max)
            });
            (0..most.len())
                .map(|i| HEADROOM * self.factor * self.around(&most, i))
                .collect()
        };
        // If f is far too strong somewhere, that place is not filled.
        let limit = TRIES * f64::from(self.style.points);
        let share = (limit / tries.iter().sum::<f64>()).min(1.0);

        let work: Vec<([i32; 3], f64)> = (self.cells.iter().copied())
            .zip(tries.into_iter().map(|n| n * share))
            .filter(|&(cell, n)| n > 0.0 && !self.outside(cell))
            .collect();
        parallel::map(&work, |&(cell, tries)| {
            let mut chance = Chance::new(cell);
            let mut out = Vec::new();
            for i in 0.. {
                let height = f64::from(i) + chance.next();
                let at = cell.map(|c| (f64::from(c) + chance.next()) * self.side);
                if f64::from(i) >= tries {
                    break;
                }
                if height >= tries || self.field.solid(at).0 >= 0.0 {
                    continue;
                }
                let value = f(at);
                let w = self.style.measure.of(value);
                let alpha = ((self.factor * w / height - 1.0) / SOFT).clamp(0.0, 1.0);
                if alpha > 0.0 {
                    out.push(Dot {
                        at,
                        value,
                        alpha: alpha as f32,
                    });
                }
            }
            out
        })
        .into_iter()
        .flatten()
        .collect()
    }

    /// Puffs in places that are spread as evenly as can be, or it would look
    /// lumpy (Roberts's R3 sequence).
    fn fog(&self, f: impl Fn(Point) -> f64 + Sync) -> Vec<Dot> {
        const STEP: Point = [0.819_172_513, 0.671_043_606, 0.549_700_477];
        let corner = self.cells[0];
        let all: Vec<usize> = (0..self.puffs).collect();
        let puff = |&i: &usize| {
            let at: Point = std::array::from_fn(|k| {
                let share = (0.5 + i as f64 * STEP[k]).fract();
                (f64::from(corner[k]) + share * self.size[k] as f64) * self.side
            });
            if self.field.solid(at).0 >= 0.0 {
                return None;
            }
            let value = f(at);
            let alpha = (self.style.measure.of(value) / self.full).min(1.0) as f32;
            (alpha > 0.002).then_some(Dot { at, value, alpha })
        };
        parallel::map(&all, puff).into_iter().flatten().collect()
    }

    /// Whether all of a cell is outside the shapes.
    fn outside(&self, cell: [i32; 3]) -> bool {
        let middle = cell.map(|c| (f64::from(c) + 0.5) * self.side);
        self.field.solid(middle).0 > 0.87 * self.side
    }

    /// The largest value in cell `i` and the ones next to it.
    fn around(&self, values: &[f64], i: usize) -> f64 {
        let [_, ny, nz] = self.size;
        let at = [i / nz / ny, i / nz % ny, i % nz];
        let mut most = values[i];
        for (k, stride) in [ny * nz, nz, 1].into_iter().enumerate() {
            if at[k] > 0 {
                most = most.max(values[i - stride]);
            }
            if at[k] + 1 < self.size[k] {
                most = most.max(values[i + stride]);
            }
        }
        most
    }
}

/// The middles of a cell's eighths.
fn samples(cell: [i32; 3], side: f64) -> impl Iterator<Item = Point> {
    (0..SAMPLES).map(move |i| {
        let half = [i & 1, i >> 1 & 1, i >> 2].map(|h| 0.25 + 0.5 * h as f64);
        std::array::from_fn(|k| (f64::from(cell[k]) + half[k]) * side)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Op;
    use crate::slicebox::Preset;
    use crate::style::Measure;

    const POINTS: Style = Style {
        points: 20_000,
        ..Style::DENSITY
    };

    fn dots(parts: &[Part], style: &Style, f: impl Fn(Point) -> f64 + Sync) -> Vec<Dot> {
        let plan = Plan::new(parts, style, &[0.0], |p, _| f(p));
        plan.map_or(Vec::new(), |plan| plan.dots(f))
    }

    fn block() -> Vec<Part> {
        vec![Part::new(Preset::Block.slice_box())]
    }

    /// The share of the points for which `test` holds.
    fn share(dots: &[Dot], test: impl Fn(Point) -> bool) -> f64 {
        let weight = |d: &Dot| f64::from(d.alpha);
        let some: f64 = dots.iter().filter(|d| test(d.at)).map(weight).sum();
        some / dots.iter().map(weight).sum::<f64>()
    }

    #[test]
    fn the_density_follows_f() {
        let half = block()[0].shape.half;
        let center = block()[0].shape.center;
        let x = |p: Point| (p[0] - center[0]) / half[0];
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.02, "{a} {b}");
        // Evenly.
        let d = dots(&block(), &POINTS, |_| -3.0);
        near(d.len() as f64 / 20_000.0, 1.0);
        near(share(&d, |p| x(p) > 0.5), 0.25);
        // Proportional to |x|, or to x².
        let d = dots(&block(), &POINTS, x);
        near(share(&d, |p| x(p).abs() < 0.5), 0.25);
        let square = Style {
            measure: Measure::Square,
            ..POINTS
        };
        let d = dots(&block(), &square, x);
        near(share(&d, |p| x(p).abs() < 0.5), 0.125);
        // Concentrated in a small part, there are still a lot of them.
        let d = dots(&block(), &POINTS, |p| (-4.0 * x(p).abs() * half[0]).exp());
        assert!(d.len() > 15_000, "{}", d.len());
        near(
            share(&d, |p| x(p).abs() * half[0] < 0.25),
            1.0 - (-1.0_f64).exp(),
        );
    }

    #[test]
    fn points_are_inside_the_shapes() {
        let mut parts = block();
        let mut hole = Part::new(Preset::Sphere.slice_box());
        hole.op = Op::Subtract;
        parts.push(hole);
        let field = Field::new(&parts);
        for density in [Density::Points, Density::Fog] {
            let d = dots(&parts, &Style { density, ..POINTS }, |_| 1.0);
            assert!(d.len() > 10_000);
            assert!(d.iter().all(|d| field.solid(d.at).0 < 0.0));
        }
    }

    #[test]
    fn nothing_to_show() {
        assert!(dots(&block(), &Style::RIVER, |_| 1.0).is_empty());
        assert!(dots(&block(), &POINTS, |_| 0.0).is_empty());
        assert!(dots(&block(), &POINTS, |_| f64::NAN).is_empty());
        assert!(dots(&[], &POINTS, |_| 1.0).is_empty());
        // A flat slice has no inside.
        let slice = vec![Part::new(Preset::Flat.slice_box())];
        assert!(dots(&slice, &POINTS, |_| 1.0).is_empty());
        // Too strong at one place to be true, but no more points than usual.
        let spike = |p: Point| 1.0 / p.iter().map(|c| c * c).sum::<f64>().powi(3);
        assert!(dots(&block(), &POINTS, spike).len() < 300_000);
    }

    #[test]
    fn points_stay_where_they_are() {
        // Time takes few away and brings few at once.
        let f = |p: Point, t: f64| (p[0] - t).sin();
        let plan = Plan::new(&block(), &POINTS, &[0.0, 1.0, 2.0], f).unwrap();
        let [a, b] = [0.0, 0.02].map(|t| plan.dots(|p| f(p, t)));
        let key = |d: &Dot| d.at.map(f64::to_bits);
        let before: std::collections::HashSet<_> = a.iter().map(key).collect();
        let same = b.iter().filter(|d| before.contains(&key(d))).count();
        assert!(same as f64 > 0.95 * b.len() as f64);
        // What moves takes its points along, wherever it goes.
        let packet = |p: Point, t: f64| (-4.0 * ((p[0] - t).powi(2) + p[1].powi(2))).exp();
        let plan = Plan::new(&block(), &POINTS, &[0.0, 4.0], packet).unwrap();
        for t in [0.0, 1.0, 2.6, 4.0] {
            let n = plan.dots(|p| packet(p, t)).len() as f64 / 20_000.0;
            assert!((n - 1.0).abs() < 0.1, "{t}: {n}");
        }
        // Neither does moving a shape within the grid.
        let mut moved = block();
        moved[0].shape.center[0] += 0.05;
        let [a, b] = [block(), moved].map(|p| dots(&p, &POINTS, |_| 1.0));
        let before: std::collections::HashSet<_> = a.iter().map(key).collect();
        let same = b.iter().filter(|d| before.contains(&key(d))).count();
        assert!(same as f64 > 0.9 * b.len() as f64, "{same}");
    }
}
