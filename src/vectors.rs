//! Vector fields: evaluating them, and laying out arrows and streamlines on
//! and inside the shapes.

use std::collections::{HashMap, HashSet};

use crate::camera::dot;
use crate::expr::Expr;
use crate::field::Scale;
use crate::mesh::{Point, between};
use crate::parallel;
use crate::scene::{Field, Part, Spot, bounds, spots};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Three typed components.
    Typed,
    /// The gradient of f.
    Gradient,
    /// The curl of the typed components.
    Curl,
}

impl Source {
    /// Whether it comes from the typed components.
    pub fn is_typed(self) -> bool {
        self != Source::Gradient
    }

    /// The field whose divergence and curl can be shown. For the curl that is
    /// the field it is the curl of: its own divergence is always 0.
    fn base(self) -> Source {
        match self {
            Source::Curl => Source::Typed,
            other => other,
        }
    }
}

/// What the surface's colors and contours show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// Only the shapes' edges.
    Nothing,
    Function,
    Strength,
    Divergence,
    Curl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Drawn {
    Arrows,
    Streamlines,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Inside,
    Surface,
}

/// What the vector panel sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vectors {
    pub on: bool,
    pub source: Source,
    pub shown: Shown,
    /// What is drawn throughout the shapes, and on their surface.
    pub inside: Option<Drawn>,
    pub surface: Option<Drawn>,
    /// Distance between arrows, or between the starts of streamlines.
    pub spacing: f64,
    /// Length of the longest arrows, in units of the spacing.
    pub size: f64,
    /// 0: all arrows are equally long. 1: length is proportional to strength.
    pub by_strength: f64,
    /// Of a streamline.
    pub length: f64,
    pub width: f32,
    pub opacity: f32,
    /// Its place in `style::PALETTES`: weak to strong.
    pub palette: usize,
    /// Pulses run along the streamlines.
    pub flow: bool,
}

impl Default for Vectors {
    fn default() -> Self {
        Vectors {
            on: false,
            source: Source::Typed,
            // Turning the field on adds it to f.
            shown: Shown::Function,
            inside: Some(Drawn::Arrows),
            surface: None,
            spacing: 1.5,
            size: 1.0,
            by_strength: 0.5,
            length: 16.0,
            width: 2.0,
            opacity: 0.9,
            palette: 0,
            flow: false,
        }
    }
}

impl Vectors {
    /// Whether pulses run along streamlines.
    pub fn flows(&self) -> bool {
        self.on && self.flow && self.draws(Drawn::Streamlines)
    }

    pub fn draws(&self, what: Drawn) -> bool {
        [self.inside, self.surface].contains(&Some(what))
    }
}

/// The field to start with.
pub const FIRST: [&str; 3] = ["-y", "x", "0"];

/// The typed functions.
pub struct Content {
    pub function: Expr,
    pub typed: [Expr; 3],
}

impl Content {
    pub fn vector(&self, source: Source, p: Point, t: f64) -> Point {
        match source {
            Source::Typed => std::array::from_fn(|k| self.typed[k].eval(p, t)),
            Source::Gradient => slopes(p, 1e-4, |q| [self.function.eval(q, t)]).map(|[d]| d),
            Source::Curl => curl(self.change(Source::Typed, p, t)),
        }
    }

    /// What the surface shows.
    pub fn scalar(&self, v: &Vectors, p: Point, t: f64) -> f64 {
        let shown = if v.on { v.shown } else { Shown::Function };
        let change = || self.change(v.source.base(), p, t);
        match shown {
            Shown::Nothing => 0.0,
            Shown::Function => self.function.eval(p, t),
            Shown::Strength => length(self.vector(v.source, p, t)),
            Shown::Divergence => {
                let d = change();
                clean(d[0][0] + d[1][1] + d[2][2], &d)
            }
            Shown::Curl => length(curl(change())),
        }
    }

    /// `[k][i]`: how component i changes along axis k. The step is wider than the
    /// gradient's own, or its rounding errors would show.
    fn change(&self, source: Source, p: Point, t: f64) -> [Point; 3] {
        slopes(p, 1e-3, |q| self.vector(source, q, t))
    }

