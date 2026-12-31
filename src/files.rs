//! Saved scenes and scripts. A scene is a script too: the shapes, then every
//! setting in `command.rs`, one per line.

use std::io;
use std::path::{Path, PathBuf};

use crate::command::{REPEATED, SETTINGS, SHAPE, Setting, Value};
use crate::document::Document;
use crate::script;
use crate::slicebox::Solid;

const ENDING: &str = "rhai";

/// Where scenes are kept: `Ferrovis` in the home folder. Made at the first
/// save.
pub fn folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(Path::new(&home).join("Ferrovis"))
}

/// The scenes in a folder, by name.
pub fn list(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let ours = path.extension()? == ENDING && path.is_file();
            ours.then(|| path.file_stem()?.to_str().map(String::from))?
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// The file of a scene, if its name can be one.
fn file(folder: &Path, name: &str) -> Result<PathBuf, String> {
    named(folder, name, ENDING)
}

/// Where an export goes.
pub fn export(folder: &Path, name: &str, ending: &str) -> Result<PathBuf, String> {
    named(&folder.join("Exports"), name, ending)
}

fn named(folder: &Path, name: &str, ending: &str) -> Result<PathBuf, String> {
    let fine = |c: char| c.is_alphanumeric() || " -_".contains(c);
    if name.trim() != name || name.is_empty() || name.len() > 100 || !name.chars().all(fine) {
        return Err("A name has letters, digits, spaces, - and _".into());
    }
    Ok(folder.join(format!("{name}.{ending}")))
}

pub fn exists(folder: &Path, name: &str) -> bool {
    file(folder, name).is_ok_and(|f| f.exists())
}

pub fn save(folder: &Path, name: &str, doc: &Document) -> Result<PathBuf, String> {
    store(folder, name, &write(doc))
}

/// Writes a file, a scene or a script.
pub fn store(folder: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    let path = file(folder, name)?;
    // First beside it, so that a failure leaves the old one whole.
    let write = || -> io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let draft = path.with_extension("tmp");
        std::fs::write(&draft, text)?;
        std::fs::rename(&draft, &path)
    };
    write().map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(path)
}

pub fn load(folder: &Path, name: &str) -> Result<String, String> {
    let path = file(folder, name)?;
    std::fs::read_to_string(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))
}

pub fn open(folder: &Path, name: &str) -> Result<Document, String> {
    read(&load(folder, name)?).map_err(|e| format!("{name}, {e}"))
}

pub fn show(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Number(x) => x.to_string(),
        Value::Text(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
    }
}

pub fn write(doc: &Document) -> String {
    let mut out = String::from("// A Ferrovis scene\nclear();\n");
    for (i, part) in doc.parts.iter().enumerate() {
        let n = i + 1;
        out += &format!("\nlet s{n} = add(\"{}\");\n", kind(part.shape.solid));
        for s in SHAPE.iter().filter(|s| !REPEATED.contains(&s.name)) {
            out += &format!("s{n}.{} = {};\n", s.name, show(&(s.get)(part)));
        }
    }
    let mut group = "";
    for s in settings(doc) {
        let first = s.name.split('.').next().unwrap_or("");
        if first != group {
            out.push('\n');
            group = first;
        }
        out += &format!("{} = {};\n", s.name, show(&(s.get)(doc)));
    }
    out
}

/// What there is to write down of a scene, besides its shapes.
fn settings(doc: &Document) -> impl Iterator<Item = &'static Setting<Document>> {
    // The range is measured again when it is opened.
    let measured = doc.auto_range;
    (SETTINGS.iter())
        .filter(move |s| !REPEATED.contains(&s.name) && !(measured && s.name == "scene.range"))
}

fn kind(solid: Solid) -> &'static str {
    match solid {
        Solid::Box => "Block",
        Solid::Cylinder => "Cylinder",
        Solid::Sphere => "Sphere",
    }
}

/// The headings in a script made from a scene, each with the settings that it
/// starts at. The first of them that is there gets it.
const HEADINGS: [(&str, &[&str]); 11] = [
    ("Function f(x, y, z, t)", &["scene.f"]),
    ("Vector field F", &["vectors.x"]),
    ("Vector field: what is shown", &["vectors.on"]),
    ("Vector field: arrows and streamlines", &["vectors.flow"]),
    ("Surface colors", &["look.palette"]),
    ("Contours, edges and glow", &["look.contours"]),
    ("Density: points or fog", &["look.density"]),
    ("Color range", &["scene.range", "scene.auto_range"]),
    ("Time", &["scene.time"]),
    ("Handles, and the shape that has them", &["scene.handles"]),
    ("Camera", &["camera.yaw"]),
];

