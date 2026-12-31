//! Runs scripts, in Rhai, beside the picture. A script works on its own copy of
//! the scene, and brings it together with the one on screen whenever it waits
//! and when it ends. So the window never waits for a script, and you never see
//! half a change.
//!
//! Scripts can't touch files or the network: Rhai has nothing for it, and
//! nothing here adds it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use rhai::{
    AST, Array, CallFnOptions, Dynamic, Engine, EvalAltResult, FLOAT, FnPtr, FuncRegistration, INT,
    ImmutableString, Map, NativeCallContext, Position, Scope,
};

use crate::change::merge;
use crate::command::{Action, Kind, SETTINGS, SHAPE, Setting, Value, find};
use crate::document::Document;
use crate::slicebox::Preset;

type Result<T> = std::result::Result<T, Box<EvalAltResult>>;

/// The groups of settings, as in `look.glow`.
pub const GROUPS: [&str; 4] = ["scene", "vectors", "look", "camera"];

/// What scripts can call, besides what Rhai has: how, and what it does. For the
/// help and completion.
pub const FUNCTIONS: &[(&str, &str)] = &[
    (
        "add(\"Sphere\")",
        "Adds a shape and gives it back: Block, Cylinder, Sphere, Flat slice or Upright slice",
    ),
    ("shape(2)", "The second shape in the list. s2 is the same"),
    ("shapes()", "All shapes, as a list"),
    (
        "clear()",
        "Removes all shapes. Add one before the script waits or ends",
    ),
    (
        "new_scene()",
        "Starts over: one block, and every setting as in a new scene. Only the camera stays",
    ),
    ("reset_camera()", "Looks from where the app starts"),
    (
        "wait(0.5)",
        "Shows the changes so far and waits, in seconds",
    ),
    (
        "animate(2, |k| look.glow = 3 * k)",
        "Calls a function on every frame for 2 seconds, with k going from 0 to 1",
    ),
    (
        "frame(t)",
        "Not to call, but to write: fn frame(t) { s1.x = cos(t); } runs on every frame, with the seconds since the start. It can use and change the variables of the script",
    ),
    ("time()", "Seconds since the script started"),
    ("random(0, 1)", "A random number between the two"),
    ("print(\"hello\")", "Writes to the terminal"),
];

/// What a shape can do: `s2.remove()`.
pub const METHODS: &[(&str, &str)] = &[
    (
        "at(3, 0, 2)",
        "Puts it there. Gives the shape back. Also takes a list: at([3, 0, 2])",
    ),
    (
        "move_to(3, 0, 2, 1.5)",
        "Moves there smoothly in 1.5 seconds. Also takes a list: move_to([3, 0, 2], 1.5)",
    ),
    (
        "glide(#{ radius: 2, z: 1 }, 1.5)",
        "Changes numbers smoothly, all at once, in 1.5 seconds. Also for look, vectors, camera and scene",
    ),
    ("copy()", "Adds a copy and gives it back"),
    ("remove()", "Removes it"),
    ("select()", "Gives it the handles"),
    ("move_up()", "One place up in the list"),
    ("move_down()", "One place down in the list"),
];

/// The x, y and z of a shape together, for scripts only.
pub const POSITION: (&str, &str) = (
    "position",
    "Where a shape is, as a list: s1.position = [3, 0, 2], or s1.position = s2.position",
);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The scene on screen, where the window and scripts meet.
pub struct Shared {
    doc: Mutex<Document>,
    /// Counts the frames that were drawn.
    frames: Mutex<u64>,
    drawn: Condvar,
    /// Asks for another frame.
    wake: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Shared {
    pub fn new(doc: Document) -> Arc<Shared> {
        Arc::new(Shared {
            doc: Mutex::new(doc),
            frames: Mutex::new(0),
            drawn: Condvar::new(),
            wake: OnceLock::new(),
        })
    }

    pub fn wake_with(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.wake.set(Box::new(wake));
    }

    /// Hands over the changes from `base` to `mine`, and gets everyone's.
    pub fn exchange(&self, base: &mut Document, mine: &mut Document) {
        let mut doc = lock(&self.doc);
        merge(&mut doc, base, mine);
        if *mine != *doc {
            mine.clone_from(&doc);
        }
        if *base != *doc {
            base.clone_from(&doc);
        }
    }

    pub fn frame_drawn(&self) {
        *lock(&self.frames) += 1;
        self.drawn.notify_all();
    }

    fn wake(&self) {
        if let Some(wake) = self.wake.get() {
            wake();
        }
    }
}

/// What went wrong, and in which line (from 1), if that is known.
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble {
    pub text: String,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Print(String),
    /// The value of a command.
    Answer(String),
    Trouble(Trouble),
    Done,
}

struct Job {
    run: u64,
    text: String,
    /// The texts of your own scripts, whose functions can be used.
    library: Vec<String>,
}

/// Runs one script after another on a thread of its own.
pub struct Runner {
    shared: Arc<Shared>,
    jobs: Sender<Job>,
    events: Receiver<(u64, Event)>,
    /// The number of the script that may go on, 0 for none.
    live: Arc<AtomicU64>,
    last: u64,
}

impl Runner {
    /// If `remember`, variables and functions stay for the next one, as in a
    /// terminal, and it answers with values.
    pub fn new(shared: Arc<Shared>, remember: bool) -> Runner {
        let (jobs, to_do) = channel();
        // Not without limit, so a script that prints forever has to wait.
        let (tell, events) = sync_channel(1000);
        let live = Arc::new(AtomicU64::new(0));
        let worker = (shared.clone(), live.clone());
        std::thread::Builder::new()
            .name("script".into())
            .stack_size(16 << 20)
            .spawn(move || work(to_do, tell, worker.0, worker.1, remember))
            .expect("a thread for scripts");
        Runner {
            shared,
            jobs,
            events,
            live,
            last: 0,
        }
    }