    pub fn uses_time(&self, v: &Vectors) -> bool {
        self.function.uses_time()
            || v.on && v.source.is_typed() && self.typed.iter().any(Expr::uses_time)
    }
}

/// How `f` changes along x, y and z (central differences with step `h`).
fn slopes<const N: usize>(p: Point, h: f64, f: impl Fn(Point) -> [f64; N]) -> [[f64; N]; 3] {
    std::array::from_fn(|k| {
        let (mut a, mut b) = (p, p);
        a[k] -= h;
        b[k] += h;
        let (fa, fb) = (f(a), f(b));
        std::array::from_fn(|i| (fb[i] - fa[i]) / (2.0 * h))
    })
}

fn curl(d: [Point; 3]) -> Point {
    [
        clean(d[1][2] - d[2][1], &d),
        clean(d[2][0] - d[0][2], &d),
        clean(d[0][1] - d[1][0], &d),
    ]
}

/// 0 instead of what is left of terms that cancel. Scaled up, those rounding
/// errors would look like a field.
fn clean(sum: f64, terms: &[Point; 3]) -> f64 {
    let size: f64 = terms.iter().flatten().map(|x| x.abs()).sum();
    if sum.abs() <= 1e-5 * size { 0.0 } else { sum }
}

fn length(v: Point) -> f64 {
    dot(v, v).sqrt()
}

fn step(p: Point, d: Point, k: f64) -> Point {
    std::array::from_fn(|i| p[i] + k * d[i])
}

/// Tells strokes apart, and stays the same when shapes, sliders or the time
/// change a little.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id {
    /// The cube of the grid, or the spot on the surface, that it starts in.
    pub name: [i32; 3],
    pub drawn: Drawn,
    pub place: Place,
}

impl Id {
    /// Seemingly random, from 0 to 1.
    pub fn chance(&self) -> f32 {
        (scramble(self.name) >> 8) as f32 / (1 << 24) as f32
    }
}

/// An arrow or a streamline.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub id: Id,
    /// False if it should fade away, because there is no room for it any more.
    pub stays: bool,
    /// It grows from here,
    pub start: Point,
    /// which a streamline has as this point.
    pub seed: usize,
    pub points: Vec<Point>,
    /// The strength at each point, from 0 to 1.
    pub strength: Vec<f32>,
    /// How visible each point is, from 0 to 1. Near a border it fades, so that
    /// nothing appears or vanishes at once when the border moves.
    pub alpha: Vec<f32>,
    /// How many pulses are between the start and each point. They are farther
    /// apart, and so faster, where the field is stronger.
    pub clock: Vec<f32>,
    /// Arrowheads: at which point, and from where to where.
    pub heads: Vec<(usize, [Point; 2])>,
}

/// Pulses on a streamline follow each other after this many seconds,
pub const PULSE: f64 = 1.6;

/// and at this distance where the field is at full strength, or next to
/// nothing. Even the shortest has many points of the line, or it would flicker
/// instead of move.
const PULSE_LENGTH: [f64; 2] = [5.0, 1.5];

/// How bright a streamline is when a pulse got there `since` ago, with 1 for the
/// time between two. It rises softly at the front, and then fades slowly.
pub fn pulse(since: f64) -> f32 {
    const FRONT: f64 = 0.25;
    const LEAST: f64 = 0.2;
    let soft = |x: f64| x * x * (3.0 - 2.0 * x);
    let since = since.rem_euclid(1.0);
    let glow = if since < FRONT {
        soft(since / FRONT)
    } else {
        1.0 - soft((since - FRONT) / (1.0 - FRONT))
    };
    (LEAST + (1.0 - LEAST) * glow) as f32
}