/// The scene as a script to go on with. It is made to be read: with headings, and
/// with rounded numbers.
pub fn as_script(doc: &Document) -> String {
    let show = |v: Value| {
        show(&match v {
            Value::Number(x) => Value::Number(format!("{x:.4e}").parse().unwrap_or(x)),
            v => v,
        })
    };
    let heading = |text: &str| format!("\n// ---- {text} ----\n");
    let mut out = String::from("// The scene as it was, to go on from here.\n");
    out += &heading("Shapes");
    out += "clear();\n";
    for (i, part) in doc.parts.iter().enumerate() {
        let n = i + 1;
        out += &format!("\nlet s{n} = add(\"{}\");\n", kind(part.shape.solid));
        // What is round has one radius instead of two or three sizes.
        let doubled: &[&str] = match part.shape.solid {
            Solid::Box => &["radius", "height"],
            Solid::Cylinder => &["size_x", "size_y", "size_z"],
            Solid::Sphere => &["size_x", "size_y", "size_z", "height"],
        };
        for s in SHAPE
            .iter()
            .filter(|s| s.name != "kind" && !doubled.contains(&s.name))
        {
            out += &format!("s{n}.{} = {};\n", s.name, show((s.get)(part)));
        }
    }
    let mut last = "";
    for s in settings(doc) {
        let found = HEADINGS.iter().find(|h| h.1.contains(&s.name));
        if let Some((text, _)) = found.filter(|h| h.0 != last) {
            out += &heading(text);
            last = text;
        }
        out += &format!("{} = {};\n", s.name, show((s.get)(doc)));
    }
    out
}

/// The scene that a file describes. What it doesn't mention is as in a new one.
pub fn read(text: &str) -> Result<Document, String> {
    script::run_once(text, Document::default(), 0).map_err(|e| match e.line {
        Some(line) => format!("line {line}: {}", e.text),
        None => e.text,
    })
}

/// Scenes to pick from, under what they are about.
#[rustfmt::skip]
pub const EXAMPLES: [(&str, &[(&str, &str)]); 6] = [
    ("Wave functions", &[
        ("Hydrogen 3d", include_str!("examples/scenes/hydrogen_3d.rhai")),
        ("Hydrogen 4f", include_str!("examples/scenes/hydrogen_4f.rhai")),
        ("Hydrogen 3s, cut open", include_str!("examples/scenes/hydrogen_cut.rhai")),
        ("Between 1s and 2p", include_str!("examples/scenes/transition.rhai")),
        ("Hybrid of 2s and 2p", include_str!("examples/scenes/hybrid.rhai")),
        ("Molecular bond", include_str!("examples/scenes/bond.rhai")),
        ("Particle in a box", include_str!("examples/scenes/box.rhai")),
        ("Particle in a bowl", include_str!("examples/scenes/oscillator.rhai")),
        ("Wave packet", include_str!("examples/scenes/packet.rhai")),
        ("Two slits", include_str!("examples/scenes/slits.rhai")),
    ]),
    ("Spherical harmonics", &[
        ("On a sphere", include_str!("examples/scenes/harmonic.rhai")),
        ("As lobes", include_str!("examples/scenes/lobes.rhai")),
        ("Ringing sphere", include_str!("examples/scenes/drum.rhai")),
        ("Multipole", include_str!("examples/scenes/multipole.rhai")),
    ]),
    ("Electricity and magnetism", &[
        ("Four charges", include_str!("examples/scenes/quadrupole.rhai")),
        ("Two wires", include_str!("examples/scenes/wires.rhai")),
        ("Antenna", include_str!("examples/scenes/antenna.rhai")),
    ]),
    ("Flow", &[
        ("Past a ball", include_str!("examples/scenes/past_ball.rhai")),
        ("Tornado", include_str!("examples/scenes/tornado.rhai")),
        ("Convection", include_str!("examples/scenes/convection.rhai")),
    ]),
    ("Vector fields", &[
        ("Smoke ring", include_str!("examples/scenes/vortex.rhai")),
        ("Linked rings", include_str!("examples/scenes/rings.rhai")),
        ("Helix", include_str!("examples/scenes/helix.rhai")),
        ("Dipole", include_str!("examples/scenes/dipole.rhai")),
        ("ABC flow", include_str!("examples/scenes/abc.rhai")),
        ("Lorenz", include_str!("examples/scenes/lorenz.rhai")),
        ("Sources and sinks", include_str!("examples/scenes/sources.rhai")),
        ("Light wave", include_str!("examples/scenes/light.rhai")),
    ]),
    ("Surfaces and patterns", &[
        ("Gyroid of points", include_str!("examples/scenes/gyroid.rhai")),
        ("Chmutov surface", include_str!("examples/scenes/chmutov.rhai")),
        ("Heart", include_str!("examples/scenes/heart.rhai")),
        ("Crystal", include_str!("examples/scenes/crystal.rhai")),
        ("Galaxy", include_str!("examples/scenes/galaxy.rhai")),
        ("Melted balls", include_str!("examples/scenes/melting.rhai")),
    ]),
];

/// Your scripts are in a folder of their own beside the scenes.
pub fn scripts(folder: &Path) -> PathBuf {
    folder.join("Scripts")
}

pub fn list_scripts(folder: Option<&Path>) -> Vec<String> {
    folder.map(|f| list(&scripts(f))).unwrap_or_default()
}

