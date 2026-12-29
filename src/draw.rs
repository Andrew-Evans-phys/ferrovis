//! Turns meshes and lines in space into triangles for the GPU, projected on
//! the CPU.
//!
//! Every vertex keeps a depth, so the GPU can tell what is in front. It is
//! NEAR / distance: 1 at the near plane, toward 0 far away. Unlike the
//! distance itself this is exact between the corners of a triangle.

use eframe::egui::{Color32, Vec2, vec2};

use crate::camera::{NEAR, Projector};
use crate::mesh::{Mesh, Point, cut_line};
use crate::palette::Rgb;
use crate::stage::{StageDot, StageMesh};

pub fn color(c: Rgb, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0, c.1, c.2, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn solid(c: Rgb) -> Color32 {
    color(c, 1.0)
}

/// How a line looks: its width in points, and its color where it is in view
/// and where a surface is in front of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pen {
    pub width: f32,
    pub seen: Color32,
    pub hidden: Color32,
}

/// Collects triangles. Washes must all come before the first line.
pub struct Canvas {
    pr: Projector,
    /// Of the view, in points.
    size: Vec2,
    pixels_per_point: f32,
    out: StageMesh,
}

impl Canvas {
    pub fn new(pr: Projector, size: Vec2, pixels_per_point: f32) -> Self {
        Canvas {
            pr,
            size,
            pixels_per_point,
            out: StageMesh::default(),
        }
    }

    pub fn finish(self) -> StageMesh {
        self.out
    }

    /// Position on screen (points) and distance in front of the eye.
    fn place(&self, p: Point) -> (Vec2, f64) {
        let ([x, y], w) = self.pr.place(p);
        (vec2(x as f32, y as f32), w)
    }

    fn vertex(&mut self, at: Vec2, w: f64, seen: Color32, hidden: Color32) -> u32 {
        let x = at.x / self.size.x * 2.0 - 1.0;
        let y = 1.0 - at.y / self.size.y * 2.0;
        self.out.vertex([x, y, (NEAR / w) as f32], seen, hidden)
    }

    /// A surface, colored at each vertex. The GPU blends between vertices, and
    /// shows only what is nearest. Where the color is fully transparent there
    /// is no surface.
    pub fn wash(&mut self, mesh: &Mesh, colors: &[Color32]) {
        // Triangles that reach behind the camera are left out. That only
        // happens with the camera inside a shape, a cell's width from the eye.
        let vertices: Vec<Option<u32>> = mesh
            .points
            .iter()
            .zip(colors)
            .map(|(&p, &c)| {
                (self.pr.clearance(p) > 0.0).then(|| {
                    let (at, w) = self.place(p);
                    self.vertex(at, w, c, c)
                })
            })
            .collect();
        for t in &mesh.triangles {
            if let [Some(a), Some(b), Some(c)] = t.map(|i| vertices[i as usize]) {
                self.out.wash_triangle([a, b, c]);
            }
        }
    }

    /// Round points of the same `radius` in space, each with its color and its
    /// opacity in view and behind a surface. `soft` ones fade toward their rim.
    pub fn dots(
        &mut self,
        dots: impl Iterator<Item = (Point, Rgb, [f32; 2])>,
        radius: f64,
        soft: bool,
    ) {
        let pixel = f64::from(1.0 / self.pixels_per_point);
        let mut all: Vec<(f32, StageDot)> = Vec::new();
        for (p, c, alpha) in dots {
            if self.pr.clearance(p) <= 0.0 {
                continue;
            }
            let (at, w) = self.place(p);
            let r = radius * self.pr.points_per_unit(w);
            // Never smaller than a pixel, but fainter instead.
            let shown = r.max(0.7 * pixel);
            let faint = (r / shown).powi(2) as f32;
            let wide = (shown + 0.5 * pixel) as f32;
            let margin = self.size + Vec2::splat(wide);
            if at.x < -wide || at.y < -wide || at.x > margin.x || at.y > margin.y {
                continue;
            }
            let depth = (NEAR / w) as f32;
            let dot = StageDot {
                at: [
                    at.x / self.size.x * 2.0 - 1.0,
                    1.0 - at.y / self.size.y * 2.0,
                    depth,
                ],
                radius: [2.0 * wide / self.size.x, 2.0 * wide / self.size.y],
                rim: if soft {
                    1.0
                } else {
                    (pixel as f32 / wide).min(1.0)
                },
                alpha: alpha.map(|a| a * faint),
                color: solid(c),
            };
            all.push((depth, dot));
        }
        // The far ones first, so that near ones cover them.
        all.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        all.iter().for_each(|(_, dot)| self.out.dot(dot));
    }

    /// A line at constant width on screen, cut where it passes behind the
    /// camera.
    pub fn line(&mut self, points: &[Point], pen: Pen) {
        let pr = self.pr;
        let inks = [pen.seen, pen.hidden];
        if inks == [Color32::TRANSPARENT; 2] {
            return;
        }
        if points.iter().all(|&p| pr.clearance(p) > 0.0) {
            self.visible_line(points, pen.width, |_| inks);
        } else {
            for piece in cut_line(points, |p| pr.clearance(p)) {
                self.visible_line(&piece, pen.width, |_| inks);
            }
        }
    }

