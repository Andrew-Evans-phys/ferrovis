//! Draws any function f(x, y, z, t) you type on boxes, cylinders and spheres
//! that you can stretch, move, turn and combine. Built on ferrodesic's slicing
//! block.
//!
//! Drag: orbit. Right-drag or Shift-drag: pan. Scroll: zoom. Double-click:
//! reset the camera. Click a shape to select it, and drag its handles to
//! stretch, move or turn it.

mod block;
mod camera;
mod draw;
mod dual;
mod expr;
mod fade;
mod field;
mod handles;
mod mesh;
mod palette;
mod panel;
mod parallel;
mod scene;
mod slicebox;
mod stage;
mod style;
mod surface;
mod vectors;

use eframe::egui::{self, PointerButton, Rect, Sense};

use block::{Picture, View};
use camera::Camera;
use expr::Expr;
use field::{EXAMPLES, Scale};
use scene::{Field, Part};
use slicebox::{Handle, Preset, REACH};
use stage::{StageCallback, StageRenderer};
use style::Style;
use vectors::{Content, Drawn, Shown, Source, Vectors};

fn main() -> eframe::Result {
    // `cargo run -- "sin(x*y)"` starts with that function.
    let typed = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("Ferrovis")
            .with_inner_size([1340.0, 860.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ferrovis",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            // The bloom stage lives in egui-wgpu's callback resources. Without
            // this the block is simply not drawn.
            let gpu = cc.wgpu_render_state.as_ref().ok_or("needs wgpu")?;
            let stage = StageRenderer::new(&gpu.device, gpu.target_format);
            gpu.renderer.write().callback_resources.insert(stage);
            let mut app = App::default();
            if !typed.is_empty() {
                app.text = typed;
                app.text_changed();
            }
            Ok(Box::new(app))
        }),
    )
}

struct App {
    /// What is in the text field, which may not be a function (yet).
    text: String,
    /// What is wrong with `text`. The last function that worked stays drawn.
    error: Option<String>,
    /// The same for the components of the vector field.
    vector_text: [String; 3],
    vector_errors: [Option<String>; 3],
    /// The functions that are drawn.
    content: Content,
    view: View,
    /// The shape that has the handles, as its place in `view.parts`.
    selected: usize,
    /// Measure the color range when the function changes, or leave it alone.
    auto_range: bool,
    playing: bool,
    grab: Option<Handle>,
    picture: Picture,
}

impl Default for App {
    fn default() -> Self {
        let text = EXAMPLES[0].1;
        let vector_text = vectors::EXAMPLES[0].1;
        let parse = |text| Expr::parse(text).expect("the examples parse");
        let content = Content {
            function: parse(text),
            typed: vector_text.map(parse),
        };
        let vectors = Vectors::default();
        App {
            text: text.into(),
            error: None,
            vector_text: vector_text.map(String::from),
            vector_errors: [const { None }; 3],
            view: View {
                camera: Camera::default(),
                parts: vec![Part::new(Preset::Block.slice_box())],
                style: Style::RIVER,
                t: 0.0,
                scale: measure(&content, &vectors),
                edit: 0,
                strength: strength(&content, &vectors),
                vectors,
                flow: 0.0,
            },
            content,
            selected: 0,
            auto_range: true,
            playing: false,
            grab: None,
            picture: Picture::default(),
        }
    }
}

/// The color range of what the surface shows.
fn measure(c: &Content, v: &Vectors) -> Scale {
    // With nothing shown, it is f that was, or will be next.
    let on = v.on && v.shown != Shown::Nothing;
    let v = &Vectors { on, ..*v };
    Scale::measure(&|p, t| c.scalar(v, p, t), REACH, moments(c, v))
}

/// The range of the vector field's strength, near the origin: many fields
/// grow or fade a lot farther out.
fn strength(c: &Content, v: &Vectors) -> Scale {
    let shown = Shown::Strength;
    let v = Vectors {
        on: true,
        shown,
        ..*v
    };
    Scale::measure(&|p, t| c.scalar(&v, p, t), 5.0, moments(c, &v))
}

