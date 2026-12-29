//! The panel on the right: the shapes, the vector field and the appearance. What
//! is needed less often is under "More" in each.
//!
//! Labels, limits and help come from the settings in `command.rs`.

use eframe::egui::{self, DragValue, Mesh, Sense, Shape, Slider, Ui, vec2};

use crate::command::{Action, Kind, MOST, SETTINGS, SHAPE, Setting, Value, find};
use crate::document::Document;
use crate::draw::solid;
use crate::scene::{Op, Part};
use crate::slicebox::{Preset, Solid};
use crate::style::{Density, PALETTES, Style};
use crate::vectors::{Drawn, Shown};

/// Widths of sliders and menus.
const SLIDER: f32 = 110.0;
const FIELD: f32 = 150.0;

/// The control for a setting: a checkbox, slider or menu.
fn control<T>(ui: &mut Ui, list: &'static [Setting<T>], name: &str, item: &mut T) {
    let s = find(list, name).expect("the panel only has settings from the list");
    ui.spacing_mut().slider_width = SLIDER;
    let (response, new) = match (s.kind, (s.get)(item)) {
        (Kind::Bool, Value::Bool(mut on)) => (ui.checkbox(&mut on, s.label), Value::Bool(on)),
        (Kind::Number { min, max }, Value::Number(mut x)) => {
            let slider = Slider::new(&mut x, min..=max).max_decimals(2);
            (ui.add(slider.text(s.label)), Value::Number(x))
        }
        (Kind::Whole { min, max }, Value::Number(mut x)) => {
            let slider = Slider::new(&mut x, min as f64..=max as f64).integer();
            (ui.add(slider.text(s.label)), Value::Number(x))
        }
        (Kind::Share, Value::Number(mut x)) => {
            let slider = Slider::new(&mut x, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", 100.0 * v))
                .custom_parser(|s| {
                    Some(s.trim_end_matches('%').trim().parse::<f64>().ok()? / 100.0)
                });
            (ui.add(slider.text(s.label)), Value::Number(x))
        }
        (Kind::Choice(options), Value::Text(mut now)) => {
            let menu = egui::ComboBox::from_label(s.label)
                .width(FIELD)
                .selected_text(now.clone());
            let shown = menu.show_ui(ui, |ui| {
                for o in options() {
                    ui.selectable_value(&mut now, o.into(), o);
                }
            });
            (shown.response, Value::Text(now))
        }
        _ => return,
    };
    response.on_hover_text(s.help);
    put(s, item, &new);
}

/// Sets what a control shows, if it was changed. Controls only offer what can
/// be set.
fn put<T>(s: &Setting<T>, item: &mut T, new: &Value) {
    if *new != (s.get)(item) {
        let _ = s.put(item, new);
    }
}

/// The options of a choice side by side.
fn buttons<T>(ui: &mut Ui, list: &'static [Setting<T>], name: &str, item: &mut T) {
    let s = find(list, name).expect("the panel only has settings from the list");
    let (Kind::Choice(options), Value::Text(mut now)) = (s.kind, (s.get)(item)) else {
        return;
    };
    ui.horizontal(|ui| {
        for o in options() {
            ui.selectable_value(&mut now, o.into(), o)
                .on_hover_text(s.help);
        }
    });
    put(s, item, &Value::Text(now));
}

/// A number to drag or type, without a label.
fn drag<T>(ui: &mut Ui, list: &'static [Setting<T>], name: &str, item: &mut T, speed: f64) {
    let s = find(list, name).expect("the panel only has settings from the list");
    if let (Kind::Number { min, max }, Value::Number(mut x)) = (s.kind, (s.get)(item)) {
        let number = DragValue::new(&mut x)
            .speed(speed)
            .max_decimals(2)
            .range(min..=max);
        let changed = ui.add(number).on_hover_text(s.help).changed();
        if changed {
            put(s, item, &Value::Number(x));
        }
    }
}

/// The part of a section that starts closed.
fn more(ui: &mut Ui, id: &str, contents: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new("More")
        .id_salt(id)
        .show_unindented(ui, contents);
}

/// A button for an action, gray where it is not possible.
fn button(ui: &mut Ui, text: &str, possible: bool, action: Action, d: &mut Document) {
    if ui.add_enabled(possible, egui::Button::new(text)).clicked() {
        let _ = action.apply(d);
    }
}

pub fn shapes(ui: &mut Ui, d: &mut Document) {
    ui.heading("Shapes");
    for (i, part) in d.parts.iter().enumerate() {
        let kind = kind(part);
        let text = if i == 0 {
            format!("1  {kind}")
        } else {
            format!("{}  {} {}", i + 1, verb(part.op), kind.to_lowercase())
        };
        let row = egui::Button::selectable(d.selected == i, text);
        if ui.add_sized([ui.available_width(), 22.0], row).clicked() {
            d.selected = i;
        }
    }
    ui.add_space(4.0);
    let room = d.parts.len() < MOST;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(room, |ui| {
            ui.menu_button("Add shape", |ui| {
                for preset in Preset::ALL {
                    if ui.button(preset.name()).clicked() {
                        let _ = Action::Add(preset).apply(d);
                        ui.close();
                    }
                }
            });
        });
        let action = Action::Copy(d.selected);
        button(ui, "Copy", room, action, d);
        let (many, action) = (d.parts.len() > 1, Action::Remove(d.selected));
        button(ui, "Remove", many, action, d);
    });
    let i = d.selected;
    let part = &mut d.parts[i];
    if i > 0 {
        buttons(ui, SHAPE, "op", part);
        // A flat slice has no inside to blend.
        if !part.shape.is_sheet() {
            control(ui, SHAPE, "smooth", part);
        }
    }
    more(ui, "more shapes", |ui| {
        buttons(ui, SHAPE, "kind", &mut d.parts[i]);
        numbers(ui, &mut d.parts[i]);
        ui.horizontal(|ui| {
            button(ui, "Move up", i > 0, Action::Raise(i), d);
            let last = i + 1 >= d.parts.len();
            button(ui, "Move down", !last, Action::Lower(i), d);
        });
    });
}

