//! The panel on the right: the shapes, the vector field and the appearance. What
//! is needed less often is under "More" in each.

use eframe::egui::{self, DragValue, Mesh, Sense, Shape, Slider, Ui, vec2};

use crate::draw::solid;
use crate::field::Scale;
use crate::scene::{Op, Part};
use crate::slicebox::{MIN_RADIUS, MOVE_LIMIT, Preset, REACH, Solid};
use crate::style::{Ink, PALETTES, Style};
use crate::vectors::{Drawn, Shown, Source, Vectors};

/// Widths of sliders and menus.
const SLIDER: f32 = 110.0;
const FIELD: f32 = 150.0;

/// More would be slow to drag around.
const MOST: usize = 8;

pub fn shapes(ui: &mut Ui, parts: &mut Vec<Part>, selected: &mut usize) {
    for (i, part) in parts.iter().enumerate() {
        let kind = kind(part);
        let text = if i == 0 {
            format!("1  {kind}")
        } else {
            format!("{}  {} {}", i + 1, verb(part.op), kind.to_lowercase())
        };
        let row = egui::Button::selectable(*selected == i, text);
        if ui.add_sized([ui.available_width(), 22.0], row).clicked() {
            *selected = i;
        }
    }

    ui.add_space(4.0);
    let (i, count) = (*selected, parts.len());
    ui.horizontal(|ui| {
        ui.add_enabled_ui(count < MOST, |ui| {
            ui.menu_button("Add shape", |ui| {
                for preset in Preset::ALL {
                    if ui.button(preset.name()).clicked() {
                        parts.push(added(preset, count));
                        *selected = count;
                        ui.close();
                    }
                }
            });
            if ui.button("Copy").clicked() {
                let mut part = parts[i];
                part.shape.shift([1.5, -1.5, 0.0]);
                parts.insert(i + 1, part);
                *selected = i + 1;
            }
        });
        let remove = egui::Button::new("Remove");
        if ui.add_enabled(count > 1, remove).clicked() {
            parts.remove(i);
            *selected = i.min(count - 2);
        }
    });
    selected_shape(ui, parts, selected);
}

/// The part of a section that starts closed.
fn more(ui: &mut Ui, id: &str, contents: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new("More")
        .id_salt(id)
        .show_unindented(ui, contents);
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

/// A new shape, a bit smaller than the preset and moved to where it overlaps
/// the others without hiding them. Slices stay whole, through the origin.
fn added(preset: Preset, count: usize) -> Part {
    let mut shape = preset.slice_box();
    if !shape.is_sheet() {
        shape.half = shape.half.map(|h| 0.7 * h);
        // Toward the camera's starting point, then around.
        let (y, x) = (-0.6 + 1.9 * (count as f64 - 1.0)).sin_cos();
        shape.center = [4.5 * x, 4.5 * y, 2.0];
    }
    Part::new(shape)
}

fn selected_shape(ui: &mut Ui, parts: &mut [Part], selected: &mut usize) {
    let i = *selected;
    let count = parts.len();
    let part = &mut parts[i];
    if i > 0 {
        ui.horizontal(|ui| {
            for op in Op::ALL {
                ui.selectable_value(&mut part.op, op, format!("{op:?}"))
                    .on_hover_text(match op {
                        Op::Union => "Both this shape and the ones above it",
                        Op::Intersect => "Only where this shape and the ones above overlap",
                        Op::Subtract => "The ones above, with this shape cut out",
                    });
            }
        });
        // A flat slice has no inside to blend.
        if !part.shape.is_sheet() {
            ui.spacing_mut().slider_width = SLIDER;
            ui.add(Slider::new(&mut part.smooth, 0.0..=5.0).text("Smooth"))
                .on_hover_text("How wide the rounded join is. 0 is a sharp edge.");
        }
    }
    more(ui, "more shapes", |ui| {
        let part = &mut parts[i];
        ui.horizontal(|ui| {
            for (solid, name) in [
                (Solid::Box, "Block"),
                (Solid::Cylinder, "Cylinder"),
                (Solid::Sphere, "Sphere"),
            ] {
                let now = part.shape.solid == solid;
                if ui.selectable_label(now, name).clicked() && !now {
                    part.shape.change(solid);
                }
            }
        });
        numbers(ui, part);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(i > 0, egui::Button::new("Move up"))
                .clicked()
            {
                parts.swap(i, i - 1);
                *selected = i - 1;
            }
            let down = egui::Button::new("Move down");
            if ui.add_enabled(i + 1 < count, down).clicked() {
                parts.swap(i, i + 1);
                *selected = i + 1;
            }
        });
    });
}