/// When to measure. A function of time is sampled at a few uneven moments,
/// because at t = 0 alone something like x·sin(t) is zero everywhere.
fn moments(c: &Content, v: &Vectors) -> &'static [f64] {
    if c.uses_time(v) {
        &[0.0, 0.7, 1.6, 2.9, 4.4]
    } else {
        &[0.0]
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl App {
    fn show(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("controls").show(ui, |ui| self.controls(ui));
        egui::Panel::right("shapes")
            .resizable(false)
            .exact_size(276.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(6.0);
                    ui.heading("Shapes");
                    panel::shapes(ui, &mut self.view.parts, &mut self.selected);
                    ui.separator();
                    self.vector_panel(ui);
                    ui.separator();
                    ui.heading("Appearance");
                    let view = &mut self.view;
                    let (scale, auto) = (&mut view.scale, &mut self.auto_range);
                    let painted = !view.vectors.on || view.vectors.shown != Shown::Nothing;
                    if panel::appearance(ui, &mut view.style, scale, auto, painted) {
                        self.measure();
                    }
                    ui.add_space(8.0);
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
            .show(ui, |ui| self.stage(ui));
    }

    /// Reads the text field again after an edit.
    fn text_changed(&mut self) {
        match Expr::parse(&self.text) {
            Ok(f) => {
                self.content.function = f;
                self.error = None;
                self.measure();
            }
            Err(e) => self.error = Some(e.0),
        }
    }

    /// The same for component `k` of the vector field.
    fn vector_changed(&mut self, k: usize) {
        match Expr::parse(&self.vector_text[k]) {
            Ok(f) => {
                self.content.typed[k] = f;
                self.vector_errors[k] = None;
                self.measure();
            }
            Err(e) => self.vector_errors[k] = Some(e.0),
        }
    }

    /// Finds the ranges again after the functions have changed.
    fn measure(&mut self) {
        let view = &mut self.view;
        view.edit += 1;
        if self.auto_range {
            view.scale = measure(&self.content, &view.vectors);
        }
        view.strength = strength(&self.content, &view.vectors);
    }

    fn vector_panel(&mut self, ui: &mut egui::Ui) {
        let v = &mut self.view.vectors;
        let before = *v;
        let title = egui::RichText::new("Vector field").heading();
        ui.checkbox(&mut v.on, title);
        if v.on {
            panel::vectors(ui, v, self.view.strength.max);
        }
        let v = &self.view.vectors;
        if v.shown != before.shown {
            self.auto_range = true;
        }
        if (v.on, v.source, v.shown) != (before.on, before.source, before.shown) {
            self.measure();
        }
    }

    fn pick_function(&mut self, text: &str) {
        self.text = text.into();
        self.auto_range = true;
        // To see it.
        let v = &mut self.view.vectors;
        if v.source == Source::Typed {
            v.shown = Shown::Function;
        }
        self.text_changed();
    }

    fn pick_field(&mut self, text: [&str; 3]) {
        self.vector_text = text.map(String::from);
        let v = &mut self.view.vectors;
        (v.on, v.source) = (true, Source::Typed);
        (0..3).for_each(|k| self.vector_changed(k));
    }

    fn examples(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Examples", |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.weak("Functions f");
                    for (name, text) in EXAMPLES {
                        if ui.selectable_label(self.text == text, name).clicked() {
                            self.pick_function(text);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.weak("Vector fields F");
                    let v = &self.view.vectors;
                    let typed = v.on && v.source == Source::Typed;
                    for (name, text) in vectors::EXAMPLES {
                        let now = typed && self.vector_text == text;
                        if ui.selectable_label(now, name).clicked() {
                            self.pick_field(text);
                            ui.close();
                        }
                    }
                });
            });
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        const HINT: &str = "x, y, z, t, r = distance from the origin, pi, e\n\
             + - * / ^, and 2x or x y for products\n\
             sin cos tan asin acos atan sinh cosh tanh exp ln log sqrt abs sign step gauss\n\
             min(a, b) max mod atan2 pow";
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            self.examples(ui);
            ui.label("f =");
            let timed = self.content.uses_time(&self.view.vectors);
            let room = if timed { 190.0 } else { 0.0 };
            let field = egui::TextEdit::singleline(&mut self.text)
                .id_salt("function")
                .font(egui::TextStyle::Monospace)
                .desired_width(ui.available_width() - room);
            if ui.add(field).on_hover_text(HINT).changed() {
                self.text_changed();
            }
            if timed {
                let name = if self.playing { "Pause" } else { "Play" };
                if ui.button(name).clicked() {
                    self.playing = !self.playing;
                }
                let t = egui::DragValue::new(&mut self.view.t);
                ui.add(t.speed(0.02).max_decimals(2).prefix("t = "));
                if ui.button("Reset").clicked() {
                    self.view.t = 0.0;
                }
            }
        });
        let v = &self.view.vectors;
        if v.on && v.source == Source::Typed {
            ui.horizontal(|ui| {
                ui.label("F =");
                let width = ui.available_width() / 3.0 - 28.0;
                for (k, name) in ["x", "y", "z"].into_iter().enumerate() {
                    ui.weak(name);
                    let field = egui::TextEdit::singleline(&mut self.vector_text[k])
                        .id_salt(("vector", k))
                        .font(egui::TextStyle::Monospace)
                        .desired_width(width);
                    if ui.add(field).on_hover_text(HINT).changed() {
                        self.vector_changed(k);
                    }
                }
            });
        }
        ui.add_space(4.0);
    }

    /// What is wrong with the text, if anything.
    fn mistake(&self) -> Option<&String> {
        let v = &self.view.vectors;
        let typed = v.on && v.source == Source::Typed;
        let mut errors = self.vector_errors.iter().flatten();
        self.error.as_ref().or(errors.next().filter(|_| typed))
    }

    fn interact(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
        let view = &mut self.view;
        if response.double_clicked() {
            view.camera = Camera::default();
            return;
        }
        let size = [rect.width() as f64, rect.height() as f64];
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            let at = [(p.x - rect.left()) as f64, (p.y - rect.top()) as f64];
            let ray = view.camera.ray(at, size);
            if let Some(i) = Field::new(&view.parts).pick(view.camera.eye(), ray) {
                self.selected = i;
            }
        }
        let shape = &mut view.parts[self.selected].shape;
        let shift = ui.input(|i| i.modifiers.shift);
        let d = response.drag_delta();
        if response.drag_started_by(PointerButton::Primary) && !shift {
            self.grab = ui
                .input(|i| i.pointer.press_origin())
                .and_then(|p| handles::at(&view.camera, shape, p, rect));
        }
        if response.drag_stopped() {
            self.grab = None;
        }
        let primary = response.dragged_by(PointerButton::Primary);
        if let (Some(h), true) = (self.grab, primary) {
            handles::drag(&view.camera, shape, h, d, rect);
        } else if response.dragged_by(PointerButton::Secondary) || (shift && primary) {
            view.camera.pan(d.x as f64, d.y as f64, size[1]);
        } else if primary {
            view.camera.orbit(d.x as f64, d.y as f64);
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            view.camera
                .zoom((scroll as f64 * 0.002).exp() * pinch as f64);
        }
    }

    fn stage(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let response = ui.interact(rect, ui.scope_id().with("block"), Sense::click_and_drag());
        self.interact(ui, &response, rect);
        let passed = ui.input(|i| i.stable_dt).min(0.1) as f64;
        let v = &self.view.vectors;
        if self.playing && self.content.uses_time(v) {
            self.view.t += passed;
            ui.ctx().request_repaint();
        }
        if v.on && v.flow && v.draws(Drawn::Streamlines) {
            self.view.flow += passed;
            ui.ctx().request_repaint();
        }

        let ppp = ui.ctx().pixels_per_point();
        let (size, seconds) = (rect.size(), passed as f32);
        let mesh = (self.picture).update(&self.view, size, ppp, &self.content, seconds);
        if self.picture.moving {
            ui.ctx().request_repaint();
        }

        let painter = ui.painter().with_clip_rect(rect);
        painter.add(StageCallback::new(0, mesh, rect, ppp, self.view.style.glow).shape(rect));
        // Handles and labels go on after the stage, so they stay crisp.
        let shape = &self.view.parts[self.selected].shape;
        if self.view.parts.len() > 1 {
            handles::guide(&self.view.camera, shape, &painter, rect);
        }
        handles::paint(&self.view.camera, shape, self.grab, &painter, rect);
        // Over the picture, so that nothing moves while you type.
        if let Some(e) = self.mistake() {
            painter.text(
                rect.left_top() + egui::vec2(12.0, 10.0),
                egui::Align2::LEFT_TOP,
                e,
                egui::FontId::proportional(14.0),
                draw::solid(palette::VERMILLION),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_is_a_function_with_a_range() {
        for (name, text) in EXAMPLES {
            let mut app = App {
                text: text.into(),
                ..Default::default()
            };
            app.text_changed();
            assert_eq!(app.error, None, "{name}");
            let value = app.content.function.eval([1.0, 2.0, 3.0], 0.5);
            assert!(value.is_finite(), "{name}");
            assert!(app.view.scale.max > 0.1, "{name}");
        }
    }

    #[test]
    fn a_mistake_keeps_the_last_picture() {
        let mut app = App::default();
        let before = app.view.clone();
        app.text = "sin(".into();
        app.text_changed();
        assert!(app.error.is_some());
        assert_eq!(app.view, before);
        app.text = "7x/11".into();
        app.text_changed();
        assert!(app.error.is_none());
        assert_ne!(app.view, before);
        assert!((app.view.scale.max - 6.7).abs() < 0.1);
        // A range set by hand survives an edit.
        app.auto_range = false;
        app.view.scale.max = 2.0;
        app.text = "100x".into();
        app.text_changed();
        assert_eq!(app.view.scale.max, 2.0);
    }

    #[test]
    fn vector_components_are_read_one_by_one() {
        let mut app = App::default();
        app.view.vectors.on = true;
        app.vector_text = ["3".into(), "4 +".into(), "0".into()];
        (0..3).for_each(|k| app.vector_changed(k));
        assert!(app.vector_errors[1].is_some() && app.vector_errors[0].is_none());
        app.vector_text[1] = "4".into();
        app.vector_changed(1);
        assert!(app.vector_errors[1].is_none());
        assert_eq!(app.view.strength.max, 5.0);
        // The surface can show the field instead of f.
        app.view.vectors.shown = Shown::Strength;
        app.measure();
        assert_eq!(app.view.scale.max, 5.0);
        app.view.vectors.on = false;
        app.measure();
        assert_ne!(app.view.scale.max, 5.0);
    }

    #[test]
    fn examples_show_what_was_picked() {
        let mut app = App::default();
        app.pick_field(vectors::EXAMPLES[2].1);
        assert!(app.view.vectors.on && app.mistake().is_none());
        assert_eq!(app.view.vectors.shown, Shown::Nothing);
        app.pick_function(EXAMPLES[3].1);
        assert_eq!(app.view.vectors.shown, Shown::Function);
        assert!(app.view.vectors.on && app.mistake().is_none());
    }

    /// Clicks and drags all over the window, and looks for a crash or numbers
    /// out of bounds.
    #[test]
    fn random_clicking_does_no_harm() {
        for vectors in [false, true] {
            click_around(vectors);
        }
    }

    fn click_around(vectors: bool) {
        let mut app = App::default();
        app.view.vectors.on = vectors;
        // Random clicks seldom get through the menu that adds shapes.
        for preset in [Preset::Sphere, Preset::Flat, Preset::Cylinder] {
            app.view.parts.push(Part::new(preset.slice_box()));
        }
        let before = app.view.clone();
        let ctx = egui::Context::default();
        let size = egui::vec2(900.0, 600.0);
        let mut seed = 7_u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % n
        };
        for _ in 0..500 {
            // Mostly the panel, otherwise the picture.
            let from = if random(3) > 0 {
                egui::pos2(630.0 + random(265) as f32, 30.0 + random(500) as f32)
            } else {
                egui::pos2(random(650) as f32, 100.0 + random(500) as f32)
            };
            let still = random(2) == 0;
            let to = from + egui::vec2(random(80) as f32 - 40.0, random(80) as f32 - 40.0);
            let to = if still { from } else { to };
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            for events in [
                vec![egui::Event::PointerMoved(from)],
                vec![button(from, true)],
                vec![egui::Event::PointerMoved(to)],
                vec![button(to, false)],
            ] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.show(ui));
                output.textures_delta.clear();
            }
            let parts = &app.view.parts;
            assert!((1..=8).contains(&parts.len()) && app.selected < parts.len());
            for p in parts {
                assert!(p.shape.half.iter().all(|h| (0.0..=REACH).contains(h)));
                assert!(p.shape.center.iter().all(|c| c.is_finite()));
            }
        }
        let after = &app.view;
        assert_ne!(after.parts, before.parts);
        assert_ne!(after.style, before.style);
        assert!(after.vectors != before.vectors && after.camera != before.camera);
    }

    /// Clicks into the field and types, as a person would.
    #[test]
    fn typing_in_the_field_changes_the_function() {
        let mut app = App::default();
        app.text.clear();
        let ctx = egui::Context::default();
        let size = egui::vec2(1100.0, 720.0);
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::Panel::top("controls").show(ui, |ui| app.controls(ui));
            });
            // Nothing draws this frame; egui insists on being told so.
            output.textures_delta.clear();
        };
        let pos = egui::pos2(400.0, 18.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        frame(vec![]);
        frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(vec![button(false)]);
        frame(vec![egui::Event::Text("x^2 + t".into())]);
        assert_eq!(app.text, "x^2 + t");
        assert_eq!(app.content.function.eval([3.0, 0.0, 0.0], 1.0), 10.0);
        assert!(app.error.is_none());
    }
}
