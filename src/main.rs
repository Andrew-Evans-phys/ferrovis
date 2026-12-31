//! Draws any function f(x, y, z, t) you type on boxes, cylinders and spheres
//! that you can stretch, move, turn and combine. Built on ferrodesic's slicing
//! block.
//!
//! Drag: orbit. Right-drag or Shift-drag: pan. Scroll: zoom. Double-click:
//! reset the camera. Click a shape to select it, and drag its handles to
//! stretch, move or turn it.

mod block;
mod camera;
mod change;
mod command;
mod density;
mod document;
mod draw;
mod dual;
mod editor;
mod export;
mod expr;
mod fade;
mod field;
mod files;
mod fog;
mod handles;
mod mesh;
mod movie;
mod palette;
mod panel;
mod parallel;
#[cfg(test)]
mod reference;
mod scene;
mod script;
mod slicebox;
mod stage;
mod style;
mod surface;
mod terminal;
mod values;
mod vectors;
mod waves;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, PointerButton, Rect, Sense};
use eframe::egui_wgpu::wgpu;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use block::Picture;
use command::Action;
use document::{Document, History};
use editor::{Editor, Next, Wish};
use export::{Export, Order};
use expr::Expr;
use field::EXAMPLES;
use movie::{FORMATS, Format};
use scene::Field;
use script::{Event, Runner, Shared, Trouble};
use slicebox::Handle;
use stage::{StageCallback, StageRenderer};
use terminal::{Ask, Terminal, Tone};
use values::Values;

const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
pub const RUN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
const TERMINAL: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::J);
const PANEL: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::B);
const SCRIPT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::E);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);

/// Drawn by `icon/icon.py`.
fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../icon/icon.png"))
        .expect("icon.png is a PNG")
}

fn main() -> eframe::Result {
    // `cargo run -- "sin(x*y)"` starts with that function.
    let typed = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("Ferrovis")
            .with_icon(icon())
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
            let mut app = App {
                gpu: Some((gpu.device.clone(), gpu.queue.clone())),
                ..Default::default()
            };
            let ctx = cc.egui_ctx.clone();
            app.shared.wake_with(move || ctx.request_repaint());
            if !typed.is_empty() {
                app.text = typed;
                app.text_changed();
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum File {
    Scene,
    Script,
}

/// What you choose for an export. It stays for the next one.
struct Choice {
    name: String,
    format: Format,
    height: u32,
    seconds: f64,
    turn: bool,
    play: bool,
    script: bool,
}

struct App {
    doc: Document,
    /// What scripts see of `doc`, and what they and we last agreed on.
    shared: Arc<Shared>,
    base: Document,
    terminal: Terminal,
    editor: Editor,
    /// Whether the editor and the terminal are shown, under the picture.
    tools: bool,
    /// The scene that an example made, to tell whether you have changed it.
    example: Option<Document>,
    /// Whether the panel on the right is shown.
    panel: bool,
    /// Close without asking.
    quit: bool,
    /// Whether a script was running in the last frame.
    was_running: bool,
    history: History,
    /// What is in the text field, which may not be a function (yet).
    text: String,
    /// What is wrong with `text`. The last function that worked stays drawn.
    error: Option<String>,
    /// The same for the components of the vector field.
    vector_text: [String; 3],
    vector_errors: [Option<String>; 3],

    /// The functions that are drawn, and their ranges.
    values: Values,
    /// The clock of the pulses on streamlines.
    flow: f64,

    /// Where scenes are saved.
    folder: Option<PathBuf>,
    /// The name of the scene, once it has been saved or opened.
    name: Option<String>,
    /// What is being saved, and the name being typed for it.
    saving: Option<(File, String)>,
    /// What to export, whether you are being asked, and the export on its way.
    choice: Choice,
    choosing: bool,
    export: Option<Export>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    /// The size of the picture on screen, in points.
    size: egui::Vec2,
    /// The scene from which the script in the editor started.
    before: Option<Document>,
    /// Something to tell, and for how many seconds more.
    note: Option<(String, f64)>,

    grab: Option<Handle>,
    picture: Picture,
}

impl Default for App {
    fn default() -> Self {
        let doc = Document::default();
        let mut app = App {
            text: doc.f.clone(),
            error: None,
            vector_text: doc.field.clone(),
            vector_errors: [const { None }; 3],
            values: Values::new(&doc),
            flow: 0.0,
            folder: files::folder(),
            name: None,
            saving: None,
            choice: Choice {
                name: String::new(),
                format: FORMATS[0],
                height: 720,
                seconds: 6.0,
                turn: false,
                play: true,
                script: false,
            },
            choosing: false,
            export: None,
            gpu: None,
            size: egui::vec2(16.0, 9.0),
            before: None,
            note: None,
            grab: None,
            picture: Picture::default(),
            history: History::new(doc.clone()),
            terminal: Terminal::new(Runner::new(Shared::new(doc.clone()), true)),
            shared: Shared::new(doc.clone()),
            base: doc.clone(),
            editor: Editor::new(Runner::new(Shared::new(doc.clone()), false)),
            tools: false,
            example: None,
            panel: true,
            quit: false,
            was_running: false,
            doc,
        };
        app.refresh();
        app.history = History::new(app.doc.clone());
        app.base = app.doc.clone();
        app.shared = Shared::new(app.doc.clone());
        app.terminal = Terminal::new(Runner::new(app.shared.clone(), true));
        app.editor = Editor::new(Runner::new(app.shared.clone(), false));
        app
    }
}

/// What the terminal says about the editor's script has the line in it.
fn in_line(event: Event) -> Event {
    match event {
        Event::Trouble(Trouble {
            text,
            line: Some(n),
        }) => Event::Trouble(Trouble {
            text: format!("Line {n}: {text}"),
            line: Some(n),
        }),
        other => other,
    }
}

/// A window in the middle that asks something.
fn dialog(title: &str) -> egui::Window<'_> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self) {
        if let Some(export) = &self.export {
            export.abandon();
        }
    }
}