    /// A line whose colors, in view and hidden, change from point to point.
    pub fn shaded_line(&mut self, points: &[Point], width: f32, inks: &[[Color32; 2]]) {
        let pr = self.pr;
        let mut from = 0;
        // Points behind the camera end a piece. Here points are close together.
        for i in 0..=points.len() {
            if i == points.len() || pr.clearance(points[i]) <= 0.0 {
                self.visible_line(&points[from..i], width, |k| inks[from + k]);
                from = i + 1;
            }
        }
    }

    /// A flat arrowhead, facing the camera.
    pub fn head(&mut self, [neck, tip]: [Point; 2], [seen, hidden]: [Color32; 2]) {
        if self.pr.clearance(neck) <= 0.0 || self.pr.clearance(tip) <= 0.0 {
            return;
        }
        let ((a, w), (b, _)) = (self.place(neck), self.place(tip));
        // Its width doesn't shrink when it points at the camera.
        let long = (0..3)
            .map(|k| (tip[k] - neck[k]).powi(2))
            .sum::<f64>()
            .sqrt();
        let half = (0.38 * long * self.pr.points_per_unit(w)) as f32;
        let side = (b - a).normalized().rot90() * half;
        let corners = [a + side, a - side, b];
        let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
        let w = w * 0.996;
        let gap = 1.0 / self.pixels_per_point;
        let inner = corners.map(|c| self.vertex(c, w, seen, hidden));
        let clear = Color32::TRANSPARENT;
        let outer = corners.map(|c| {
            let out = c + (c - middle).normalized() * 1.5 * gap;
            self.vertex(out, w, clear, clear)
        });
        self.out.line_triangle(inner);
        for k in 0..3 {
            let n = (k + 1) % 3;
            self.out.line_triangle([inner[k], inner[n], outer[n]]);
            self.out.line_triangle([inner[k], outer[n], outer[k]]);
        }
    }

    /// `inks` gives the colors, in view and hidden, at each of `points`.
    fn visible_line(&mut self, points: &[Point], width: f32, inks: impl Fn(usize) -> [Color32; 2]) {
        // Skip points closer than a pixel to the last one, keeping the ends.
        let mut path: Vec<(Vec2, f64, usize)> = Vec::with_capacity(points.len());
        let gap = 1.0 / self.pixels_per_point;
        for (i, &p) in points.iter().enumerate() {
            let (at, w) = self.place(p);
            let next = (at, w, i);
            if i + 1 == points.len() {
                while path.len() > 1 && (path[path.len() - 1].0 - next.0).length() < gap {
                    path.pop();
                }
                path.push(next);
            } else if path.last().is_none_or(|l| (l.0 - next.0).length() >= gap) {
                path.push(next);
            }
        }
        if path.len() < 2 {
            return;
        }
        let last = path.len() - 1;
        let closed = last > 2 && points.first() == points.last();
        let dir = |i: usize| (path[i + 1].0 - path[i].0).normalized();

        // Across the line: transparent, solid, solid, transparent, so its
        // edges are smooth.
        let feather = gap;
        let core = ((width - feather) / 2.0).max(0.0);
        let across = [-core - feather, -core, core, core + feather];
        let clear = Color32::TRANSPARENT;
        let row = |canvas: &mut Self, i: usize, side: Vec2| -> [u32; 4] {
            let (at, w, point) = path[i];
            let [seen, hidden] = inks(point);
            // A little toward the eye, to lie on top of its own surface.
            let w = w * 0.996;
            std::array::from_fn(|k| {
                let (seen, hidden) = if k == 0 || k == 3 {
                    (clear, clear)
                } else {
                    (seen, hidden)
                };
                canvas.vertex(at + side * across[k], w, seen, hidden)
            })
        };
        let mut before: Option<[u32; 4]> = None;
        for i in 0..=last {
            let into = match i {
                0 if closed => dir(last - 1),
                0 => dir(0),
                _ => dir(i - 1),
            };
            let onward = match i {
                _ if i < last => dir(i),
                _ if closed => dir(0),
                _ => into,
            };
            let turn = into.dot(onward);
            let (end, start) = if turn > -0.5 {
                // The two edges meet: along the bisector, longer by 1/cos.
                let half = (into + onward).normalized();
                let side = half.rot90() / half.dot(onward).max(0.5);
                let r = row(self, i, side);
                (r, r)
            } else {
                (row(self, i, into.rot90()), row(self, i, onward.rot90()))
            };
            if let Some(b) = before {
                for k in 0..3 {
                    self.out.line_triangle([b[k], b[k + 1], end[k + 1]]);
                    self.out.line_triangle([b[k], end[k + 1], end[k]]);
                }
            }
            before = Some(start);
        }
    }
}

/// Lines drawn over the picture by egui, always in view.
pub fn overlay(pr: &Projector, line: &[Point]) -> Vec<Vec<Vec2>> {
    cut_line(line, |p| pr.clearance(p))
        .into_iter()
        .map(|piece| {
            let place = |p: Point| {
                let ([x, y], _) = pr.place(p);
                vec2(x as f32, y as f32)
            };
            piece.into_iter().map(place).collect()
        })
        .collect()
}
