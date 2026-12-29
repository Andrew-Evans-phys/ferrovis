//! The script editor under the picture.

use std::ops::Range;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Align2, Color32, FontId, Rect, TextBuffer, TextStyle, Ui, pos2, vec2};

use crate::draw::solid;
use crate::palette::{self, Rgb};
use crate::script::{Event, FUNCTIONS, GROUPS, METHODS, Runner, Trouble};

pub const EXAMPLES: [(&str, &str); 6] = [
    ("Orbit", include_str!("examples/orbit.rhai")),
    ("Moving slice", include_str!("examples/slices.rhai")),
    ("Ring of balls", include_str!("examples/ring.rhai")),
    ("Tour of looks", include_str!("examples/looks.rhai")),
    ("Div and curl", include_str!("examples/calculus.rhai")),
    ("More waves", include_str!("examples/waves.rhai")),
];

/// What takes the place of the script in the editor.
#[derive(Debug, Clone, PartialEq)]
pub enum Next {
    New,
    Open(String),
    Example(usize),
    /// Nothing: the app closes.
    Quit,
}

/// What a click in the editor asks for.
#[derive(Debug, PartialEq)]
pub enum Wish {
    Run,
    Stop,
    Save,
    SaveAs,
    Next(Next),
}

pub struct Editor {
    pub runner: Runner,
    pub text: String,
    /// The name of its file, once it has one, and what is in it.
    pub name: Option<String>,
    pub saved: String,
    /// What runs, or ran last, and what was wrong with it.
    ran: String,
    trouble: Option<Trouble>,
    /// The last thing it printed.
    said: String,
    /// What waits for an answer, because it would lose changes.
    pub asking: Option<Next>,
    pub focused: bool,
}

impl Editor {
    pub fn new(runner: Runner) -> Editor {
        Editor {
            runner,
            text: String::new(),
            name: None,
            saved: String::new(),
            ran: String::new(),
            trouble: None,
            said: String::new(),
            asking: None,
            focused: false,
        }
    }

    pub fn modified(&self) -> bool {
        self.text != self.saved && !self.text.trim().is_empty()
    }

    /// Another script in place of this one.
    pub fn load(&mut self, name: Option<String>, text: String) {
        self.name = name;
        self.saved = text.clone();
        self.text = text;
        self.trouble = None;
        self.said.clear();
    }

    pub fn run(&mut self, text: String, library: Vec<String>) {
        self.trouble = None;
        self.said.clear();
        self.ran = text.clone();
        self.runner.run(text, library);
    }

