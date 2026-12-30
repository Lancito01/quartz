//! Quartz's end of the line to a widget the owner has dropped in: what it shows, as last told, what's sent to it, and the
//! threads that pass bytes to and from the sandboxed process it's in. Nothing here waits for a widget.

use crate::files::Files;
use quartz_core::{
    flyout::Sheet,
    remote::{
        Datagram, Down, Event as Sent, Net, Op, Policy, Reply, Socket, State, Told, Up, read_frame,
        write_frame,
    },
    settings::Item,
    widget::{self, Face, Spec},
};
use quartz_platform::{net::Direct, sandbox};
use quartz_widget::{Done, Input, News, Widget};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// What one of them may hold open and be waiting for at once, and say in a second. More is taken as a crash.
const HANDLES: usize = 16;
const CALLS: usize = 32;
const MESSAGES: u32 = 500;
/// The longest anything on the network is waited for.
const PATIENCE: Duration = Duration::from_secs(600);
/// The most that's read at once.
const PIECE: usize = 64 * 1024;

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From a host's thread to the one that draws. `u32` is which run of the host it was.
pub enum Heard {
    Told(String, u32, Told),
    /// The process has ended, or said what nobody should.
    Gone(String, u32),
    /// It has started, with this id.
    Ready(String, u32, u32),
    /// It couldn't be started.
    Failed(String, u32, String),
}

/// What the threads need of one of them.
pub struct Serving {
    pub name: &'static str,
    pub policy: Policy,
    pub kept: PathBuf,
    files: Files,
    open: Mutex<HashMap<u32, Held>>,
    next: AtomicU32,
    calls: AtomicUsize,
}

#[derive(Clone)]
enum Held {
    Socket(Arc<dyn Socket>),
    Datagram(Arc<dyn Datagram>),
}

impl Serving {
    pub fn new(spec: &Spec, policy: Policy, kept: PathBuf, files: Files) -> Self {
        Self {
            name: spec.name,
            policy,
            kept,
            files,
            open: Mutex::default(),
            next: AtomicU32::new(1),
            calls: AtomicUsize::new(0),
        }
    }

    fn hold(&self, one: Held) -> Result<u32, String> {
        let mut open = lock(&self.open);
        if open.len() >= HANDLES {
            return Err("it has too much open".into());
        }
        let handle = self.next.fetch_add(1, Ordering::Relaxed);
        open.insert(handle, one);
        Ok(handle)
    }

    fn held(&self, handle: u32) -> Result<Held, String> {
        lock(&self.open)
            .get(&handle)
            .cloned()
            .ok_or_else(|| "that's not open".into())
    }

    fn perform(&self, op: Op) -> Result<Reply, String> {
        let net = Direct(self.policy);
        let time = |ms: u64| Duration::from_millis(ms).min(PATIENCE);
        Ok(match op {
            Op::Http(request) => Reply::Http(net.http(&request)?),
            Op::Open(request, ms) => {
                let (status, answer) = net.open(&request, time(ms))?;
                Reply::Opened(self.hold(Held::Socket(answer.into()))?, status)
            }
            Op::WebSocket(request, ms) => {
                let socket = net.websocket(&request, time(ms))?;
                Reply::Opened(self.hold(Held::Socket(socket.into()))?, 101)
            }
            Op::Tcp(host, port) => {
                Reply::Opened(self.hold(Held::Socket(net.tcp(&host, port)?.into()))?, 0)
            }
            Op::Udp => Reply::Opened(self.hold(Held::Datagram(net.udp()?.into()))?, 0),
            Op::Send { handle, data, to } => {
                match (self.held(handle)?, to) {
                    (Held::Socket(socket), None) => socket.send(&data)?,
                    (Held::Datagram(socket), Some(to)) => socket.send_to(&data, &to)?,
                    _ => return Err("that doesn't send so".into()),
                }
                Reply::Done
            }
            Op::Recv { handle, ms } => {
                let mut into = vec![0; PIECE];
                let (length, from) = match self.held(handle)? {
                    Held::Socket(socket) => (socket.recv(&mut into, time(ms))?, None),
                    Held::Datagram(socket) => match socket.recv_from(&mut into, time(ms))? {
                        Some((length, from)) => (length, Some(from)),
                        None => return Ok(Reply::Done),
                    },
                };
                into.truncate(length);
                Reply::Data { data: into, from }
            }
            Op::Close(handle) => {
                lock(&self.open).remove(&handle);
                Reply::Done
            }
            Op::Mdns(service, ms) => Reply::Found(net.mdns(&service, time(ms))?),
        })
    }