/// The arrows and streamlines of `f`. `before` has those that are in the picture
/// now, and whether they stay. Such streamlines are preferred, so that a small
/// change of the shapes doesn't pick others.
pub fn strokes(
    v: &Vectors,
    parts: &[Part],
    scale: Scale,
    before: &HashMap<Id, bool>,
    f: impl Fn(Point) -> Point + Sync,
) -> Vec<Stroke> {
    let shapes = Field::new(parts);
    let bounds = bounds(parts);
    let mut out = Vec::new();
    // Flat slices have no inside, so there it goes on the surface, if that is
    // still free.
    if let Some(drawn) = v.inside
        && (bounds.is_some() || v.surface.is_none())
    {
        let starts = match bounds {
            Some(b) => grid(b, v.spacing, |p| -shapes.solid(p).0),
            None => spots(parts, v.spacing),
        };
        let solid = bounds.is_some();
        let place = Place::Inside;
        out = lay_out(v, drawn, place, &shapes, solid, starts, scale, before, &f);
    }
    if let Some(drawn) = v.surface {
        let starts = spots(parts, v.spacing);
        let place = Place::Surface;
        let on = lay_out(v, drawn, place, &shapes, false, starts, scale, before, &f);
        out.extend(on);
    }
    out
}

/// Through the inside if `solid`, otherwise along the surface.
#[allow(clippy::too_many_arguments)]
fn lay_out(
    v: &Vectors,
    drawn: Drawn,
    place: Place,
    shapes: &Field,
    solid: bool,
    mut starts: Vec<Spot>,
    scale: Scale,
    before: &HashMap<Id, bool>,
    f: &(impl Fn(Point) -> Point + Sync),
) -> Vec<Stroke> {
    starts.sort_by_key(|s| (scramble(s.name), s.name));
    let id = |s: &Spot| Id {
        name: s.name,
        drawn,
        place,
    };
    let field = |p: Point| {
        let d = f(p);
        let size = length(d);
        (size.is_finite() && size > 1e-9 * scale.max).then(|| (d.map(|c| c / size), size))
    };
    match drawn {
        Drawn::Arrows => parallel::map(&starts, |s| {
            let p = s.at;
            let (dir, size) = field(p)?;
            let strength = (size / scale.max).min(1.0);
            let long = 0.95 * v.spacing * v.size * strength.powf(v.by_strength);
            // On a surface the tail is on it, inside the middle is.
            let tail = if solid { step(p, dir, -long / 2.0) } else { p };
            let tip = step(tail, dir, long);
            let neck = step(tip, dir, -(0.4 * long).min(0.45));
            Some(Stroke {
                id: id(s),
                stays: true,
                start: p,
                seed: 0,
                points: vec![tail, neck],
                strength: vec![strength as f32; 2],
                alpha: vec![s.weight as f32; 2],
                clock: vec![0.0; 2],
                heads: vec![(1, [neck, tip])],
            })
        })
        .into_iter()
        .flatten()
        .collect(),
        Drawn::Streamlines => {
            let lines = parallel::map(&starts, |s| {
                let next = |p: Point, way: f64| {
                    if solid {
                        through(p, way, &field, |p| shapes.solid(p).0)
                    } else {
                        along(p, way, &field, |p| shapes.surface(p))
                    }
                };
                streamline(id(s), s, v.length, scale, next, field)
            });
            // Where lines crowd together, leave out those that start on
            // another one. One that was there before may stay unless it all but
            // lies on another.
            let (near, on) = (0.5 * v.spacing, 0.15 * v.spacing);
            let (mut near_taken, mut on_taken) = (HashSet::new(), HashSet::new());
            let (old, new): (Vec<_>, Vec<_>) =
                (lines.into_iter()).partition(|l| before.get(&l.id) == Some(&true));
            let olds = old.len();
            let mut out = Vec::new();
            for (i, mut line) in old.into_iter().chain(new).enumerate() {
                let most = line.alpha.iter().copied().fold(0.0, f32::max);
                let fits = if i < olds {
                    most > 0.0 && !on_taken.contains(&cube(line.start, on))
                } else {
                    most > 0.5 && !near_taken.contains(&cube(line.start, near))
                };
                line.stays = fits;
                if !fits && most > 0.0 && before.contains_key(&line.id) {
                    out.push(line);
                } else if fits {
                    near_taken.extend(line.points.iter().map(|&p| cube(p, near)));
                    on_taken.extend(line.points.iter().map(|&p| cube(p, on)));
                    out.push(line);
                }
            }
            out
        }
    }
}

/// The cube of a grid that `p` is in.
fn cube(p: Point, size: f64) -> [i32; 3] {
    p.map(|c| (c / size).floor() as i32)
}

/// An order without a direction, and the same every time.
fn scramble([x, y, z]: [i32; 3]) -> u32 {
    let h = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ z.wrapping_mul(83_492_791))
        as u32;
    (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d)
}

