//! Writes `docs/reference.md` from the lists that the app itself goes by, and
//! checks that it is up to date.

use crate::command::{SETTINGS, SHAPE, Setting};
use crate::script::{FUNCTIONS, GROUPS, METHODS, POSITION};
use crate::terminal::{COMMANDS, range};

const ABOUT: &str = "# Reference

Every setting, function and command. This page is made from the same lists as the
app's own help, so it is complete. In the terminal, `help look` or `help animate`
shows the same.

Settings can be set in a script (`look.glow = 2;`) or in the terminal
(`look glow 2`). Texts and formulas go in quotes in a script.
";

/// What would be taken for a border or for formatting.
fn plain(text: &str) -> String {
    text.replace('|', "\\|").replace('*', "\\*")
}

fn row(cells: &[&str]) -> String {
    format!("| {} |\n", cells.join(" | "))
}

fn settings<'a, T: 'static>(list: impl Iterator<Item = &'a Setting<T>>) -> String {
    let mut out = String::from("| Setting | Values | What it does |\n| --- | --- | --- |\n");
    for s in list {
        let (name, kind) = (format!("`{}`", s.name), plain(&range(s.kind)));
        out += &row(&[&name, &kind, &plain(s.help)]);
    }
    out
}

fn calls(list: &[(&str, &str)]) -> String {
    let mut out = String::from("| | |\n| --- | --- |\n");
    for (usage, help) in list {
        // A border inside of code needs this in a table.
        let usage = format!("`{}`", usage.replace('|', "\\|"));
        out += &row(&[&usage, &plain(help)]);
    }
    out
}

fn reference() -> String {
    let mut out = String::from(ABOUT);
    for group in GROUPS {
        let start = format!("{group}.");
        let of = SETTINGS.iter().filter(|s| s.name.starts_with(&start));
        out += &format!("\n## {group}\n\n{}", settings(of));
    }
    out += &format!(
        "\n## Shapes\n\nOf `s1`, `s2` and so on, or of a variable: `ball.radius = 2;`.\n\n{}",
        settings(SHAPE.iter())
    );
    let (name, help) = POSITION;
    out += &row(&[&format!("`{name}`"), "three numbers", &plain(help)]);
    out += &format!(
        "\nWhat a shape can do: `ball.remove();`.\n\n{}",
        calls(METHODS)
    );
    out += &format!("\n## Functions in scripts\n\n{}", calls(FUNCTIONS));
    out += &format!("\n## Commands in the terminal\n\n{}", calls(COMMANDS));
    out
}

#[test]
fn the_reference_is_up_to_date() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/reference.md");
    let now = reference();
    if std::env::var_os("UPDATE_REFERENCE").is_some() {
        std::fs::write(path, &now).unwrap();
    }
    let there = std::fs::read_to_string(path).unwrap_or_default();
    // Git may have changed the ends of lines.
    let there = there.replace("\r\n", "\n");
    let hint = "run: UPDATE_REFERENCE=1 cargo test reference";
    assert!(there == now, "docs/reference.md is out of date, {hint}");
}

/// Every script in the documentation does what it says, or at least runs.
#[test]
fn the_scripts_in_the_documentation_run() {
    use crate::document::Document;
    let page = include_str!("../docs/scripting.md");
    let scripts: Vec<&str> = (page.split("```rust\n").skip(1))
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    assert!(scripts.len() >= 5);
    for text in scripts {
        // Some go on with a ball from before.
        let text = format!("let ball = add(\"Sphere\").at(0, 0, 0);\n{text}");
        if let Err(e) = crate::script::run_once(&text, Document::default(), 10) {
            panic!("{e:?} in\n{text}");
        }
    }
}