fn verb(op: Op) -> &'static str {
    match op {
        Op::Union => "Add",
        Op::Intersect => "Overlap with",
        Op::Subtract => "Cut out",
    }
}

fn kind(part: &Part) -> &'static str {
    match part.shape.solid {
        _ if part.shape.is_sheet() => "Slice",
        Solid::Box => "Block",
        Solid::Cylinder => "Cylinder",
        Solid::Sphere => "Sphere",
    }
}

fn numbers(ui: &mut Ui, part: &mut Part) {
    let rows: &[(&str, &[&str])] = match part.shape.solid {
        Solid::Box => &[
            ("Position", &["x", "y", "z"]),
            ("Size", &["size_x", "size_y", "size_z"]),
            ("Turn, tilt", &["turn", "tilt"]),
        ],
        Solid::Cylinder => &[
            ("Position", &["x", "y", "z"]),
            ("Radius, height", &["radius", "height"]),
            ("Turn, tilt", &["turn", "tilt"]),
        ],
        Solid::Sphere => &[("Position", &["x", "y", "z"]), ("Radius", &["radius"])],
    };
    egui::Grid::new("numbers").num_columns(2).show(ui, |ui| {
        for (label, names) in rows {
            ui.label(*label);
            ui.horizontal(|ui| {
                for name in *names {
                    let speed = if name.starts_with('t') { 1.0 } else { 0.05 };
                    drag(ui, SHAPE, name, part, speed);
                }
            });
            ui.end_row();
        }
    });
}

/// Switches for the function and the vector field, one of them or both, and for
/// the handles.
pub fn shown(ui: &mut Ui, d: &mut Document) {
    let (mut function, mut field) = (d.shows_function(), d.vectors.on);
    ui.horizontal(|ui| {
        let a = ui.checkbox(&mut function, "Function");
        let b = ui.checkbox(&mut field, "Vector field");
        let a = a.on_hover_text("Color the surface by f");
        let b = b.on_hover_text("Draw arrows or streamlines, also together with the function");
        if a.changed() || b.changed() {
            d.show_only(function, field);
        }
        control(ui, SETTINGS, "scene.handles", d);
    });
}

