//! The terminal under the picture. It takes scripts and short commands, such as
//! `add sphere at 3 0 2`, and shows the commands for what you do in the panel.

use std::collections::VecDeque;
use std::path::Path;

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Color32, Id, Key, Modifiers, RichText, Ui};

use crate::command::{Kind, SETTINGS, SHAPE, Setting, Value, find};
use crate::document::Document;
use crate::draw::solid;
use crate::files::{self, show};
use crate::palette;
use crate::script::{Event, FUNCTIONS, GROUPS, METHODS, POSITION, Runner};
use crate::slicebox::Preset;

/// The commands that are not part of scripts.
pub const COMMANDS: &[(&str, &str)] = &[
    ("help look", "All about a group, a setting or a command"),
    ("look", "The settings of a group now. Also s1, s2 and so on"),
    ("f = x^2 - y", "Another function"),
    ("undo", "Takes back the last step. redo brings it back"),
    ("new", "Starts a new scene"),
    ("open Name", "Opens a saved scene"),
    ("save Name", "Saves the scene"),
    ("export Name", "Makes an MP4 or a GIF of the scene"),
    ("edit Name", "Opens a script in the editor"),
    (
        "run Name",
        "Runs a script. Without a name, the one in the editor",
    ),
    ("stop", "Stops what is running"),
    ("files", "Your scenes and scripts"),
    ("clear", "Empties the terminal. clear() removes all shapes"),
];

/// What a line in the terminal asks for.
#[derive(Debug, PartialEq)]
pub enum Ask {
    /// To run this script.
    Script(String),
    Help(String),
    /// The settings of a group or a shape.
    Show(String),
    Undo,
    Redo,
    New,
    Open(String),
    Save(String),
    Export(String),
    Edit(String),
    Run(String),
    Stop,
    Files,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tone {
    /// What you typed.
    Typed,
    Plain,
    /// Commands for what happened elsewhere, and help.
    Quiet,
    Trouble,
}

pub struct Terminal {
    pub runner: Runner,
    lines: VecDeque<(Tone, String)>,
    input: String,
    /// What was typed before, the place in it, and what was being typed when
    /// you went there.
    past: Vec<String>,
    place: usize,
    draft: String,
    /// What Tab goes through: where it starts, and which one is in.
    options: Vec<String>,
    from: usize,
    turn: Option<usize>,
    /// Put the cursor into the input.
    pub focus: bool,
}

impl Terminal {
    /// More lines than this are forgotten.
    const MOST: usize = 500;

    pub fn new(runner: Runner) -> Terminal {
        let mut t = Terminal {
            runner,
            lines: VecDeque::new(),
            input: String::new(),
            past: Vec::new(),
            place: 0,
            draft: String::new(),
            options: Vec::new(),
            from: 0,
            turn: None,
            focus: false,
        };
        t.say(
            Tone::Quiet,
            "Try: add sphere at 3 0 2. Tab completes, help explains.",
        );
        t
    }

    pub fn say(&mut self, tone: Tone, text: &str) {
        for line in text.lines() {
            // One endless line would be as slow as many.
            let line = match line.char_indices().nth(2000) {
                Some((i, _)) => format!("{}…", &line[..i]),
                None => line.into(),
            };
            self.lines.push_back((tone, line));
        }
        let extra = self.lines.len().saturating_sub(Self::MOST);
        self.lines.drain(..extra);
    }

    pub fn hear(&mut self, event: &Event) {
        match event {
            Event::Print(text) | Event::Answer(text) => self.say(Tone::Plain, text),
            Event::Trouble(t) => self.say(Tone::Trouble, &t.text),
            Event::Done => {}
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    #[cfg(test)]
    pub fn text(&self) -> String {
        self.lines.iter().map(|(_, l)| format!("{l}\n")).collect()
    }

    /// Shows it, and gives the line you entered.
    pub fn show(&mut self, ui: &mut Ui, doc: &Document, folder: Option<&Path>) -> Option<String> {
        let mut entered = None;
        let below = egui::Panel::bottom("terminal input").frame(egui::Frame::NONE);
        below.show(ui, |ui| entered = self.input(ui, doc, folder));
        egui::ScrollArea::vertical()
            .id_salt("terminal")
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (tone, line) in &self.lines {
                    let (mark, color) = match tone {
                        Tone::Typed => ("> ", Color32::WHITE),
                        Tone::Plain => ("", solid(palette::TEXT)),
                        Tone::Quiet => ("", ui.visuals().weak_text_color()),
                        Tone::Trouble => ("", solid(palette::VERMILLION)),
                    };
                    ui.label(
                        RichText::new(format!("{mark}{line}"))
                            .monospace()
                            .color(color),
                    );
                }
            });
        entered
    }