    pub fn running(&self) -> bool {
        self.live.load(Ordering::SeqCst) != 0
    }

    /// Runs a script, instead of the one that may be running.
    pub fn run(&mut self, text: String, library: Vec<String>) {
        self.stop();
        self.last += 1;
        let run = self.last;
        self.live.store(run, Ordering::SeqCst);
        let _ = self.jobs.send(Job { run, text, library });
    }

    /// After this the script changes nothing any more. Returns whether there
    /// was one.
    pub fn stop(&mut self) -> bool {
        let _doc = lock(&self.shared.doc);
        self.live.swap(0, Ordering::SeqCst) != 0
    }

    /// What the script has said since the last time.
    pub fn events(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        for (run, event) in self.events.try_iter().take(1000) {
            if run == self.last && self.live.load(Ordering::SeqCst) == run {
                if event == Event::Done {
                    self.live.store(0, Ordering::SeqCst);
                }
                out.push(event);
            }
        }
        out
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop();
    }
}

fn work(
    jobs: Receiver<Job>,
    events: SyncSender<(u64, Event)>,
    shared: Arc<Shared>,
    live: Arc<AtomicU64>,
    remember: bool,
) {
    let mut scope = Scope::new();
    let mut functions = AST::empty();
    for job in jobs {
        let doc = lock(&shared.doc).clone();
        let link = Link {
            shared: shared.clone(),
            live: live.clone(),
            run: job.run,
            events: events.clone(),
        };
        let tell = |e| {
            let _ = events.send((job.run, e));
        };
        let host = Host::new(doc, Some(link));
        if !remember {
            scope = Scope::new();
            functions = AST::empty();
        }
        let engine = engine(&host);
        let result = run(&engine, &host, &mut scope, &mut functions, &job, remember);
        match result {
            Ok(value) if remember && !value.is_unit() => {
                tell(Event::Answer(say(&host, &value)));
            }
            Ok(_) => {}
            Err(e) => tell(Event::Trouble(e)),
        }
        tell(Event::Done);
        shared.wake();
    }
}

/// Runs a script at once, without waiting and without the screen, and then its
/// `frame` function that many times. Gives up on one that takes too long.
pub fn run_once(
    text: &str,
    doc: Document,
    frames: usize,
) -> std::result::Result<Document, Trouble> {
    let host = Host::new(doc, None);
    host.borrow_mut().frames = frames;
    let engine = engine(&host);
    let job = Job {
        run: 0,
        text: text.into(),
        library: Vec::new(),
    };
    let (mut scope, mut functions) = (Scope::new(), AST::empty());
    let _ = run(&engine, &host, &mut scope, &mut functions, &job, false)?;
    let doc = host.borrow().doc.clone();
    Ok(doc)
}

/// The frames of a script, taken at even steps of its own clock, however long
/// it works on each.
pub struct Film {
    /// Seconds between frames.
    pub step: f64,
    /// Gets every frame, and says whether to go on.
    pub show: Box<dyn FnMut(&Document) -> bool>,
    /// Set this to stop a script that shows nothing.
    pub cancel: Arc<AtomicBool>,
}

/// Runs a script from its start for a film, until `show` wants no more. When the
/// script has ended, its last scene goes on.
pub fn film(
    text: String,
    library: Vec<String>,
    doc: Document,
    film: Film,
) -> std::result::Result<(), Trouble> {
    let host = Host::new(doc, None);
    host.borrow_mut().film = Some(film);
    let engine = engine(&host);
    let job = Job {
        run: 0,
        text,
        library,
    };
    let (mut scope, mut functions) = (Scope::new(), AST::empty());
    let ran = run(&engine, &host, &mut scope, &mut functions, &job, false);
    if host.borrow().ended {
        return Ok(());
    }
    let _ = ran?;
    while host.borrow_mut().pass(1.0).is_ok() {}
    Ok(())
}

fn run(
    engine: &Engine,
    host: &Rc<RefCell<Host>>,
    scope: &mut Scope<'static>,
    functions: &mut AST,
    job: &Job,
    remember: bool,
) -> std::result::Result<Dynamic, Trouble> {
    let ast = engine.compile(&job.text).map_err(|e| Trouble {
        text: e.err_type().to_string(),
        line: e.position().line(),
    })?;
    let own: Vec<String> = ast.iter_functions().map(|f| f.name.to_string()).collect();
    let trouble = |e: Box<EvalAltResult>| explain(*e, &own);

    let mut all = AST::empty();
    for text in &job.library {
        // One with a mistake is only left out.
        if let Ok(other) = engine.compile(text) {
            let mut other = other.clone_functions_only();
            // This is for the script itself.
            other.retain_functions(|_, _, name, _| name != "frame");
            all = all.merge(&other);
        }
    }
    *functions = functions.merge(&ast.clone_functions_only());
    let all = all.merge(functions).merge(&ast);
    let value = engine
        .eval_ast_with_scope::<Dynamic>(scope, &all)
        .map_err(trouble)?;
    host.borrow_mut().exchange().map_err(trouble)?;

    let frame = ast
        .iter_functions()
        .any(|f| f.name == "frame" && f.params.len() == 1);
    if frame && !remember {
        // It sees the script's variables. They are also in `this`, for scripts
        // that were written so.
        let mut this: Map = (scope.iter())
            .map(|(name, _, value)| (name.into(), value))
            .collect();
        let mut this_value = Dynamic::from(std::mem::take(&mut this));
        let start = host.borrow().clock();
        while host.borrow_mut().more_frames() {
            let t = host.borrow().clock() - start;
            let options = CallFnOptions::new()
                .eval_ast(false)
                .bind_this_ptr(&mut this_value);
            let _ = engine
                .call_fn_with_options::<Dynamic>(options, scope, &all, "frame", (t,))
                .map_err(trouble)?;
            host.borrow_mut().next_frame().map_err(trouble)?;
        }
    }
    Ok(value)
}

/// The innermost error in the script's own text.
fn explain(mut e: EvalAltResult, own: &[String]) -> Trouble {
    let mut line = None;
    loop {
        line = e.position().line().or(line);
        match e {
            EvalAltResult::ErrorInFunctionCall(name, _, inner, _)
                if name.starts_with("anon$") || own.contains(&name) =>
            {
                e = *inner;
            }
            EvalAltResult::ErrorInFunctionCall(name, _, mut inner, _) => {
                let _ = inner.take_position();
                let text = format!("in {name}: {inner}");
                return Trouble { text, line };
            }
            _ => break,
        }
    }
    let text = match &mut e {
        EvalAltResult::ErrorRuntime(what, _) => what.to_string(),
        EvalAltResult::ErrorTerminated(why, _) if !why.is_unit() => why.to_string(),
        EvalAltResult::ErrorTerminated(..) => "Stopped".into(),
        EvalAltResult::ErrorVariableNotFound(name, _)
        | EvalAltResult::ErrorPropertyNotFound(name, _) => {
            format!("There is nothing called {name} here")
        }
        _ => {
            let _ = e.take_position();
            e.to_string()
        }
    };
    Trouble { text, line }
}

/// What ties a script to the screen.
struct Link {
    shared: Arc<Shared>,
    live: Arc<AtomicU64>,
    run: u64,
    events: SyncSender<(u64, Event)>,
}

impl Link {
    fn stopped(&self) -> bool {
        self.live.load(Ordering::SeqCst) != self.run
    }
}

/// What the functions of a script work with.
struct Host {
    doc: Document,
    base: Document,
    link: Option<Link>,
    start: Instant,
    /// The time, without a screen: waiting only moves it on.
    now: f64,
    /// How many more frames, without a screen.
    frames: usize,
    film: Option<Film>,
    /// How many frames of the film there are, and whether it wants no more.
    shown: u64,
    ended: bool,
    random: u64,
}

/// A group of settings.
#[derive(Clone, Copy)]
struct Group(&'static str);

/// A shape, by its id.
#[derive(Clone, Copy)]
struct Shape(u32);

#[derive(Clone, Copy)]
enum Target {
    Group(&'static str),
    Shape(u32),
}

fn stop() -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorTerminated(
        Dynamic::UNIT,
        Position::NONE,
    ))
}

impl Host {
    fn new(doc: Document, link: Option<Link>) -> Rc<RefCell<Host>> {
        Rc::new(RefCell::new(Host {
            base: doc.clone(),
            doc,
            link,
            start: Instant::now(),
            now: 0.0,
            frames: 0,
            film: None,
            shown: 0,
            ended: false,
            random: 0x2545_F491_4F6C_DD1D,
        }))
    }