/// How the vector field is drawn. `max` is its full strength.
pub fn vectors(ui: &mut Ui, d: &mut Document, max: f64) {
    ui.heading("Vector field");
    buttons(ui, SETTINGS, "vectors.source", d);
    for name in ["vectors.inside", "vectors.surface", "vectors.color"] {
        control(ui, SETTINGS, name, d);
    }
    let [arrows, lines] = [Drawn::Arrows, Drawn::Streamlines].map(|w| d.vectors.draws(w));
    if lines {
        control(ui, SETTINGS, "vectors.flow", d);
    }
    more(ui, "more vectors", |ui| {
        control(ui, SETTINGS, "vectors.spacing", d);
        if arrows {
            control(ui, SETTINGS, "vectors.arrow_size", d);
            control(ui, SETTINGS, "vectors.by_strength", d);
        }
        if lines {
            control(ui, SETTINGS, "vectors.line_length", d);
        }
        control(ui, SETTINGS, "vectors.width", d);
        control(ui, SETTINGS, "vectors.opacity", d);
        palette(ui, "vectors.palette", false, d);
        legend(ui, &["0".into(), String::new(), short(max)]);
    });
}

/// The colors, opacities and lines.
pub fn appearance(ui: &mut Ui, d: &mut Document) {
    ui.heading("Appearance");
    control(ui, SETTINGS, "look.preset", d);
    // Without colors on the surface these do nothing.
    let painted = !d.vectors.on || d.vectors.shown != Shown::Nothing;
    ui.add_enabled_ui(painted, |ui| {
        palette(ui, "look.palette", d.style.reversed, d);
        legend(ui, &[short(-d.range), "0".into(), short(d.range)]);
        control(ui, SETTINGS, "look.opacity", d);
    });
    // The density is of f.
    ui.add_enabled_ui(d.shows_function(), |ui| {
        control(ui, SETTINGS, "look.density", d);
    });
    more(ui, "more appearance", |ui| {
        ui.horizontal(|ui| {
            ui.label("Color range ±");
            let speed = d.range * 0.01;
            drag(ui, SETTINGS, "scene.range", d, speed);
            control(ui, SETTINGS, "scene.auto_range", d);
        });
        control(ui, SETTINGS, "look.reversed", d);
        for name in ["ink", "contour_count", "line_width", "glow"] {
            control(ui, SETTINGS, &format!("look.{name}"), d);
        }
        ui.add_space(4.0);
        if d.style.density != Density::Off {
            ui.weak("Density");
            let points = d.style.density == Density::Points;
            for name in [
                "density_of",
                "density_power",
                "points",
                "point_size",
                "point_opacity",
            ] {
                // Fog has only an opacity.
                if !points && ["points", "point_size"].contains(&name) {
                    continue;
                }
                control(ui, SETTINGS, &format!("look.{name}"), d);
            }
            ui.add_space(4.0);
        }
        ui.weak("Opacity");
        for name in ["fade", "contours", "hidden", "inner", "edges"] {
            control(ui, SETTINGS, &format!("look.{name}"), d);
        }
    });
}

/// A menu of the palettes for the setting `name`, and a bar with the one in use.
fn palette(ui: &mut Ui, name: &str, reversed: bool, d: &mut Document) {
    let s = find(SETTINGS, name).expect("the panel only has settings from the list");
    let Value::Text(mut now) = (s.get)(d) else {
        return;
    };
    let of = |i| Style {
        palette: i,
        reversed,
        ..Style::RIVER
    };
    egui::ComboBox::from_label(s.label)
        .width(FIELD)
        .selected_text(now.clone())
        .height(400.0)
        .show_ui(ui, |ui| {
            for (i, p) in PALETTES.iter().enumerate() {
                ui.horizontal(|ui| {
                    let bar = swatch(ui, &of(i), vec2(80.0, 14.0));
                    let label = ui.selectable_label(now == p.name, p.name);
                    if bar.clicked() || label.clicked() {
                        now = p.name.into();
                        ui.close();
                    }
                });
            }
        })
        .response
        .on_hover_text(s.help);
    let i = PALETTES.iter().position(|p| p.name == now).unwrap_or(0);
    swatch(ui, &of(i), vec2(ui.available_width(), 12.0));
    put(s, d, &Value::Text(now));
}

