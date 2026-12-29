//! Several shapes combined into one: unions, overlaps and cut-outs, with sharp
//! or smooth joins.
//!
//! Each shape says how far a point is from it ([`Distance`]). Combining shapes
//! combines those distances: a union is their minimum, an overlap their
//! maximum, and a smooth join rounds the kink between the two.
//!
//! Sharp joins are exact: every shape's own surface is cut where the others
//! say it is no longer on the outside. Smooth joins have a surface of their
//! own, which `dual.rs` finds from the combined distance.
//!
//! A flat slice has a surface but no inside, so it is kept apart: it can be
//! added, and cut by the solid shapes, but never blends or cuts anything.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::dual::{self, Fold};
use crate::mesh::{Mesh, Point, cut_line};
use crate::parallel;
use crate::slicebox::{Distance, SliceBox};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Union,
    Intersect,
    Subtract,
}

/// A shape, and how it joins everything before it in the list. The first
/// shape's `op` and `smooth` are not used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    /// Tells it from the others, also when they change places. New for every
    /// shape that is made.
    pub id: u32,
    pub shape: SliceBox,
    pub op: Op,
    /// How wide the smooth join is; 0 is sharp.
    pub smooth: f64,
}

impl Part {
    pub fn new_id() -> u32 {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    pub fn new(shape: SliceBox) -> Part {
        Part {
            id: Part::new_id(),
            shape,
            op: Op::Union,
            smooth: 0.0,
        }
    }
}

/// A distance and the direction in which it grows.
type Graded = (f64, Point);

const NOWHERE: Graded = (f64::INFINITY, [0.0, 0.0, 1.0]);

/// The smaller of two distances, rounded off over a width `k` (the quadratic
/// smooth minimum).
fn smooth_min(a: Graded, b: Graded, k: f64) -> Graded {
    let h = (k - (a.0 - b.0).abs()).max(0.0);
    let (near, far) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    if h == 0.0 || !far.0.is_finite() {
        return near;
    }
    let share = h / (2.0 * k);
    (
        near.0 - h * h / (4.0 * k),
        std::array::from_fn(|i| near.1[i] * (1.0 - share) + far.1[i] * share),
    )
}

fn flip((d, g): Graded) -> Graded {
    (-d, g.map(|c| -c))
}

fn smooth_max(a: Graded, b: Graded, k: f64) -> Graded {
    flip(smooth_min(flip(a), flip(b), k))
}

struct Piece {
    distance: Distance,
    sheet: bool,
    op: Op,
    smooth: f64,
}

/// The combined distance function.
pub struct Field(Vec<Piece>);

/// Shapes that touch exactly (two boxes side by side, or one on the other)
/// would both or neither show the shared face. This decides: the first does.
const TIE: f64 = 1e-6;

impl Field {
    pub fn new(parts: &[Part]) -> Field {
        Field(
            parts
                .iter()
                .enumerate()
                .map(|(i, p)| Piece {
                    distance: p.shape.distance(),
                    sheet: p.shape.is_sheet(),
                    op: if i == 0 { Op::Union } else { p.op },
                    smooth: p.smooth,
                })
                .collect(),
        )
    }

    /// The first `n` shapes combined: the solid part and the flat slices.
    fn combine(&self, n: usize, p: Point, smooth: bool) -> [Graded; 2] {
        let (mut solid, mut sheet) = (NOWHERE, NOWHERE);
        for piece in &self.0[..n] {
            let d = piece.distance.at(p);
            let k = if smooth { piece.smooth } else { 0.0 };
            match (piece.op, piece.sheet) {
                (Op::Union, false) => solid = smooth_min(solid, d, k),
                (Op::Union, true) => sheet = smooth_min(sheet, d, 0.0),
                (Op::Intersect, false) => {
                    solid = smooth_max(solid, d, k);
                    sheet = smooth_max(sheet, d, 0.0);
                }
                (Op::Intersect, true) => {
                    sheet = smooth_max(smooth_min(solid, sheet, 0.0), d, 0.0);
                    solid = NOWHERE;
                }
                (Op::Subtract, false) => {
                    solid = smooth_max(solid, flip(d), k);
                    sheet = smooth_max(sheet, flip(d), 0.0);
                }
                (Op::Subtract, true) => {}
            }
        }
        [solid, sheet]
    }

