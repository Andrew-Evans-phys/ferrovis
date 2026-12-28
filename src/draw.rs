//! Turns 3D lines and surfaces into egui shapes, projected on the CPU.

use eframe::egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, pos2};

use crate::camera::Projector;
use crate::palette::Rgb;
use crate::surface::Surface;

pub fn color(c: Rgb, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0, c.1, c.2, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn solid(c: Rgb) -> Color32 {
    color(c, 1.0)
}

fn to_screen(pr: &Projector, rect: Rect, p: [f64; 3]) -> Option<Pos2> {
    pr.project(p)
        .map(|(s, _)| pos2(rect.left() + s[0] as f32, rect.top() + s[1] as f32))
}

/// A 3D line at constant width on screen, cut where it passes behind the
/// camera.
pub fn line3(
    out: &mut Vec<Shape>,
    pr: &Projector,
    rect: Rect,
    points: &[[f64; 3]],
    width: f32,
    c: Color32,
) {
    let mut piece: Vec<Pos2> = Vec::new();
    let mut flush = |piece: &mut Vec<Pos2>| {
        let pts = thin(std::mem::take(piece), 1.0);
        stroke(out, &pts, width, c, 0.0);
    };
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (ca, cb) = (pr.clearance(a), pr.clearance(b));
        if ca <= 0.0 && cb <= 0.0 {
            continue;
        }
        let cut = || {
            let t = ca / (ca - cb);
            std::array::from_fn(|k| a[k] + t * (b[k] - a[k]))
        };
        let start = if ca > 0.0 { a } else { cut() };
        let end = if cb > 0.0 { b } else { cut() };
        if piece.is_empty() {
            piece.extend(to_screen(pr, rect, start));
        }
        piece.extend(to_screen(pr, rect, end));
        if cb <= 0.0 {
            flush(&mut piece);
        }
    }
    flush(&mut piece);
}

/// A see-through surface as a mesh of `n` cells, coloured at each vertex by
/// `paint`. The GPU blends between vertices, so this is the smooth wash.
///
/// Only the part where `front` is positive is drawn, cut exactly along the
/// outline so that a round surface gets a smooth edge.
pub fn wash(
    out: &mut Vec<Shape>,
    pr: &Projector,
    rect: Rect,
    s: &Surface,
    n: [usize; 2],
    front: impl Fn([f64; 2]) -> f64,
    paint: impl Fn([f64; 3]) -> Color32,
) {
    let mut mesh = Mesh::default();
    let ([u0, u1], [v0, v1]) = (s.range_u, s.range_v);
    let node = |i: usize, j: usize| {
        [
            u0 + (u1 - u0) * i as f64 / n[0] as f64,
            v0 + (v1 - v0) * j as f64 / n[1] as f64,
        ]
    };
    for i in 0..n[0] {
        for j in 0..n[1] {
            let cell = [
                node(i, j),
                node(i + 1, j),
                node(i + 1, j + 1),
                node(i, j + 1),
            ];
            let cell: Vec<[f64; 3]> = clip_polygon(&cell, &front)
                .into_iter()
                .map(|q| s.at(q))
                .collect();
            let clipped = clip_polygon(&cell, |p| pr.clearance(p));
            let base = mesh.vertices.len() as u32;
            for p in &clipped {
                let Some(s) = to_screen(pr, rect, *p) else {
                    continue;
                };
                mesh.colored_vertex(s, paint(*p));
            }
            for k in 2..(mesh.vertices.len() as u32).saturating_sub(base) {
                mesh.add_triangle(base, base + k - 1, base + k);
            }
        }
    }
    if !mesh.is_empty() {
        out.push(Shape::mesh(mesh));
    }
}

/// A stroke along `path` with round caps, and (when `gap` > 0) a black gap
/// of that width on each side, drawn first, so a stroke drawn later cuts
/// cleanly through the ones below it.
pub fn stroke(out: &mut Vec<Shape>, path: &[Pos2], width: f32, c: Color32, gap: f32) {
    if path.len() < 2 {
        return;
    }
    let ends = [path[0], path[path.len() - 1]];
    if gap > 0.0 {
        let w = width + 2.0 * gap;
        out.push(Shape::line(path.to_vec(), Stroke::new(w, Color32::BLACK)));
        for e in ends {
            out.push(Shape::circle_filled(e, w / 2.0, Color32::BLACK));
        }
    }
    out.push(Shape::line(path.to_vec(), Stroke::new(width, c)));
    if width >= 2.0 {
        for e in ends {
            out.push(Shape::circle_filled(e, width / 2.0, c));
        }
    }
}

/// Drops points closer than `min_px` to the previously kept one, always
/// keeping the ends, so a zoomed-out curve is not hundreds of points per pixel.
pub fn thin(points: Vec<Pos2>, min_px: f32) -> Vec<Pos2> {
    if points.len() <= 2 {
        return points;
    }
    let last = points[points.len() - 1];
    let mut out = vec![points[0]];
    for &p in &points[1..points.len() - 1] {
        if p.distance(*out.last().expect("not empty")) >= min_px {
            out.push(p);
        }
    }
    out.push(last);
    out
}

/// The part of a convex polygon where `inside` is positive
/// (Sutherland–Hodgman).
fn clip_polygon<const N: usize>(
    corners: &[[f64; N]],
    inside: impl Fn([f64; N]) -> f64,
) -> Vec<[f64; N]> {
    let side: Vec<f64> = corners.iter().map(|&p| inside(p)).collect();
    let mut out = Vec::with_capacity(corners.len() + 1);
    for (i, &a) in corners.iter().enumerate() {
        let next = (i + 1) % corners.len();
        let (b, ca, cb) = (corners[next], side[i], side[next]);
        if ca > 0.0 {
            out.push(a);
        }
        if (ca > 0.0) != (cb > 0.0) {
            out.push(between(a, b, ca / (ca - cb)));
        }
    }
    out
}

fn between<const N: usize>(a: [f64; N], b: [f64; N], t: f64) -> [f64; N] {
    std::array::from_fn(|k| a[k] + t * (b[k] - a[k]))
}

/// Cuts a polyline where `front` changes sign. Each piece says whether it is
/// in front.
pub fn split_line(
    line: &[[f64; 2]],
    front: impl Fn([f64; 2]) -> f64,
) -> Vec<(bool, Vec<[f64; 2]>)> {
    let mut out: Vec<(bool, Vec<[f64; 2]>)> = Vec::new();
    let mut last: Option<([f64; 2], f64)> = None;
    for &p in line {
        let c = front(p);
        match (last, out.last_mut()) {
            (Some((_, b)), Some(piece)) if (b > 0.0) == (c > 0.0) => piece.1.push(p),
            (Some((a, b)), Some(piece)) => {
                let cut = between(a, p, b / (b - c));
                piece.1.push(cut);
                out.push((c > 0.0, vec![cut, p]));
            }
            _ => out.push((c > 0.0, vec![p])),
        }
        last = Some((p, c));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_where_it_goes_behind() {
        let line = [[-2.0, 0.0], [-1.0, 0.0], [1.0, 0.0], [2.0, 0.0]];
        let pieces = split_line(&line, |p| p[0]);
        assert_eq!(
            pieces,
            [
                (false, vec![[-2.0, 0.0], [-1.0, 0.0], [0.0, 0.0]]),
                (true, vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]),
            ]
        );
        assert_eq!(split_line(&line, |_| 1.0).len(), 1);
    }
}