/// What the ends and the middle of the bar above stand for.
fn legend(ui: &mut Ui, [low, middle, high]: &[String; 3]) {
    ui.horizontal(|ui| {
        ui.weak(low);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(high);
            ui.vertical_centered(|ui| ui.weak(middle));
        });
    });
}

/// A bar with the palette's colors, low to high.
fn swatch(ui: &mut Ui, style: &Style, size: egui::Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    const N: u32 = 32;
    let mut mesh = Mesh::default();
    for i in 0..=N {
        let s = i as f32 / N as f32;
        let x = rect.left() + s * rect.width();
        let c = solid(style.color(2.0 * s as f64 - 1.0));
        mesh.colored_vertex(egui::pos2(x, rect.top()), c);
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), c);
        if i > 0 {
            let k = 2 * i;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    response
}

/// A number in few characters.
fn short(v: f64) -> String {
    if v != 0.0 && !(0.001..1e5).contains(&v.abs()) {
        format!("{v:.1e}")
    } else {
        format!("{}", (v * 1000.0).round() / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::Source;
    use eframe::egui::{Event, Modifiers, PointerButton, RawInput, Rect, pos2};

    /// Clicks all over a section, once and then again farther down, where a menu
    /// would be open. Gives the scenes that come of it.
    fn click_everywhere(start: &Document, show: impl Fn(&mut Ui, &mut Document)) -> Vec<Document> {
        let spots = (4..440)
            .step_by(8)
            .flat_map(|y| [12, 60, 100, 150, 200].map(|x| (x, y)));
        let mut out = Vec::new();
        for (x, y) in spots {
            for below in [30, 55, 80] {
                let ctx = egui::Context::default();
                let mut d = start.clone();
                let mut frame = |event| {
                    let input = RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(276.0, 900.0))),
                        events: vec![event],
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| show(ui, &mut d));
                    output.textures_delta.clear();
                    out.push(d.clone());
                };
                for pos in [pos2(x as f32, y as f32), pos2(60.0, (y + below) as f32)] {
                    let button = |pressed| Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::default(),
                    };
                    frame(Event::PointerMoved(pos));
                    frame(button(true));
                    frame(button(false));
                    frame(Event::PointerMoved(pos));
                }
            }
        }
        out
    }

    #[test]
    fn every_section_has_an_effect() {
        let start = Document::default();
        let looks = click_everywhere(&start, appearance);
        let any = |found: &[Document], what: fn(&Document) -> bool| found.iter().any(what);
        assert!(any(&looks, |d| d.style.surface == 0.55));
        assert!(
            any(&looks, |d| d.style.palette > 0 && d.style.surface == 0.1),
            "the palette menu"
        );
        assert!(any(&looks, |d| d.style == Style::SOLID), "the look menu");

        let mut on = start.clone();
        on.vectors.on = true;
        let fields = click_everywhere(&on, |ui, d| vectors(ui, d, 1.0));
        let switched = click_everywhere(&on, shown);
        assert!(any(&switched, |d| !d.vectors.on));
        assert!(any(&switched, |d| !d.handles));
        assert!(any(&switched, |d| d.vectors.on && !d.shows_function()));
        assert!(any(&fields, |d| d.vectors.source == Source::Gradient));
        assert!(any(&fields, |d| d.vectors.surface.is_some()));
        assert!(any(&fields, |d| d.vectors.shown == Shown::Strength));

        let parts = click_everywhere(&start, shapes);
        assert!(any(&parts, |d| d.parts.len() == 2));
        // These are under "More", which takes a while to open.
        let kinds = click_everywhere(&start, |ui, d| buttons(ui, SHAPE, "kind", &mut d.parts[0]));
        assert!(any(&kinds, |d| d.parts[0].shape.solid == Solid::Cylinder));
    }
}