    /// What it wants kept, in a file only Quartz writes.
    fn keep(&self, text: Option<String>) {
        let done = match text {
            Some(text) if text.len() <= 256 * 1024 => {
                let folder = self.kept.parent().map_or(Ok(()), std::fs::create_dir_all);
                folder.and_then(|()| std::fs::write(&self.kept, text))
            }
            Some(_) => Err(std::io::ErrorKind::FileTooLarge.into()),
            None => match std::fs::remove_file(&self.kept) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };
        if let Err(error) = done {
            self.files.log(&format!(
                "{}: what it keeps can't be written: {error}",
                self.name
            ));
        }
    }
}

/// One sandboxed process and what's in it.
pub struct Process {
    /// Once it's there. Dropping it ends the process.
    child: Arc<Mutex<Option<sandbox::Child>>>,
    ended: Arc<AtomicBool>,
    to: mpsc::Sender<Vec<u8>>,
    serving: Arc<Mutex<HashMap<u32, Arc<Serving>>>>,
    pub run: u32,
    /// It has started, so what it owes an answer to is waited for.
    pub ready: bool,
    /// Its widgets, by the number each was loaded with.
    pub members: HashMap<u32, Item>,
}

/// What a process is started with.
pub struct Launch {
    pub exe: PathBuf,
    pub key: String,
    pub run: u32,
    pub variables: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}

impl Process {
    /// Starts it on a thread of its own, as antivirus can take long over it; what's sent meanwhile waits. `prepare` runs
    /// there first, and `tell` hands what it says to the thread that draws.
    pub fn start(
        launch: Launch,
        prepare: impl FnOnce() -> Result<(), String> + Send + 'static,
        tell: impl Fn(Heard) + Send + 'static,
    ) -> Self {
        let (to, queue) = mpsc::channel::<Vec<u8>>();
        let serving = Arc::new(Mutex::new(HashMap::<u32, Arc<Serving>>::new()));
        let child = Arc::new(Mutex::new(None));
        let ended = Arc::new(AtomicBool::new(false));
        let (all, answers, holds, gone) =
            (serving.clone(), to.clone(), child.clone(), ended.clone());
        let run = launch.run;
        std::thread::spawn(move || {
            let Launch {
                exe,
                key,
                run,
                variables,
            } = launch;
            let started = prepare().and_then(|()| {
                let container = format!("quartz.widget.{key}");
                sandbox::spawn(&exe, "widget-host", &container, &variables)
                    .map_err(|error| error.message())
            });
            let mut pipes = match started {
                Ok((child, pipes)) => {
                    let mut holds = lock(&holds);
                    if gone.load(Ordering::Acquire) {
                        return;
                    }
                    tell(Heard::Ready(key.clone(), run, child.id()));
                    *holds = Some(child);
                    pipes
                }
                Err(error) => return tell(Heard::Failed(key, run, error)),
            };
            std::thread::spawn(move || {
                for bytes in queue {
                    if write_frame(&mut pipes.to, &bytes).is_err() {
                        return;
                    }
                }
            });
            let (mut since, mut count) = (Instant::now(), 0);
            while let Some(bytes) = read_frame(&mut pipes.from) {
                if since.elapsed() >= Duration::from_secs(1) {
                    (since, count) = (Instant::now(), 0);
                }
                count += 1;
                let Ok(told) = serde_json::from_slice::<Told>(&bytes) else {
                    break;
                };
                if count > MESSAGES {
                    break;
                }
                let Some(one) = lock(&all).get(&told.from).cloned() else {
                    continue;
                };
                match told.msg {
                    Up::Call { call, op } => serve(one, told.from, call, op, &answers),
                    Up::Keep(text) => one.keep(text),
                    Up::Log(mut text) => {
                        text.retain(|c| !c.is_control());
                        let text: String = text.chars().take(500).collect();
                        one.files.log(&format!("{}: {text}", one.name));
                    }
                    msg => tell(Heard::Told(
                        key.clone(),
                        run,
                        Told {
                            from: told.from,
                            msg,
                        },
                    )),
                }
            }
            tell(Heard::Gone(key, run));
        });
        Self {
            child,
            ended,
            to,
            serving,
            run,
            ready: false,
            members: HashMap::new(),
        }
    }