    fn input(&mut self, ui: &mut Ui, doc: &Document, folder: Option<&Path>) -> Option<String> {
        let id = Id::unique("terminal line");
        if ui.memory(|m| m.has_focus(id)) {
            let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            let changed = if pressed(Key::Tab) {
                self.complete(doc, folder)
            } else if pressed(Key::ArrowUp) {
                self.go(self.place.checked_sub(1))
            } else if pressed(Key::ArrowDown) {
                self.go(Some(self.place + 1))
            } else {
                false
            };
            if changed && let Some(mut state) = TextEditState::load(ui.ctx(), id) {
                let end = CCursor::new(self.input.chars().count());
                state.cursor.set_char_range(Some(CCursorRange::one(end)));
                state.store(ui.ctx(), id);
            }
        }
        if !self.options.is_empty() {
            let text = self.options.iter().take(40).cloned().collect::<Vec<_>>();
            ui.add(egui::Label::new(RichText::new(text.join("   ")).weak().small()).truncate());
        }
        ui.add_space(2.0);
        let response = ui
            .horizontal(|ui| {
                ui.monospace(">");
                let field = egui::TextEdit::singleline(&mut self.input)
                    .id(id)
                    .font(egui::TextStyle::Monospace)
                    .lock_focus(true)
                    .hint_text("add sphere at 3 0 2")
                    .desired_width(ui.available_width());
                ui.add(field)
            })
            .inner;
        ui.add_space(4.0);
        if std::mem::take(&mut self.focus) {
            response.request_focus();
        }
        if response.changed() {
            self.options.clear();
            self.turn = None;
        }
        if !(response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
            return None;
        }
        // On to the next.
        response.request_focus();
        self.enter()
    }

    fn enter(&mut self) -> Option<String> {
        self.options.clear();
        self.turn = None;
        let line = std::mem::take(&mut self.input).trim().to_string();
        if !line.is_empty() && self.past.last() != Some(&line) {
            self.past.push(line.clone());
        }
        self.place = self.past.len();
        self.say(Tone::Typed, &line);
        (!line.is_empty()).then_some(line)
    }

    /// Goes to a line that was typed before; one after the last is the new one.
    fn go(&mut self, place: Option<usize>) -> bool {
        let Some(place) = place.filter(|p| *p <= self.past.len()) else {
            return false;
        };
        if self.place == self.past.len() {
            self.draft = self.input.clone();
        }
        self.place = place;
        self.input = self.past.get(place).unwrap_or(&self.draft).clone();
        self.options.clear();
        self.turn = None;
        true
    }

    /// Tab: first as far as all options agree, then one after the other.
    fn complete(&mut self, doc: &Document, folder: Option<&Path>) -> bool {
        if self.options.is_empty() {
            (self.from, self.options) = options(&self.input, doc, folder);
            let Some(first) = self.options.first() else {
                return false;
            };
            let mut same = first.clone();
            for o in &self.options {
                let agree = |(a, b): &(char, char)| a.eq_ignore_ascii_case(b);
                let n = same.chars().zip(o.chars()).take_while(agree).count();
                same = same.chars().take(n).collect();
            }
            if same.len() > self.input.len() - self.from || self.options.len() == 1 {
                self.input.truncate(self.from);
                self.input += &same;
                if self.options.len() == 1 {
                    self.options.clear();
                }
                return true;
            }
        }
        let turn = self.turn.map_or(0, |t| (t + 1) % self.options.len());
        self.turn = Some(turn);
        self.input.truncate(self.from);
        self.input += &self.options[turn];
        true
    }
}

/// The name in front of `(`, a space or a dot.
fn head(usage: &str) -> &str {
    usage.split(['(', ' ', '.']).next().unwrap_or(usage)
}

fn is_shape(word: &str) -> bool {
    let n = word.strip_prefix('s').unwrap_or("");
    !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
}

/// The setting `name` of a group or, for any other `target`, of a shape.
fn kind(target: &str, name: &str) -> Option<Kind> {
    if GROUPS.contains(&target) {
        find(SETTINGS, &format!("{target}.{name}")).map(|s| s.kind)
    } else {
        find(SHAPE, name).map(|s| s.kind)
    }
}

/// The names of the settings of a group, or of shapes.
fn names(target: &str) -> Vec<&'static str> {
    if GROUPS.contains(&target) {
        let of = |s: &Setting<Document>| s.name.strip_prefix(target)?.strip_prefix('.');
        SETTINGS.iter().filter_map(of).collect()
    } else {
        SHAPE.iter().map(|s| s.name).collect()
    }
}