    pub fn hear(&mut self, event: &Event) {
        match event {
            Event::Print(text) | Event::Answer(text) => {
                self.said = text
                    .lines()
                    .last()
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect();
            }
            // Not if the line is not here any more.
            Event::Trouble(t) if self.ran == self.text => self.trouble = Some(t.clone()),
            _ => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui, scripts: impl Fn() -> Vec<String>) -> Option<Wish> {
        let mut wish = None;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if self.runner.running() {
                if ui.button("Stop").clicked() {
                    wish = Some(Wish::Stop);
                }
            } else {
                let run = ui.button("Run");
                let keys = ui.ctx().format_shortcut(&crate::RUN);
                if run.on_hover_text(keys).clicked() {
                    wish = Some(Wish::Run);
                }
            }
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    wish = Some(Wish::Next(Next::New));
                }
                if ui.button("Save").clicked() {
                    wish = Some(Wish::Save);
                }
                if ui.button("Save as…").clicked() {
                    wish = Some(Wish::SaveAs);
                }
                let names = scripts();
                if !names.is_empty() {
                    ui.separator();
                    ui.weak("Open");
                    let list = egui::ScrollArea::vertical().max_height(240.0);
                    list.show(ui, |ui| {
                        for name in names {
                            let now = self.name.as_ref() == Some(&name);
                            if ui.selectable_label(now, &name).clicked() {
                                wish = Some(Wish::Next(Next::Open(name)));
                                ui.close();
                            }
                        }
                    });
                }
            });
            let name = self.name.as_deref().unwrap_or("Not saved yet");
            let mark = if self.modified() { " •" } else { "" };
            ui.weak(format!("{name}{mark}"));
            // Without a line there is no better place for it.
            match &self.trouble {
                Some(t) if t.line.is_none() => {
                    ui.colored_label(solid(palette::VERMILLION), &t.text);
                }
                _ => {
                    ui.add(egui::Label::new(&self.said).truncate());
                }
            }
        });
        ui.add_space(2.0);
        egui::ScrollArea::both()
            .id_salt("script")
            .auto_shrink(false)
            .show(ui, |ui| self.field(ui));
        wish
    }

    fn field(&mut self, ui: &mut Ui) {
        const NUMBERS: f32 = 38.0;
        let font = TextStyle::Monospace.resolve(ui.style());
        let mut layout = |ui: &Ui, text: &dyn TextBuffer, _: f32| {
            let job = colored(text.as_str(), &font);
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let room = ui.available_size();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let left = ui.allocate_space(vec2(NUMBERS, 1.0)).1.left();
            let output = egui::TextEdit::multiline(&mut self.text)
                .id_salt("script text")
                .code_editor()
                .frame(egui::Frame::NONE)
                .hint_text("let ball = add(\"Sphere\");\nball.move_to(3, 0, 2, 1.5);")
                .desired_width(room.x - NUMBERS)
                .min_size(vec2(0.0, room.y - 4.0))
                .layouter(&mut layout)
                .show(ui);
            self.focused = output.response.has_focus();
            if output.response.changed() {
                self.trouble = None;
            }
            // Lines don't wrap, so rows are lines.
            let painter = ui.painter();
            let clip = ui.clip_rect();
            let wrong = self.trouble.as_ref().and_then(|t| Some((t.line?, &t.text)));
            for (i, row) in output.galley.rows.iter().enumerate() {
                let row = row.rect().translate(output.galley_pos.to_vec2());
                if row.bottom() < clip.top() || row.top() > clip.bottom() {
                    continue;
                }
                let here = wrong.filter(|(line, _)| *line == i + 1);
                let color = match here {
                    Some(_) => solid(palette::VERMILLION),
                    None => ui.visuals().weak_text_color(),
                };
                let at = pos2(left + NUMBERS - 10.0, row.top());
                painter.text(at, Align2::RIGHT_TOP, i + 1, font.clone(), color);
                if let Some((_, text)) = here {
                    let band = Rect::from_x_y_ranges(left..=clip.right(), row.y_range());
                    painter.rect_filled(band, 0.0, color.gamma_multiply(0.18));
                    let at = pos2(row.right() + 24.0, row.top());
                    let text = text.replace('\n', " ");
                    painter.text(at, Align2::LEFT_TOP, text, font.clone(), color);
                }
            }
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    Plain,
    Comment,
    Text,
    Number,
    Word,
    /// What Ferrovis adds to the language.
    Known,
}

fn color(class: Class) -> Color32 {
    solid(match class {
        Class::Plain => palette::TEXT,
        Class::Comment => Rgb::hex(0x7F8796),
        Class::Text => Rgb::hex(0x6FD3B0),
        Class::Number => palette::SKY,
        Class::Word => Rgb::hex(0xE39BC4),
        Class::Known => Rgb::hex(0xF0C75E),
    })
}

fn colored(text: &str, font: &FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (range, class) in classes(text) {
        job.append(
            &text[range],
            0.0,
            TextFormat::simple(font.clone(), color(class)),
        );
    }
    job
}

const WORDS: [&str; 28] = [
    "let",
    "const",
    "if",
    "else",
    "for",
    "in",
    "while",
    "loop",
    "do",
    "until",
    "fn",
    "return",
    "break",
    "continue",
    "switch",
    "throw",
    "try",
    "catch",
    "true",
    "false",
    "this",
    "private",
    "import",
    "export",
    "as",
    "global",
    "is_def_var",
    "is_def_fn",
];

/// Splits a script into its parts, for the colors. Together they are all of it.
fn classes(text: &str) -> Vec<(Range<usize>, Class)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let while_ = |f: &dyn Fn(char) -> bool| rest.find(|c| !f(c)).unwrap_or(rest.len());
        let (len, class) = if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), Class::Comment)
        } else if rest.starts_with("/*") {
            (comment(rest), Class::Comment)
        } else if matches!(c, '"' | '`' | '\'') {
            (quoted(rest, c), Class::Text)
        } else if c.is_ascii_digit() {
            let n = while_(&|c| c.is_ascii_alphanumeric() || c == '_');
            // Not the dots of 0..5.
            let more = rest[n..].strip_prefix('.').map_or(0, |r| {
                r.find(|c: char| !c.is_ascii_alphanumeric())
                    .unwrap_or(r.len())
            });
            (n + if more > 0 { more + 1 } else { 0 }, Class::Number)
        } else if c.is_alphabetic() || c == '_' {
            let n = while_(&|c| c.is_alphanumeric() || c == '_');
            (n, word(&rest[..n], text[..at].ends_with('.')))
        } else {
            let start = |c: char| c.is_alphanumeric() || "_\"`'/".contains(c);
            // At least this one.
            let n = c.len_utf8();
            (
                n + rest[n..].find(start).unwrap_or(rest.len() - n),
                Class::Plain,
            )
        };
        out.push((at..at + len, class));
        at += len;
    }
    out
}