    pub fn serve(&mut self, id: u32, item: Item, serving: Serving) {
        lock(&self.serving).insert(id, Arc::new(serving));
        self.members.insert(id, item);
    }

    pub fn line(&self) -> mpsc::Sender<Vec<u8>> {
        self.to.clone()
    }

    pub fn end(&self) {
        self.ended.store(true, Ordering::Release);
        lock(&self.child).take();
    }
}

/// Does what it asks on a thread of its own, as it can take long, and sends the answer.
fn serve(one: Arc<Serving>, id: u32, call: u32, op: Op, to: &mpsc::Sender<Vec<u8>>) {
    let to = to.clone();
    let answer = move |result| {
        if let Ok(bytes) = serde_json::to_vec(&Down::Reply { id, call, result }) {
            _ = to.send(bytes);
        }
    };
    // Closing only forgets, and has to come before what's asked after it.
    if let Op::Close(_) = op {
        return answer(one.perform(op));
    }
    if one.calls.fetch_add(1, Ordering::Relaxed) >= CALLS {
        one.calls.fetch_sub(1, Ordering::Relaxed);
        return answer(Err("it's waiting for too much at once".into()));
    }
    let spawned = std::thread::Builder::new()
        .stack_size(256 << 10)
        .spawn(move || {
            let result = one.perform(op);
            one.calls.fetch_sub(1, Ordering::Relaxed);
            answer(result);
        });
    _ = spawned;
}

/// One of them as the thread that draws has it.
pub struct Proxy {
    pub id: u32,
    spec: &'static Spec,
    /// The one that's loaded.
    runs: Option<&'static Spec>,
    state: State,
    /// Set while it's loaded.
    line: Option<mpsc::Sender<Vec<u8>>>,
    /// Behind a `RefCell`, as asking for its sheet can make it send what size it's to be.
    sent: RefCell<Sent_>,
    rem: f32,
}

#[derive(Default)]
struct Sent_ {
    n: u32,
    /// Those it hasn't answered yet, and since when.
    waiting: VecDeque<(u32, Instant)>,
    options: Option<Value>,
    wanted: Option<(bool, bool, f32)>,
}

/// Texts of widgets that Quartz holds on to for good. There are only so many, so that a widget can't fill the memory.
fn keep(text: &str) -> &'static str {
    static KEPT: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut kept = lock(&KEPT);
    let kept = kept.get_or_insert_default();
    if let Some(one) = kept.get(text) {
        return one;
    }
    if kept.len() >= 500 {
        return "…";
    }
    let one: &'static str = text.chars().take(200).collect::<String>().leak();
    kept.insert(one);
    one
}

impl Proxy {
    pub fn new(id: u32, spec: &'static Spec) -> Self {
        Self {
            id,
            spec,
            runs: None,
            state: State::default(),
            line: None,
            sent: RefCell::default(),
            rem: 14.0,
        }
    }

    /// Loaded in a process, which hears from now on.
    pub fn loaded(&mut self, line: mpsc::Sender<Vec<u8>>, spec: &'static Spec) {
        (self.line, self.runs) = (Some(line), Some(spec));
        *self.sent.get_mut() = Sent_::default();
    }

    /// Not loaded any more: it shows nothing.
    pub fn unloaded(&mut self) {
        (self.line, self.runs) = (None, None);
        self.state = State::default();
        *self.sent.get_mut() = Sent_::default();
    }

    /// Whether what's loaded as this number is that one.
    pub fn runs(&self, id: u32, spec: &'static Spec) -> bool {
        self.id == id && self.runs.is_some_and(|runs| std::ptr::eq(runs, spec))
    }

    /// Waits anew for what it owes.
    pub fn forgive(&mut self) {
        let now = Instant::now();
        self.sent
            .get_mut()
            .waiting
            .iter_mut()
            .for_each(|one| one.1 = now);
    }

    pub fn set_spec(&mut self, spec: &'static Spec) {
        self.spec = spec;
    }

    pub fn rem(&mut self, rem: f32) {
        self.rem = rem;
    }

    fn send(&self, event: Sent) {
        let Some(line) = &self.line else {
            return;
        };
        let mut sent = self.sent.borrow_mut();
        sent.n += 1;
        let n = sent.n;
        if let Ok(bytes) = serde_json::to_vec(&Down::Event {
            id: self.id,
            n,
            event,
        }) {
            sent.waiting.push_back((n, Instant::now()));
            _ = line.send(bytes);
        }
    }