/// What a kind of setting can be, if there are only a few.
fn choices(kind: Option<Kind>) -> Vec<String> {
    match kind {
        Some(Kind::Bool) => vec!["true".into(), "false".into()],
        Some(Kind::Choice(all)) => all().into_iter().map(String::from).collect(),
        _ => Vec::new(),
    }
}

/// What could stand at the end of `text`, and where it starts.
fn options(text: &str, doc: &Document, folder: Option<&Path>) -> (usize, Vec<String>) {
    let in_word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    let mut from = text.trim_end_matches(in_word).len();
    let before = text[..from].trim_end();
    let words: Vec<&str> = before.split_whitespace().collect();
    let own = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let presets = Preset::ALL.map(Preset::name);
    let scripts = || files::list_scripts(folder);
    let scenes = || folder.map(files::list).unwrap_or_default();

    let mut all: Vec<String> = Vec::new();
    if text.matches('"').count() % 2 == 1 {
        // Inside quotes: what the setting can be.
        let quote = text.rfind('"').unwrap_or(0);
        let (left, path) = (&text[..quote], |s: &str| {
            let s = s.trim_end().trim_end_matches('=').trim_end();
            s[s.trim_end_matches(in_word).len()..].to_string()
        });
        from = quote + 1;
        if left.ends_with("add(") {
            all = own(&presets);
        } else if let Some((target, name)) = path(left).split_once('.') {
            all = choices(kind(target, name));
        }
    } else if let Some((target, name)) = text[from..].split_once('.') {
        if !name.contains('.') && !target.is_empty() {
            all = (names(target).iter())
                .map(|n| format!("{target}.{n}"))
                .collect();
            if !GROUPS.contains(&target) {
                let methods = METHODS.iter().map(|(usage, _)| head(usage));
                all.extend(methods.map(|n| format!("{target}.{n}(")));
                all.push(format!("{target}.{}", POSITION.0));
            }
        }
    } else {
        match words[..] {
            [] => {
                all = own(&GROUPS);
                all.extend(COMMANDS.iter().map(|(usage, _)| head(usage).into()));
                all.extend(FUNCTIONS.iter().map(|(usage, _)| head(usage).into()));
                all.extend((1..=doc.parts.len()).map(|n| format!("s{n}")));
            }
            ["add"] => all = presets.map(str::to_lowercase).into(),
            ["open" | "save" | "export"] => all = scenes(),
            ["run" | "edit"] => all = scripts(),
            ["help"] => {
                all = own(&GROUPS);
                all.push("shape".into());
                all.extend(FUNCTIONS.iter().map(|(usage, _)| head(usage).into()));
            }
            [target] if GROUPS.contains(&target) || is_shape(target) => {
                all = own(&names(target));
                if is_shape(target) {
                    all.extend(METHODS.iter().map(|(usage, _)| head(usage).into()));
                }
            }
            [target, name] if GROUPS.contains(&target) || is_shape(target) => {
                all = choices(kind(target, name));
            }
            [path] if path.contains('.') => {
                let (target, name) = path.split_once('.').unwrap_or_default();
                all = choices(kind(target, name));
            }
            _ => {
                all = own(&GROUPS);
                all.extend(
                    FUNCTIONS
                        .iter()
                        .map(|(usage, _)| format!("{}(", head(usage))),
                );
                all.extend((1..=doc.parts.len()).map(|n| format!("s{n}")));
            }
        }
    }
    let start = text[from..].to_lowercase();
    all.retain(|o| o.to_lowercase().starts_with(&start));
    all.sort();
    all.dedup();
    (from, all)
}