    fn clock(&self) -> f64 {
        match self.link {
            Some(_) => self.start.elapsed().as_secs_f64(),
            None => self.now,
        }
    }

    /// Shows the changes, and gets those that others have made.
    fn exchange(&mut self) -> Result<()> {
        if self.doc.parts.is_empty() {
            return Err("The scene has no shapes left. Add one before waiting or ending".into());
        }
        if let Some(link) = &self.link {
            let mut doc = lock(&link.shared.doc);
            // `Runner::stop` holds the lock too, so this can't come too late.
            if link.stopped() {
                return Err(stop());
            }
            merge(&mut doc, &self.base, &self.doc);
            self.doc.clone_from(&doc);
            drop(doc);
            link.shared.wake();
        }
        self.base.clone_from(&self.doc);
        Ok(())
    }

    /// Lets time pass without a screen. A film gets the frames in it.
    fn pass(&mut self, seconds: f64) -> Result<()> {
        let end = self.now + seconds.max(0.0);
        if let Some(film) = &mut self.film {
            // Not the one at the very end: more may change before it.
            while (self.shown as f64) * film.step < end - 1e-9 {
                if !(film.show)(&self.doc) {
                    self.ended = true;
                    return Err(stop());
                }
                self.shown += 1;
                if self.doc.playing {
                    self.doc.t += film.step;
                    self.base.t = self.doc.t;
                }
            }
        }
        self.now = end;
        Ok(())
    }

    fn wait(&mut self, seconds: f64) -> Result<()> {
        self.exchange()?;
        let Some(link) = &self.link else {
            return self.pass(seconds);
        };
        let start = Instant::now();
        loop {
            let left = seconds - start.elapsed().as_secs_f64();
            if link.stopped() {
                return Err(stop());
            }
            if left <= 0.0 {
                break;
            }
            std::thread::sleep(Duration::from_secs_f64(left.min(0.02)));
        }
        self.exchange()
    }

