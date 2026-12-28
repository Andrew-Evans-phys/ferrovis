//! Triangle meshes in space: cutting them along a boundary, and finding the
//! lines on them where a function equals a level (marching triangles).

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

pub type Point = [f64; 3];

/// Vertices are shared between triangles, so lines found on the mesh join up.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub points: Vec<Point>,
    pub normals: Vec<Point>,
    pub triangles: Vec<[u32; 3]>,
}

/// An edge between two vertices, the lower one first.
type Edge = (u32, u32);

fn edge(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}

pub fn between(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|k| a[k] + t * (b[k] - a[k]))
}

/// Where `keep` changes sign between `a` (positive) and `b` (not), as a
/// fraction of the way.
fn boundary(a: Point, b: Point, keep: &impl Fn(Point) -> f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        if keep(between(a, b, mid)) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

impl Mesh {
    pub fn append(&mut self, other: Mesh) {
        let base = self.points.len() as u32;
        self.points.extend(other.points);
        self.normals.extend(other.normals);
        self.triangles
            .extend(other.triangles.iter().map(|t| t.map(|i| i + base)));
    }

    /// The part of the mesh where `keep` is positive, and the lines it was cut
    /// along.
    pub fn cut(self, keep: impl Fn(Point) -> f64) -> (Mesh, Vec<Vec<Point>>) {
        let inside: Vec<bool> = self.points.iter().map(|&p| keep(p) > 0.0).collect();
        if inside.iter().all(|&k| k) {
            return (self, Vec::new());
        }
        let mut out = Mesh::default();
        let mut moved: Vec<Option<u32>> = vec![None; self.points.len()];
        let mut cuts: HashMap<Edge, u32> = HashMap::new();
        let mut segments = Vec::new();
        let mut add = |p, n| {
            out.points.push(p);
            out.normals.push(n);
            out.points.len() as u32 - 1
        };
        let mut triangles = Vec::new();
        for t in &self.triangles {
            let mut corners: Vec<u32> = Vec::with_capacity(4);
            let mut ends: Vec<u32> = Vec::with_capacity(2);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (ia, ib) = (a as usize, b as usize);
                if inside[ia] {
                    let new =
                        *moved[ia].get_or_insert_with(|| add(self.points[ia], self.normals[ia]));
                    corners.push(new);
                }
                if inside[ia] != inside[ib] {
                    let new = *cuts.entry(edge(a, b)).or_insert_with(|| {
                        let (from, to) = if inside[ia] { (ia, ib) } else { (ib, ia) };
                        let (p, q) = (self.points[from], self.points[to]);
                        let s = boundary(p, q, &keep);
                        add(
                            between(p, q, s),
                            between(self.normals[from], self.normals[to], s),
                        )
                    });
                    corners.push(new);
                    ends.push(new);
                }
            }
            for k in 2..corners.len() {
                triangles.push([corners[0], corners[k - 1], corners[k]]);
            }
            if let [a, b] = ends[..] {
                segments.push((a, b));
            }
        }
        out.triangles = triangles;
        let lines = join(&segments)
            .into_iter()
            .map(|l| l.into_iter().map(|i| out.points[i as usize]).collect())
            .collect();
        (out, lines)
    }

    /// For each of `levels`, the lines where `f` equals it. `values` is `f` at
    /// each vertex. Triangles that `skip` says yes to, or that touch a value that is
    /// not finite, have none.
    pub fn level_lines(
        &self,
        f: impl Fn(Point) -> f64,
        values: &[f64],
        levels: &[f64],
        skip: impl Fn([u32; 3]) -> bool,
    ) -> Vec<Vec<Vec<Point>>> {
        let mut segments: Vec<Vec<(Edge, Edge)>> = vec![Vec::new(); levels.len()];
        for t in &self.triangles {
            let v = t.map(|i| values[i as usize]);
            let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
            if v.iter().any(|v| !v.is_finite()) {
                continue;
            }
            for (level, out) in levels.iter().zip(&mut segments) {
                // Where a function is constant (r on a sphere about the
                // origin), rounding would scatter specks if it equals a level.
                let noise = 1e-9 * lo.abs().max(hi.abs()).max(level.abs());
                if lo > *level || hi <= *level || hi - lo <= noise || skip(*t) {
                    continue;
                }
                let above = v.map(|v| v > *level);
                let mut ends = (0..3)
                    .filter(|&k| above[k] != above[(k + 1) % 3])
                    .map(|k| edge(t[k], t[(k + 1) % 3]));
                if let (Some(a), Some(b)) = (ends.next(), ends.next()) {
                    out.push((a, b));
                }
            }
        }
        levels
            .iter()
            .zip(&segments)
            .map(|(level, segments)| {
                let place = |(a, b): Edge| {
                    let (a, b) = (a as usize, b as usize);
                    let (p, q) = (self.points[a], self.points[b]);
                    let t = (level - values[a]) / (values[b] - values[a]);
                    // Once more, from this guess to the end on its other side:
                    // without it lines wobble with the size of the triangles.
                    let guess = between(p, q, t);
                    let v = f(guess);
                    let (end, w) = if (v > *level) == (values[a] > *level) {
                        (q, values[b])
                    } else {
                        (p, values[a])
                    };
                    let s = (level - v) / (w - v);
                    if (0.0..=1.0).contains(&s) {
                        between(guess, end, s)
                    } else {
                        guess
                    }
                };
                join(segments)
                    .into_iter()
                    .map(|l| l.into_iter().map(place).collect())
                    .collect()
            })
            .collect()
    }
}

