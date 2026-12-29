//! The picture: a function drawn on the combined shapes.
//!
//! It is made in three steps, each kept until something it depends on changes:
//! the skin (from the shapes), the paint on it (from the function, time and
//! style), and the triangles on screen (from the camera).

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{Color32, Vec2};

use crate::camera::{Camera, dot, sub};
use crate::density::{Dot, Plan};
use crate::draw::{Canvas, Pen, color};
use crate::fade::{self, Crowd};
use crate::field::Scale;
use crate::fog::{self, Grid, Volume};
use crate::mesh::{Mesh, Point, between, join};
use crate::palette;
use crate::parallel;
use crate::scene::{Part, Skin, skin};
use crate::stage::StageMesh;
use crate::style::{Density, Measure, PALETTES, Style};
use crate::vectors::{Content, Drawn, PULSE, Place, Shown, Source, Vectors, pulse, strokes};

/// Everything the picture depends on, except for the function itself: `edit`
/// has to change with it.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub parts: Vec<Part>,
    pub camera: Camera,
    pub style: Style,
    pub t: f64,
    pub scale: Scale,
    pub edit: u64,
    pub vectors: Vectors,
    /// The range of the vector field's strength.
    pub strength: Scale,
    /// The clock of the pulses on streamlines.
    pub flow: f64,
    /// Moments at which to measure what changes with time.
    pub times: &'static [f64],
}

/// The function's colors and contours on a skin.
struct Paint {
    colors: Vec<Color32>,
    lines: Vec<(Vec<Point>, Pen)>,
}