    /// Shows the changes and waits until they have been drawn.
    fn next_frame(&mut self) -> Result<()> {
        let Some(link) = &self.link else {
            self.exchange()?;
            let step = self.film.as_ref().map_or(1.0 / 60.0, |f| f.step);
            return self.pass(step);
        };
        let shared = link.shared.clone();
        let before = *lock(&shared.frames);
        self.exchange()?;
        // A window that is covered may not draw, so not forever.
        let frames = lock(&shared.frames);
        let long = Duration::from_millis(100);
        let _ = (shared.drawn).wait_timeout_while(frames, long, |n| *n == before);
        Ok(())
    }

    /// Whether to call `frame` again.
    fn more_frames(&mut self) -> bool {
        if self.link.is_some() || self.film.is_some() {
            return true;
        }
        let more = self.frames > 0;
        self.frames = self.frames.saturating_sub(1);
        more
    }

    fn place(&self, id: u32) -> Result<usize> {
        let found = self.doc.parts.iter().position(|p| p.id == id);
        found.ok_or_else(|| "That shape has been removed".into())
    }

    fn act(&mut self, action: Action) -> Result<()> {
        Ok(action.apply(&mut self.doc)?)
    }

    fn get(&self, target: Target, name: &str) -> Result<Dynamic> {
        match target {
            Target::Group(group) => {
                let s = known(SETTINGS, &format!("{group}.{name}"))?;
                Ok(to_script(s.kind, (s.get)(&self.doc)))
            }
            Target::Shape(id) => {
                let part = &self.doc.parts[self.place(id)?];
                if name == POSITION.0 {
                    let list: Array = part.shape.center.iter().map(|c| (*c).into()).collect();
                    return Ok(list.into());
                }
                let s = known(SHAPE, name)?;
                Ok(to_script(s.kind, (s.get)(part)))
            }
        }
    }