/// Works out what a line asks for.
pub fn understand(line: &str) -> Result<Ask, String> {
    let line = line.trim();
    let (first, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    // "open Name", and also open("Name").
    for (name, ask) in [
        ("open", Ask::Open as fn(String) -> Ask),
        ("save", Ask::Save),
        ("export", Ask::Export),
        ("edit", Ask::Edit),
        ("run", Ask::Run),
        ("help", Ask::Help),
    ] {
        let Some(what) = line.strip_prefix(name) else {
            continue;
        };
        if what.is_empty() || what.starts_with([' ', '(']) {
            let what = what.trim().trim_end_matches(';');
            let inner = what.strip_prefix('(').and_then(|w| w.strip_suffix(')'));
            return Ok(ask(unquoted(inner.unwrap_or(what)).into()));
        }
    }
    if rest.is_empty() {
        match line.trim_end_matches(';').trim_end_matches("()") {
            "undo" => return Ok(Ask::Undo),
            "redo" => return Ok(Ask::Redo),
            "new" => return Ok(Ask::New),
            "stop" => return Ok(Ask::Stop),
            "files" => return Ok(Ask::Files),
            _ if line == "clear" => return Ok(Ask::Clear),
            _ if GROUPS.contains(&line) || is_shape(line) => return Ok(Ask::Show(line.into())),
            _ => {}
        }
    }
    Ok(Ask::Script(
        short(first, rest)?.unwrap_or_else(|| line.into()),
    ))
}

fn unquoted(text: &str) -> &str {
    let text = text.trim();
    let inner = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    inner.unwrap_or(text)
}

/// `text` as a value in a script.
fn literal(kind: Kind, text: &str) -> String {
    match (kind, text) {
        (Kind::Bool, "on" | "yes") => "true".into(),
        (Kind::Bool, "off" | "no") => "false".into(),
        (Kind::Choice(_) | Kind::Formula, _) => show(&Value::Text(unquoted(text).into())),
        (Kind::Share, _) => match text.strip_suffix('%').map(str::parse::<f64>) {
            Some(Ok(x)) => (x / 100.0).to_string(),
            _ => text.into(),
        },
        _ => text.into(),
    }
}

/// The script for a short command, or none if it isn't one.
fn short(first: &str, rest: &str) -> Result<Option<String>, String> {
    let words: Vec<&str> = (rest.split([' ', ',', '\t']))
        .filter(|w| !w.is_empty())
        .collect();
    let plain = !rest.contains(['(', ')', '=', ';', '{', '"']);

    if first == "f" || first.starts_with("f=") {
        let text = first.strip_prefix("f=").unwrap_or("").to_string() + " " + rest;
        let text = text.trim();
        let text = text.strip_prefix('=').unwrap_or(text);
        if text.is_empty() {
            return Ok(Some("scene.f".into()));
        }
        return Ok(Some(format!("scene.f = {};", literal(Kind::Formula, text))));
    }

    // "look glow 2", "look.glow 2" and "s2 remove".
    let (target, name, value) = match first.split_once('.') {
        Some((target, name)) => (target, name, rest),
        None => {
            let (name, value) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            (first, name, value.trim())
        }
    };
    if GROUPS.contains(&target) || is_shape(target) {
        if let Some(kind) = kind(target, name) {
            if value.is_empty() {
                return Ok(Some(format!("{target}.{name}")));
            }
            // Not "s1.x + 1".
            let mut start = value.chars();
            let is_value = match start.next() {
                Some('-' | '.') => start.next().is_some_and(|c| c.is_ascii_digit() || c == '.'),
                Some(c) => c.is_alphanumeric() || c == '"',
                None => false,
            };
            let formula = matches!(kind, Kind::Formula) && !value.starts_with('=');
            if is_value || formula {
                return Ok(Some(format!("{target}.{name} = {};", literal(kind, value))));
            }
        }
        let method = METHODS.iter().any(|(usage, _)| head(usage) == name);
        if method && plain && is_shape(target) && !first.contains('.') {
            return Ok(Some(format!("{target}.{name}({})", words[1..].join(", "))));
        }
        return Ok(None);
    }
    if !plain {
        return Ok(None);
    }
    if first == "add" {
        return add(&words).map(Some);
    }
    // "remove 2" and "wait 1".
    let simple = |(usage, _): &&(&str, &str)| head(usage) == first && usage.ends_with("()");
    if METHODS.iter().any(|m| simple(&m)) && words.len() == 1 {
        let n = words[0].trim_start_matches('s');
        if n.parse::<usize>().is_ok() {
            return Ok(Some(format!("s{n}.{first}()")));
        }
    }
    if ["wait", "shapes", "reset_camera", "time", "random"].contains(&first) {
        return Ok(Some(format!("{first}({})", words.join(", "))));
    }
    Ok(None)
}

/// "sphere at 3 0 2 radius 2 op subtract"
fn add(words: &[&str]) -> Result<String, String> {
    let more = |w: &&str| *w == "at" || find(SHAPE, w).is_some();
    let n = words.iter().position(more).unwrap_or(words.len());
    let shape = Preset::named(&words[..n].join(" "))?.name();
    if n == words.len() {
        return Ok(format!("add(\"{shape}\")"));
    }
    let mut out = format!("{{ let it = add(\"{shape}\");");
    let mut rest = &words[n..];
    while let [name, values @ ..] = rest {
        let count = if *name == "at" { 3 } else { 1 };
        if values.len() < count {
            return Err(if *name == "at" {
                "at takes three numbers, as in: add sphere at 3 0 2".into()
            } else {
                format!("{name} takes a value")
            });
        }
        out += &match find(SHAPE, name) {
            Some(s) => format!(" it.{name} = {};", literal(s.kind, values[0])),
            None if *name == "at" => format!(" it.at({});", values[..3].join(", ")),
            None => return Err(format!("There is no setting called {name}")),
        };
        rest = &values[count..];
    }
    Ok(out + " it }")
}

pub fn range(kind: Kind) -> String {
    match kind {
        Kind::Number { min, .. } if min.is_infinite() => "any number".into(),
        // Nobody gets to the other end.
        Kind::Number { min, max } if max >= 1e300 => format!("from {min}"),
        Kind::Bool => "true or false".into(),
        Kind::Number { min, max } => format!("{} to {}", round(min), round(max)),
        Kind::Share => "0 to 1".into(),
        Kind::Whole { min, max } => format!("{min} to {max}, whole"),
        Kind::Choice(all) => all().join(", "),
        Kind::Formula => "a formula in quotes".into(),
    }
}

/// Five digits are enough to read.
fn round(x: f64) -> f64 {
    format!("{x:.4e}").parse().unwrap_or(x)
}

/// A command with numbers that are not too long to read.
pub fn readable(command: &str) -> String {
    let number = command.split_once(" = ").and_then(|(name, value)| {
        let x: f64 = value.strip_suffix(';')?.parse().ok()?;
        Some(format!("{name} = {};", round(x)))
    });
    number.unwrap_or_else(|| command.into())
}

fn table<'a>(rows: impl Iterator<Item = (String, &'a str)>) -> String {
    let rows: Vec<_> = rows.collect();
    let wide = rows.iter().map(|(a, _)| a.len()).filter(|n| *n <= 36).max();
    let wide = wide.unwrap_or(0);
    let row = |(a, b): (String, &str)| format!("  {a:wide$}  {b}\n");
    rows.into_iter().map(row).collect()
}