    /// The solid part of everything, smooth joins included.
    pub fn solid(&self, p: Point) -> Graded {
        self.combine(self.0.len(), p, true)[0]
    }

    /// Solids and flat slices together: 0 on everything that is drawn.
    pub fn surface(&self, p: Point) -> Graded {
        let [solid, sheet] = self.combine(self.0.len(), p, true);
        smooth_min(solid, sheet, 0.0)
    }

    fn all(&self, p: Point) -> f64 {
        self.surface(p).0
    }

    /// Positive where the surface of shape `i` is part of the result, if all
    /// joins between solids are sharp.
    fn keep(&self, i: usize, p: Point) -> f64 {
        let me = &self.0[i];
        if me.sheet && me.op == Op::Subtract {
            return f64::NEG_INFINITY;
        }
        let mut keep = f64::INFINITY;
        if i > 0 {
            // Flat slices are cut by smooth joins as they are.
            let [solid, sheet] = self.combine(i, p, me.sheet);
            let before = if me.sheet {
                solid.0.min(sheet.0)
            } else {
                solid.0
            };
            keep = match (me.op, me.sheet) {
                (Op::Union, _) => before - TIE,
                (_, true) => TIE - before,
                (_, false) => -before - TIE,
            };
        }
        for next in &self.0[i + 1..] {
            let d = || next.distance.at(p).0;
            keep = keep.min(match (next.op, next.sheet) {
                (Op::Union, true) if !me.sheet => continue,
                (Op::Intersect, true) if !me.sheet => return f64::NEG_INFINITY,
                (Op::Subtract, true) => continue,
                (Op::Union, _) => d() + TIE,
                (Op::Intersect, _) => TIE - d(),
                (Op::Subtract, false) => d() - TIE,
            });
        }
        keep
    }

    /// The shape whose surface a ray from `eye` along the unit vector `dir`
    /// meets first. On a cut-out that is the shape doing the cutting.
    pub fn pick(&self, eye: Point, dir: Point) -> Option<usize> {
        let mut far = 0.0;
        for _ in 0..512 {
            let p: Point = std::array::from_fn(|k| eye[k] + far * dir[k]);
            let step = self.all(p).abs();
            if step < 1e-3 {
                let near = |i: &usize| self.0[*i].distance.at(p).0.abs();
                return (0..self.0.len()).min_by(|a, b| near(a).total_cmp(&near(b)));
            }
            far += step;
            if far > 1e4 {
                break;
            }
        }
        None
    }
}

/// What there is to draw, in space: independent of the function and the
/// camera, so it is only worked out again when a shape changes.
#[derive(Debug, Default)]
pub struct Skin {
    pub outer: Mesh,
    /// The planes through the origin, inside the solid.
    pub middle: Mesh,
    /// Sharp edges, and the lines where shapes meet.
    pub edges: Vec<Vec<Point>>,
    /// The mesh of the smooth joins and its folds, if there are any. It is
    /// the start of `outer`.
    pub folds: Vec<Fold>,
}

pub fn skin(parts: &[Part]) -> Skin {
    let field = Field::new(parts);
    let alone = parts.len() == 1;
    let smooth = (field.0.iter().skip(1)).any(|p| p.smooth > 0.0 && !p.sheet);
    let mut out = Skin::default();
    if smooth && let Some(bounds) = bounds(parts) {
        (out.outer, out.folds) = dual::mesh(bounds, |p| field.solid(p));
    }
    for (i, part) in parts.iter().enumerate() {
        let keep = |p| field.keep(i, p);
        let surfaces = part.shape.surfaces();
        let outer = parallel::map(&surfaces.outer, |s| match s.mesh() {
            mesh if alone => (mesh, Vec::new()),
            mesh => mesh.cut(keep),
        });
        for (mesh, cuts) in outer {
            if !smooth || field.0[i].sheet {
                out.outer.append(mesh);
            }
            out.edges.extend(cuts);
        }
        for e in part.shape.edges() {
            if alone {
                out.edges.push(e);
            } else {
                out.edges.extend(cut_line(&e, keep));
            }
        }
        if i > 0 && part.op == Op::Subtract {
            continue;
        }
        // Inside everything, and not where an earlier shape has already drawn
        // the same plane.
        let middle = parallel::map(&surfaces.middle, |s| {
            s.mesh().cut(|p| {
                let mut keep = TIE - field.solid(p).0;
                for piece in &field.0[..i] {
                    if piece.op != Op::Subtract && !piece.sheet {
                        keep = keep.min(piece.distance.at(p).0);
                    }
                }
                keep
            })
        });
        for (mesh, _) in middle {
            out.middle.append(mesh);
        }
    }
    if smooth {
        // What the smooth joins leave of the sharp edges.
        const ON: f64 = 0.01;
        out.edges = (out.edges.iter())
            .flat_map(|e| cut_line(e, |p| ON - field.all(p).abs()))
            .collect();
    }
    out
}

/// A point on the surface of the combined shapes.
pub struct Spot {
    pub name: [i32; 3],
    pub at: Point,
    /// From 0 to 1: how much of it is there. It goes to 0 where shapes cut each
    /// other.
    pub weight: f64,
}

/// Points about `spacing` apart on everything that is drawn. Each stays where it
/// is on its own shape, wherever that goes.
pub fn spots(parts: &[Part], spacing: f64) -> Vec<Spot> {
    let field = Field::new(parts);
    let soft = 0.3 * spacing.min(1.0);
    let smooth = (field.0.iter().skip(1)).any(|p| p.smooth > 0.0 && !p.sheet);
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        for (j, s) in part.shape.surfaces().outer.iter().enumerate() {
            let found = parallel::map(&s.spots(spacing), |&([a, b], uv, weight)| {
                let (mut at, _) = s.at(uv);
                let keep = field.keep(i, at);
                if keep <= 0.0 {
                    return None;
                }
                if smooth && !field.0[i].sheet {
                    // Out to the surface of the smooth joins.
                    for _ in 0..12 {
                        let (d, n) = field.solid(at);
                        at = std::array::from_fn(|k| at[k] - d * n[k]);
                    }
                    if field.solid(at).0.abs() > 1e-3 {
                        return None;
                    }
                }
                Some(Spot {
                    name: [(16 * i + j) as i32, a, b],
                    at,
                    weight: weight * (keep / soft).min(1.0),
                })
            });
            out.extend(found.into_iter().flatten());
        }
    }
    out
}