    fn put(&mut self, target: Target, name: &str, v: &Dynamic) -> Result<()> {
        if matches!(target, Target::Shape(_)) && name == POSITION.0 {
            let list = v.clone().try_cast::<Array>().unwrap_or_default();
            // All of it or nothing.
            let before = self.doc.parts.clone();
            let all = point(&list)?;
            let done = all
                .iter()
                .try_for_each(|(name, v)| self.put(target, name, v));
            if done.is_err() {
                self.doc.parts = before;
            }
            return done;
        }
        let v = from_script(v)?;
        match target {
            Target::Group(group) => {
                known(SETTINGS, &format!("{group}.{name}"))?.put(&mut self.doc, &v)?;
            }
            Target::Shape(id) => {
                let i = self.place(id)?;
                known(SHAPE, name)?.put(&mut self.doc.parts[i], &v)?;
            }
        }
        Ok(())
    }
}

fn known<T>(list: &'static [Setting<T>], name: &str) -> Result<&'static Setting<T>> {
    find(list, name).ok_or_else(|| format!("There is no setting called {name}").into())
}

fn to_script(kind: Kind, v: Value) -> Dynamic {
    match (kind, v) {
        (Kind::Whole { .. }, Value::Number(x)) => (x as INT).into(),
        (_, Value::Number(x)) => x.into(),
        (_, Value::Bool(b)) => b.into(),
        (_, Value::Text(s)) => s.into(),
    }
}

fn from_script(v: &Dynamic) -> Result<Value> {
    if let Ok(b) = v.as_bool() {
        Ok(Value::Bool(b))
    } else if let Ok(s) = v.clone().into_string() {
        Ok(Value::Text(s))
    } else {
        number(v).map(Value::Number)
    }
}

/// The three numbers of a position, by the names of their settings.
fn point(list: &Array) -> Result<[(&'static str, Dynamic); 3]> {
    let [x, y, z] = &list[..] else {
        return Err("A position is a list of three numbers, as in [3, 0, 2]".into());
    };
    Ok([("x", x.clone()), ("y", y.clone()), ("z", z.clone())])
}

fn number(v: &Dynamic) -> Result<f64> {
    let x = v.as_float().or_else(|_| v.as_int().map(|i| i as FLOAT));
    x.map_err(|_| "This has to be a number".into())
}

/// Text for a value in the terminal.
fn say(host: &Rc<RefCell<Host>>, v: &Dynamic) -> String {
    match v.clone().try_cast::<Shape>() {
        Some(Shape(id)) => match host.borrow().place(id) {
            Ok(i) => format!("shape {}", i + 1),
            Err(_) => "a removed shape".into(),
        },
        None => v.to_string(),
    }
}

/// Changes numbers smoothly from what they are.
fn glide(host: &Rc<RefCell<Host>>, target: Target, to: &Map, seconds: &Dynamic) -> Result<()> {
    let seconds = number(seconds)?;
    let mut steps = Vec::new();
    {
        let mut h = host.borrow_mut();
        let before = h.doc.clone();
        let mut all = to.clone();
        if matches!(target, Target::Shape(_))
            && let Some(list) = all.remove(POSITION.0)
        {
            let list = list.try_cast::<Array>().unwrap_or_default();
            all.extend(point(&list)?.map(|(name, v)| (name.into(), v)));
        }
        for (name, to) in &all {
            let from = number(&h.get(target, name)?)
                .map_err(|_| format!("{name} is not a number, so it can't glide"))?;
            let to = number(to)?;
            // Find out now if it can't go there.
            h.put(target, name, &to.into())?;
            steps.push((name.clone(), from, to));
        }
        h.doc = before;
    }
    over(host, seconds, |k| {
        let mut h = host.borrow_mut();
        // Slowly at the start and the end.
        let k = k * k * (3.0 - 2.0 * k);
        for (name, from, to) in &steps {
            let x = if k == 1.0 {
                *to
            } else {
                from + k * (to - from)
            };
            let whole = h.get(target, name)?.as_int().is_ok();
            let x = if whole { x.round() } else { x };
            h.put(target, name, &x.into())?;
        }
        Ok(())
    })
}

/// Calls `f` on every frame for some time, with how much of it has passed.
fn over(
    host: &Rc<RefCell<Host>>,
    seconds: f64,
    mut f: impl FnMut(f64) -> Result<()>,
) -> Result<()> {
    let start = host.borrow().clock();
    loop {
        let passed = host.borrow().clock() - start;
        let k = if passed < seconds {
            passed / seconds
        } else {
            1.0
        };
        f(k)?;
        host.borrow_mut().next_frame()?;
        if k == 1.0 {
            return Ok(());
        }
    }
}

fn engine(host: &Rc<RefCell<Host>>) -> Engine {
    let mut e = Engine::new();
    // No other files.
    e.set_module_resolver(rhai::module_resolvers::DummyModuleResolver::new());
    // Otherwise a wrong name gives (), and trouble only later, somewhere else.
    e.set_fail_on_invalid_map_property(true);
    e.set_max_string_size(10_000_000);
    e.set_max_array_size(1_000_000);
    e.set_max_map_size(1_000_000);
    e.register_type_with_name::<Group>("Group");
    e.register_type_with_name::<Shape>("Shape");

    /// A clone of `host` for a closure to keep.
    macro_rules! with {
        ($h:ident, $f:expr) => {{
            let $h = host.clone();
            $f
        }};
    }

    let link = host.borrow().link.as_ref().map(|l| (l.live.clone(), l.run));
    let cancel = host.borrow().film.as_ref().map(|f| f.cancel.clone());
    e.on_progress(move |count| match (&link, &cancel) {
        (_, Some(cancel)) => {
            (count % 256 == 0 && cancel.load(Ordering::SeqCst)).then_some(Dynamic::UNIT)
        }
        (Some((live, run)), _) => {
            (count % 256 == 0 && live.load(Ordering::SeqCst) != *run).then_some(Dynamic::UNIT)
        }
        _ => (count > 20_000_000).then(|| "This takes too long".into()),
    });
    let say_it = with!(h, move |text: &str| {
        let h = h.borrow();
        if let Some(link) = &h.link {
            let _ = link.events.send((link.run, Event::Print(text.into())));
            link.shared.wake();
        }
    });
    e.on_print(say_it.clone());
    e.on_debug(move |text, _, _| say_it(text));

    // The groups, s1, s2 ... and constants, also inside functions. Your own
    // variables come first.
    #[allow(deprecated)] // It isn't: "volatile", its author says.
    e.on_var(with!(h, move |name, _, context| {
        if context.scope().contains(name) {
            return Ok(None);
        }
        if let Some(group) = GROUPS.iter().find(|g| **g == name) {
            return Ok(Some(Dynamic::from(Group(group))));
        }
        let place = name.strip_prefix('s').and_then(|n| n.parse::<usize>().ok());
        if let Some(n) = place {
            let h = h.borrow();
            let part = n.checked_sub(1).and_then(|i| h.doc.parts.get(i));
            return match part {
                Some(p) => Ok(Some(Dynamic::from(Shape(p.id)))),
                None => Err(format!("There is no shape {n}").into()),
            };
        }
        Ok(match name {
            "PI" => Some(std::f64::consts::PI.into()),
            "TAU" => Some(std::f64::consts::TAU.into()),
            _ => None,
        })
    }));

    // Settings. "Pure" lets them be set through what `on_var` gives.
    FuncRegistration::new_index_getter()
        .with_purity(true)
        .register_into_engine(
            &mut e,
            with!(h, move |g: &mut Group, name: ImmutableString| h
                .borrow()
                .get(Target::Group(g.0), &name)),
        );
    FuncRegistration::new_index_getter()
        .with_purity(true)
        .register_into_engine(
            &mut e,
            with!(h, move |s: &mut Shape, name: ImmutableString| h
                .borrow()
                .get(Target::Shape(s.0), &name)),
        );
    FuncRegistration::new_index_setter()
        .with_purity(true)
        .register_into_engine(
            &mut e,
            with!(h, move |g: &mut Group,
                           name: ImmutableString,
                           v: Dynamic| {
                h.borrow_mut().put(Target::Group(g.0), &name, &v)
            }),
        );
    FuncRegistration::new_index_setter()
        .with_purity(true)
        .register_into_engine(
            &mut e,
            with!(h, move |s: &mut Shape,
                           name: ImmutableString,
                           v: Dynamic| {
                h.borrow_mut().put(Target::Shape(s.0), &name, &v)
            }),
        );

    // Shapes.
    e.register_fn(
        "add",
        with!(h, move |kind: &str| -> Result<Shape> {
            let preset = Preset::named(kind)?;
            let mut h = h.borrow_mut();
            h.act(Action::Add(preset))?;
            Ok(Shape(h.doc.parts[h.doc.selected].id))
        }),
    );
    e.register_fn(
        "shape",
        with!(h, move |n: INT| -> Result<Shape> {
            let h = h.borrow();
            let i = usize::try_from(n - 1).ok();
            let part = i.and_then(|i| h.doc.parts.get(i));
            part.map(|p| Shape(p.id))
                .ok_or_else(|| format!("There is no shape {n}").into())
        }),
    );
    e.register_fn(
        "shapes",
        with!(h, move || -> Array {
            let h = h.borrow();
            h.doc
                .parts
                .iter()
                .map(|p| Dynamic::from(Shape(p.id)))
                .collect()
        }),
    );
    e.register_fn(
        "clear",
        with!(h, move || {
            let mut h = h.borrow_mut();
            h.doc.parts.clear();
            h.doc.selected = 0;
        }),
    );
    e.register_fn(
        "new_scene",
        with!(h, move || {
            let mut h = h.borrow_mut();
            h.doc = Document {
                camera: h.doc.camera,
                ..Document::default()
            };
        }),
    );
    e.register_fn(
        "reset_camera",
        with!(h, move || h.borrow_mut().act(Action::ResetCamera)),
    );
    let actions = [
        ("remove", Action::Remove as fn(usize) -> Action),
        ("move_up", Action::Raise),
        ("move_down", Action::Lower),
    ];
    for (name, action) in actions {
        FuncRegistration::new(name)
            .with_purity(true)
            .in_global_namespace()
            .register_into_engine(
                &mut e,
                with!(h, move |s: &mut Shape| -> Result<()> {
                    let mut h = h.borrow_mut();
                    let i = h.place(s.0)?;
                    h.act(action(i))
                }),
            );
    }
    e.register_fn(
        "copy",
        with!(h, move |s: Shape| -> Result<Shape> {
            let mut h = h.borrow_mut();
            let i = h.place(s.0)?;
            h.act(Action::Copy(i))?;
            Ok(Shape(h.doc.parts[i + 1].id))
        }),
    );
    e.register_fn(
        "select",
        with!(h, move |s: Shape| -> Result<()> {
            let mut h = h.borrow_mut();
            h.doc.selected = h.place(s.0)?;
            Ok(())
        }),
    );
    e.register_fn(
        "at",
        with!(h, move |s: Shape,
                       x: Dynamic,
                       y: Dynamic,
                       z: Dynamic|
              -> Result<Shape> {
            let mut h = h.borrow_mut();
            for (name, v) in [("x", x), ("y", y), ("z", z)] {
                h.put(Target::Shape(s.0), name, &v)?;
            }
            Ok(s)
        }),
    );
    e.register_fn(
        "at",
        with!(h, move |s: Shape, to: Array| -> Result<Shape> {
            h.borrow_mut()
                .put(Target::Shape(s.0), POSITION.0, &to.into())?;
            Ok(s)
        }),
    );
    e.register_fn(
        "move_to",
        with!(h, move |s: Shape, to: Array, seconds: Dynamic| {
            let to = point(&to)?.map(|(name, v)| (name.into(), v));
            glide(&h, Target::Shape(s.0), &to.into_iter().collect(), &seconds)
        }),
    );
    e.register_fn("==", |a: Shape, b: Shape| a.0 == b.0);
    e.register_fn("!=", |a: Shape, b: Shape| a.0 != b.0);

    // Time.
    e.register_fn(
        "wait",
        with!(h, move |seconds: Dynamic| -> Result<()> {
            let seconds = number(&seconds)?;
            h.borrow_mut().wait(seconds)
        }),
    );
    e.register_fn("time", with!(h, move || h.borrow().clock()));
    e.register_fn(
        "animate",
        with!(h, move |c: NativeCallContext,
                       seconds: Dynamic,
                       f: FnPtr| {
            over(&h, number(&seconds)?, |k| {
                f.call_within_context::<Dynamic>(&c, (k,)).map(|_| ())
            })
        }),
    );
    e.register_fn(
        "move_to",
        with!(h, move |s: Shape,
                       x: Dynamic,
                       y: Dynamic,
                       z: Dynamic,
                       seconds: Dynamic| {
            let to = [("x", x), ("y", y), ("z", z)].map(|(name, v)| (name.into(), v));
            glide(&h, Target::Shape(s.0), &to.into_iter().collect(), &seconds)
        }),
    );
    e.register_fn(
        "glide",
        with!(h, move |s: Shape, to: Map, seconds: Dynamic| {
            glide(&h, Target::Shape(s.0), &to, &seconds)
        }),
    );
    e.register_fn(
        "glide",
        with!(h, move |g: Group, to: Map, seconds: Dynamic| {
            glide(&h, Target::Group(g.0), &to, &seconds)
        }),
    );
    e.register_fn(
        "random",
        with!(h, move |a: Dynamic, b: Dynamic| -> Result<FLOAT> {
            let (a, b) = (number(&a)?, number(&b)?);
            let r = &mut h.borrow_mut().random;
            *r ^= *r << 13;
            *r ^= *r >> 7;
            *r ^= *r << 17;
            Ok(a + (b - a) * (*r >> 11) as f64 / (1_u64 << 53) as f64)
        }),
    );
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;
    use crate::files::tests::{all, unusual};
    use crate::slicebox::Solid;

    fn once(text: &str) -> Document {
        run_once(text, Document::default(), 0).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
    }

    fn trouble(text: &str) -> Trouble {
        run_once(text, Document::default(), 3).unwrap_err()
    }

    #[test]
    fn settings_and_shapes() {
        let d = once(
            r#"
            scene.f = "2x sin(y)";
            look.glow = 2;
            let ball = add("sphere");
            ball.op = "subtract";
            ball.x += 1;
            for i in 1..4 { let b = add("Block").at(i, 0, -i); b.smooth = i / 2.0; }
            fn grow(shape, by) { shape.radius += by; look.opacity = 0.5; }
            grow(ball, 0.5);
            s1.size_x = 4;
            if shapes().len() == 5 && shape(2) == ball { shape(5).remove(); }
            "#,
        );
        assert_eq!(
            (d.f.as_str(), d.style.glow, d.style.surface),
            ("2x sin(y)", 2.0, 0.5)
        );
        assert_eq!(d.parts.len(), 4);
        assert_eq!(
            (d.parts[1].shape.solid, d.parts[1].shape.half[0]),
            (Solid::Sphere, 4.0)
        );
        assert_eq!(
            (d.parts[3].shape.center, d.parts[3].smooth),
            ([2.0, 0.0, -2.0], 1.0)
        );
        assert_eq!(d.parts[0].shape.half[0], 2.0);
    }

    #[test]
    fn the_function_can_be_switched() {
        let shown = |text: &str| {
            let d = once(text);
            (d.shows_function(), d.vectors.on)
        };
        assert_eq!(shown("scene.function = false;"), (false, true));
        assert_eq!(shown("vectors.on = true;"), (true, true));
        assert_eq!(
            shown("vectors.on = true; scene.function = false;"),
            (false, true)
        );
        let back = "scene.function = false; scene.function = true;";
        assert_eq!(shown(back), (true, true));
        let toggle = "scene.function = false; scene.function = !scene.function;";
        assert_eq!(shown(toggle), (true, true));
        // Another color of the surface is left alone.
        let d = once("vectors.on = true; vectors.color = \"Curl\"; scene.function = false;");
        assert_eq!(d.vectors.shown, crate::vectors::Shown::Curl);
    }

    #[test]
    fn positions_as_lists() {
        let d = once(
            "let b = add(\"Sphere\"); let p = [3, 0, -2.5]; b.move_to(p, 1);
             if b.position != [3.0, 0.0, -2.5] { throw b.position; }
             let c = b.copy(); c.position = [1, 2, 3]; c.position[1] = 5;
             c.position[0] += 1; add(\"Block\").at(c.position);
             s1.glide(#{ position: b.position, size_x: 2 }, 0.5);",
        );
        let at: Vec<_> = d.parts.iter().map(|p| p.shape.center).collect();
        let (b, c) = ([3.0, 0.0, -2.5], [2.0, 5.0, 3.0]);
        assert_eq!(at, [b, b, c, c]);
        assert_eq!(d.parts[0].shape.half[0], 1.0);
        for text in [
            "s1.position = [1, 2];",
            "s1.position = 3;",
            "s1.move_to([1, 2, 3, 4], 1);",
            "s1.at([]);",
        ] {
            assert!(trouble(text).text.contains("three numbers"), "{text}");
        }
        assert!(
            trouble("s1.position = [1, 2, \"a\"];")
                .text
                .contains("number")
        );
        // One that can't be reached changes nothing.
        let d = once("try { s1.position = [1, 2, 999]; } catch { }");
        assert_eq!(d.parts[0].shape.center, [0.0; 3]);
    }

    /// A saved scene is a script.
    #[test]
    fn a_saved_scene_runs() {
        let d = unusual();
        assert_eq!(all(&once(&files::write(&d))), all(&d));
    }

    #[test]
    fn trouble_has_a_line() {
        for (text, line, why) in [
            (
                "look.glow = 1;\nlook.glow = 9;",
                2,
                "look.glow goes from 0 to 3",
            ),
            ("\n\nlook.shine = 1;", 3, "no setting called look.shine"),
            ("let a = 1;\nlet b = ;", 2, ""),
            ("fn f() {\n  s7.x = 1;\n}\nf();", 2, "no shape 7"),
            ("\nadd(\"cube\");", 2, "no shape called cube"),
            ("\nnothing + 1", 2, "nothing called nothing"),
            (
                "let ball = s1;\nfn frame(t) {\n ball1.x = 1;\n}",
                3,
                "nothing called ball1",
            ),
            (
                "let ball = s1;\nfn frame(t) {\n this.ball1.x = 1;\n}",
                3,
                "nothing called ball1",
            ),
            (
                "let a = s1.copy();\na.remove();\na.x = 1;",
                3,
                "has been removed",
            ),
            ("\nclear();", 0, "no shapes left"),
            ("scene.f = \"sin(\";", 1, ""),
            ("\nanimate(1, |k| {\n  look.glow = 9;\n});", 3, "goes from"),
            ("fn frame(t) {\n look.glow = 9;\n}", 2, "goes from"),
            ("s1.glide(#{ op: 1 }, 1);", 1, "can't glide"),
            ("loop {}", 1, "too long"),
            ("import \"x\" as x;", 1, ""),
        ] {
            let t = trouble(text);
            assert_eq!(t.line.unwrap_or(0), line, "{text}: {t:?}");
            assert!(t.text.contains(why) && !t.text.contains("line "), "{t:?}");
        }
    }

    #[test]
    fn animation() {
        let d = once(
            "let b = s1; b.move_to(3, 1, 2, 1.5); look.glide(#{ glow: 0, contour_count: 9 }, 1);
             if time() < 2.5 || time() > 2.7 { throw time(); }
             animate(1, |k| camera.distance = 10 + k); wait(2);",
        );
        assert_eq!(d.parts[0].shape.center, [3.0, 1.0, 2.0]);
        assert_eq!((d.style.glow, d.style.count), (0.0, 9));
        assert_eq!(d.camera.distance, 11.0);
        // frame() uses and changes the script's variables,
        let text = "let b = add(\"Sphere\"); let n = 0;
                    fn frame(t) { n += 1; b.x = n; }";
        let d = run_once(text, Document::default(), 5).unwrap();
        assert_eq!(d.parts[1].shape.center[0], 5.0);
        // maps still take new names,
        let d = once("let m = #{}; m.a = 1; m[\"b\"] = 2; s1.x = m.a + m.b;");
        assert_eq!(d.parts[0].shape.center[0], 3.0);
        // and `this` has the variables too.
        let text = "let b = add(\"Sphere\"); let n = 0;
                    fn frame(t) { this.n += 1; this.b.x = this.n; look.glow = t; }";
        let d = run_once(text, Document::default(), 5).unwrap();
        assert_eq!(d.parts[1].shape.center[0], 5.0);
        assert!((d.style.glow - 4.0 / 60.0).abs() < 1e-6);
    }

    /// Lets a runner go on until it is done, or for two seconds.
    #[test]
    fn a_film_has_even_frames() {
        let film_of = |text: &str, count: usize| {
            let frames = Rc::new(RefCell::new(Vec::new()));
            let got = frames.clone();
            let made = Film {
                step: 0.1,
                show: Box::new(move |d| {
                    let mut got = got.borrow_mut();
                    got.push((d.parts[0].shape.center[0], d.t));
                    got.len() < count
                }),
                cancel: Arc::default(),
            };
            film(text.into(), Vec::new(), Document::default(), made).unwrap();
            frames.take()
        };
        let near = |got: Vec<(f64, f64)>, want: &[(f64, f64)]| {
            let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
            let same = got.len() == want.len()
                && (got.iter().zip(want)).all(|(g, w)| close(g.0, w.0) && close(g.1, w.1));
            assert!(same, "{got:?}");
        };
        // From the start, and by the clock of the film.
        near(
            film_of("fn frame(t) { s1.x = t; }", 3),
            &[(0.0, 0.0), (0.1, 0.0), (0.2, 0.0)],
        );
        // A script that ends leaves its last scene, whose clock goes on.
        near(
            film_of("s1.x = 1; wait(0.2); s1.x = 2; scene.playing = true;", 4),
            &[(1.0, 0.0), (1.0, 0.0), (2.0, 0.0), (2.0, 0.1)],
        );
    }

    #[test]
    fn a_film_can_be_stopped() {
        let made = Film {
            step: 0.1,
            show: Box::new(|_| true),
            cancel: Arc::new(AtomicBool::new(true)),
        };
        let e = film("loop {}".into(), Vec::new(), Document::default(), made);
        assert_eq!(e.unwrap_err().text, "Stopped");
    }

    fn finish(r: &mut Runner, mut also: impl FnMut()) -> Vec<Event> {
        let mut out = Vec::new();
        let start = Instant::now();
        while r.running() && start.elapsed().as_secs() < 2 {
            out.extend(r.events());
            r.shared.frame_drawn();
            also();
            std::thread::sleep(Duration::from_millis(2));
        }
        out
    }

    #[test]
    fn a_terminal_remembers() {
        let shared = Shared::new(Document::default());
        let mut r = Runner::new(shared.clone(), true);
        let mut ask = |text: &str| {
            r.run(
                text.into(),
                vec!["fn twice(x) { 2 * x }".into(), "oops(".into()],
            );
            finish(&mut r, || ())
        };
        assert_eq!(ask("let a = 20; fn f(x) { x + 1 }"), [Event::Done]);
        assert_eq!(
            ask("f(twice(a))"),
            [Event::Answer("41".into()), Event::Done]
        );
        assert_eq!(
            ask("print(a); s1")[..2],
            [Event::Print("20".into()), Event::Answer("shape 1".into())]
        );
        assert!(matches!(&ask("a.b.c")[0], Event::Trouble(_)));
        assert_eq!(ask("a")[0], Event::Answer("20".into()));
    }

    #[test]
    fn scripts_and_you_at_once() {
        let start = Document::default();
        let shared = Shared::new(start.clone());
        let mut r = Runner::new(shared.clone(), false);
        let (mut base, mut mine) = (start.clone(), start);
        r.run(
            "for i in 0..20 { s1.x = i * 0.1; wait(0.005); } look.glow = 0.5;".into(),
            vec![],
        );
        finish(&mut r, || {
            mine.parts[0].shape.center[1] += 0.01;
            shared.exchange(&mut base, &mut mine);
        });
        shared.exchange(&mut base, &mut mine);
        let c = mine.parts[0].shape.center;
        assert!((c[0] - 1.9).abs() < 1e-9 && c[1] > 0.02, "{c:?}");
        assert_eq!(mine.style.glow, 0.5);
    }

    #[test]
    fn stopping() {
        let shared = Shared::new(Document::default());
        let mut r = Runner::new(shared.clone(), false);
        for text in [
            "loop { }",
            "wait(100);",
            "loop { print(1); }",
            "fn frame(t) { s1.x = t; }",
        ] {
            r.run(text.into(), vec![]);
            std::thread::sleep(Duration::from_millis(30));
            assert!(r.running() && r.stop() && !r.running());
            let then = lock(&shared.doc).clone();
            std::thread::sleep(Duration::from_millis(20));
            assert_eq!(*lock(&shared.doc), then, "{text}: no change after stopping");
            assert!(r.events().is_empty());
        }
        // And it is ready for the next.
        r.run("look.glow = 0;".into(), vec![]);
        assert_eq!(finish(&mut r, || ()), [Event::Done]);
        assert_eq!(lock(&shared.doc).style.glow, 0.0);
    }
}