/// Joins segments that share an end into chains. A closed chain ends where it
/// starts.
pub fn join<K: Copy + Eq + Hash>(segments: &[(K, K)]) -> Vec<Vec<K>> {
    let mut at: HashMap<K, Vec<usize>> = HashMap::with_capacity(segments.len());
    for (k, (a, b)) in segments.iter().enumerate() {
        at.entry(*a).or_default().push(k);
        at.entry(*b).or_default().push(k);
    }
    let mut used = vec![false; segments.len()];
    let mut out = Vec::new();
    for start in 0..segments.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut chain = VecDeque::from([segments[start].0, segments[start].1]);
        for front in [false, true] {
            loop {
                let end = chain[if front { 0 } else { chain.len() - 1 }];
                let Some(k) = at[&end].iter().copied().find(|&k| !used[k]) else {
                    break;
                };
                used[k] = true;
                let (a, b) = segments[k];
                let other = if a == end { b } else { a };
                if front {
                    chain.push_front(other);
                } else {
                    chain.push_back(other);
                }
            }
        }
        out.push(chain.into());
    }
    out
}

/// The pieces of a line where `keep` is positive.
pub fn cut_line(line: &[Point], keep: impl Fn(Point) -> f64) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    let mut piece: Vec<Point> = Vec::new();
    let mut last: Option<(Point, bool)> = None;
    for &p in line {
        let inside = keep(p) > 0.0;
        match last {
            Some((q, true)) if !inside => {
                piece.push(between(q, p, boundary(q, p, &keep)));
                out.push(std::mem::take(&mut piece));
            }
            Some((q, false)) if inside => piece.push(between(p, q, boundary(p, q, &keep))),
            _ => {}
        }
        if inside {
            piece.push(p);
        }
        last = Some((p, inside));
    }
    out.push(piece);
    out.retain(|p| p.len() > 1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slicebox::Preset;

    fn length(p: Point) -> f64 {
        p.iter().map(|c| c * c).sum::<f64>().sqrt()
    }

    #[test]
    fn contours_of_distance_are_circles() {
        let flat = Preset::Flat.slice_box().surfaces().outer[0].mesh();
        let values: Vec<f64> = flat.points.iter().map(|&p| length(p)).collect();
        let lines = flat.level_lines(length, &values, &[3.0], |_| false);
        assert_eq!(lines[0].len(), 1, "one closed curve");
        assert_eq!(lines[0][0].first(), lines[0][0].last());
        for p in &lines[0][0] {
            assert!((length(*p) - 3.0).abs() < 1e-3);
        }
    }

    #[test]
    fn contours_on_a_sphere() {
        let ball = Preset::Sphere.slice_box().surfaces().outer[0].mesh();
        let z: Vec<f64> = ball.points.iter().map(|p| p[2]).collect();
        let lines = ball.level_lines(|p| p[2], &z, &[2.0], |_| false);
        assert_eq!(lines[0].len(), 1, "one circle of latitude");
        // Constant on the sphere, up to rounding, and equal to the level.
        let r2: Vec<f64> = ball.points.iter().map(|p| length(*p).powi(2)).collect();
        assert!(ball.level_lines(|p| length(p).powi(2), &r2, &[25.0], |_| false)[0].is_empty());
    }

    #[test]
    fn cutting_keeps_one_side_and_returns_the_cut() {
        let flat = Preset::Flat.slice_box().surfaces().outer[0].mesh();
        let (disc, cuts) = flat.cut(|p| 4.0 - length(p));
        assert!(disc.points.iter().all(|&p| length(p) < 4.0 + 1e-9));
        assert_eq!(cuts.len(), 1);
        for p in &cuts[0] {
            assert!((length(*p) - 4.0).abs() < 1e-5);
        }
        let area: f64 = disc
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| disc.points[i as usize]);
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
            })
            .sum();
        assert!((area / (16.0 * std::f64::consts::PI) - 1.0).abs() < 2e-3);
    }

    #[test]
    fn a_line_is_cut_at_the_boundary() {
        let line = [[-2.0, 0.0, 0.0], [2.0, 0.0, 0.0], [6.0, 0.0, 0.0]];
        let pieces = cut_line(&line, |p| (p[0] - 1.0).abs() - 1.0);
        assert_eq!(pieces.len(), 2, "without 0 to 2");
        assert!(pieces[0][1][0].abs() < 1e-5);
        let pieces = cut_line(&line, |p| p[0] - 1.0);
        assert_eq!(pieces.len(), 1);
        assert!((pieces[0][0][0] - 1.0).abs() < 1e-5 && pieces[0].len() == 3);
    }
}