    /// Since when it has owed an answer.
    pub fn waiting_since(&self) -> Option<Instant> {
        self.sent.borrow().waiting.front().map(|one| one.1)
    }

    /// What it says it shows now. Whether it's one Quartz takes.
    pub fn show(&mut self, state: State, item: Item) -> bool {
        state.safe(item).map(|state| self.state = state).is_some()
    }

    pub fn answered(&mut self, n: u32) {
        self.sent.get_mut().waiting.retain(|one| one.0 > n);
    }

    fn want(&self, on_bar: bool, open: bool) {
        let now = Some((on_bar, open, self.rem));
        if self.line.is_some() && self.sent.borrow().wanted != now {
            self.sent.borrow_mut().wanted = now;
            let rem = self.rem;
            self.send(Sent::Wanted { on_bar, open, rem });
        }
    }
}

/// A proxy is both among the widgets and with those that look after the processes.
pub struct Shared(pub Rc<RefCell<Proxy>>);

impl Widget for Shared {
    fn options(&mut self, options: &Value) {
        let proxy = self.0.borrow();
        if proxy.line.is_some() && proxy.sent.borrow().options.as_ref() != Some(options) {
            proxy.sent.borrow_mut().options = Some(options.clone());
            proxy.send(Sent::Options(options.clone()));
        }
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        self.0.borrow().want(on_bar, open);
    }

    fn told(&mut self, _news: News) {}

    fn face(&self) -> Option<Face> {
        self.0.borrow().state.face.clone()
    }

    fn idle(&self) -> &'static str {
        let proxy = self.0.borrow();
        match proxy.spec.user.as_ref().map(|user| user.state) {
            Some(widget::State::Waiting) => "it waits for your permission, at the warning sign",
            Some(widget::State::Denied) => "you haven't allowed it",
            Some(widget::State::Broken) => "it stopped working",
            Some(widget::State::Unfit(why)) => why,
            _ if proxy.state.idle.is_empty() => "it has nothing to show",
            _ => keep(&proxy.state.idle),
        }
    }

    fn ready(&self) -> bool {
        self.0.borrow().state.ready
    }

    fn sheet(&self, _rem: f32) -> Sheet {
        self.0.borrow().state.sheet.clone().unwrap_or_default()
    }

    fn input(&mut self, input: Input) -> Done {
        let event = match input {
            // Only built-in ones are ticked.
            Input::Tick => return Done::Nothing,
            Input::Middle => Sent::Middle,
            Input::Wheel(steps) => Sent::Wheel(steps),
            Input::Control(which) => Sent::Control(which),
            Input::Tab(key) => Sent::Tab(key.into()),
            Input::Key(does) => Sent::Key(does.into()),
            Input::Act { does, middle } => Sent::Act {
                does: does.into(),
                middle,
            },
            Input::Slide { does, value, done } => Sent::Slide {
                does: does.into(),
                value,
                done,
            },
            Input::Point { does, x, y, done } => Sent::Point {
                does: does.into(),
                x,
                y,
                done,
            },
            Input::Button(id) => Sent::Button(id.into()),
            Input::Woke => Sent::Woke,
            Input::TimeChanged => Sent::TimeChanged,
            Input::Settings => Sent::Settings,
            // Only a built-in one has icons, something to type in, or something else on each monitor.
            _ => return Done::Nothing,
        };
        self.0.borrow().send(event);
        Done::Nothing
    }

    fn notes(&self) -> Vec<(&'static str, String, bool)> {
        let notes = &self.0.borrow().state.notes;
        notes
            .iter()
            .map(|(key, said, wrong)| (keep(key), said.clone(), *wrong))
            .collect()
    }

    fn button(&self, id: &str) -> Option<&'static str> {
        let proxy = self.0.borrow();
        proxy
            .state
            .buttons
            .iter()
            .find(|one| one.0 == id)
            .map(|one| keep(&one.1))
    }

    fn status(&self) -> Value {
        let proxy = self.0.borrow();
        let mut status = match &proxy.state.status {
            Value::Object(all) => Value::Object(all.clone()),
            _ => json!({}),
        };
        status["loaded"] = proxy.line.is_some().into();
        status
    }
}