/// Points of a grid that stays where it is when the shapes move. `depth` is how
/// far inside a point is.
fn grid([lo, hi]: [Point; 2], spacing: f64, depth: impl Fn(Point) -> f64 + Sync) -> Vec<Spot> {
    const MOST: f64 = 40_000.0;
    let volume: f64 = (0..3).map(|k| hi[k] - lo[k] + spacing).product();
    let spacing = spacing.max((volume / MOST).cbrt());
    let soft = 0.3 * spacing.min(1.0);
    let (a, b) = (cube(lo, spacing), cube(hi, spacing));
    let cubes: Vec<[i32; 3]> = (a[0]..=b[0])
        .flat_map(|x| (a[1]..=b[1]).flat_map(move |y| (a[2]..=b[2]).map(move |z| [x, y, z])))
        .collect();
    // The middle of each cube, which keeps clear of the origin.
    parallel::map(&cubes, |&name| {
        let at = name.map(|c| (c as f64 + 0.5) * spacing);
        let depth = depth(at);
        (depth > 0.0).then(|| Spot {
            name,
            at,
            weight: (depth / soft).min(1.0),
        })
    })
    .into_iter()
    .flatten()
    .collect()
}

/// The length of a step along a streamline.
const STEP: f64 = 0.12;

/// Where a step ends, and whether the line ends there too.
type Next = Option<(Point, bool)>;

/// One step through space, forwards (`way` = 1) or backwards (−1), up to where
/// `distance` is no longer negative. (Runge–Kutta, fourth order.)
fn through(
    p: Point,
    way: f64,
    field: &impl Fn(Point) -> Option<(Point, f64)>,
    distance: impl Fn(Point) -> f64,
) -> Next {
    let h = way * STEP;
    let a = field(p)?.0;
    let b = field(step(p, a, h / 2.0))?.0;
    let c = field(step(p, b, h / 2.0))?.0;
    let d = field(step(p, c, h))?.0;
    let q = std::array::from_fn(|k| p[k] + h / 6.0 * (a[k] + 2.0 * (b[k] + c[k]) + d[k]));
    let (from, to) = (distance(p), distance(q));
    if to < 0.0 {
        Some((q, false))
    } else if from < 0.0 {
        Some((between(p, q, from / (from - to)), true))
    } else {
        None
    }
}

/// One step along a surface, following the part of the field that lies in it.
fn along(
    p: Point,
    way: f64,
    field: &impl Fn(Point) -> Option<(Point, f64)>,
    surface: impl Fn(Point) -> (f64, Point),
) -> Next {
    let flat = |p: Point| {
        let (v, _) = field(p)?;
        let (_, n) = surface(p);
        let v = step(v, n, -dot(v, n));
        let size = length(v);
        (size > 1e-3).then(|| v.map(|c| c / size))
    };
    let start = flat(p)?;
    let go = |h: f64| {
        let middle = step(p, start, way * h / 2.0);
        let mut q = step(p, flat(middle)?, way * h);
        // Far off the surface: over a sharp edge.
        if surface(q).0.abs() > 0.3 * STEP {
            return None;
        }
        // Back onto it. Near an edge that can take more than one go.
        for _ in 0..4 {
            let (d, n) = surface(q);
            if d.abs() < 1e-3 {
                return Some(q);
            }
            q = step(q, n, -d);
        }
        None
    };
    if let Some(q) = go(STEP) {
        return Some((q, false));
    }
    // As far as it goes, so that the end moves evenly when the edge does.
    let (mut far, mut most, mut end) = (0.0, STEP, None);
    for _ in 0..6 {
        let h = (far + most) / 2.0;
        match go(h) {
            Some(q) => (far, end) = (h, Some((q, true))),
            None => most = h,
        }
    }
    end
}

