//! Draws any function f(x, y, z, t) you type on a box, cylinder or sphere that
//! you can stretch, move and turn. Built on ferrodesic's slicing block.
//!
//! Drag: orbit. Right-drag or Shift-drag: pan. Scroll: zoom. Double-click:
//! reset the camera. Drag a handle to stretch, move or turn the box.

mod block;
mod camera;
mod contour;
mod draw;
mod expr;
mod field;
mod handles;
mod palette;
mod slicebox;
mod stage;
mod surface;

use std::sync::Arc;

use eframe::egui::{self, PointerButton, Rect, Sense};

use block::{Look, block_shapes};
use camera::Camera;
use expr::Expr;
use field::{EXAMPLES, Scale};
use slicebox::{Handle, Preset, REACH, SliceBox};
use stage::{StageCallback, StageMesh, StageRenderer};

fn main() -> eframe::Result {
    // `cargo run -- "sin(x*y)"` starts with that function.
    let typed = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("Function viewer")
            .with_inner_size([1100.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native(
        "function-viewer",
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

/// Everything the picture depends on. While it stays the same, last frame's
/// mesh is reused.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    camera: Camera,
    slice: SliceBox,
    look: Look,
    t: f64,
    scale: Scale,
    /// Goes up whenever `App::function` changes.
    edit: u64,
}

struct App {
    /// What is in the text field, which may not be a function (yet).
    text: String,
    /// What is wrong with `text`. The last function that worked stays drawn.
    error: Option<String>,
    function: Expr,
    view: View,
    /// Measure the colour range when the function changes, or leave it alone.
    auto_range: bool,
    playing: bool,
    bloom: bool,
    grab: Option<Handle>,
    cache: Option<(View, Rect, f32, Arc<StageMesh>)>,
}

impl Default for App {
    fn default() -> Self {
        let text = EXAMPLES[0].1;
        let function = Expr::parse(text).expect("the examples parse");
        App {
            text: text.into(),
            error: None,
            view: View {
                camera: Camera::default(),
                slice: SliceBox::default(),
                look: Look::River,
                t: 0.0,
                scale: measure(&function),
                edit: 0,
            },
            function,
            auto_range: true,
            playing: false,
            bloom: true,
            grab: None,
            cache: None,
        }
    }
}

/// The colour range of `f`. A function of time is sampled at a few uneven
/// moments, because at t = 0 alone something like x·sin(t) is zero everywhere.
fn measure(f: &Expr) -> Scale {
    let times: &[f64] = if f.uses_time() {
        &[0.0, 0.7, 1.6, 2.9, 4.4]
    } else {
        &[0.0]
    };
    Scale::measure(&|p, t| f.eval(p, t), REACH, times)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("controls").show(ui, |ui| self.controls(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
            .show(ui, |ui| self.stage(ui));
    }
}

impl App {
    /// Reads the text field again after an edit.
    fn text_changed(&mut self) {
        match Expr::parse(&self.text) {
            Ok(f) => {
                self.function = f;
                self.error = None;
                self.view.edit += 1;
                if self.auto_range {
                    self.view.scale = measure(&self.function);
                }
            }
            Err(e) => self.error = Some(e.0),
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("f(x, y, z, t) =");
            let field = egui::TextEdit::singleline(&mut self.text)
                .id_salt("function")
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY);
            if ui.add(field).changed() {
                self.text_changed();
            }
        });
        // Always one line, so the picture doesn't jump while you type.
        match &self.error {
            Some(e) => ui.colored_label(draw::solid(palette::VERMILLION), e),
            None => ui.weak(
                "r = distance from the origin, pi, e, ^, sin cos tan asin acos atan sinh cosh \
                 tanh exp ln log sqrt abs sign step gauss min(a, b) max mod atan2 …",
            ),
        };
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (name, text) in EXAMPLES {
                if ui.selectable_label(self.text == text, name).clicked() {
                    self.text = text.into();
                    self.auto_range = true;
                    self.text_changed();
                }
            }
            ui.separator();
            for look in [Look::River, Look::Curvature] {
                ui.selectable_value(&mut self.view.look, look, format!("{look:?} look"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for p in Preset::ALL {
                if ui.button(p.name()).clicked() {
                    self.view.slice = p.slice_box();
                }
            }
            ui.separator();
            let timed = self.function.uses_time();
            let play = egui::Checkbox::new(&mut self.playing, "Play");
            ui.add_enabled(timed, play);
            let t = egui::DragValue::new(&mut self.view.t)
                .speed(0.02)
                .max_decimals(2)
                .prefix("t = ");
            ui.add_enabled(timed, t);
            if ui.add_enabled(timed, egui::Button::new("t = 0")).clicked() {
                self.view.t = 0.0;
            }
            ui.separator();
            let max = &mut self.view.scale.max;
            let speed = *max * 0.01;
            let range = egui::DragValue::new(max)
                .speed(speed)
                .range(1e-9..=1e300)
                .prefix("Colours: ±");
            if ui.add(range).changed() {
                self.auto_range = false;
            }
            if ui.checkbox(&mut self.auto_range, "Auto").changed() && self.auto_range {
                self.view.scale = measure(&self.function);
            }
            ui.separator();
            ui.checkbox(&mut self.bloom, "Bloom");
        });
        ui.add_space(4.0);
    }

    fn interact(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
        let view = &mut self.view;
        if response.double_clicked() {
            view.camera = Camera::default();
            return;
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let d = response.drag_delta();
        if response.drag_started_by(PointerButton::Primary) && !shift {
            self.grab = ui
                .input(|i| i.pointer.press_origin())
                .and_then(|p| handles::at(&view.camera, &view.slice, p, rect));
        }
        if response.drag_stopped() {
            self.grab = None;
        }
        let primary = response.dragged_by(PointerButton::Primary);
        if let (Some(h), true) = (self.grab, primary) {
            handles::drag(&view.camera, &mut view.slice, h, d, rect);
        } else if response.dragged_by(PointerButton::Secondary) || (shift && primary) {
            view.camera
                .pan(d.x as f64, d.y as f64, rect.height() as f64);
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
        if self.playing && self.function.uses_time() {
            self.view.t += ui.input(|i| i.stable_dt).min(0.1) as f64;
            ui.ctx().request_repaint();
        }

        let ppp = ui.ctx().pixels_per_point();
        let mesh = match &self.cache {
            Some((v, r, s, mesh)) if (*v, *r, *s) == (self.view, rect, ppp) => Arc::clone(mesh),
            _ => {
                let View {
                    camera,
                    slice,
                    look,
                    t,
                    scale,
                    edit: _,
                } = self.view;
                let f = |p| self.function.eval(p, t);
                let shapes = block_shapes(&camera, rect, &slice, &f, scale, look);
                Arc::new(StageMesh::tessellate(shapes, rect, ppp))
            }
        };
        self.cache = Some((self.view, rect, ppp, Arc::clone(&mesh)));

        let painter = ui.painter().with_clip_rect(rect);
        painter.add(StageCallback::new(0, mesh, rect, ppp, self.bloom).shape(rect));
        // Handles and labels go on after the stage, so they stay crisp.
        handles::paint(
            &self.view.camera,
            &self.view.slice,
            self.grab,
            &painter,
            rect,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_is_a_function_with_a_range() {
        for (name, text) in EXAMPLES {
            let f = Expr::parse(text).expect(name);
            assert!(f.eval([1.0, 2.0, 3.0], 0.5).is_finite(), "{name}");
            assert!(measure(&f).max > 0.1, "{name}");
        }
    }

    #[test]
    fn a_mistake_keeps_the_last_picture() {
        let mut app = App::default();
        let before = app.view;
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
        assert_eq!(app.function.eval([3.0, 0.0, 0.0], 1.0), 10.0);
        assert!(app.error.is_none());
    }
}