fn numbers(ui: &mut Ui, part: &mut Part) {
    let b = &mut part.shape;
    let round = b.solid.round_axes();
    egui::Grid::new("numbers").num_columns(2).show(ui, |ui| {
        ui.label("Position");
        ui.horizontal(|ui| {
            for c in &mut b.center {
                let v = DragValue::new(c).speed(0.05).max_decimals(2);
                ui.add(v.range(-MOVE_LIMIT..=MOVE_LIMIT));
            }
        });
        ui.end_row();

        if round > 0 {
            ui.label("Radius");
            let mut r = b.half[0];
            let v = DragValue::new(&mut r).speed(0.03).max_decimals(2);
            if ui.add(v.range(MIN_RADIUS..=REACH)).changed() {
                b.half[..round].fill(r);
            }
            ui.end_row();
        }
        if round < 3 {
            ui.label(if round == 0 { "Size" } else { "Height" });
            ui.horizontal(|ui| {
                for h in &mut b.half[round..] {
                    let mut whole = 2.0 * *h;
                    let v = DragValue::new(&mut whole).speed(0.05).max_decimals(2);
                    if ui.add(v.range(0.0..=2.0 * REACH)).changed() {
                        *h = whole / 2.0;
                    }
                }
            });
            ui.end_row();

            ui.label("Turn, tilt");
            ui.horizontal(|ui| {
                for (angle, most) in [(&mut b.turn, 180.0), (&mut b.tilt, 90.0)] {
                    let mut degrees = angle.to_degrees();
                    let v = DragValue::new(&mut degrees).max_decimals(1).suffix("°");
                    if ui.add(v.range(-most..=most)).changed() {
                        *angle = degrees.to_radians();
                    }
                }
            });
            ui.end_row();
        }
    });
}

/// The colors, opacities and lines. `painted` is whether the surface shows
/// anything. Returns whether the range should be measured again.
pub fn appearance(
    ui: &mut Ui,
    style: &mut Style,
    scale: &mut Scale,
    auto: &mut bool,
    painted: bool,
) -> bool {
    ui.spacing_mut().slider_width = SLIDER;
    let mut measure = false;
    let now = Style::PRESETS.iter().find(|(_, s)| s == style);
    egui::ComboBox::from_label("Look")
        .width(FIELD)
        .selected_text(now.map_or("Custom", |(name, _)| name))
        .show_ui(ui, |ui| {
            for (name, preset) in Style::PRESETS {
                ui.selectable_value(style, preset, name);
            }
        });
    ui.add_enabled_ui(painted, |ui| {
        palette(ui, "Palette", style.reversed, &mut style.palette);
        legend(ui, &[short(-scale.max), "0".into(), short(scale.max)]);
        percent(ui, &mut style.surface, "Opacity").on_hover_text("0 is clear, 100% is solid");
    });
    more(ui, "more appearance", |ui| {
        ui.horizontal(|ui| {
            let speed = scale.max * 0.01;
            let range = DragValue::new(&mut scale.max)
                .speed(speed)
                .range(1e-9..=1e300)
                .prefix("±");
            if ui.add(range).changed() {
                *auto = false;
            }
            ui.label("Color range");
            measure = ui.checkbox(auto, "Auto").changed() && *auto;
        });
        ui.checkbox(&mut style.reversed, "Reverse colors");
        ui.horizontal(|ui| {
            ui.label("Lines");
            for ink in Ink::ALL {
                ui.selectable_value(&mut style.ink, ink, format!("{ink:?}"));
            }
        });
        ui.add(Slider::new(&mut style.count, 0..=12).text("Contours"))
            .on_hover_text("On each side of 0");
        let width = Slider::new(&mut style.width, 0.5..=5.0).max_decimals(1);
        ui.add(width.text("Line width"));
        let glow = Slider::new(&mut style.glow, 0.0..=3.0).max_decimals(2);
        ui.add(glow.text("Glow"));
        ui.add_space(4.0);
        ui.weak("Opacity");
        for (value, name, hint) in [
            (
                &mut style.fade,
                "Fade at 0",
                "Make the surface clearer where the function is near zero",
            ),
            (&mut style.contours, "Contours", "Contours in plain view"),
            (
                &mut style.hidden,
                "Hidden",
                "Contours behind a surface, as if seen through it",
            ),
            (
                &mut style.inner,
                "Inner planes",
                "Contours on the planes through the origin, inside the shapes",
            ),
            (
                &mut style.edges,
                "Edges",
                "Edges and outlines of the shapes",
            ),
        ] {
            percent(ui, value, name).on_hover_text(hint);
        }
    });
    measure
}

