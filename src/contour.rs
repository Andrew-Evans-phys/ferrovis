//! Contour lines of any function on a surface of the slice (marching squares).

use std::collections::HashMap;

use crate::surface::Surface;

/// The curves where `f` equals each of `levels`, by marching squares on a grid
/// of `n` cells over the surface's rectangle of (u, v), sampled once. They are
/// joined into polylines in (u, v).
pub fn contour_lines(
    s: &Surface,
    n: [usize; 2],
    levels: &[f64],
    f: impl Fn([f64; 2]) -> f64,
) -> Vec<(f64, Vec<Vec<[f64; 2]>>)> {
    let [u0, u1] = s.range_u;
    let [v0, v1] = s.range_v;
    let at = |i: usize, j: usize| {
        [
            u0 + (u1 - u0) * i as f64 / n[0] as f64,
            v0 + (v1 - v0) * j as f64 / n[1] as f64,
        ]
    };
    let samples: Vec<Vec<f64>> = (0..=n[0])
        .map(|i| (0..=n[1]).map(|j| f(at(i, j))).collect())
        .collect();
    // A function that is constant here (r on a sphere about the origin) has no
    // lines, but rounding would scatter specks if a level equals the constant.
    let finite = || samples.iter().flatten().copied().filter(|v| v.is_finite());
    let (lo, hi) = finite().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    });
    let size = levels
        .iter()
        .fold(lo.abs().max(hi.abs()), |m, l| m.max(l.abs()));
    if hi - lo <= 1e-9 * size {
        return Vec::new();
    }
    levels
        .iter()
        .map(|&level| (level, march(&samples, n, level, &at)))
        .collect()
}

fn march(
    samples: &[Vec<f64>],
    n: [usize; 2],
    level: f64,
    at: &dyn Fn(usize, usize) -> [f64; 2],
) -> Vec<Vec<[f64; 2]>> {
    let vals: Vec<Vec<f64>> = samples
        .iter()
        .map(|row| row.iter().map(|v| v - level).collect())
        .collect();
    // An edge is named by its lower-left grid point and direction (0: +u,
    // 1: +v); the crossing on it is found by linear interpolation.
    type Edge = (usize, usize, u8);
    let cross = |e: Edge| -> [f64; 2] {
        let (i, j, d) = e;
        let (i2, j2) = if d == 0 { (i + 1, j) } else { (i, j + 1) };
        let (a, b) = (vals[i][j], vals[i2][j2]);
        let t = if a == b { 0.5 } else { a / (a - b) };
        let (p, q) = (at(i, j), at(i2, j2));
        [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]
    };
    let mut segs: Vec<(Edge, Edge)> = Vec::new();
    for i in 0..n[0] {
        for j in 0..n[1] {
            let c = [
                vals[i][j],
                vals[i + 1][j],
                vals[i + 1][j + 1],
                vals[i][j + 1],
            ];
            if c.iter().any(|v| !v.is_finite()) {
                continue;
            }
            // Edges: bottom, right, top, left.
            let edges: [Edge; 4] = [(i, j, 0), (i + 1, j, 1), (i, j + 1, 0), (i, j, 1)];
            let hit: Vec<usize> = (0..4)
                .filter(|&k| (c[k] > 0.0) != (c[(k + 1) % 4] > 0.0))
                .collect();
            match hit.len() {
                2 => segs.push((edges[hit[0]], edges[hit[1]])),
                4 => {
                    // A saddle: pair the crossings by the centre's sign.
                    let centre = c.iter().sum::<f64>() / 4.0;
                    if (centre > 0.0) == (c[0] > 0.0) {
                        segs.push((edges[0], edges[3]));
                        segs.push((edges[1], edges[2]));
                    } else {
                        segs.push((edges[0], edges[1]));
                        segs.push((edges[2], edges[3]));
                    }
                }
                _ => {}
            }
        }
    }
    // Join segments that share an edge into polylines.
    let mut by_edge: HashMap<Edge, Vec<usize>> = HashMap::new();
    for (k, (a, b)) in segs.iter().enumerate() {
        by_edge.entry(*a).or_default().push(k);
        by_edge.entry(*b).or_default().push(k);
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut chain = std::collections::VecDeque::from([segs[start].0, segs[start].1]);
        for front in [false, true] {
            loop {
                let end = if front {
                    chain[0]
                } else {
                    chain[chain.len() - 1]
                };
                let next = by_edge[&end].iter().copied().find(|&k| !used[k]);
                let Some(k) = next else { break };
                used[k] = true;
                let (a, b) = segs[k];
                let other = if a == end { b } else { a };
                if front {
                    chain.push_front(other);
                } else {
                    chain.push_back(other);
                }
            }
        }
        out.push(chain.into_iter().map(cross).collect());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slicebox::{Preset, surfaces};

    #[test]
    fn contours_of_distance_are_circles() {
        let plane = surfaces(&Preset::Flat.slice_box(), [0.0, 0.0, 20.0])[0];
        let dist = |p: [f64; 3]| p.iter().map(|c| c * c).sum::<f64>().sqrt();
        let lines = contour_lines(&plane, [80, 80], &[3.0], |q| dist(plane.at(q)));
        assert_eq!(lines[0].1.len(), 1, "one closed curve");
        for p in &lines[0].1[0] {
            assert!((p[0].hypot(p[1]) - 3.0).abs() < 1e-2);
        }
    }

    #[test]
    fn contours_on_a_sphere() {
        let ball = surfaces(&Preset::Sphere.slice_box(), [20.0, 0.0, 0.0])[0];
        let n = ball.cells(48);
        let lines = contour_lines(&ball, n, &[2.0], |q| ball.at(q)[2]);
        assert_eq!(lines[0].1.len(), 1, "one circle of latitude");
        for q in &lines[0].1[0] {
            assert!((ball.at(*q)[2] - 2.0).abs() < 1e-2);
        }
        // Constant on the sphere, up to rounding, and equal to the level.
        let r2 = |q| ball.at(q).iter().map(|c| c * c).sum::<f64>();
        assert!(contour_lines(&ball, n, &[25.0], r2).is_empty());
    }
}