type PaintKey = (Style, f64, Scale, u64, Shown, Source);
/// What the places of points depend on, other than the shapes.
type PlanKey = (Density, Measure, f32, u32, f32, u64, &'static [f64]);
type StrokesKey = (Vectors, f64, Scale, u64);
type MeshKey = (Camera, Vec2, f32, f64);

/// The last picture, and what it was made from.
#[derive(Default)]
pub struct Picture {
    skin: Option<(Vec<Part>, Skin)>,
    paint: Option<(PaintKey, Paint)>,
    /// Where points of the density may be.
    plan: Option<(PlanKey, Option<Plan>)>,
    /// Where fog is measured, and the fog.
    grid: Option<(PlanKey, Option<Grid>)>,
    volume: Option<(f64, Arc<Volume>)>,
    /// The points, and when they are for.
    dots: Option<(f64, Vec<Dot>)>,
    strokes: Option<StrokesKey>,
    /// The shapes have changed since the strokes were laid out.
    moved: bool,
    crowd: Crowd,
    /// 1 where the vector field has the shapes to itself, 0 where the surface
    /// is painted, and between them on the way.
    clear: f32,
    /// 1 while pulses run along streamlines.
    flowing: f32,
    /// Something is still on its way, so there should be another frame soon.
    pub moving: bool,
    mesh: Option<(MeshKey, Arc<StageMesh>)>,
}

impl Picture {
    /// The picture of `content`, `size` points large, `seconds` after the last
    /// one.
    pub fn update(
        &mut self,
        view: &View,
        size: Vec2,
        pixels_per_point: f32,
        content: &Content,
        seconds: f32,
    ) -> Arc<StageMesh> {
        if !matches!(&self.skin, Some((parts, _)) if *parts == view.parts) {
            self.skin = Some((view.parts.clone(), skin(&view.parts)));
            self.paint = None;
            self.plan = None;
            self.grid = None;
            self.moved = true;
        }
        let skin = &self.skin.as_ref().expect("made above").1;

        let (v, t) = (view.vectors, view.t);
        let (shown, source) = if v.on {
            (v.shown, v.source)
        } else {
            (Shown::Function, Source::Typed)
        };
        let nothing = shown == Shown::Nothing;
        let before = (self.clear, self.flowing);
        fade::approach(&mut self.clear, nothing as u8 as f32, seconds);
        fade::approach(&mut self.flowing, v.flow as u8 as f32, seconds);
        self.moving = before != (self.clear, self.flowing);
        // The function stays until its surface has faded.
        let shown = if nothing && self.clear < 1.0 {
            Shown::Function
        } else {
            shown
        };
        // f is the same whatever the field is.
        let source = match shown {
            Shown::Nothing | Shown::Function => Source::Typed,
            _ => source,
        };
        let key = (view.style, t, view.scale, view.edit, shown, source);
        if !matches!(&self.paint, Some((k, _)) if *k == key) {
            let of = Vectors { shown, ..v };
            let f = |p| content.scalar(&of, p, t);
            self.paint = Some((key, paint(skin, f, view.scale, &view.style)));
            self.mesh = None;
        }
        let paint = &self.paint.as_ref().expect("made above").1;

        // Only of f itself.
        let s = &view.style;
        let density = if shown == Shown::Function {
            s.density
        } else {
            Density::Off
        };
        let key = (
            density,
            s.measure,
            s.power,
            s.points,
            s.point_size,
            view.edit,
            view.times,
        );
        let f = |p: Point, t: f64| content.function.eval(p, t);
        if !matches!(&self.plan, Some((k, _)) if *k == key) {
            let style = Style { density, ..*s };
            self.plan = Some((key, Plan::new(&view.parts, &style, view.times, f)));
            self.dots = None;
        }
        let plan = &self.plan.as_ref().expect("made above").1;
        if !matches!(&self.dots, Some((at, _)) if *at == t) {
            let dots = plan.as_ref().map(|plan| plan.dots(|p| f(p, t)));
            self.dots = Some((t, dots.unwrap_or_default()));
            self.mesh = None;
        }
        let dots = &self.dots.as_ref().expect("made above").1;
        if !matches!(&self.grid, Some((k, _)) if *k == key) {
            let style = Style { density, ..*s };
            self.grid = Some((key, Grid::new(&view.parts, &style, view.times, f)));
            self.volume = None;
            self.mesh = None;
        }
        let grid = &self.grid.as_ref().expect("made above").1;
        if let Some(grid) = grid
            && !matches!(&self.volume, Some((at, _)) if *at == t)
        {
            self.volume = Some((t, Arc::new(grid.fill(|p| f(p, t)))));
            self.mesh = None;
        }

        let key = (v, t, view.strength, view.edit);
        if self.moved || self.strokes != Some(key) {
            // Only the shapes or the time are different.
            let steady =
                matches!(self.strokes, Some(k) if (k.0, k.2, k.3) == (key.0, key.2, key.3));
            let strokes = if v.on {
                let before = if steady {
                    self.crowd.ids()
                } else {
                    HashMap::new()
                };
                let f = |p| content.vector(v.source, p, t);
                strokes(&v, &view.parts, view.strength, &before, f)
            } else {
                Vec::new()
            };
            self.moved = false;
            // The source as well as the text makes it another field.
            let field = 3 * view.edit + v.source as u64;
            self.crowd.replace(strokes, field, !steady);
            self.strokes = Some(key);
            self.mesh = None;
        }
        self.moving |= self.crowd.advance(seconds);
        if self.moving {
            self.mesh = None;
        }

        let key = (view.camera, size, pixels_per_point, view.flow);
        if let Some((k, mesh)) = &self.mesh
            && *k == key
        {
            return Arc::clone(mesh);
        }
        let pr = view.camera.projector([size.x as f64, size.y as f64]);
        let mut canvas = Canvas::new(pr, size, pixels_per_point);
        let alone = view.parts.len() == 1;
        draw(
            &mut canvas,
            skin,
            paint,
            &view.style,
            alone,
            view.camera.eye(),
            1.0 - self.clear,
        );
        let painted = 1.0 - self.clear;
        let through = 1.0 - painted * view.style.surface;
        if let Some(plan) = plan {
            draw_dots(&mut canvas, dots, plan.radius, view, painted, through);
        }
        if let Some((_, volume)) = &self.volume {
            let aspect = f64::from(size.x / size.y);
            let (style, scale) = (&view.style, view.scale);
            let shares = [painted, through];
            canvas.fog(fog::seen(
                volume,
                &view.camera,
                aspect,
                style,
                scale,
                shares,
            ));
        }
        draw_strokes(&mut canvas, &self.crowd, view, through, self.flowing);
        let mesh = Arc::new(canvas.finish());
        self.mesh = Some((key, Arc::clone(&mesh)));
        mesh
    }
}

fn paint(skin: &Skin, f: impl Fn(Point) -> f64 + Sync, scale: Scale, style: &Style) -> Paint {
    let count = style.count as i32;
    let levels: Vec<f64> = (-count..=count)
        .map(|i| scale.max * i as f64 / (count as f64 + 0.5))
        .collect();
    let values = |m: &Mesh| -> Vec<f64> { parallel::map(&m.points, |&p| f(p)) };

    let mut lines = Vec::new();
    let mut contours = |mesh: &Mesh, values: &[f64], width, seen, hidden| {
        let found = mesh.level_lines(&f, values, &levels, |_| false);
        for (level, found) in levels.iter().zip(found) {
            let c = style.ink.on(style.color(scale.level(*level)));
            let pen = Pen {
                width,
                seen: color(c, seen),
                hidden: color(c, hidden),
            };
            lines.extend(found.into_iter().map(|l| (l, pen)));
        }
    };
    let outer = values(&skin.outer);
    if style.contours > 0.0 || style.hidden > 0.0 {
        contours(
            &skin.outer,
            &outer,
            style.width,
            style.contours,
            style.hidden,
        );
    }
    if style.inner > 0.0 {
        let inner = values(&skin.middle);
        let width = 0.6 * style.width;
        contours(&skin.middle, &inner, width, style.inner, style.inner);
    }
    let colors = (outer.iter())
        .map(|&v| {
            let level = scale.level(v);
            // Where f is undefined, draw nothing.
            let alpha = if v.is_finite() {
                style.opacity(level)
            } else {
                0.0
            };
            color(style.color(level), alpha)
        })
        .collect();
    Paint { colors, lines }
}

/// `painted` fades the paint: 1 is as it is, 0 leaves only the edges. Doing that
/// here is a lot faster than painting again for every step.
fn draw(
    canvas: &mut Canvas,
    skin: &Skin,
    paint: &Paint,
    style: &Style,
    alone: bool,
    eye: Point,
    painted: f32,
) {
    if painted == 1.0 {
        canvas.wash(&skin.outer, &paint.colors);
    } else {
        let colors: Vec<_> = paint.colors.iter().map(|&c| faded(c, painted)).collect();
        canvas.wash(&skin.outer, &colors);
    }
    // Contours first, or they would cut the edges into dashes.
    if painted > 0.0 {
        for (l, pen) in &paint.lines {
            let pen = Pen {
                width: pen.width,
                seen: pen.seen.gamma_multiply(painted),
                hidden: pen.hidden.gamma_multiply(painted),
            };
            canvas.line(l, pen);
        }
    }
    let surface = painted * style.surface;
    // One shape that you can see through shows all of its edges. With several,
    // that would be a tangle.
    let share = if alone { 1.0 - surface.powi(2) } else { 0.25 };
    let share = share.min(1.0 - surface.powi(4));
    let pen = Pen {
        width: 1.5,
        seen: color(palette::TEXT, style.edges),
        hidden: color(palette::TEXT, style.edges * share),
    };
    for e in &skin.edges {
        canvas.line(e, pen);
    }
    for l in outline(skin, eye) {
        canvas.line(&l, pen);
    }
}

/// `painted` and `through` are as for the rest.
fn draw_dots(
    canvas: &mut Canvas,
    dots: &[Dot],
    radius: f64,
    view: &View,
    painted: f32,
    through: f32,
) {
    let most = painted * view.style.point_opacity;
    let dots = dots.iter().map(|d| {
        let c = view.style.color(view.scale.level(d.value));
        let alpha = d.alpha * most;
        (d.at, c, [alpha, alpha * through])
    });
    canvas.dots(dots, radius);
}

/// Less of a color, but never nothing of one that was there: that would mean
/// that there is no surface.
fn faded(c: Color32, by: f32) -> Color32 {
    let [r, g, b, a] = c.gamma_multiply(by).to_array();
    Color32::from_rgba_premultiplied(r, g, b, a.max(c.a().min(1)))
}

/// `through` is how much of them you see through a surface.
fn draw_strokes(canvas: &mut Canvas, crowd: &Crowd, view: &View, through: f32, flowing: f32) {
    let v = &view.vectors;
    let palette = &PALETTES[v.palette];
    for m in &crowd.members {
        let s = &m.stroke;
        let grown = m.presence;
        // On the surface, this tells the far side from the near one.
        let through = match s.id.place {
            Place::Inside => through,
            Place::Surface => 0.3 * through,
        };
        let ink = |strength: f32, alpha: f32| {
            let c = palette.color(2.0 * strength as f64 - 1.0);
            let alpha = alpha * v.opacity;
            [color(c, alpha), color(c, alpha * through)]
        };
        if s.id.drawn == Drawn::Arrows {
            // Arrows grow from where they start.
            let grow = |p: Point| between(s.start, p, grown as f64);
            let ink = ink(s.strength[0], grown * s.alpha[0]);
            let points: Vec<Point> = s.points.iter().map(|&p| grow(p)).collect();
            canvas.shaded_line(&points, v.width, &vec![ink; points.len()]);
            for (_, head) in &s.heads {
                canvas.head(head.map(grow), ink);
            }
            continue;
        }
        // Streamlines draw themselves from there in both directions, with
        // softly fading ends.
        const SOFT: f32 = 12.0;
        let longest = s.seed.max(s.points.len() - 1 - s.seed) as f32;
        let reach = grown * (longest + SOFT);
        let drawn = |i: usize| ((reach - i.abs_diff(s.seed) as f32) / SOFT).clamp(0.0, 1.0);
        // Every line has its own beat, or all would pulse at once.
        let beat = view.flow / PULSE + s.id.chance() as f64;
        let inks: Vec<_> = (0..s.points.len())
            .map(|i| {
                let pulse = pulse(beat - s.clock[i] as f64);
                ink(
                    s.strength[i],
                    s.alpha[i] * drawn(i) * (1.0 - flowing * (1.0 - pulse)),
                )
            })
            .collect();
        canvas.shaded_line(&s.points, v.width, &inks);
        if flowing < 1.0 {
            for &(i, head) in &s.heads {
                canvas.head(
                    head,
                    ink(s.strength[i], s.alpha[i] * drawn(i) * (1.0 - flowing)),
                );
            }
        }
    }
}

/// The outline of what is round: where it turns away from the eye.
fn outline(skin: &Skin, eye: Point) -> Vec<Vec<Point>> {
    let mesh = &skin.outer;
    // Smooth joins can bend within a triangle's width, so theirs follows the
    // edges between triangles. Everything else with them is flat.
    if !skin.folds.is_empty() {
        let segments: Vec<(u32, u32)> = skin
            .folds
            .iter()
            .filter(|f| {
                let away = sub(eye, mesh.points[f.ends[0] as usize]);
                let [a, b] = f.normals.map(|n| dot(n, away) > 0.0);
                a != b
            })
            .map(|f| (f.ends[0], f.ends[1]))
            .collect();
        return join(&segments)
            .into_iter()
            .map(|l| l.into_iter().map(|i| mesh.points[i as usize]).collect())
            .collect();
    }
    let facing: Vec<f64> = (mesh.points.iter().zip(&mesh.normals))
        .map(|(p, n)| dot(*n, sub(eye, *p)))
        .collect();
    // Shapes with sharp joins share no triangles, and on a flat face the
    // normals are all the same.
    let flat = |t: [u32; 3]| {
        let [a, b, c] = t.map(|i| mesh.normals[i as usize]);
        a == b && b == c
    };
    // No refining between vertices: the guess is already where it should be.
    mesh.level_lines(|_| 0.0, &facing, &[0.0], flat).remove(0)
}