fn word(word: &str, after_dot: bool) -> Class {
    let named = |list: &[(&str, &str)]| list.iter().any(|(u, _)| u.split('(').next() == Some(word));
    let shape = word
        .strip_prefix('s')
        .is_some_and(|n| n.parse::<usize>().is_ok());
    if WORDS.contains(&word) {
        Class::Word
    } else if after_dot {
        if named(METHODS) {
            Class::Known
        } else {
            Class::Plain
        }
    } else if GROUPS.contains(&word) || shape || word == "frame" || named(FUNCTIONS) {
        Class::Known
    } else {
        Class::Plain
    }
}

/// The length of a comment, which can have others inside.
fn comment(text: &str) -> usize {
    let mut depth = 0;
    let mut at = 0;
    while at < text.len() {
        let rest = &text.as_bytes()[at..];
        if rest.starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if rest.starts_with(b"*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return at;
            }
        } else {
            at += 1;
        }
    }
    text.len()
}

/// The length of a text with its quotes. Only `…` goes on in the next line.
fn quoted(text: &str, quote: char) -> usize {
    let mut chars = text.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        if c == quote {
            return i + 1;
        } else if c == '\\' && quote != '`' {
            chars.next();
        } else if c == '\n' && quote != '`' {
            return i;
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::script::{Shared, run_once};

    #[test]
    fn every_example_runs() {
        for (name, text) in EXAMPLES {
            let start = Document::default();
            let end = run_once(text, start.clone(), 200);
            let end = end.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_ne!(start, end, "{name}");
        }
    }

    #[test]
    fn colors_cover_the_text() {
        let text = "let a = 0..5; // é\n/* a /* b */ c */ look.glow = 1.5e3 + x;\n\"q\\\"é\" `${1}\nü` 'c' s2.remove() ball.look";
        for text in EXAMPLES
            .map(|e| e.1)
            .into_iter()
            .chain([text, "\"open", "/* open", "é/", "\"\\"])
        {
            let mut at = 0;
            for (range, _) in classes(text) {
                assert!(range.start == at && range.end > at, "{range:?} in {text}");
                at = range.end;
            }
            assert_eq!(at, text.len());
        }
        let class = |part: &str| {
            let all = classes(text);
            let found = all.iter().find(|(r, _)| &text[r.clone()] == part);
            found.unwrap_or_else(|| panic!("{part} in {all:?}")).1
        };
        assert_eq!(class("let"), Class::Word);
        assert_eq!(class("0"), Class::Number);
        assert_eq!(class("1.5e3"), Class::Number);
        assert_eq!(class("/* a /* b */ c */"), Class::Comment);
        assert_eq!(class("\"q\\\"é\""), Class::Text);
        assert_eq!(class("`${1}\nü`"), Class::Text);
        assert_eq!(
            [class("look"), class("s2"), class("remove")],
            [Class::Known; 3]
        );
        assert_eq!(class("glow"), Class::Plain);
    }

    #[test]
    fn a_mistake_is_marked_until_you_type() {
        let mut e = Editor::new(Runner::new(Shared::new(Document::default()), false));
        e.load(None, "a\nb".into());
        assert!(!e.modified());
        let trouble = Trouble {
            text: "no".into(),
            line: Some(2),
        };
        e.ran = e.text.clone();
        e.hear(&Event::Trouble(trouble.clone()));
        assert_eq!(e.trouble, Some(trouble.clone()));
        // One in another text says nothing about this one.
        e.load(None, "c".into());
        e.hear(&Event::Trouble(trouble));
        assert_eq!(e.trouble, None);
    }
}
