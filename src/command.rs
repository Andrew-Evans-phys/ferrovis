//! Every setting and every action, by name. The panel, saved scenes, the
//! terminal and scripts all go by these lists, so what is added here is
//! available everywhere.
//!
//! A new field of a scene needs a line here. If it is forgotten,
//! `everything_is_saved` in `files.rs` doesn't compile or fails.

use crate::camera::Camera;
use crate::document::Document;
use crate::expr::Expr;
use crate::scene::{Op, Part};
use crate::slicebox::{MIN_RADIUS, Preset, REACH, Solid};
use crate::style::{Density, Ink, Measure, PALETTES, Style};
use crate::vectors::{Drawn, Shown, Source};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl Value {
    /// A short number stays short: 0.1, not 0.10000000149.
    fn short(x: f32) -> Value {
        Value::Number(x.to_string().parse().unwrap_or(x as f64))
    }

    // `Setting::put` has checked the type before these are called.
    fn on(&self) -> bool {
        *self == Value::Bool(true)
    }

    fn number(&self) -> f64 {
        if let Value::Number(x) = self { *x } else { 0.0 }
    }

    fn text(&self) -> &str {
        if let Value::Text(s) = self { s } else { "" }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Bool,
    Number {
        min: f64,
        max: f64,
    },
    /// From 0 to 1, shown as a percentage.
    Share,
    Whole {
        min: u32,
        max: u32,
    },
    Choice(fn() -> Vec<&'static str>),
    /// A formula in x, y, z and t.
    Formula,
}

/// One thing that can be set, of a scene or of a shape.
pub struct Setting<T: 'static> {
    pub name: &'static str,
    /// In the panel.
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    pub get: fn(&T) -> Value,
    set: fn(&mut T, &Value) -> Result<(), String>,
}

impl<T> Setting<T> {
    /// Sets it, or says why not.
    pub fn put(&self, item: &mut T, value: &Value) -> Result<(), String> {
        let name = self.name;
        let within = |x: f64, min: f64, max: f64| {
            // Room for rounding, as in degrees to radians and back.
            let slack = 1e-9 * max.abs().max(1.0);
            if x >= min - slack && x <= max + slack {
                Ok(Value::Number(x.clamp(min, max)))
            } else {
                Err(format!("{name} goes from {min} to {max}, not {x}"))
            }
        };
        let value = match (self.kind, value) {
            (Kind::Bool, Value::Bool(_)) | (Kind::Formula, Value::Text(_)) => value.clone(),
            (Kind::Bool, _) => return Err(format!("{name} is true or false")),
            (Kind::Formula, _) => return Err(format!("{name} is a formula in quotes")),
            (Kind::Number { min, max }, Value::Number(x)) => within(*x, min, max)?,
            (Kind::Share, Value::Number(x)) => within(*x, 0.0, 1.0)?,
            (Kind::Whole { min, max }, Value::Number(x)) if x.fract() == 0.0 => {
                within(*x, min as f64, max as f64)?
            }
            (Kind::Whole { .. }, Value::Number(_)) => {
                return Err(format!("{name} is a whole number"));
            }
            (Kind::Number { .. } | Kind::Share | Kind::Whole { .. }, _) => {
                return Err(format!("{name} is a number"));
            }
            (Kind::Choice(options), given) => {
                let options = options();
                let found = (options.iter()).find(|o| o.eq_ignore_ascii_case(given.text()));
                match found {
                    Some(o) => Value::Text((*o).into()),
                    None => return Err(format!("{name} is one of: {}", options.join(", "))),
                }
            }
        };
        (self.set)(item, &value)
    }
}

pub fn find<T>(list: &'static [Setting<T>], name: &str) -> Option<&'static Setting<T>> {
    list.iter().find(|s| s.name == name)
}

/// A setting whose value can be read and written with two closures.
const fn setting<T>(
    name: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
    get: fn(&T) -> Value,
    set: fn(&mut T, &Value) -> Result<(), String>,
) -> Setting<T> {
    Setting {
        name,
        label,
        help,
        kind,
        get,
        set,
    }
}

const fn number(min: f64, max: f64) -> Kind {
    Kind::Number { min, max }
}

/// The entry of `list` with the name that `v` has, by `name`.
fn pick<A: Copy>(list: &[(&'static str, A)], v: &Value) -> A {
    let found = list.iter().find(|(name, _)| *name == v.text());
    found.unwrap_or(&list[0]).1
}

fn name_of<A: Copy + PartialEq>(list: &[(&'static str, A)], a: A) -> Value {
    let found = list.iter().find(|(_, b)| *b == a);
    Value::Text(found.map_or("Custom", |(name, _)| name).into())
}

fn names<A>(list: &[(&'static str, A)]) -> Vec<&'static str> {
    list.iter().map(|(name, _)| *name).collect()
}

const SOURCES: [(&str, Source); 3] = [
    ("Typed F", Source::Typed),
    ("Gradient of f", Source::Gradient),
    ("Curl of F", Source::Curl),
];
const DRAWN: [(&str, Option<Drawn>); 3] = [
    ("Nothing", None),
    ("Arrows", Some(Drawn::Arrows)),
    ("Streamlines", Some(Drawn::Streamlines)),
];
const SHOWN: [(&str, Shown); 5] = [
    ("Nothing", Shown::Nothing),
    ("f", Shown::Function),
    ("Strength", Shown::Strength),
    ("Divergence", Shown::Divergence),
    ("Curl", Shown::Curl),
];
const INKS: [(&str, Ink); 4] = [
    ("Palette", Ink::Palette),
    ("Pale", Ink::Pale),
    ("White", Ink::White),
    ("Black", Ink::Black),
];
const DENSITIES: [(&str, Density); 3] = [
    ("Off", Density::Off),
    ("Points", Density::Points),
    ("Fog", Density::Fog),
];
const MEASURES: [(&str, Measure); 2] = [
    ("Size of f", Measure::Size),
    ("Square of f", Measure::Square),
];
const OPS: [(&str, Op); 3] = [
    ("Union", Op::Union),
    ("Intersect", Op::Intersect),
    ("Subtract", Op::Subtract),
];
const SOLIDS: [(&str, Solid); 3] = [
    ("Block", Solid::Box),
    ("Cylinder", Solid::Cylinder),
    ("Sphere", Solid::Sphere),
];

fn palettes() -> Vec<&'static str> {
    PALETTES.iter().map(|p| p.name).collect()
}

fn palette(v: &Value) -> usize {
    let found = PALETTES.iter().position(|p| p.name == v.text());
    found.unwrap_or(0)
}

fn formula(v: &Value) -> Result<String, String> {
    Expr::parse(v.text()).map_err(|e| e.0)?;
    Ok(v.text().into())
}

/// A field that is stored as it is.
macro_rules! plain {
    (bool $($f:tt)+) => {
        (|d| Value::Bool(d.$($f)+), |d, v| { d.$($f)+ = v.on(); Ok(()) })
    };
    (f64 $($f:tt)+) => {
        (|d| Value::Number(d.$($f)+), |d, v| { d.$($f)+ = v.number(); Ok(()) })
    };
    (f32 $($f:tt)+) => {
        (|d| Value::short(d.$($f)+), |d, v| { d.$($f)+ = v.number() as f32; Ok(()) })
    };
    (degrees $($f:tt)+) => {
        (
            |d| Value::Number(d.$($f)+.to_degrees()),
            |d, v| { d.$($f)+ = v.number().to_radians(); Ok(()) },
        )
    };
    (palette $($f:tt)+) => {
        (
            |d| Value::Text(PALETTES[d.$($f)+].name.into()),
            |d, v| { d.$($f)+ = palette(v); Ok(()) },
        )
    };
    (with $get:expr, $set:expr) => {
        ($get, $set)
    };
    (text $($f:tt)+) => {
        (|d| Value::Text(d.$($f)+.clone()), |d, v| { d.$($f)+ = formula(v)?; Ok(()) })
    };
    ($list:ident $($f:tt)+) => {
        (|d| name_of(&$list, d.$($f)+), |d, v| { d.$($f)+ = pick(&$list, v); Ok(()) })
    };
}

macro_rules! list {
    ($item:ty; $($name:literal, $label:literal, $help:literal, $kind:expr, ($($how:tt)+);)+) => {
        &[$({
            let (get, set): (fn(&$item) -> Value, fn(&mut $item, &Value) -> Result<(), String>) =
                plain!($($how)+);
            setting($name, $label, $help, $kind, get, set)
        }),+]
    };
}

/// These repeat what others say, so they are not saved.
pub const REPEATED: [&str; 4] = ["look.preset", "scene.function", "radius", "height"];

const ANY: Kind = number(f64::NEG_INFINITY, f64::INFINITY);
/// Wide enough for everything that dragging a face can lead to.
const PLACE: Kind = number(-2.0 * REACH, 2.0 * REACH);
const SIZE: Kind = number(0.0, 4.0 * REACH);

/// What can be set of a scene. The names have two parts, for scripts to come:
/// `vectors.spacing = 2`. Saved scenes set them in this order.
#[rustfmt::skip]
pub const SETTINGS: &[Setting<Document>] = list![Document;
    "scene.f", "f", "The function f(x, y, z, t)", Kind::Formula, (text f);
    "vectors.x", "x", "The x component of F", Kind::Formula, (text field[0]);
    "vectors.y", "y", "The y component of F", Kind::Formula, (text field[1]);
    "vectors.z", "z", "The z component of F", Kind::Formula, (text field[2]);
    "vectors.on", "Vector field", "Draw a vector field", Kind::Bool, (bool vectors.on);
    "vectors.source", "Field", "Three typed components, their curl, or the gradient of f",
        Kind::Choice(|| names(&SOURCES)), (SOURCES vectors.source);
    "vectors.inside", "Inside", "What to draw throughout the shapes",
        Kind::Choice(|| names(&DRAWN)), (DRAWN vectors.inside);
    "vectors.surface", "On surface", "What to draw on the surface of the shapes",
        Kind::Choice(|| names(&DRAWN)), (DRAWN vectors.surface);
    "vectors.color", "Surface color",
        "What the surface shows: nothing, f, the strength of what is drawn, or the \
         divergence of F or the size of its curl. With the gradient, F is the gradient",
        Kind::Choice(|| names(&SHOWN)),
        (with |d| name_of(&SHOWN, d.vectors.shown), |d, v| {
            d.vectors.shown = pick(&SHOWN, v);
            // Another quantity has another range.
            d.auto_range = true;
            Ok(())
        });
    "vectors.flow", "Animate flow",
        "Pulses run along the lines, faster where the field is stronger",
        Kind::Bool, (bool vectors.flow);
    "vectors.spacing", "Spacing", "Between arrows, or between the starts of streamlines",
        number(0.5, 4.0), (f64 vectors.spacing);
    "vectors.arrow_size", "Arrow size", "Length of the longest arrows",
        number(0.2, 3.0), (f64 vectors.size);
    "vectors.by_strength", "By strength",
        "0: all arrows equally long. 1: length is proportional to strength",
        number(0.0, 1.0), (f64 vectors.by_strength);
    "vectors.line_length", "Line length", "Of the longest streamlines",
        number(2.0, 80.0), (f64 vectors.length);
    "vectors.width", "Width", "Of arrows and streamlines",
        number(0.5, 6.0), (f32 vectors.width);
    "vectors.opacity", "Opacity", "Inside a shape, the surface's own opacity dims them too",
        Kind::Share, (f32 vectors.opacity);
    "vectors.palette", "Strength", "Colors from weak to strong",
        Kind::Choice(palettes), (palette vectors.palette);
    "look.preset", "Look", "Sets everything else about the look",
        Kind::Choice(|| names(&Style::PRESETS)),
        (with |d| name_of(&Style::PRESETS, d.style), |d, v| {
            d.style = pick(&Style::PRESETS, v);
            Ok(())
        });
    "look.palette", "Palette", "Colors from low to high",
        Kind::Choice(palettes), (palette style.palette);
    "look.reversed", "Reverse colors", "Swap the ends of the palette",
        Kind::Bool, (bool style.reversed);
    "look.opacity", "Opacity", "0 is clear, 100% is solid", Kind::Share, (f32 style.surface);
    "look.fade", "Fade at 0", "Make the surface clearer where the function is near zero",
        Kind::Share, (f32 style.fade);
    "look.contours", "Contours", "Opacity of contours in plain view",
        Kind::Share, (f32 style.contours);
    "look.hidden", "Hidden", "Opacity of contours behind a surface",
        Kind::Share, (f32 style.hidden);
    "look.inner", "Inner planes",
        "Opacity of contours on the planes through the origin, inside the shapes",
        Kind::Share, (f32 style.inner);
    "look.edges", "Edges", "Opacity of the edges and outlines of the shapes",
        Kind::Share, (f32 style.edges);
    "look.ink", "Lines", "Color of the contours", Kind::Choice(|| names(&INKS)), (INKS style.ink);
    "look.contour_count", "Contours", "Contours on each side of 0",
        Kind::Whole { min: 0, max: 12 },
        (with |d| Value::Number(d.style.count as f64), |d, v| {
            d.style.count = v.number() as u32;
            Ok(())
        });
    "look.line_width", "Line width", "Width of the contours",
        number(0.5, 5.0), (f32 style.width);
    "look.glow", "Glow", "Strength of the glow around bright lines",
        number(0.0, 3.0), (f32 style.glow);
    "look.density", "Density",
        "Fill the shapes with f: points, more where f is stronger, or fog, thicker there",
        Kind::Choice(|| names(&DENSITIES)), (DENSITIES style.density);
    "look.density_of", "By",
        "How f counts: its size, or its square, which for a wave function is the probability",
        Kind::Choice(|| names(&MEASURES)), (MEASURES style.measure);
    "look.density_power", "Power",
        "The strength is raised to this: more than 1 draws the density together where f \
         is strongest, less than 1 spreads it",
        number(0.2, 8.0), (f32 style.power);
    "look.points", "Points", "How many points; fog has none", Kind::Whole { min: 1000, max: 200_000 },
        (with |d| Value::Number(d.style.points as f64), |d, v| {
            d.style.points = v.number() as u32;
            Ok(())
        });
    "look.point_size", "Point size", "Of the points",
        number(0.3, 5.0), (f32 style.point_size);
    "look.point_opacity", "Density opacity", "Opacity of the points or the fog",
        Kind::Share, (f32 style.point_opacity);
    "scene.range", "Color range", "The value at the ends of the palette",
        number(1e-9, 1e300),
        (with |d| Value::Number(d.range), |d, v| {
            (d.range, d.auto_range) = (v.number(), false);
            Ok(())
        });
    "scene.auto_range", "Auto", "Measure the color range",
        Kind::Bool, (bool auto_range);
    "scene.time", "t", "The time t", ANY, (f64 t);
    "scene.playing", "Play", "Let time pass", Kind::Bool, (bool playing);
    "scene.function", "Function",
        "Color the surface by f. Turned off without a vector field, the field comes on",
        Kind::Bool,
        (with |d| Value::Bool(d.shows_function()), |d, v| {
            d.show_only(v.on(), d.vectors.on);
            Ok(())
        });
    "scene.handles", "Handles",
        "Draw the points for dragging the selected shape, and its guide lines",
        Kind::Bool, (bool handles);
    "scene.selected", "Selected", "The shape that has the handles, counted from 1",
        Kind::Whole { min: 1, max: MOST as u32 },
        (with |d| Value::Number(d.selected as f64 + 1.0), |d, v| {
            let i = v.number() as usize - 1;
            if i >= d.parts.len() {
                return Err(format!("There is no shape {}", i + 1));
            }
            d.selected = i;
            Ok(())
        });
    "camera.yaw", "Yaw", "Degrees around the vertical", ANY, (degrees camera.yaw);
    "camera.pitch", "Pitch", "Degrees above the horizon",
        number(-89.0, 89.0), (degrees camera.pitch);
    "camera.distance", "Distance", "From the point it looks at",
        number(0.5, 500.0), (f64 camera.distance);
    "camera.x", "x", "Where it looks", ANY, (f64 camera.target[0]);
    "camera.y", "y", "Where it looks", ANY, (f64 camera.target[1]);
    "camera.z", "z", "Where it looks", ANY, (f64 camera.target[2]);
    "camera.view_angle", "View angle", "Degrees from the bottom to the top of the picture",
        number(1.0, 150.0), (degrees camera.fov_y);
];

/// What can be set of a shape: `s1.smooth = 1`.
#[rustfmt::skip]
pub const SHAPE: &[Setting<Part>] = list![Part;
    "kind", "Kind", "What it is shaped like", Kind::Choice(|| names(&SOLIDS)),
        (with |p| name_of(&SOLIDS, p.shape.solid), |p, v| {
            let solid = pick(&SOLIDS, v);
            if solid != p.shape.solid {
                p.shape.change(solid);
            }
            Ok(())
        });
    "op", "Join", "Union: both this shape and the ones above it. Intersect: only where they \
        overlap. Subtract: the ones above, with this shape cut out",
        Kind::Choice(|| names(&OPS)), (OPS op);
    "smooth", "Smooth", "How wide the rounded join is. 0 is a sharp edge",
        number(0.0, 5.0), (f64 smooth);
    "x", "x", "Position", PLACE, (f64 shape.center[0]);
    "y", "y", "Position", PLACE, (f64 shape.center[1]);
    "z", "z", "Position", PLACE, (f64 shape.center[2]);
    "size_x", "Width", "The whole width. Thinner than 1.5 is a flat slice", SIZE,
        (with |p| size(p, 0), |p, v| set_size(p, 0, v));
    "size_y", "Depth", "The whole depth. Thinner than 1.5 is a flat slice", SIZE,
        (with |p| size(p, 1), |p, v| set_size(p, 1, v));
    "size_z", "Height", "The whole height. Thinner than 1.5 is a flat slice", SIZE,
        (with |p| size(p, 2), |p, v| set_size(p, 2, v));
    "radius", "Radius", "Of a cylinder or sphere", number(MIN_RADIUS, 2.0 * REACH),
        (with |p| Value::Number(p.shape.half[0]), |p, v| {
            let round = p.shape.solid.round_axes();
            if round == 0 {
                return Err("A block has no radius, but size_x, size_y and size_z".into());
            }
            p.shape.half[..round].fill(v.number());
            Ok(())
        });
    "height", "Height", "Of a block or cylinder", SIZE,
        (with |p| size(p, 2), |p, v| {
            if p.shape.solid == Solid::Sphere {
                return Err("A sphere has a radius, not a height".into());
            }
            set_size(p, 2, v)
        });
    "turn", "Turn", "Degrees about the vertical", number(-180.0, 180.0), (degrees shape.turn);
    "tilt", "Tilt", "Degrees about its first axis", number(-90.0, 90.0), (degrees shape.tilt);
];

fn size(p: &Part, axis: usize) -> Value {
    Value::Number(2.0 * p.shape.half[axis])
}

/// What is round stays round.
fn set_size(p: &mut Part, axis: usize, v: &Value) -> Result<(), String> {
    let half = v.number() / 2.0;
    let round = p.shape.solid.round_axes();
    if axis >= round {
        p.shape.half[axis] = half;
    } else if half < MIN_RADIUS {
        return Err(format!("The radius is at least {MIN_RADIUS}"));
    } else {
        p.shape.half[..round].fill(half);
    }
    Ok(())
}

/// More shapes would be slow to drag around.
pub const MOST: usize = 8;

/// What can be done to a scene. Shapes are given by their place in the list,
/// from 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// Adds a shape and selects it.
    Add(Preset),
    Copy(usize),
    Remove(usize),
    /// Moves a shape one place up in the list, or down.
    Raise(usize),
    Lower(usize),
    ResetCamera,
}

impl Action {
    /// Does it, or says why not.
    pub fn apply(self, d: &mut Document) -> Result<(), String> {
        let count = d.parts.len();
        if let Action::Copy(i) | Action::Remove(i) | Action::Raise(i) | Action::Lower(i) = self
            && i >= count
        {
            return Err(format!("There is no shape {}", i + 1));
        }
        if let Action::Add(_) | Action::Copy(_) = self
            && count >= MOST
        {
            return Err(format!("There can be {MOST} shapes at most"));
        }
        match self {
            Action::Add(preset) => {
                d.parts.push(added(preset, count));
                d.selected = count;
            }
            Action::Copy(i) => {
                let mut part = d.parts[i];
                part.id = Part::new_id();
                part.shape.shift([1.5, -1.5, 0.0]);
                d.parts.insert(i + 1, part);
                d.selected = i + 1;
            }
            Action::Remove(_) if count == 1 => return Err("The last shape has to stay".into()),
            Action::Remove(i) => {
                d.parts.remove(i);
                d.selected = i.min(count - 2);
            }
            Action::Raise(0) => return Err("It is the first already".into()),
            Action::Raise(i) => {
                d.parts.swap(i, i - 1);
                d.selected = i - 1;
            }
            Action::Lower(i) if i + 1 == count => return Err("It is the last already".into()),
            Action::Lower(i) => {
                d.parts.swap(i, i + 1);
                d.selected = i + 1;
            }
            Action::ResetCamera => d.camera = Camera::default(),
        }
        Ok(())
    }
}

/// A new shape. After the first it is a bit smaller than the preset and moved
/// to where it overlaps the others without hiding them. Slices stay whole,
/// through the origin.
fn added(preset: Preset, count: usize) -> Part {
    let mut shape = preset.slice_box();
    if count > 0 && !shape.is_sheet() {
        shape.half = shape.half.map(|h| 0.7 * h);
        // Toward the camera's starting point, then around.
        let (y, x) = (-0.6 + 1.9 * (count as f64 - 1.0)).sin_cos();
        shape.center = [4.5 * x, 4.5 * y, 2.0];
    }
    Part::new(shape)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(d: &mut Document, name: &str, v: Value) -> Result<(), String> {
        find(SETTINGS, name).expect(name).put(d, &v)
    }

    fn text(s: &str) -> Value {
        Value::Text(s.into())
    }

    #[test]
    fn names_are_unique_and_explained() {
        let all: Vec<_> = (SETTINGS.iter().map(|s| (s.name, s.help)))
            .chain(SHAPE.iter().map(|s| (s.name, s.help)))
            .collect();
        for (i, (name, help)) in all.iter().enumerate() {
            assert!(!help.is_empty() && !help.contains("  "), "{name}: {help}");
            assert!(all[..i].iter().all(|(other, _)| other != name), "{name}");
        }
        assert!(SETTINGS.iter().all(|s| s.name.split('.').count() == 2));
        assert!(SHAPE.iter().all(|s| !s.name.contains('.')));
    }

    #[test]
    fn values_are_checked() {
        let mut d = Document::default();
        let before = d.clone();
        for (name, v, why) in [
            (
                "vectors.spacing",
                Value::Number(9.0),
                "goes from 0.5 to 4, not 9",
            ),
            ("vectors.spacing", Value::Number(f64::NAN), "goes from"),
            ("vectors.spacing", text("2"), "is a number"),
            ("vectors.on", Value::Number(1.0), "is true or false"),
            (
                "vectors.inside",
                text("dots"),
                "one of: Nothing, Arrows, Streamlines",
            ),
            ("look.contour_count", Value::Number(1.5), "whole number"),
            ("scene.selected", Value::Number(2.0), "no shape 2"),
            ("scene.f", text("sin("), ""),
        ] {
            let e = put(&mut d, name, v).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
        assert_eq!(d, before);
        put(&mut d, "vectors.inside", text("streamlines")).unwrap();
        assert_eq!(d.vectors.inside, Some(Drawn::Streamlines));
        put(&mut d, "look.preset", text("Solid")).unwrap();
        assert_eq!(d.style, Style::SOLID);
        put(&mut d, "look.glow", Value::Number(0.3)).unwrap();
        let look = find(SETTINGS, "look.preset").unwrap();
        assert_eq!((look.get)(&d), text("Custom"));
    }

    #[test]
    fn shapes_stay_possible() {
        let mut p = Part::new(Preset::Cylinder.slice_box());
        let mut put = |name: &str, x: f64| {
            let s = find(SHAPE, name).unwrap();
            s.put(&mut p, &Value::Number(x)).map(|()| p.shape.half)
        };
        assert_eq!(put("size_x", 6.0), Ok([3.0, 3.0, 4.0]));
        assert_eq!(put("radius", 2.0), Ok([2.0, 2.0, 4.0]));
        assert_eq!(put("height", 1.0), Ok([2.0, 2.0, 0.5]));
        assert!(put("size_y", 0.1).is_err());
    }

    #[test]
    fn actions_keep_a_shape_selected() {
        let mut d = Document::default();
        assert!(Action::Remove(0).apply(&mut d).is_err());
        assert!(Action::Copy(1).apply(&mut d).is_err());
        for n in 1..MOST {
            Action::Add(Preset::Sphere).apply(&mut d).unwrap();
            assert_eq!((d.parts.len(), d.selected), (n + 1, n));
        }
        assert!(Action::Add(Preset::Flat).apply(&mut d).is_err());
        assert!(Action::Lower(MOST - 1).apply(&mut d).is_err());
        Action::Raise(MOST - 1).apply(&mut d).unwrap();
        assert_eq!(d.selected, MOST - 2);
        Action::Remove(MOST - 1).apply(&mut d).unwrap();
        assert_eq!((d.parts.len(), d.selected), (MOST - 1, MOST - 2));
    }
}