impl App {
    fn show(&mut self, ui: &mut egui::Ui) {
        self.hear_scripts(ui.ctx());
        self.shortcuts(ui);
        egui::Panel::top("controls").show(ui, |ui| self.controls(ui));
        if self.panel {
            egui::Panel::right("shapes")
                .resizable(false)
                .exact_size(276.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.add_space(6.0);
                        panel::shown(ui, &mut self.doc);
                        ui.separator();
                        panel::shapes(ui, &mut self.doc);
                        if self.doc.vectors.on {
                            ui.separator();
                            panel::vectors(ui, &mut self.doc, self.values.strength.max);
                        }
                        ui.separator();
                        panel::appearance(ui, &mut self.doc);
                        ui.add_space(8.0);
                    });
                });
        }
        if self.tools {
            egui::Panel::bottom("tools")
                .resizable(true)
                .default_size(230.0)
                .size_range(90.0..=600.0)
                .show(ui, |ui| self.tools(ui));
        }
        self.editor.focused &= self.tools;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
            .show(ui, |ui| self.stage(ui));
        self.save_window(ui.ctx());
        self.export_window(ui.ctx());
        self.export_progress(ui.ctx());
        self.closing(ui.ctx());
        // A drag or some typing is one step, once it is over. So is a script.
        let busy = ui.input(|i| i.pointer.any_down()) || ui.ctx().egui_wants_keyboard_input();
        if !busy && !self.running() {
            self.settle();
        }
        self.sync();
        self.shared.frame_drawn();
    }

    fn running(&self) -> bool {
        self.terminal.runner.running() || self.editor.runner.running()
    }

    /// Makes a step of what you did, and tells the commands for it.
    fn settle(&mut self) {
        let Some(before) = self.history.settle(&self.doc) else {
            return;
        };
        let all = change::describe(before, &self.doc);
        const MOST: usize = 12;
        for command in all.iter().take(MOST) {
            self.terminal.say(Tone::Quiet, &terminal::readable(command));
        }
        if all.len() > MOST {
            let more = format!("// and {} more", all.len() - MOST);
            self.terminal.say(Tone::Quiet, &more);
        }
    }

    /// Brings together what you and scripts have changed.
    fn sync(&mut self) {
        let (f, field) = (self.doc.f.clone(), self.doc.field.clone());
        let chosen = |d: &Document| d.parts.get(d.selected).map(|p| p.id);
        let shape = chosen(&self.doc);
        self.shared.exchange(&mut self.base, &mut self.doc);
        // Leaves alone what you are typing, unless it is out of date.
        if self.doc.f != f {
            self.text = self.doc.f.clone();
            self.error = None;
        }
        for (k, old) in field.iter().enumerate() {
            if self.doc.field[k] != *old {
                self.vector_text[k] = self.doc.field[k].clone();
                self.vector_errors[k] = None;
            }
        }
        if chosen(&self.doc) != shape {
            self.grab = None;
        }
        self.refresh();
    }

    fn hear_scripts(&mut self, ctx: &egui::Context) {
        // First hear that it is done, then get what it did.
        for event in self.terminal.runner.events() {
            self.terminal.hear(&event);
        }
        for event in self.editor.runner.events() {
            self.editor.hear(&event);
            self.terminal.hear(&in_line(event));
        }
        self.sync();
        let running = self.running();
        if self.was_running && !running {
            // The commands for this were in the script.
            self.history.settle(&self.doc);
            if self.editor.ran_example() {
                self.example = Some(self.doc.clone());
            }
        }
        self.was_running = running;
        if running {
            // Also if it only prints.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Stops scripts and keeps what they have done. Returns whether any ran.
    fn halt(&mut self) -> bool {
        let stopped = self.terminal.runner.stop() | self.editor.runner.stop();
        self.sync();
        if stopped {
            self.history.settle(&self.doc);
        }
        self.was_running = false;
        stopped
    }

    fn terminal(&mut self, ui: &mut egui::Ui) {
        let folder = self.folder.as_deref();
        if let Some(line) = self.terminal.show(ui, &self.doc, folder) {
            self.obey(&line);
        }
    }

    /// Does what a line in the terminal asks for.
    fn obey(&mut self, line: &str) {
        let ask = match terminal::understand(line) {
            Ok(ask) => ask,
            Err(e) => return self.terminal.say(Tone::Trouble, &e),
        };
        let done = match ask {
            Ask::Script(text) => {
                let library = self.before_running();
                self.terminal.runner.run(text, library);
                Ok(String::new())
            }
            Ask::Help(about) => Ok(terminal::help(&about)),
            Ask::Show(what) => terminal::settings(&what, &self.doc),
            Ask::Undo if self.undo() => Ok(String::new()),
            Ask::Undo => Err("There is nothing to undo".into()),
            Ask::Redo if self.redo() => Ok(String::new()),
            Ask::Redo => Err("There is nothing to redo".into()),
            Ask::New => {
                self.new_scene();
                Ok(String::new())
            }
            Ask::Open(name) => self.open(&name).map(|_| format!("Opened {name}")),
            Ask::Save(name) => self.save_from_terminal(name),
            Ask::Export(name) => {
                self.ask_export(name);
                Ok(String::new())
            }
            Ask::Stop if self.halt() => Ok("Stopped".into()),
            Ask::Stop => Err("Nothing is running".into()),
            Ask::Files => Ok(self.list_files()),
            Ask::Clear => {
                self.terminal.clear();
                Ok(String::new())
            }
            Ask::Edit(name) => {
                self.tools = true;
                if !name.is_empty() {
                    self.ask_or_do(Next::Open(name));
                }
                Ok(String::new())
            }
            Ask::Run(name) if name.is_empty() => {
                self.run_script(self.editor.text.clone());
                Ok(String::new())
            }
            Ask::Run(name) => (self.script_folder())
                .and_then(|f| files::load(&f, &name))
                .map(|text| self.run_script(text))
                .map(|_| String::new()),
        };
        match done {
            Ok(text) => self.terminal.say(Tone::Plain, &text),
            Err(e) => self.terminal.say(Tone::Trouble, &e),
        }
    }

    /// Before a script changes things, what you did becomes a step. Gives the
    /// functions it can use.
    fn before_running(&mut self) -> Vec<String> {
        if !self.running() {
            self.settle();
        }
        self.sync();
        self.was_running = true;
        files::library(self.folder.as_deref())
    }

    fn run_script(&mut self, text: String) {
        self.editor.runner.stop();
        let library = self.before_running();
        self.before = Some(self.doc.clone());
        self.editor.run(text, library);
    }

    fn script_folder(&self) -> Result<PathBuf, String> {
        let folder = self.folder.as_deref();
        folder
            .map(files::scripts)
            .ok_or_else(|| "There is no home folder".into())
    }

    /// The editor and the terminal side by side, with a border to drag.
    fn tools(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        egui::Panel::right("terminal")
            .resizable(true)
            .default_size(0.42 * width)
            .size_range(150.0..=(width - 200.0).max(150.0))
            .show(ui, |ui| self.terminal(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.script(ui));
    }

    fn script(&mut self, ui: &mut egui::Ui) {
        let folder = self.folder.clone();
        let scripts = || files::list_scripts(folder.as_deref());
        match self.editor.show(ui, scripts) {
            Some(Wish::Run) => self.run_script(self.editor.text.clone()),
            Some(Wish::Stop) => {
                self.halt();
            }
            Some(Wish::Save) => self.save_script(),
            Some(Wish::SaveAs) => self.saving = Some((File::Script, String::new())),
            Some(Wish::Next(next)) => self.ask_or_do(next),
            None => {}
        }
    }

    fn save_script(&mut self) {
        match self.editor.name.clone() {
            Some(name) => self.save_as(File::Script, &name),
            None => self.saving = Some((File::Script, String::new())),
        }
    }

    /// Asks first if your script has changes that would be lost.
    fn ask_or_do(&mut self, next: Next) {
        if self.editor.modified() {
            self.editor.asking = Some(next);
        } else {
            self.go_on(next);
        }
    }

    fn go_on(&mut self, next: Next) {
        match next {
            Next::New => self.editor.load(None, String::new()),
            Next::Open(name) => {
                let text = self.script_folder().and_then(|f| files::load(&f, &name));
                match text {
                    Ok(text) => self.editor.load(Some(name), text),
                    Err(e) => self.tell(e),
                }
            }
            Next::Example(i) => {
                let text = editor::EXAMPLES[i].1;
                self.editor.load(None, text.into());
                self.run_script(text.into());
            }
            Next::Scene => {
                // What still runs would go on changing it.
                self.halt();
                self.editor.load(None, files::as_script(&self.doc));
                self.tools = true;
                self.editor.focus = true;
            }
            Next::Quit => self.quit = true,
        }
    }

    /// Asks before changes to your script are lost, also when you close the
    /// window.
    fn closing(&mut self, ctx: &egui::Context) {
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && !self.quit && self.editor.modified() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.editor.asking = Some(Next::Quit);
        }
        let Some(next) = self.editor.asking.clone() else {
            return;
        };
        let (mut discard, mut cancel) = (false, false);
        dialog("Your script has changes").show(ctx, |ui| {
            ui.label("They are not saved. Discard them?");
            ui.horizontal(|ui| {
                discard = ui.button("Discard").clicked();
                cancel = ui.button("Cancel").clicked();
            });
            cancel |= ui.input(|i| i.key_pressed(Key::Escape));
        });
        if discard || cancel {
            self.editor.asking = None;
        }
        if discard {
            self.go_on(next);
        }
        if self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn list_files(&self) -> String {
        let folder = self.folder.as_deref();
        let row = |what: &str, names: Vec<String>| match names[..] {
            [] => format!("{what}: none yet"),
            _ => format!("{what}: {}", names.join(", ")),
        };
        let scenes = row("Scenes", folder.map(files::list).unwrap_or_default());
        let scripts = row("Scripts", files::list_scripts(folder));
        format!("{scenes}\n{scripts}")
    }

    fn save_from_terminal(&mut self, name: String) -> Result<String, String> {
        if name.is_empty() || self.name.as_ref() == Some(&name) {
            self.save();
            return Ok(String::new());
        }
        if (self.folder.as_deref()).is_some_and(|f| files::exists(f, &name)) {
            // Replacing takes a click.
            self.saving = Some((File::Scene, name));
            return Ok(String::new());
        }
        self.save_as(File::Scene, &name);
        Ok(String::new())
    }

    /// Undo, redo and save. While you type, undo is the text field's own.
    fn shortcuts(&mut self, ui: &egui::Ui) {
        if ui.input_mut(|i| i.consume_shortcut(&PANEL)) {
            self.panel = !self.panel;
        }
        if ui.input_mut(|i| i.consume_shortcut(&TERMINAL)) {
            self.toggle_tools();
        }
        if ui.input_mut(|i| i.consume_shortcut(&SCRIPT)) {
            self.ask_or_do(Next::Scene);
        }
        if self.tools && ui.input_mut(|i| i.consume_shortcut(&RUN)) {
            self.run_script(self.editor.text.clone());
        }
        if ui.input_mut(|i| i.consume_shortcut(&SAVE)) {
            if self.editor.focused {
                self.save_script();
            } else {
                self.save();
            }
        }
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        // Redo first: undo is the same without Shift.
        if ui.input_mut(|i| i.consume_shortcut(&REDO)) {
            self.redo();
        } else if ui.input_mut(|i| i.consume_shortcut(&UNDO)) {
            self.undo();
        }
    }

    fn toggle_tools(&mut self) {
        self.tools = !self.tools;
        self.terminal.focus = self.tools;
    }

    /// Undo also stops a script, and takes back all that it did.
    fn undo(&mut self) -> bool {
        self.halt();
        let done = self.history.undo(&mut self.doc);
        if done {
            self.replaced();
        }
        done
    }

    fn redo(&mut self) -> bool {
        self.halt();
        let done = self.history.redo(&mut self.doc);
        if done {
            self.replaced();
        }
        done
    }

    fn new_scene(&mut self) {
        self.halt();
        self.settle();
        self.doc = Document::default();
        self.before = None;
        self.name = None;
        self.replaced();
        self.history.settle(&self.doc);
    }

    /// After something other than typing has changed the functions.
    fn replaced(&mut self) {
        self.text = self.doc.f.clone();
        self.vector_text = self.doc.field.clone();
        self.error = None;
        self.vector_errors = [const { None }; 3];
        self.grab = None;
        self.refresh();
    }

    /// Reads the text field again after an edit.
    fn text_changed(&mut self) {
        self.error = Expr::parse(&self.text).err().map(|e| e.0);
        if self.error.is_none() {
            self.doc.f = self.text.clone();
        }
        self.refresh();
    }

    /// The same for component `k` of the vector field.
    fn vector_changed(&mut self, k: usize) {
        self.vector_errors[k] = Expr::parse(&self.vector_text[k]).err().map(|e| e.0);
        if self.vector_errors[k].is_none() {
            self.doc.field[k] = self.vector_text[k].clone();
        }
        self.refresh();
    }

    /// Brings the functions and ranges up to date with the document.
    fn refresh(&mut self) {
        self.values.refresh(&mut self.doc);
    }

    /// Shows an example. It takes the place of what is shown: only you switch on
    /// both the function and the field, and then both stay.
    fn pick_function(&mut self, text: &str) {
        self.leave_example();
        self.text = text.into();
        self.doc.auto_range = true;
        let v = &self.doc.vectors;
        // The gradient alone shows f too, in its way.
        if v.on && v.source.is_typed() && !self.doc.shows_function() {
            self.doc.show_only(true, false);
        }
        self.text_changed();
    }

    fn tell(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), 4.0));
    }

    /// Saves under the name it has, or asks for one.
    fn save(&mut self) {
        match self.name.clone() {
            Some(name) => self.save_as(File::Scene, &name),
            None => self.saving = Some((File::Scene, String::new())),
        }
    }

    fn folder_of(&self, what: File) -> Option<PathBuf> {
        let folder = self.folder.clone()?;
        Some(match what {
            File::Scene => folder,
            File::Script => files::scripts(&folder),
        })
    }

    fn save_as(&mut self, what: File, name: &str) {
        let Some(folder) = self.folder_of(what) else {
            return self.tell("There is no home folder to save in");
        };
        let saved = match what {
            File::Scene => files::save(&folder, name, &self.doc),
            File::Script => files::store(&folder, name, &self.editor.text),
        };
        match saved {
            Ok(path) => {
                self.tell(format!("Saved as {}", path.display()));
                self.saving = None;
                if what == File::Scene {
                    self.name = Some(name.into());
                } else {
                    self.editor.name = Some(name.into());
                    self.editor.saved = self.editor.text.clone();
                }
            }
            Err(e) => self.tell(e),
        }
    }

    fn open(&mut self, name: &str) -> Result<(), String> {
        let folder = self.folder.clone().ok_or("There is no home folder")?;
        let doc = files::open(&folder, name)?;
        self.show_scene(doc);
        self.name = Some(name.into());
        Ok(())
    }

    /// Puts a scene in the place of this one, as one step to undo.
    fn show_scene(&mut self, doc: Document) {
        self.halt();
        self.settle();
        self.doc = doc;
        self.before = None;
        self.replaced();
        self.history.settle(&self.doc);
    }

    /// Shows an example that is a whole scene, seen from where you are.
    fn pick_scene(&mut self, text: &str) {
        let doc = files::read(text).expect("the examples are tested");
        self.show_scene(Document {
            camera: self.doc.camera,
            ..doc
        });
        // Saving must not put it in place of the scene that was open.
        self.name = None;
        self.example = Some(self.doc.clone());
    }

    /// The next example is not to be seen with the shapes and the look of the last
    /// one, unless you have made them yours.
    fn leave_example(&mut self) {
        let running = self.editor.runner.running() && self.editor.ran_example();
        let as_it_was = self.example.as_ref().is_some_and(|e| {
            *e == Document {
                camera: e.camera,
                t: e.t,
                playing: e.playing,
                selected: e.selected,
                range: e.range,
                ..self.doc.clone()
            }
        });
        if running || as_it_was {
            let camera = self.doc.camera;
            self.show_scene(Document {
                camera,
                ..Document::default()
            });
            self.name = None;
        }
        self.example = None;
    }

    fn save_window(&mut self, ctx: &egui::Context) {
        let Some((what, mut name)) = self.saving.clone() else {
            return;
        };
        let Some(folder) = self.folder_of(what) else {
            self.saving = None;
            return;
        };
        let noun = if what == File::Scene {
            "scene"
        } else {
            "script"
        };
        let (mut save, mut cancel) = (false, false);
        dialog(&format!("Save {noun}")).show(ctx, |ui| {
            let field = ui.add(egui::TextEdit::singleline(&mut name).hint_text("Name"));
            // Ready to type when it opens.
            if self.saving.as_ref().is_some_and(|(_, n)| n.is_empty()) && name.is_empty() {
                field.request_focus();
            }
            let there = files::exists(&folder, name.trim());
            if there {
                ui.weak(format!("This replaces the {noun} of that name."));
            }
            ui.horizontal(|ui| {
                save = ui.button(if there { "Replace" } else { "Save" }).clicked();
                cancel = ui.button("Cancel").clicked();
            });
            let (enter, escape) =
                ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
            // Replacing takes a click.
            save |= enter && !there;
            cancel |= escape;
        });
        self.saving = (!cancel).then(|| (what, name.clone()));
        if save {
            self.save_as(what, name.trim());
        }
    }

    /// Opens the window for an export, with what makes sense for this scene.
    fn ask_export(&mut self, name: String) {
        if self.export.is_some() {
            return self.tell("One export at a time");
        }
        let timed = self.values.content.uses_time(&self.doc.vectors);
        let c = &mut self.choice;
        c.script = self.editor.runner.running();
        // Something has to move.
        c.turn = !c.script && !timed && !self.doc.vectors.flows();
        c.play = timed;
        let named = || self.name.clone().unwrap_or_else(|| "Untitled".into());
        c.name = if name.is_empty() { named() } else { name };
        self.choosing = true;
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        if !self.choosing {
            return;
        }
        let Some(folder) = self.folder.clone() else {
            self.choosing = false;
            return self.tell("There is no home folder to export to");
        };
        let timed = self.values.content.uses_time(&self.doc.vectors);
        let script = !self.editor.text.trim().is_empty();
        let c = &mut self.choice;
        let (mut export, mut cancel) = (false, false);
        dialog("Export").show(ctx, |ui| {
            egui::Grid::new("export").num_columns(2).show(ui, |ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(200.0));
                ui.end_row();
                if FORMATS.len() > 1 {
                    ui.label("Format");
                    ui.horizontal(|ui| {
                        for &f in FORMATS {
                            ui.selectable_value(&mut c.format, f, f.ending().to_uppercase());
                        }
                    });
                    ui.end_row();
                }
                ui.label("Height");
                ui.horizontal(|ui| {
                    for h in [480, 720, 1080] {
                        ui.selectable_value(&mut c.height, h, h.to_string());
                    }
                });
                ui.end_row();
                ui.label("Length");
                let length = egui::DragValue::new(&mut c.seconds).range(0.5..=60.0);
                ui.add(length.speed(0.1).max_decimals(1).suffix(" s"));
                ui.end_row();
            });
            ui.checkbox(&mut c.turn, "Turn around the scene once");
            if script {
                ui.checkbox(&mut c.script, "Run the script from its start")
                    .on_hover_text("The one in the editor");
            }
            if timed && !(script && c.script) {
                ui.checkbox(&mut c.play, "Let time run");
            }
            let path = files::export(&folder, c.name.trim(), c.format.ending());
            match &path {
                Ok(p) if p.exists() => ui.weak("This replaces the file of that name."),
                Ok(_) => ui.weak("Goes into the folder Ferrovis/Exports."),
                Err(e) => ui.weak(e),
            };
            ui.horizontal(|ui| {
                let there = path.as_ref().is_ok_and(|p| p.exists());
                let button = egui::Button::new(if there { "Replace" } else { "Export" });
                export = ui.add_enabled(path.is_ok(), button).clicked();
                cancel = ui.button("Cancel").clicked();
            });
            cancel |= ui.input(|i| i.key_pressed(Key::Escape));
        });
        self.choosing = !(export || cancel);
        if export {
            self.start_export(ctx, &folder);
        }
    }

    fn start_export(&mut self, ctx: &egui::Context, folder: &std::path::Path) {
        let c = &self.choice;
        let Ok(path) = files::export(folder, c.name.trim(), c.format.ending()) else {
            return;
        };
        let Some(gpu) = self.gpu.clone() else {
            return;
        };
        let script = c.script && !self.editor.text.trim().is_empty();
        let order = Order {
            doc: self.export_from(script),
            script: script.then(|| {
                let library = files::library(self.folder.as_deref());
                (self.editor.text.clone(), library)
            }),
            path,
            format: c.format,
            view: self.size,
            height: c.height,
            seconds: c.seconds,
            turn: c.turn,
            play: c.play,
        };
        let ctx = ctx.clone();
        self.export = Some(Export::start(order, gpu, move || ctx.request_repaint()));
    }

    /// The scene on screen. Or, for a script that has changed it, the one from
    /// which that started, seen from where you are now.
    fn export_from(&self, script: bool) -> Document {
        match &self.before {
            Some(before) if script && self.editor.ran_this() => Document {
                camera: self.doc.camera,
                ..before.clone()
            },
            _ => self.doc.clone(),
        }
    }

    /// How far the export is, over the picture.
    fn export_progress(&mut self, ctx: &egui::Context) {
        let Some(export) = &self.export else {
            return;
        };
        if let Some(result) = export.result() {
            let path = export.path.display().to_string();
            self.export = None;
            match result {
                Ok(()) => {
                    let text = format!("Exported to {path}");
                    self.terminal.say(Tone::Plain, &text);
                    self.tell(text);
                }
                Err(e) => {
                    self.terminal.say(Tone::Trouble, &e);
                    self.tell(e);
                }
            }
            return;
        }
        egui::Window::new("Exporting")
            .title_bar(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -16.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let done = export.progress();
                    let text = if done < 1.0 { "Exporting" } else { "Finishing" };
                    let bar = egui::ProgressBar::new(done).desired_width(220.0);
                    ui.add(bar.text(text));
                    if ui.button("Cancel").clicked() {
                        export.cancel();
                    }
                });
            });
    }

    fn scene_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Scene", |ui| {
            if ui.button("New").clicked() {
                self.new_scene();
                self.terminal.say(Tone::Quiet, "new");
            }
            let save = egui::Button::new("Save").shortcut_text(ui.ctx().format_shortcut(&SAVE));
            if ui.add(save).clicked() {
                self.save();
            }
            if ui.button("Save as…").clicked() {
                self.saving = Some((File::Scene, String::new()));
            }
            let export = egui::Button::new("Export…");
            if ui.add_enabled(self.export.is_none(), export).clicked() {
                self.ask_export(String::new());
            }
            let script = egui::Button::new("Edit as script")
                .shortcut_text(ui.ctx().format_shortcut(&SCRIPT));
            if ui.add(script).clicked() {
                self.ask_or_do(Next::Scene);
            }
            ui.separator();
            let undo = egui::Button::new("Undo").shortcut_text(ui.ctx().format_shortcut(&UNDO));
            if ui.add_enabled(self.history.can_undo(), undo).clicked() {
                self.undo();
            }
            let redo = egui::Button::new("Redo").shortcut_text(ui.ctx().format_shortcut(&REDO));
            if ui.add_enabled(self.history.can_redo(), redo).clicked() {
                self.redo();
            }
            let names = self.folder.as_deref().map(files::list).unwrap_or_default();
            if !names.is_empty() {
                ui.separator();
                ui.weak("Open");
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for name in names {
                            let now = self.name.as_ref() == Some(&name);
                            if ui.selectable_label(now, &name).clicked() {
                                match self.open(&name) {
                                    Ok(()) => {
                                        let line = format!("open {name}");
                                        self.terminal.say(Tone::Quiet, &line);
                                    }
                                    Err(e) => self.tell(e),
                                }
                                ui.close();
                            }
                        }
                    });
            }
        });
    }

    fn examples(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Examples", |ui| {
            // As wide as the names are, or the last column gets what is left.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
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
                // Waves, vector fields, and the rest.
                let (waves, others) = files::EXAMPLES.split_at(2);
                let (fields, others) = others.split_at(3);
                for column in [waves, fields, others] {
                    ui.vertical(|ui| {
                        for (about, scenes) in column {
                            ui.weak(*about);
                            for (name, text) in *scenes {
                                if ui.selectable_label(false, *name).clicked() {
                                    self.pick_scene(text);
                                    ui.close();
                                }
                            }
                            ui.add_space(6.0);
                        }
                    });
                    ui.separator();
                }
                ui.vertical(|ui| {
                    ui.weak("Scripts");
                    for (i, (name, _)) in editor::EXAMPLES.iter().enumerate() {
                        if ui.selectable_label(false, *name).clicked() {
                            self.tools = true;
                            self.ask_or_do(Next::Example(i));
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
             min(a, b) max mod atan2 pow\n\
             ylm(l, m) hydrogen(n, l, m, a)";
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            self.scene_menu(ui);
            self.examples(ui);
            let keys = ui.ctx().format_shortcut(&TERMINAL);
            let help = format!("Write scripts and type commands ({keys})");
            let button = ui.selectable_label(self.tools, "Scripting");
            if button.on_hover_text(help).clicked() {
                self.toggle_tools();
            }
            let keys = ui.ctx().format_shortcut(&PANEL);
            let button = ui.selectable_label(self.panel, "Panel");
            if button
                .on_hover_text(format!("Shapes and appearance ({keys})"))
                .clicked()
            {
                self.panel = !self.panel;
            }
            ui.label("f =");
            let timed = self.values.content.uses_time(&self.doc.vectors);
            let room = if timed { 190.0 } else { 0.0 };
            let field = egui::TextEdit::singleline(&mut self.text)
                .id_salt("function")
                .font(egui::TextStyle::Monospace)
                .desired_width(ui.available_width() - room);
            if ui.add(field).on_hover_text(HINT).changed() {
                self.text_changed();
            }
            if timed {
                let name = if self.doc.playing { "Pause" } else { "Play" };
                if ui.button(name).clicked() {
                    self.doc.playing = !self.doc.playing;
                }
                let t = egui::DragValue::new(&mut self.doc.t);
                ui.add(t.speed(0.02).max_decimals(2).prefix("t = "));
                if ui.button("Reset").clicked() {
                    self.doc.t = 0.0;
                }
            }
        });
        let v = &self.doc.vectors;
        if v.on && v.source.is_typed() {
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
        let v = &self.doc.vectors;
        let typed = v.on && v.source.is_typed();
        let mut errors = self.vector_errors.iter().flatten();
        self.error.as_ref().or(errors.next().filter(|_| typed))
    }

    fn interact(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
        let view = &mut self.doc;
        if response.double_clicked() {
            let _ = Action::ResetCamera.apply(view);
            return;
        }
        let size = [rect.width() as f64, rect.height() as f64];
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            let at = [(p.x - rect.left()) as f64, (p.y - rect.top()) as f64];
            let ray = view.camera.ray(at, size);
            if let Some(i) = Field::new(&view.parts).pick(view.camera.eye(), ray) {
                view.selected = i;
            }
        }
        let shape = &mut view.parts[view.selected].shape;
        let shift = ui.input(|i| i.modifiers.shift);
        let d = response.drag_delta();
        if !view.handles {
            self.grab = None;
        } else if response.drag_started_by(PointerButton::Primary) && !shift {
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
        self.refresh();
        let passed = ui.input(|i| i.stable_dt).min(0.1) as f64;
        let v = &self.doc.vectors;
        if self.doc.playing && self.values.content.uses_time(v) {
            self.doc.t += passed;
            ui.ctx().request_repaint();
        }
        if v.flows() {
            self.flow += passed;
            ui.ctx().request_repaint();
        }

        self.size = rect.size();
        let ppp = ui.ctx().pixels_per_point();
        let (size, seconds) = (rect.size(), passed as f32);
        let d = &self.doc;
        let view = self.values.view(d, self.flow);
        let mesh = (self.picture).update(&view, size, ppp, &self.values.content, seconds);
        if self.picture.moving {
            ui.ctx().request_repaint();
        }

        let painter = ui.painter().with_clip_rect(rect);
        painter.add(StageCallback::new(0, mesh, rect, ppp, view.style.glow).shape(rect));
        // Handles and labels go on after the stage, so they stay crisp.
        let shape = &view.parts[self.doc.selected].shape;
        if d.handles {
            if view.parts.len() > 1 {
                handles::guide(&view.camera, shape, &painter, rect);
            }
            handles::paint(&view.camera, shape, self.grab, &painter, rect);
        }
        // Over the picture, so that nothing moves while you type.
        let corner = rect.left_top() + egui::vec2(12.0, 10.0);
        let font = egui::FontId::proportional(14.0);
        if let Some(e) = self.mistake() {
            let color = draw::solid(palette::VERMILLION);
            painter.text(corner, egui::Align2::LEFT_TOP, e, font, color);
        } else if let Some((text, left)) = &mut self.note {
            let color = draw::solid(palette::TEXT);
            painter.text(corner, egui::Align2::LEFT_TOP, text, font, color);
            *left -= passed;
            ui.ctx().request_repaint();
        } else if let Some(text) = self.values.zero {
            let color = ui.visuals().weak_text_color();
            painter.text(corner, egui::Align2::LEFT_TOP, text, font, color);
        }
        self.note.take_if(|(_, left)| *left <= 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Part;
    use crate::slicebox::{Preset, REACH};
    use crate::values::moments;
    use crate::vectors::{Shown, Source};

    impl App {
        fn type_field(&mut self, text: [&str; 3]) {
            self.vector_text = text.map(String::from);
            if !self.doc.vectors.on {
                self.doc.show_only(false, true);
            }
            (0..3).for_each(|k| self.vector_changed(k));
        }
    }

    #[test]
    fn the_icon_is_square_with_empty_corners() {
        let icon = icon();
        assert_eq!((icon.width, icon.height), (512, 512));
        // macOS adds the color of clear pixels to what is behind them.
        let mut clear = icon.rgba.chunks(4).filter(|p| p[3] == 0).peekable();
        assert!(clear.peek().is_some());
        assert!(clear.all(|p| p == [0; 4]));
    }

    #[test]
    fn every_example_is_a_function_with_a_range() {
        for (name, text) in EXAMPLES {
            let mut app = App {
                text: text.into(),
                ..Default::default()
            };
            app.text_changed();
            assert_eq!(app.error, None, "{name}");
            let value = app.values.content.function.eval([1.0, 2.0, 3.0], 0.5);
            assert!(value.is_finite(), "{name}");
            assert!(app.doc.range > 0.1, "{name}");
        }
    }

    #[test]
    fn a_mistake_keeps_the_last_picture() {
        let mut app = App::default();
        let before = app.doc.clone();
        app.text = "sin(".into();
        app.text_changed();
        assert!(app.error.is_some());
        assert_eq!(app.doc, before);
        app.text = "7x/11".into();
        app.text_changed();
        assert!(app.error.is_none());
        assert_ne!(app.doc, before);
        assert!((app.doc.range - 6.7).abs() < 0.1);
        // A range set by hand survives an edit.
        app.doc.auto_range = false;
        app.doc.range = 2.0;
        app.text = "100x".into();
        app.text_changed();
        assert_eq!(app.doc.range, 2.0);
    }

    #[test]
    fn vector_components_are_read_one_by_one() {
        let mut app = App::default();
        app.doc.vectors.on = true;
        app.vector_text = ["3".into(), "4 +".into(), "0".into()];
        (0..3).for_each(|k| app.vector_changed(k));
        assert!(app.vector_errors[1].is_some() && app.vector_errors[0].is_none());
        app.vector_text[1] = "4".into();
        app.vector_changed(1);
        assert!(app.vector_errors[1].is_none());
        assert_eq!(app.values.strength.max, 5.0);
        // The surface can show the field instead of f.
        app.doc.vectors.shown = Shown::Strength;
        app.refresh();
        assert_eq!(app.doc.range, 5.0);
        app.doc.vectors.on = false;
        app.refresh();
        assert_ne!(app.doc.range, 5.0);
    }

    /// Drags every spot on a line through the picture, handles and all.
    #[test]
    fn hidden_handles_cannot_be_dragged() {
        for shown in [true, false] {
            let ctx = egui::Context::default();
            let mut app = App {
                folder: None,
                ..Default::default()
            };
            app.doc.handles = shown;
            let (parts, camera) = (app.doc.parts.clone(), app.doc.camera);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0));
            // Where one is: the middle of the picture is that of the view.
            let stage = Rect::from_min_max(egui::pos2(0.0, 36.0), egui::pos2(624.0, 900.0));
            let mut spots = Vec::new();
            for x in (8..620).step_by(12) {
                for y in (40..896).step_by(12) {
                    let p = egui::pos2(x as f32, y as f32);
                    if handles::at(&camera, &parts[0].shape, p, stage).is_some() {
                        spots.push(p);
                    }
                }
            }
            assert!(!spots.is_empty());
            for p in spots {
                app.doc.camera = camera;
                let to = p + egui::vec2(25.0, 25.0);
                for event in [
                    egui::Event::PointerMoved(p),
                    button(p, true),
                    egui::Event::PointerMoved(to),
                    button(to, false),
                ] {
                    let input = egui::RawInput {
                        screen_rect: Some(rect),
                        events: vec![event],
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| app.show(ui));
                    output.textures_delta.clear();
                }
            }
            assert_eq!(app.doc.parts != parts, shown);
        }
    }

    #[test]
    fn fields_without_a_curl() {
        let mut app = App::default();
        app.type_field(["x", "y", "z"]);
        assert_eq!(app.values.zero, None);
        app.doc.vectors.source = Source::Curl;
        app.refresh();
        assert_eq!(app.values.zero, Some("The curl is 0 everywhere"));
        // Mistakes in a field count while its curl is shown.
        app.type_field(["-y", "x", "0"]);
        assert_eq!(app.doc.vectors.source, Source::Curl);
        assert_eq!(
            (app.values.zero, app.values.strength.max.round()),
            (None, 2.0)
        );
        app.vector_text[0] = "sin(".into();
        app.vector_changed(0);
        assert!(app.mistake().is_some());
        app.type_field(["-y", "x", "0"]);
        app.doc.vectors.shown = Shown::Divergence;
        app.refresh();
        assert_eq!(app.values.zero, Some("The divergence is 0 everywhere"));
    }

    #[test]
    fn examples_show_what_was_picked() {
        let mut app = App::default();
        let shown = |app: &App| (app.doc.shows_function(), app.doc.vectors.on);
        let f = EXAMPLES[3].1;
        // One takes the place of the other, however often.
        for _ in 0..3 {
            let (_, field) = files::EXAMPLES[4].1[0];
            app.pick_scene(field);
            assert_eq!(shown(&app), (false, true));
            app.pick_function(f);
            assert_eq!(shown(&app), (true, false));
        }
        // Both only if you say so, and then both stay.
        app.doc.show_only(true, true);
        app.pick_function(f);
        assert_eq!(shown(&app), (true, true));
        // The gradient follows f, alone or with it.
        app.doc.vectors.source = Source::Gradient;
        app.pick_function(EXAMPLES[1].1);
        assert_eq!(shown(&app), (true, true));
        app.doc.show_only(false, true);
        app.pick_function(f);
        assert_eq!(shown(&app), (false, true));
        assert_eq!(app.doc.vectors.source, Source::Gradient);
        // Never neither.
        app.doc.show_only(false, false);
        assert_eq!(shown(&app), (true, false));
        app.doc.show_only(false, false);
        assert_eq!(shown(&app), (false, true));
        assert!(app.mistake().is_none());
    }

    #[test]
    fn example_scenes_show_something() {
        for (name, text) in files::EXAMPLES.into_iter().flat_map(|e| e.1) {
            let mut app = App {
                name: Some("mine".into()),
                ..Default::default()
            };
            app.doc.camera.yaw = 0.5;
            let before = app.doc.clone();
            app.pick_scene(text);
            assert!(app.mistake().is_none() && app.name.is_none(), "{name}");
            assert_eq!(app.doc.camera, before.camera);
            let (d, times) = (&app.doc, moments(&app.values.content, &app.doc.vectors));
            assert_eq!(d.playing, times.len() > 1, "{name}");
            let f = |p, t| app.values.content.function.eval(p, t);
            if d.style.density == style::Density::Points {
                let plan = density::Plan::new(&d.parts, &d.style, times, f).unwrap();
                for &t in times {
                    // About as many as asked for.
                    let share = plan.dots(|p| f(p, t)).len() as f64 / d.style.points as f64;
                    assert!((0.3..2.0).contains(&share), "{name} at {t}: {share}");
                }
            }
            app.undo();
            assert_eq!(app.doc.f, before.f);
        }
    }

    /// Whatever was there before, for a script to start from.
    fn anything() -> Vec<Document> {
        let mut field = Document::default();
        field.show_only(false, true);
        let texts = files::EXAMPLES.into_iter().flat_map(|e| e.1);
        let scenes = texts.map(|(_, text)| files::read(text).unwrap());
        let scripts = editor::EXAMPLES
            .into_iter()
            .map(|(_, text)| script::run_once(text, Document::default(), 100).unwrap());
        scenes.chain(scripts).chain([field]).collect()
    }

    /// Without the names of the shapes, which are always new.
    fn told(d: &Document) -> String {
        files::write(&Document {
            camera: Default::default(),
            ..d.clone()
        })
    }

    #[test]
    fn example_scripts_do_the_same_after_anything() {
        let before = anything();
        for (name, text) in editor::EXAMPLES {
            let end = |d: Document| told(&script::run_once(text, d, 100).unwrap());
            let want = end(Document::default());
            for d in &before {
                assert_eq!(end(d.clone()), want, "{name}");
            }
        }
    }

    #[test]
    fn examples_do_not_mix() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        let fresh = |f: &str| Document {
            f: f.into(),
            ..Document::default()
        };
        let same = |a: &Document, b: &Document| {
            let plain = |d: &Document| Document {
                auto_range: true,
                ..d.clone()
            };
            told(&plain(a)) == told(&plain(b))
        };
        // The scene goes, but not one that you have changed.
        app.pick_scene(files::EXAMPLES[0].1[0].1);
        app.pick_function("x y");
        assert!(same(&app.doc, &fresh("x y")));
        app.pick_scene(files::EXAMPLES[0].1[0].1);
        app.doc.style.points = 5000;
        app.pick_function("x y");
        assert_eq!(app.doc.style.points, 5000);
        // Of a running script nothing is left either.
        app.type_field(["1", "2", "3"]);
        app.go_on(Next::Example(6));
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(5));
            app.hear_scripts(&ctx);
            if app.doc.f.starts_with("hydrogen") {
                break;
            }
        }
        assert!(app.doc.f.starts_with("hydrogen(1") && app.doc.shows_function());
        assert!(app.running());
        app.pick_function("z");
        assert!(!app.running());
        assert!(same(&app.doc, &fresh("z")));
    }

    #[test]
    fn a_scene_becomes_a_script() {
        for mut d in anything() {
            d.parts[0].shape.turn = 0.1234567;
            let mut app = App::default();
            app.show_scene(d);
            // Unsaved work is asked about first.
            app.editor.text = "let a = 1;".into();
            app.ask_or_do(Next::Scene);
            assert_eq!(app.editor.asking, Some(Next::Scene));
            app.go_on(Next::Scene);
            assert!(app.tools && app.editor.name.is_none() && !app.editor.modified());
            // Running it anywhere gives the scene again, but for the rounding.
            let text = app.editor.text.clone();
            let again = script::run_once(&text, Document::default(), 0).unwrap();
            assert_eq!(files::as_script(&again), text);
            assert_eq!(text.matches("// ---- ").count(), 12, "every heading once");
            // Nothing is left out: with round numbers it is the same file.
            assert_eq!(told(&again), {
                let rounded =
                    script::run_once(&text, files::read(files::EXAMPLES[0].1[2].1).unwrap(), 0);
                told(&rounded.unwrap())
            });
            assert!((again.parts[0].shape.turn - 0.1234567).abs() < 1e-5);
            assert_eq!(again.camera.distance, app.doc.camera.distance);
        }
    }

    #[test]
    fn undo_takes_back_a_whole_change() {
        let mut app = App::default();
        let (text, range) = (app.text.clone(), app.doc.range);
        app.pick_function("100x");
        app.history.settle(&app.doc);
        assert!(app.doc.range > 100.0);
        app.undo();
        assert_eq!((&app.text, app.doc.range), (&text, range));
        assert_eq!(app.values.content.function.eval([1.0; 3], 0.0), {
            Expr::parse(&text).unwrap().eval([1.0; 3], 0.0)
        });
        app.redo();
        assert_eq!(app.text, "100x");
        assert_eq!(app.values.content.function.eval([1.0; 3], 0.0), 100.0);
    }

    #[test]
    fn a_scene_comes_back_as_it_was() {
        let dir = std::env::temp_dir().join(format!("ferrovis-app-{}", std::process::id()));
        let mut app = App {
            folder: Some(dir.clone()),
            ..Default::default()
        };
        app.pick_function("x y");
        app.type_field(["1", "2", "2"]);
        app.save();
        assert!(app.saving.is_some(), "asks for a name");
        app.save_as(File::Scene, "one");
        assert!(app.saving.is_none());
        let saved = app.doc.clone();
        app.pick_function("z");
        app.history.settle(&app.doc);
        app.open("one").unwrap();
        assert_eq!(files::write(&app.doc), files::write(&saved));
        assert_eq!((app.text.as_str(), app.values.strength.max), ("x y", 3.0));
        // Opening the wrong one can be undone.
        app.undo();
        assert_eq!(app.text, "z");
        assert!(app.open("missing").is_err());
        assert_eq!(app.text, "z");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Runs frames until scripts are done, or for two seconds.
    fn frames(app: &mut App, ctx: &egui::Context) {
        let start = std::time::Instant::now();
        loop {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
            if !app.running() || start.elapsed().as_secs() > 2 {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn the_terminal_and_the_panel_are_one() {
        let ctx = egui::Context::default();
        let mut app = App {
            folder: None,
            tools: true,
            ..Default::default()
        };
        frames(&mut app, &ctx);
        let enter = |app: &mut App, line: &str| {
            app.obey(line);
            frames(app, &ctx);
        };
        enter(&mut app, "add sphere at 3 0 2");
        assert_eq!(app.doc.parts[1].shape.center, [3.0, 0.0, 2.0]);
        assert!(app.terminal.text().contains("shape 2"));
        enter(&mut app, "f = 50x");
        assert_eq!((app.text.as_str(), app.doc.range > 50.0), ("50x", true));
        // A script is one step.
        enter(
            &mut app,
            "for i in 0..5 { look.glow = i / 10.0; wait(0.01); s1.y = i; }",
        );
        assert_eq!(
            (app.doc.parts[0].shape.center[1], app.doc.style.glow),
            (4.0, 0.4)
        );
        enter(&mut app, "undo");
        assert_eq!(
            (app.doc.parts[0].shape.center[1], app.text.as_str()),
            (0.0, "50x")
        );
        enter(&mut app, "undo");
        assert_ne!(app.text, "50x");
        enter(&mut app, "redo");
        assert_eq!(app.text, "50x");
        // What you do elsewhere shows up as a command.
        app.terminal.clear();
        app.doc.style.glow = 0.25;
        frames(&mut app, &ctx);
        assert_eq!(app.terminal.text(), "look.glow = 0.25;\n");
        enter(&mut app, "look.glow = 99");
        assert!(app.terminal.text().contains("look.glow goes from 0 to"));
        // Undo stops a script that goes on.
        app.obey("let n = 0; loop { n += 1; s1.x = 1 + n % 5; wait(0.005); }");
        for _ in 0..20 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.show(ui));
            output.textures_delta.clear();
            std::thread::sleep(Duration::from_millis(3));
        }
        assert!(app.running());
        app.obey("undo");
        assert!(!app.running());
        frames(&mut app, &ctx);
        assert_eq!(
            (app.doc.parts[0].shape.center[0], app.doc.style.glow),
            (0.0, 0.25)
        );
    }

    #[test]
    fn keys_in_the_terminal_and_the_editor() {
        let ctx = egui::Context::default();
        let mut app = App {
            folder: None,
            ..Default::default()
        };
        let press = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
        };
        let key = |app: &mut App, key, modifiers| {
            for pressed in [true, false] {
                let event = egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                };
                press(app, vec![event]);
            }
        };
        let write = |app: &mut App, text: &str| press(app, vec![egui::Event::Text(text.into())]);
        press(&mut app, vec![]);
        key(&mut app, Key::J, Modifiers::COMMAND);
        assert!(app.tools);
        // Also while typing, the panel can go and come back.
        key(&mut app, Key::B, Modifiers::COMMAND);
        assert!(!app.panel);
        key(&mut app, Key::B, Modifiers::COMMAND);
        assert!(app.panel);
        // So can the scene become a script.
        key(&mut app, Key::E, Modifiers::COMMAND);
        assert_eq!(app.editor.text, files::as_script(&app.doc));
        key(&mut app, Key::A, Modifiers::NONE);
        assert!(app.editor.focused && app.tools);
        app.terminal.focus = true;
        key(&mut app, Key::A, Modifiers::NONE);
        // Ready to type at once, and again after each line.
        write(&mut app, "look.gl");
        key(&mut app, Key::Tab, Modifiers::NONE);
        write(&mut app, " 0.5");
        key(&mut app, Key::Enter, Modifiers::NONE);
        frames(&mut app, &ctx);
        assert_eq!(app.doc.style.glow, 0.5);
        write(&mut app, "s1 x 2");
        key(&mut app, Key::Enter, Modifiers::NONE);
        frames(&mut app, &ctx);
        assert_eq!(app.doc.parts[0].shape.center[0], 2.0);
        // Up twice, and a change to that line.
        key(&mut app, Key::ArrowUp, Modifiers::NONE);
        key(&mut app, Key::ArrowUp, Modifiers::NONE);
        write(&mut app, "5");
        key(&mut app, Key::Enter, Modifiers::NONE);
        frames(&mut app, &ctx);
        assert_eq!(app.doc.style.glow, 0.55);
        // The script runs with keys too, and doesn't get a line break from it.
        app.editor.text = "look.glow = 2;".into();
        key(&mut app, Key::Enter, Modifiers::COMMAND);
        frames(&mut app, &ctx);
        assert_eq!(app.doc.style.glow, 2.0);
        assert_eq!(app.editor.text, "look.glow = 2;");
    }

    /// Clicks into the editor and pastes several lines from elsewhere.
    #[test]
    fn a_script_can_be_pasted() {
        let ctx = egui::Context::default();
        let mut app = App {
            folder: None,
            tools: true,
            ..Default::default()
        };
        let at = egui::pos2(200.0, 800.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let code = "let b = add(\"Sphere\");\nfor i in 0..3 {\n\tb.x = i; // é\n}\n";
        for event in [
            egui::Event::PointerMoved(at),
            egui::Event::PointerMoved(at),
            button(true),
            button(false),
            egui::Event::Paste(code.into()),
        ] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                events: vec![event],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
        }
        assert_eq!(app.editor.text, code);
        app.obey("run");
        frames(&mut app, &ctx);
        assert_eq!(app.doc.parts[1].shape.center[0], 2.0);
    }

    #[test]
    fn scripts_are_kept_and_run() {
        let dir = std::env::temp_dir().join(format!("ferrovis-scripts-{}", std::process::id()));
        let ctx = egui::Context::default();
        let mut app = App {
            folder: Some(dir.clone()),
            tools: true,
            ..Default::default()
        };
        frames(&mut app, &ctx);
        app.editor.text = "fn half(x) { x / 2.0 }\nlook.glow = half(3);\nlook.glow = 9;".into();
        app.obey("run");
        frames(&mut app, &ctx);
        assert!((app.terminal.text()).contains("Line 3: look.glow goes from"));
        // What it had not shown yet is dropped: no half changes.
        assert_eq!(app.doc.style.glow, 1.0);
        // A script that is not saved is not lost.
        app.ask_or_do(Next::New);
        assert!(app.editor.asking.is_some() && !app.editor.text.is_empty());
        app.editor.asking = None;
        app.save_as(File::Script, "Tools");
        assert!(!app.editor.modified());
        app.ask_or_do(Next::New);
        assert!(app.editor.text.is_empty());
        // Its functions can be used in the terminal.
        app.obey("look.glow = half(1)");
        frames(&mut app, &ctx);
        assert_eq!(app.doc.style.glow, 0.5);
        app.obey("edit Tools");
        assert_eq!(app.editor.name.as_deref(), Some("Tools"));
        app.obey("files");
        assert!(app.terminal.text().contains("Scripts: Tools"));
        app.obey("run Nothing");
        assert!(app.terminal.text().contains("Could not open"));
        std::fs::remove_dir_all(&dir).unwrap();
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
        let mut app = App {
            // Clicks must not touch real files.
            folder: None,
            tools: vectors,
            ..Default::default()
        };
        app.doc.vectors.on = vectors;
        // Random clicks seldom get through the menu that adds shapes.
        for preset in [Preset::Sphere, Preset::Flat, Preset::Cylinder] {
            app.doc.parts.push(Part::new(preset.slice_box()));
        }
        let before = app.doc.clone();
        let mut changed = [false; 4];
        let ctx = egui::Context::default();
        let size = egui::vec2(900.0, 900.0);
        let mut seed = 7_u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % n
        };
        for _ in 0..500 {
            // Mostly the panel, otherwise the picture.
            let from = if random(3) > 0 {
                egui::pos2(630.0 + random(265) as f32, 30.0 + random(800) as f32)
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
            let (now, old) = (&app.doc, &before);
            changed[0] |= now.parts != old.parts;
            changed[1] |= now.style != old.style;
            changed[2] |= now.vectors != old.vectors;
            changed[3] |= now.camera != old.camera;
            // Whatever you do, it can be saved and opened again.
            let again = files::read(&files::write(&app.doc));
            assert_eq!(again.map(|d| d.parts.len()), Ok(app.doc.parts.len()));
            let parts = &app.doc.parts;
            assert!((1..=8).contains(&parts.len()) && app.doc.selected < parts.len());
            for p in parts {
                assert!(p.shape.half.iter().all(|h| (0.0..=REACH).contains(h)));
                assert!(p.shape.center.iter().all(|c| c.is_finite()));
            }
        }
        assert_eq!(changed, [true; 4], "shapes, look, vectors, camera");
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
        assert_eq!(app.values.content.function.eval([3.0, 0.0, 0.0], 1.0), 10.0);
        assert!(app.error.is_none());
    }
}
