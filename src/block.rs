//! The block itself: a function drawn on a box, cylinder or sphere.
//!
//! Why this needs no depth buffer: the shapes are convex, so the parts turned
//! towards the eye never overlap on screen. Drawing the washes first and the
//! lines over them is always the right order.

use eframe::egui::{Rect, Shape};

use crate::camera::Camera;
use crate::contour::contour_lines;
use crate::draw::{color, line3, split_line, wash};
use crate::field::{Scale, river_color, wash_color};
use crate::palette;
use crate::slicebox::{SliceBox, surfaces};
use crate::surface::{Kind, Surface};

/// The two looks from ferrodesic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// The Curvature tab: strong wash, a few pale contours.
    Curvature,
    /// The River tab: faint wash, more and brighter coloured contours, also on the
    /// planes through the origin.
    River,
}

/// Cells per side of a wash, and of the contour grid. Raise them for
/// functions with fine detail; the cost grows with the square.
const WASH_CELLS: usize = 48;
const CONTOUR_CELLS: usize = 96;

/// The shapes for `f` on box `b`, ready for `StageMesh::tessellate`.
pub fn block_shapes(
    camera: &Camera,
    rect: Rect,
    b: &SliceBox,
    f: &dyn Fn([f64; 3]) -> f64,
    scale: Scale,
    look: Look,
) -> Vec<Shape> {
    let pr = camera.projector([rect.width() as f64, rect.height() as f64]);
    let eye = camera.eye();
    let surfaces = surfaces(b, eye);
    // Positive on what is turned towards the eye.
    let front = |s: &Surface, q: [f64; 2]| match s.kind {
        Kind::Round => s.facing(q, eye),
        Kind::Face => 1.0,
        Kind::Back | Kind::Middle => -1.0,
    };
    let mut out = Vec::new();

    // Wash opacity, and how many contours on each side of zero.
    let (wash_alpha, levels) = match look {
        Look::Curvature => (0.4, 2),
        Look::River => (0.1, 3),
    };
    let paint = |level: f64| match look {
        Look::Curvature => wash_color(level),
        Look::River => river_color(level),
    };

    // 1. The washes, on what is turned towards us.
    for s in &surfaces {
        if !matches!(s.kind, Kind::Face | Kind::Round) {
            continue;
        }
        wash(
            &mut out,
            &pr,
            rect,
            s,
            s.cells(WASH_CELLS),
            |q| front(s, q),
            |p| {
                let v = f(p);
                // Where f is undefined, draw nothing.
                let alpha = if v.is_finite() { wash_alpha } else { 0.0 };
                color(paint(scale.level(v)), alpha)
            },
        );
    }

    // 2. The edges, and the outline of what is round.
    let (edge, edge_alpha) = match look {
        Look::Curvature => (palette::GRID_GRAY, 0.35),
        Look::River => (palette::TEXT, 0.85),
    };
    for e in b.edges() {
        line3(&mut out, &pr, rect, &e, 1.5, color(edge, edge_alpha));
    }
    for s in surfaces.iter().filter(|s| s.kind == Kind::Round) {
        let outline = contour_lines(s, s.cells(CONTOUR_CELLS), &[0.0], |q| front(s, q));
        for line in outline.iter().flat_map(|(_, lines)| lines) {
            let pts: Vec<_> = line.iter().map(|q| s.at(*q)).collect();
            line3(&mut out, &pr, rect, &pts, 1.5, color(edge, edge_alpha));
        }
    }

    // 3. Contours: bright on the near faces, faint on what is behind them.
    let levels: Vec<f64> = (-levels..=levels)
        .map(|i| scale.max * i as f64 / (levels as f64 + 0.5))
        .collect();
    for s in &surfaces {
        if (look, s.kind) == (Look::Curvature, Kind::Middle) {
            continue;
        }
        let style = |in_front: bool| match (look, s.kind, in_front) {
            (Look::River, Kind::Middle, _) => (0.26, 1.1),
            (Look::Curvature, _, true) => (0.85, 2.0),
            (Look::Curvature, _, false) => (0.25, 1.4),
            (Look::River, _, true) => (0.95, 1.8),
            (Look::River, _, false) => (0.2, 1.1),
        };
        for (value, lines) in contour_lines(s, s.cells(CONTOUR_CELLS), &levels, |q| f(s.at(q))) {
            let c = match look {
                Look::Curvature => palette::WHITE.mix(paint(scale.level(value)), 0.5),
                Look::River => paint(scale.level(value)),
            };
            for line in lines {
                for (in_front, piece) in split_line(&line, |q| front(s, q)) {
                    let (alpha, width) = style(in_front);
                    let pts: Vec<_> = piece.iter().map(|q| s.at(*q)).collect();
                    line3(&mut out, &pr, rect, &pts, width, color(c, alpha));
                }
            }
        }
    }
    out
}