fn usages(list: &'static [(&str, &str)]) -> String {
    table(list.iter().map(|(a, b)| (a.to_string(), *b)))
}

fn setting_line((name, help): (&str, &str)) -> String {
    format!("  {name}: a list of three numbers\n      {help}\n")
}

pub fn help(about: &str) -> String {
    let about = about.trim().trim_end_matches("()");
    if about.is_empty() {
        return format!(
            "Short commands\n{}\nSet anything: look.glow = 2, or: look glow 2\n\
             Groups: {}. Shapes: s1, s2 and so on\n\n\
             More: help look, help shape, help functions, help animate",
            usages(COMMANDS),
            GROUPS.join(", ")
        );
    }
    if about == "functions" {
        return usages(FUNCTIONS);
    }
    let setting = |name: &str, kind, help| format!("  {name}: {}\n      {help}\n", range(kind));
    if GROUPS.contains(&about) {
        let start = format!("{about}.");
        let of = SETTINGS.iter().filter(|s| s.name.starts_with(&start));
        return of.map(|s| setting(s.name, s.kind, s.help)).collect();
    }
    let shape = || SHAPE.iter().map(|s| setting(s.name, s.kind, s.help));
    if about == "shape" || about == "shapes" || is_shape(about) {
        let settings: String = shape().collect();
        let get = FUNCTIONS
            .iter()
            .filter(|(usage, _)| head(usage).starts_with("shape"));
        let get = table(get.map(|(a, b)| (a.to_string(), *b)));
        let position = setting_line(POSITION);
        return format!(
            "For example s1.x = 2\n{settings}{position}\n{}{get}",
            usages(METHODS)
        );
    }
    let mut out = String::new();
    for s in SETTINGS {
        if s.name == about || s.name.split('.').nth(1) == Some(about) {
            out += &setting(s.name, s.kind, s.help);
        }
    }
    let name = about.split_once('.').map_or(about, |(_, name)| name);
    if out.is_empty() || !about.contains('.') {
        if let Some(s) = find(SHAPE, name) {
            out += &setting(&format!("s1.{name}"), s.kind, s.help);
        }
        for (usage, help) in COMMANDS
            .iter()
            .chain(FUNCTIONS)
            .chain(METHODS)
            .chain([&POSITION])
        {
            if head(usage) == name {
                out += &format!("  {usage}\n      {help}\n");
            }
        }
    }
    if out.is_empty() {
        out = format!("There is nothing called {about}. Try help");
    }
    out
}