/// A box around the solid part, or `None` if there is none.
pub fn bounds(parts: &[Part]) -> Option<[Point; 2]> {
    let mut all: Option<[Point; 2]> = None;
    let mut bulge: f64 = 0.0;
    for (i, part) in parts.iter().enumerate() {
        let sheet = part.shape.is_sheet();
        let b = part.shape.bounds();
        let join = |a: [Point; 2], low: fn(f64, f64) -> f64, high: fn(f64, f64) -> f64| {
            [
                std::array::from_fn(|k| low(a[0][k], b[0][k])),
                std::array::from_fn(|k| high(a[1][k], b[1][k])),
            ]
        };
        match if i == 0 { Op::Union } else { part.op } {
            Op::Union if !sheet => {
                all = Some(all.map_or(b, |a| join(a, f64::min, f64::max)));
                // A smooth union swells by up to a quarter of its width.
                bulge += part.smooth / 4.0;
            }
            Op::Intersect if sheet => all = None,
            Op::Intersect => all = all.map(|a| join(a, f64::max, f64::min)),
            _ => {}
        }
    }
    let [lo, hi] = all?;
    let [lo, hi] = [lo.map(|c| c - bulge), hi.map(|c| c + bulge)];
    (0..3).all(|k| hi[k] > lo[k]).then_some([lo, hi])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slicebox::Preset;

    fn part(preset: Preset, center: Point, op: Op, smooth: f64) -> Part {
        let mut shape = preset.slice_box();
        shape.center = center;
        Part {
            id: 0,
            shape,
            op,
            smooth,
        }
    }

    /// A sphere of radius 5 and a second one 5 to the right.
    fn spheres(op: Op, smooth: f64) -> Vec<Part> {
        vec![
            part(Preset::Sphere, [0.0; 3], Op::Union, 0.0),
            part(Preset::Sphere, [5.0, 0.0, 0.0], op, smooth),
        ]
    }

    fn area(m: &Mesh) -> f64 {
        let cross = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| m.points[i as usize]);
            let sub = crate::camera::sub;
            let n = crate::camera::cross(sub(b, a), sub(c, a));
            n.iter().map(|c| c * c).sum::<f64>().sqrt() / 2.0
        };
        m.triangles.iter().map(cross).sum()
    }

    #[test]
    fn sharp_joins_have_the_right_area() {
        // The spheres meet at x = 2.5, so each cap has height 2.5.
        let whole = 4.0 * std::f64::consts::PI * 25.0;
        let cap = 2.0 * std::f64::consts::PI * 5.0 * 2.5;
        for (op, want) in [
            (Op::Union, 2.0 * (whole - cap)),
            (Op::Intersect, 2.0 * cap),
            (Op::Subtract, whole),
        ] {
            let s = skin(&spheres(op, 0.0));
            assert!((area(&s.outer) / want - 1.0).abs() < 2e-3, "{op:?}");
            // The circle where they meet, once from each sphere.
            assert_eq!(s.edges.len(), 2, "{op:?}");
            for p in s.edges.concat() {
                assert!((p[0] - 2.5).abs() < 3e-3, "{op:?} {p:?}");
            }
        }
    }

    #[test]
    fn everything_drawn_lies_on_the_combined_surface() {
        for op in [Op::Union, Op::Intersect, Op::Subtract] {
            for smooth in [0.0, 1.5] {
                let mut parts = spheres(op, smooth);
                parts.push(part(Preset::Block, [2.0, 3.0, 1.0], Op::Subtract, 0.0));
                let field = Field::new(&parts);
                let s = skin(&parts);
                assert!(s.outer.points.len() > 1000, "{op:?} {smooth}");
                for p in &s.outer.points {
                    assert!(field.all(*p).abs() < 0.03, "{op:?} {smooth} {p:?}");
                }
                assert!(s.middle.points.iter().all(|&p| field.all(p) < 1e-3));
            }
        }
    }

    #[test]
    fn a_smooth_union_fills_the_crease() {
        let field = |k| Field::new(&spheres(Op::Union, k));
        let crease = [2.5, 0.0, 18.75_f64.sqrt()];
        assert!(field(0.0).all(crease).abs() < 1e-9);
        assert!((field(2.0).all(crease) + 0.5).abs() < 1e-9);
        // Far from the crease nothing changes.
        assert!(field(2.0).all([-5.0, 0.0, 0.0]).abs() < 1e-9);
        assert!(skin(&spheres(Op::Union, 2.0)).edges.is_empty());
    }

    #[test]
    fn a_slice_cut_by_a_sphere_is_a_disc() {
        let slice = part(Preset::Flat, [0.0, 0.0, 3.0], Op::Union, 0.0);
        let ball = |op, k| part(Preset::Sphere, [0.0; 3], op, k);
        let disc = std::f64::consts::PI * 16.0;
        let flat = 14.0 * 14.0;
        let sphere = 4.0 * std::f64::consts::PI * 25.0;
        for k in [0.0, 1.0] {
            for (op, want) in [
                (Op::Intersect, disc),
                (Op::Subtract, flat - disc),
                (Op::Union, sphere + flat - disc),
            ] {
                // On a union the slice stays whole when it comes first.
                let s = skin(&[slice, ball(op, k)]);
                let got = area(&s.outer);
                assert!((got / want - 1.0).abs() < 5e-3, "{op:?} {k}: {got}");
            }
            let s = skin(&[
                ball(Op::Union, 0.0),
                Part {
                    op: Op::Intersect,
                    smooth: k,
                    ..slice
                },
            ]);
            assert!((area(&s.outer) / disc - 1.0).abs() < 5e-3);
        }
    }

    #[test]
    fn a_shape_on_itself_is_drawn_once() {
        let b = |op| part(Preset::Block, [0.0; 3], op, 0.0);
        let once = area(&skin(&[b(Op::Union)]).outer);
        for op in [Op::Union, Op::Intersect] {
            let twice = area(&skin(&[b(Op::Union), b(op)]).outer);
            assert!((twice / once - 1.0).abs() < 1e-6, "{op:?}");
        }
        let gone = skin(&[b(Op::Union), b(Op::Subtract)]);
        assert!(gone.outer.triangles.is_empty() && gone.edges.is_empty());
    }

    #[test]
    fn picking_finds_what_you_see() {
        let field = |op| Field::new(&spheres(op, 0.0));
        let left = |f: Field| f.pick([20.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        assert_eq!(left(field(Op::Union)), Some(1));
        assert_eq!(left(field(Op::Intersect)), Some(0));
        // Into the cut-out: the shape that made it.
        assert_eq!(left(field(Op::Subtract)), Some(1));
        let up = field(Op::Union).pick([20.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert_eq!(up, None);
    }
}