fn streamline(
    id: Id,
    spot: &Spot,
    longest: f64,
    scale: Scale,
    next: impl Fn(Point, f64) -> Next,
    field: impl Fn(Point) -> Option<(Point, f64)>,
) -> Stroke {
    let start = spot.at;
    let most = (longest / STEP / 2.0).ceil() as usize;
    let walk = |way: f64, most: usize| {
        let mut out = Vec::new();
        let mut p = start;
        let mut before = [0.0; 3];
        while out.len() < most {
            let Some((q, end)) = next(p, way) else { break };
            // A sharp turn: the field runs together here, and the line would
            // only jump from side to side.
            let ahead = step(q, p, -1.0);
            if dot(ahead, before) < 0.5 * length(ahead) * length(before) {
                break;
            }
            before = ahead;
            out.push(q);
            p = q;
            // Back where it began.
            if out.len() > 8 && length(step(p, start, -1.0)) < 0.6 * STEP {
                out.push(start);
                return (out, true);
            }
            if end {
                break;
            }
        }
        (out, false)
    };
    let (ahead, closed) = walk(1.0, 2 * most);
    let mut points = Vec::new();
    let mut seed = 0;
    if closed {
        points.push(start);
        points.extend(ahead);
    } else {
        points.extend(walk(-1.0, most).0.into_iter().rev());
        seed = points.len();
        points.push(start);
        points.extend(ahead.into_iter().take(most));
    }

    let strength: Vec<f32> = points
        .iter()
        .map(|&p| field(p).map_or(0.0, |(_, size)| (size / scale.max).min(1.0)) as f32)
        .collect();
    let mut clock = vec![0.0; points.len()];
    let mut way = vec![0.0; points.len()];
    for i in 1..points.len() {
        let far = length(step(points[i], points[i - 1], -1.0));
        way[i] = way[i - 1] + far;
        let [strong, weak] = PULSE_LENGTH;
        let apart = weak + (strong - weak) * strength[i] as f64;
        clock[i] = clock[i - 1] + (far / apart) as f32;
    }
    // Around a loop goes a whole number of pulses, or there would be a seam.
    let around = clock[points.len() - 1];
    if closed && around > 0.0 {
        let fit = around.round().max(1.0) / around;
        clock.iter_mut().for_each(|c| *c *= fit);
    }
    // Open ends are soft, and short lines faint.
    let whole = way[points.len() - 1];
    let weight = spot.weight * ((whole - 0.4) / 1.0).clamp(0.0, 1.0);
    let alpha = (way.iter())
        .map(|w| {
            let end = if closed { 1.0 } else { w.min(whole - w) / 0.6 };
            (weight * end.min(1.0)) as f32
        })
        .collect();
    // From the start, so that nothing jumps when the ends move.
    let zero = clock[seed];
    clock.iter_mut().for_each(|c| *c -= zero);
    // A head at the start and every few units from there.
    const APART: usize = 40;
    let mut at: Vec<usize> = (seed % APART..points.len())
        .step_by(APART)
        .filter(|&i| i >= 3)
        .collect();
    if at.is_empty() {
        at.push(points.len() / 2);
    }
    let heads = (at.into_iter().filter(|&i| i >= 3))
        .map(|i| (i, [points[i - 3], points[i]]))
        .collect();
    Stroke {
        id,
        stays: true,
        start,
        seed,
        points,
        strength,
        alpha,
        clock,
        heads,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Op;
    use crate::slicebox::Preset;

    fn content(typed: [&str; 3], f: &str) -> Content {
        Content {
            function: Expr::parse(f).unwrap(),
            typed: typed.map(|c| Expr::parse(c).unwrap()),
        }
    }

    /// Pulses move: no point of a line changes a lot from one frame to the next,
    /// or from one point to the next, also where a loop closes.
    /// Of many kinds: a name and the three components.
    const EXAMPLES: [(&str, [&str; 3]); 7] = [
        ("Vortex", ["-y", "x", "0"]),
        ("Helix", ["-y", "x", "3"]),
        (
            "Dipole",
            ["3x z/(r^5 + 1)", "3y z/(r^5 + 1)", "(3z^2 - r^2)/(r^5 + 1)"],
        ),
        (
            "ABC flow",
            ["sin(z) + cos(y)", "sin(x) + cos(z)", "sin(y) + cos(x)"],
        ),
        // Scaled to a third and moved to fit about the origin.
        (
            "Lorenz",
            ["10(y - x)", "x(3 - 3z) - y", "3x y - 8/3 (z + 25/3)"],
        ),
        ("Sources", ["sin(x)", "sin(y)", "sin(z)"]),
        ("Light wave", ["cos(z - 2t)", "sin(z - 2t)", "0"]),
    ];

    #[test]
    fn pulses_are_smooth() {
        let parts = [Part::new(Preset::Block.slice_box())];
        let v = Vectors {
            on: true,
            inside: Some(Drawn::Streamlines),
            ..Vectors::default()
        };
        for (name, text) in EXAMPLES {
            let field = text.map(|t| Expr::parse(t).unwrap());
            let f = |p: Point| field.each_ref().map(|e| e.eval(p, 0.0));
            let lines = strokes(&v, &parts, Scale { max: 3.0 }, &HashMap::new(), f);
            assert!(!lines.is_empty());
            let (mut frame, mut next) = (0.0_f32, 0.0_f32);
            for l in &lines {
                for k in 0..200 {
                    let beat = k as f64 / 60.0 / PULSE;
                    let at = |c: f32, beat: f64| pulse(beat - c as f64);
                    for (i, &c) in l.clock.iter().enumerate() {
                        frame = frame.max((at(c, beat) - at(c, beat + 1.0 / 60.0 / PULSE)).abs());
                        if i > 0 {
                            next = next.max((at(c, beat) - at(l.clock[i - 1], beat)).abs());
                        }
                    }
                    let (first, last) = (l.clock[0], l.clock[l.clock.len() - 1]);
                    if l.points[0] == l.points[l.points.len() - 1] {
                        assert!((at(first, beat) - at(last, beat)).abs() < 1e-3, "seam");
                    }
                }
            }
            println!("{name}: frame {frame:.3} next {next:.3}");
            assert!(frame < 0.06 && next < 0.4, "{name}: {frame} {next}");
        }
    }

    #[test]
    fn derivatives() {
        let c = content(["x y", "y^2 z", "sin(x)"], "x^2 y + z");
        let p: Point = [0.7, -1.2, 2.0];
        let [x, y, z] = p;
        let g = c.vector(Source::Gradient, p, 0.0);
        for (a, b) in g.iter().zip([2.0 * x * y, x * x, 1.0]) {
            assert!((a - b).abs() < 1e-6);
        }
        let mut v = Vectors {
            on: true,
            ..Default::default()
        };
        let mut show = |shown, want: f64| {
            v.shown = shown;
            let got = c.scalar(&v, p, 0.0);
            assert!((got - want).abs() < 1e-5, "{shown:?}: {got}, not {want}");
        };
        show(Shown::Function, x * x * y + z);
        show(Shown::Divergence, y + 2.0 * y * z);
        show(Shown::Curl, length([-y * y, -x.cos(), -x]));
        // Of a gradient: the Laplacian, and nothing.
        v.source = Source::Gradient;
        v.shown = Shown::Divergence;
        assert!((c.scalar(&v, p, 0.0) - 2.0 * y).abs() < 1e-3);
        v.shown = Shown::Curl;
        assert_eq!(c.scalar(&v, p, 0.0), 0.0);

        // The curl as a field, colored by what it is the curl of.
        let want = [-y * y, -x.cos(), -x];
        let got = c.vector(Source::Curl, p, 0.0);
        assert!((0..3).all(|k| (got[k] - want[k]).abs() < 1e-5), "{got:?}");
        v.source = Source::Curl;
        v.shown = Shown::Strength;
        assert!((c.scalar(&v, p, 0.0) - length(want)).abs() < 1e-5);
        v.shown = Shown::Divergence;
        assert!((c.scalar(&v, p, 0.0) - (y + 2.0 * y * z)).abs() < 1e-5);
    }

    /// Where the terms cancel, nothing is left, not even rounding errors.
    #[test]
    fn no_curl_is_exactly_none() {
        for field in [
            ["x", "y", "z"],
            ["1000 y z", "1000 x z", "1000 x y"],
            ["x/r^3", "y/r^3", "z/r^3"],
            ["cos(x) sin(y)", "sin(x) cos(y)", "1"],
        ] {
            let c = content(field, "0");
            for i in 0..200 {
                let p = [0.7, 1.3, 2.1].map(|k| 1.0 + 4.0 * (i as f64 * k).sin().abs());
                assert_eq!(c.vector(Source::Curl, p, 0.0), [0.0; 3], "{field:?} {p:?}");
            }
        }
    }

    fn lay(parts: &[Part], v: &Vectors, f: impl Fn(Point) -> Point + Sync) -> Vec<Stroke> {
        let scale = Scale { max: 5.0 };
        strokes(v, parts, scale, &HashMap::new(), f)
    }

    fn vectors(drawn: Drawn, place: Place) -> Vectors {
        Vectors {
            on: true,
            inside: (place == Place::Inside).then_some(drawn),
            surface: (place == Place::Surface).then_some(drawn),
            ..Default::default()
        }
    }

    #[test]
    fn a_vortex_has_round_streamlines() {
        let parts = [Part::new(Preset::Cylinder.slice_box())];
        let v = Vectors {
            length: 60.0,
            ..vectors(Drawn::Streamlines, Place::Inside)
        };
        let lines = lay(&parts, &v, |[x, y, _]| [-y, x, 0.0]);
        assert!(lines.len() > 5);
        for l in &lines {
            let r = |p: &Point| p[0].hypot(p[1]);
            let first = r(&l.points[0]);
            assert!(l.points.iter().all(|p| (r(p) - first).abs() < 1e-3));
            assert_eq!(l.points.first(), l.points.last(), "closed");
            assert!(l.clock.is_sorted() && !l.heads.is_empty());
            // The heads point the way the field does.
            let (_, [a, b]) = l.heads[0];
            assert!(a[0] * b[1] - a[1] * b[0] > 0.0);
        }
    }

    #[test]
    fn streamlines_end_where_the_field_runs_together() {
        // Toward the plane x = 0 from both sides.
        let parts = [Part::new(Preset::Block.slice_box())];
        let v = vectors(Drawn::Streamlines, Place::Inside);
        let lines = lay(&parts, &v, |[x, _, _]| [-x.signum(), 0.0, 0.0]);
        assert!(!lines.is_empty());
        for l in &lines {
            let x: Vec<f64> = l.points.iter().map(|p| p[0].abs()).collect();
            assert!(x.windows(2).all(|w| w[1] < w[0] + 1e-9), "{x:?}");
        }
    }

    #[test]
    fn everything_stays_in_its_place() {
        let mut ball = Part::new(Preset::Sphere.slice_box());
        ball.shape.center = [4.0, -3.0, 2.0];
        ball.op = Op::Subtract;
        let solid = [Part::new(Preset::Block.slice_box()), ball];
        let slice = [Part::new(Preset::Flat.slice_box()), ball];
        let f = |[x, y, z]: Point| [y + z.sin(), z - x, x.cos() + 0.3];
        for (parts, place) in [
            (&solid, Place::Inside),
            (&solid, Place::Surface),
            (&slice, Place::Inside),
            (&slice, Place::Surface),
        ] {
            let field = Field::new(parts);
            let lines = lay(parts, &vectors(Drawn::Streamlines, place), f);
            assert!(lines.len() > 20, "{place:?}: {}", lines.len());
            for p in lines.iter().flat_map(|l| &l.points) {
                if place == Place::Inside && parts == &solid {
                    assert!(field.solid(*p).0 < 1e-2);
                } else {
                    assert!(field.surface(*p).0.abs() < 5e-3, "{p:?}");
                }
            }
            let arrows = lay(parts, &vectors(Drawn::Arrows, place), f);
            assert!(arrows.len() > 40, "{place:?}: {}", arrows.len());
        }
    }

    #[test]
    fn inside_and_surface_at_once() {
        let f = |[x, y, _]: Point| [-y, x, 1.0];
        let both = Vectors {
            surface: Some(Drawn::Streamlines),
            ..vectors(Drawn::Arrows, Place::Inside)
        };
        let block = [Part::new(Preset::Block.slice_box())];
        let mut apart = lay(&block, &vectors(Drawn::Arrows, Place::Inside), f);
        apart.extend(lay(&block, &vectors(Drawn::Streamlines, Place::Surface), f));
        assert_eq!(lay(&block, &both, f), apart);
        // A flat slice has only a surface, and shows what is set for that.
        let slice = [Part::new(Preset::Flat.slice_box())];
        let on_slice = lay(&slice, &both, f);
        assert!(!on_slice.is_empty());
        assert!(on_slice.iter().all(|s| s.id.drawn == Drawn::Streamlines));
        let neither = Vectors {
            inside: None,
            ..Default::default()
        };
        assert!(lay(&block, &neither, f).is_empty());
    }

    /// How much of what is drawn changes when a shape moves by `d`, at worst.
    fn flicker(v: &Vectors, op: Op, smooth: f64, d: f64) -> f64 {
        let f = |[x, y, z]: Point| [z.sin() + y.cos(), x.sin() + z.cos(), y.sin() + x.cos()];
        let mut ball = Part::new(Preset::Sphere.slice_box());
        ball.shape.center = [3.5, -3.0, 2.5];
        (ball.op, ball.smooth) = (op, smooth);
        let mut parts = [Part::new(Preset::Block.slice_box()), ball];
        let ink = |s: &Stroke| -> f64 {
            (s.points.windows(2).zip(s.alpha.windows(2)))
                .map(|(p, a)| length(step(p[1], p[0], -1.0)) * (a[0] + a[1]) as f64 / 2.0)
                .sum()
        };
        let drawn = v.inside.or(v.surface).unwrap();
        let mut worst: f64 = 0.0;
        let mut last: Vec<Stroke> = Vec::new();
        for i in 0..20 {
            let before = last.iter().map(|s| (s.id, s.stays)).collect();
            let now = strokes(v, &parts, Scale { max: 2.4 }, &before, f);
            let mut change = 0.0;
            for s in &now {
                let old = last.iter().find(|o| o.id == s.id);
                change += match old {
                    Some(o) if length(step(o.start, s.start, -1.0)) < 2.5 * d => {
                        (ink(s) - ink(o)).abs()
                    }
                    Some(o) => ink(s) + ink(o),
                    // Lines grow in, if there is room.
                    None if drawn == Drawn::Streamlines => 0.0,
                    None => ink(s),
                };
            }
            let gone = (last.iter()).filter(|o| o.stays && now.iter().all(|s| s.id != o.id));
            change += gone.map(ink).sum::<f64>();
            if i > 0 {
                worst = worst.max(change / now.iter().map(ink).sum::<f64>());
            }
            last = now;
            parts[1].shape.center[0] -= d;
        }
        worst
    }

    #[test]
    fn moving_a_shape_does_not_flicker() {
        for place in [Place::Inside, Place::Surface] {
            for (drawn, most) in [(Drawn::Arrows, 0.05), (Drawn::Streamlines, 0.1)] {
                for (op, smooth) in [(Op::Subtract, 0.0), (Op::Union, 2.5)] {
                    let got = flicker(&vectors(drawn, place), op, smooth, 0.05);
                    assert!(got < most, "{drawn:?} {place:?} {op:?}: {got:.3}");
                }
            }
        }
    }

    #[test]
    fn arrow_lengths_follow_the_strength() {
        let parts = [Part::new(Preset::Block.slice_box())];
        let long = |by_strength| {
            let v = Vectors {
                by_strength,
                ..vectors(Drawn::Arrows, Place::Inside)
            };
            // A quarter of the full strength of 5.
            let a = &lay(&parts, &v, |_| [1.25, 0.0, 0.0])[0];
            a.heads[0].1[1][0] - a.points[0][0]
        };
        let full = 0.95 * 1.5;
        assert!((long(0.0) - full).abs() < 1e-9);
        assert!((long(0.5) - full / 2.0).abs() < 1e-9);
        assert!((long(1.0) - full / 4.0).abs() < 1e-9);
        // No arrows where there is no field.
        let v = vectors(Drawn::Arrows, Place::Inside);
        assert!(lay(&parts, &v, |_| [0.0; 3]).is_empty());
        assert!(lay(&parts, &v, |_| [f64::NAN; 3]).is_empty());
    }

    #[test]
    fn fields_parse_and_have_a_strength() {
        for (name, typed) in EXAMPLES {
            let c = content(typed, "x");
            let v = c.vector(Source::Typed, [1.0, 2.0, 3.0], 0.5);
            assert!(length(v) > 1e-3 && length(v).is_finite(), "{name}");
        }
    }
}