/// The settings of a group or a shape as they are.
pub fn settings(of: &str, doc: &Document) -> Result<String, String> {
    fn line<T>(name: String, s: &Setting<T>, item: &T) -> String {
        readable(&format!("{name} = {};", show(&(s.get)(item)))) + "\n"
    }
    if let Some(n) = of.strip_prefix('s').and_then(|n| n.parse::<usize>().ok()) {
        let part = n.checked_sub(1).and_then(|i| doc.parts.get(i));
        let part = part.ok_or_else(|| format!("There is no shape {n}"))?;
        let lines = SHAPE
            .iter()
            .map(|s| line(format!("{of}.{}", s.name), s, part));
        return Ok(lines.collect());
    }
    let start = format!("{of}.");
    let group = SETTINGS.iter().filter(|s| s.name.starts_with(&start));
    Ok(group.map(|s| line(s.name.into(), s, doc)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::{Shared, run_once};

    fn script(line: &str) -> String {
        match understand(line) {
            Ok(Ask::Script(s)) => s,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn short_commands_become_scripts() {
        for (line, wanted) in [
            ("add sphere", "add(\"Sphere\")"),
            (
                "add flat slice at 0 0 -1",
                "{ let it = add(\"Flat slice\"); it.at(0, 0, -1); it }",
            ),
            (
                "add sphere at 3,0,2 radius 2 op subtract",
                "{ let it = add(\"Sphere\"); it.at(3, 0, 2); it.radius = 2; it.op = \"subtract\"; it }",
            ),
            ("look glow 2", "look.glow = 2;"),
            ("look.glow 2", "look.glow = 2;"),
            ("look opacity 50%", "look.opacity = 0.5;"),
            ("look.glow", "look.glow"),
            ("look preset solid", "look.preset = \"solid\";"),
            ("vectors on yes", "vectors.on = true;"),
            ("scene function off", "scene.function = false;"),
            ("vectors x -sin(y)", "vectors.x = \"-sin(y)\";"),
            ("s1 x -2", "s1.x = -2;"),
            ("s1 move_to 3 0 2 1.5", "s1.move_to(3, 0, 2, 1.5)"),
            ("remove 2", "s2.remove()"),
            ("f = x^2 - y", "scene.f = \"x^2 - y\";"),
            ("f sin(x)", "scene.f = \"sin(x)\";"),
            ("wait 1", "wait(1)"),
            // These are scripts already.
            ("s1.x + 1", "s1.x + 1"),
            ("s1.x += 1", "s1.x += 1"),
            ("look.glow = 2; s1.y = 1", "look.glow = 2; s1.y = 1"),
            ("let a = add(\"Sphere\")", "let a = add(\"Sphere\")"),
            ("f(3)", "f(3)"),
            ("clear()", "clear()"),
            ("runner + 1", "runner + 1"),
        ] {
            assert_eq!(script(line), wanted, "{line}");
        }
        for line in ["add cube", "add sphere at 3 0", "add sphere radius"] {
            assert!(understand(line).is_err(), "{line}");
        }
        assert_eq!(
            understand("open My scene"),
            Ok(Ask::Open("My scene".into()))
        );
        assert_eq!(understand("run(\"Orbit\");"), Ok(Ask::Run("Orbit".into())));
        assert_eq!(understand("run"), Ok(Ask::Run(String::new())));
        assert_eq!(understand("clear"), Ok(Ask::Clear));
        assert_eq!(understand("s2"), Ok(Ask::Show("s2".into())));
    }

    #[test]
    fn short_commands_work() {
        let mut d = Document::default();
        for line in [
            "add sphere at 3 0 2 radius 2 op subtract",
            "s2 copy",
            "s3 move_to 1 1 1 0.5",
            "look palette viridis",
            "vectors on on",
            "vectors inside arrows",
            "f = 2x",
            "remove 1",
        ] {
            d = run_once(&script(line), d, 0).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        }
        assert_eq!((d.parts.len(), d.f.as_str()), (2, "2x"));
        assert_eq!(d.parts[0].shape.center, [3.0, 0.0, 2.0]);
        assert_eq!(d.parts[1].shape.center, [1.0; 3]);
        assert!(d.vectors.on && d.vectors.inside.is_some());
    }

    #[test]
    fn completion() {
        let doc = Document::default();
        let find = |text: &str| {
            let (from, all) = options(text, &doc, None);
            (text[..from].to_string(), all)
        };
        assert_eq!(find("look.gl").1, ["look.glow"]);
        assert_eq!(
            find("let a = look.gl"),
            ("let a = ".into(), vec!["look.glow".into()])
        );
        assert_eq!(find("look gl").1, ["glow"]);
        assert_eq!(find("scene.fu").1, ["scene.function"]);
        assert_eq!(
            find("s1.move").1,
            ["s1.move_down(", "s1.move_to(", "s1.move_up("]
        );
        assert_eq!(find("ball.rad").1, ["ball.radius"]);
        assert_eq!(find("ball.pos").1, ["ball.position"]);
        assert_eq!(find("add sp").1, ["sphere"]);
        assert_eq!(
            find("look.palette = \"vir"),
            ("look.palette = \"".into(), vec!["Viridis".into()])
        );
        assert_eq!(find("look palette vir").1, ["Viridis"]);
        assert_eq!(find("add(\"Cy").1, ["Cylinder"]);
        assert!(find("").1.contains(&"help".to_string()));
        assert!(find("qqq").1.is_empty());
        // Not in the middle of a character.
        assert!(find("é").1.is_empty());

        let shared = Shared::new(doc.clone());
        let mut t = Terminal::new(Runner::new(shared, true));
        t.input = "s1.mo".into();
        assert!(t.complete(&doc, None));
        assert_eq!(t.input, "s1.move_");
        let mut next = || {
            t.complete(&doc, None);
            t.input.clone()
        };
        assert_eq!([next(), next()], ["s1.move_down(", "s1.move_to("]);
        assert_eq!([next(), next()], ["s1.move_up(", "s1.move_down("]);
    }

    #[test]
    fn earlier_lines_come_back() {
        let mut t = Terminal::new(Runner::new(Shared::new(Document::default()), true));
        for line in ["one", "two", "two"] {
            t.input = line.into();
            assert_eq!(t.enter().as_deref(), Some(line));
        }
        t.input = "new".into();
        t.go(t.place.checked_sub(1));
        assert_eq!(t.input, "two");
        t.go(t.place.checked_sub(1));
        assert_eq!(t.input, "one");
        assert!(!t.go(t.place.checked_sub(1)));
        t.go(Some(t.place + 1));
        t.go(Some(t.place + 1));
        assert_eq!(t.input, "new");
        assert!(!t.go(Some(t.place + 1)));
    }

    #[test]
    fn everything_has_help() {
        for s in SETTINGS {
            assert!(help(s.name).contains(s.help), "{}", s.name);
            let group = s.name.split('.').next().unwrap();
            assert!(
                GROUPS.contains(&group),
                "{} is out of reach for scripts",
                s.name
            );
        }
        for (usage, text) in COMMANDS.iter().chain(FUNCTIONS).chain(METHODS) {
            assert!(
                help(head(usage)).contains(text) || GROUPS.contains(&head(usage)),
                "{usage}"
            );
        }
        assert!(help("shape").contains("s1.x") && help("functions").contains("animate"));
        assert!(help("position").contains(POSITION.1) && help("shape").contains(POSITION.1));
        assert!(help("nonsense").contains("nothing called"));
        assert_eq!(readable("s1.x = 1.23456789;"), "s1.x = 1.2346;");
        assert!(
            settings("s1", &Document::default())
                .unwrap()
                .contains("s1.op = \"Union\";")
        );
        assert!(settings("s9", &Document::default()).is_err());
    }
}