/// The texts of all your scripts, whose functions others can use.
pub fn library(folder: Option<&Path>) -> Vec<String> {
    let Some(folder) = folder.map(scripts) else {
        return Vec::new();
    };
    let names = list(&folder).into_iter();
    names.filter_map(|n| load(&folder, &n).ok()).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::camera::Camera;
    use crate::scene::{Op, Part};
    use crate::slicebox::SliceBox;
    use crate::style::{Density, Ink, Measure, Style};
    use crate::vectors::{Drawn, Shown, Source, Vectors};

    /// A scene in which everything is different from a new one. All fields are
    /// written out, without `..`: a new field has to be added here, and then
    /// `everything_is_saved` fails until it has a setting.
    pub fn unusual() -> Document {
        let part = |solid, half, op| Part {
            id: 0,
            shape: SliceBox {
                solid,
                center: [1.25, -2.0, 0.1],
                half,
                turn: 0.5,
                tilt: -0.25,
            },
            op,
            smooth: 1.5,
        };
        Document {
            f: "2x sin(y) + 0.1 z^2".into(),
            field: ["z".into(), "x y".into(), "-1/3".into()],
            parts: vec![
                part(Solid::Cylinder, [2.0, 2.0, 3.3], Op::Subtract),
                part(Solid::Box, [2.0, 0.0, 5.1], Op::Intersect),
                part(Solid::Sphere, [3.0; 3], Op::Subtract),
            ],
            selected: 1,
            handles: false,
            style: Style {
                palette: 4,
                reversed: true,
                surface: 0.33,
                fade: 0.7,
                contours: 0.21,
                hidden: 0.47,
                inner: 0.05,
                edges: 0.66,
                ink: Ink::White,
                width: 3.1,
                count: 7,
                glow: 2.2,
                density: Density::Fog,
                measure: Measure::Square,
                power: 2.5,
                points: 12_345,
                point_size: 1.7,
                point_opacity: 0.35,
            },
            vectors: Vectors {
                on: true,
                source: Source::Gradient,
                shown: Shown::Curl,
                inside: None,
                surface: Some(Drawn::Streamlines),
                spacing: 2.3,
                size: 1.7,
                by_strength: 0.9,
                length: 33.0,
                width: 4.4,
                opacity: 0.55,
                palette: 8,
                flow: true,
            },
            camera: Camera {
                target: [0.5, 1.5, -2.5],
                distance: 17.0,
                yaw: 9.0,
                pitch: -0.3,
                fov_y: 0.9,
            },
            t: 12.75,
            playing: true,
            range: 1e-5,
            auto_range: false,
        }
    }

    /// All there is in a scene, as text. Angles are rounded: they are saved in
    /// degrees.
    pub fn all(d: &Document) -> String {
        let mut d = d.clone();
        let round = |a: &mut f64| *a = (*a * 1e12).round() / 1e12;
        for a in [&mut d.camera.yaw, &mut d.camera.pitch, &mut d.camera.fov_y] {
            round(a);
        }
        for p in &mut d.parts {
            p.id = 0;
            round(&mut p.shape.turn);
            round(&mut p.shape.tilt);
        }
        format!("{d:#?}")
    }

    #[test]
    fn everything_is_saved() {
        let d = unusual();
        // Line by line, every value differs from a new scene's.
        assert_eq!(all(&read(&write(&d)).unwrap()), all(&d));
        let new = Document::default();
        assert_eq!(all(&read(&write(&new)).unwrap()), all(&new));
        for s in SETTINGS.iter().filter(|s| !REPEATED.contains(&s.name)) {
            assert_ne!((s.get)(&d), (s.get)(&new), "{}", s.name);
        }
    }

    #[test]
    fn mistakes_have_a_line() {
        for (text, why) in [
            ("clear();", "no shapes"),
            ("\nlook.glow = 9;", "line 2: look.glow goes from"),
            ("look.shine = 1;", "no setting called look.shine"),
            ("look.glow = 1\nlook.glow = 1", "line 2"),
            ("let a = add(\"Cube\");", "no shape called Cube"),
            (
                "let a = add(\"Block\");\na.radius = 2;",
                "line 2: A block has no radius",
            ),
            ("loop {}", "too long"),
        ] {
            let e = read(text).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
    }

    #[test]
    fn save_list_and_open() {
        let dir = std::env::temp_dir().join(format!("ferrovis-test-{}", std::process::id()));
        assert!(list(&dir).is_empty());
        let mut d = Document::default();
        save(&dir, "b two", &d).unwrap();
        save(&dir, "A", &d).unwrap();
        d.t = 5.0;
        assert!(exists(&dir, "A") && !exists(&dir, "C"));
        save(&dir, "A", &d).unwrap();
        assert_eq!(list(&dir), ["A", "b two"]);
        assert_eq!(open(&dir, "A").unwrap().t, 5.0);
        for bad in ["", "../x", "a/b", ".hidden", " x"] {
            assert!(save(&dir, bad, &d).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
