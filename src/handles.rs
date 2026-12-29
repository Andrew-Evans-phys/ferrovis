//! The slicing box's handles: small squares on the faces to stretch it, a cross to move it
//! and a ring to turn it.

use crate::camera::{Camera, cross, normalize};
use crate::draw::{color, overlay, solid};
use crate::palette;
use crate::slicebox::{Handle, SliceBox};
use eframe::egui;

/// How close (px) a press must be to a box handle to grab it.
pub const REACH: f32 = 14.0;

/// The handles' screen positions.
pub fn spots(camera: &Camera, b: &SliceBox, rect: egui::Rect) -> Vec<(Handle, egui::Pos2)> {
    let pr = camera.projector([rect.width() as f64, rect.height() as f64]);
    b.handles()
        .into_iter()
        .filter_map(|(h, p)| {
            pr.project(p)
                .map(|s| (h, rect.min + egui::vec2(s[0] as f32, s[1] as f32)))
        })
        .collect()
}

/// The handle under `p`, if one is within reach.
pub fn at(camera: &Camera, b: &SliceBox, p: egui::Pos2, rect: egui::Rect) -> Option<Handle> {
    spots(camera, b, rect)
        .into_iter()
        .map(|(h, q)| (h, (q - p).length()))
        .filter(|&(_, d)| d < REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// Applies a drag of `d` pixels to handle `h`.
pub fn drag(camera: &Camera, b: &mut SliceBox, h: Handle, d: egui::Vec2, rect: egui::Rect) {
    let size = [rect.width() as f64, rect.height() as f64];
    let pr = camera.projector(size);
    let screen = |p: [f64; 3]| pr.project(p).map(|s| egui::vec2(s[0] as f32, s[1] as f32));
    match h {
        Handle::Face { axis, sign } => {
            // How far the pointer moved along the face's outward direction
            // on screen.
            let a = b.axes()[axis];
            let p: [f64; 3] = std::array::from_fn(|k| b.center[k] + a[k] * sign * b.half[axis]);
            let q: [f64; 3] = std::array::from_fn(|k| p[k] + a[k] * sign);
            if let (Some(sp), Some(sq)) = (screen(p), screen(q)) {
                let v = sq - sp;
                let along = d.dot(v) as f64 / (v.length_sq() as f64).max(60.0);
                b.push(axis, sign, along);
            }
        }
        Handle::Move => {
            let eye = camera.eye();
            let t = camera.target;
            let f = normalize(std::array::from_fn(|k| t[k] - eye[k]));
            let right = normalize(cross(f, [0.0, 0.0, 1.0]));
            let up = cross(right, f);
            let c = b.center;
            let dist = (0..3).map(|k| (c[k] - eye[k]).powi(2)).sum::<f64>().sqrt();
            let per_px = 2.0 * dist * (camera.fov_y / 2.0).tan() / size[1];
            let (dx, dy) = (d.x as f64 * per_px, -d.y as f64 * per_px);
            b.shift(std::array::from_fn(|k| right[k] * dx + up[k] * dy));
        }
        Handle::Turn => {
            b.rotate(d.x as f64 * 0.009, d.y as f64 * 0.009);
        }
    }
}

/// Draws faint lines around the shape being changed, which show where it is
/// also when most of it is cut away.
pub fn guide(camera: &Camera, b: &SliceBox, painter: &egui::Painter, rect: egui::Rect) {
    let pr = camera.projector([rect.width() as f64, rect.height() as f64]);
    let stroke = egui::Stroke::new(1.0, color(palette::SKY, 0.35));
    for line in b.guides().iter().flat_map(|l| overlay(&pr, l)) {
        let points = line.into_iter().map(|v| rect.min + v).collect();
        painter.add(egui::Shape::line(points, stroke));
    }
}

/// Draws the handles over the stage: sky blue with a black ring; the one being dragged turns white.
pub fn paint(
    camera: &Camera,
    b: &SliceBox,
    grab: Option<Handle>,
    painter: &egui::Painter,
    rect: egui::Rect,
) {
    let ink = solid(palette::INK);
    let ring = egui::Stroke::new(2.5, egui::Color32::BLACK);
    let glyph = egui::Stroke::new(2.0, ink);
    for (h, p) in spots(camera, b, rect) {
        let fill = solid(if grab == Some(h) {
            palette::WHITE
        } else {
            palette::SKY
        });
        match h {
            Handle::Face { .. } => {
                let r = egui::Rect::from_center_size(p, egui::vec2(15.0, 15.0));
                painter.rect(r, 3.0, fill, ring, egui::StrokeKind::Outside);
            }
            Handle::Move => {
                painter.circle(p, 13.0, fill, ring);
                for v in [egui::vec2(7.0, 0.0), egui::vec2(0.0, 7.0)] {
                    painter.line_segment([p - v, p + v], glyph);
                }
            }
            Handle::Turn => {
                painter.circle(p, 13.0, fill, ring);
                painter.circle_stroke(p, 5.5, glyph);
            }
        }
    }
}