/// How the vector field is drawn. `max` is its full strength.
pub fn vectors(ui: &mut Ui, v: &mut Vectors, max: f64) {
    ui.spacing_mut().slider_width = SLIDER;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut v.source, Source::Typed, "Typed F");
        ui.selectable_value(&mut v.source, Source::Gradient, "Gradient of f");
    });
    for (value, name, hint) in [
        (&mut v.inside, "Inside", "Throughout the shapes"),
        (&mut v.surface, "On surface", "On the surface of the shapes"),
    ] {
        let text = |d: Option<Drawn>| d.map_or("Nothing".into(), |d| format!("{d:?}"));
        egui::ComboBox::from_label(name)
            .width(FIELD)
            .selected_text(text(*value))
            .show_ui(ui, |ui| {
                for d in [None, Some(Drawn::Arrows), Some(Drawn::Streamlines)] {
                    ui.selectable_value(value, d, text(d));
                }
            })
            .response
            .on_hover_text(hint);
    }
    let names = [
        (Shown::Nothing, "Nothing"),
        (Shown::Function, "f"),
        (Shown::Strength, "Strength of F"),
        (Shown::Divergence, "Divergence of F"),
        (Shown::Curl, "Curl of F (size)"),
    ];
    let now = names.iter().find(|(s, _)| *s == v.shown);
    egui::ComboBox::from_label("Surface color")
        .width(FIELD)
        .selected_text(now.map_or("", |(_, name)| name))
        .show_ui(ui, |ui| {
            for (shown, name) in names {
                ui.selectable_value(&mut v.shown, shown, name);
            }
        });
    if v.draws(Drawn::Streamlines) {
        ui.checkbox(&mut v.flow, "Animate flow")
            .on_hover_text("Pulses run along the lines, faster where the field is stronger.");
    }
    more(ui, "more vectors", |ui| {
        let slider = |ui: &mut Ui, value: &mut f64, range, name: &str, hint: &str| {
            ui.add(Slider::new(value, range).max_decimals(2).text(name))
                .on_hover_text(hint);
        };
        let hint = "Between arrows, or between the starts of streamlines";
        slider(ui, &mut v.spacing, 0.5..=4.0, "Spacing", hint);
        if v.draws(Drawn::Arrows) {
            let hint = "Length of the longest arrows";
            slider(ui, &mut v.size, 0.2..=3.0, "Arrow size", hint);
            let hint = "0: all equally long. 1: length is proportional to strength.";
            slider(ui, &mut v.by_strength, 0.0..=1.0, "By strength", hint);
        }
        if v.draws(Drawn::Streamlines) {
            let hint = "Of the longest streamlines";
            slider(ui, &mut v.length, 2.0..=80.0, "Line length", hint);
        }
        let width = Slider::new(&mut v.width, 0.5..=6.0).max_decimals(1);
        ui.add(width.text("Width"));
        percent(ui, &mut v.opacity, "Opacity")
            .on_hover_text("Inside a shape, the surface's own opacity dims them too.");
        palette(ui, "Strength", false, &mut v.palette);
        legend(ui, &["0".into(), String::new(), short(max)]);
    });
}

fn percent(ui: &mut Ui, value: &mut f32, name: &str) -> egui::Response {
    let slider = Slider::new(value, 0.0..=1.0)
        .custom_formatter(|v, _| format!("{:.0}%", 100.0 * v))
        .custom_parser(|s| Some(s.trim_end_matches('%').trim().parse::<f64>().ok()? / 100.0));
    ui.add(slider.text(name))
}

/// A menu of the palettes, and a bar with the one in use. `chosen` is its place
/// in the list.
fn palette(ui: &mut Ui, label: &str, reversed: bool, chosen: &mut usize) {
    let of = |i| Style {
        palette: i,
        reversed,
        ..Style::RIVER
    };
    egui::ComboBox::from_label(label)
        .width(FIELD)
        .selected_text(PALETTES[*chosen].name)
        .height(400.0)
        .show_ui(ui, |ui| {
            for (i, p) in PALETTES.iter().enumerate() {
                ui.horizontal(|ui| {
                    let bar = swatch(ui, &of(i), vec2(80.0, 14.0));
                    let name = ui.selectable_label(*chosen == i, p.name);
                    if bar.clicked() || name.clicked() {
                        *chosen = i;
                        ui.close();
                    }
                });
            }
        });
    swatch(ui, &of(*chosen), vec2(ui.available_width(), 12.0));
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
