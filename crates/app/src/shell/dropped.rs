//! The widgets the owner has dropped in: finding them, asking before one runs, keeping it in its process, and taking it
//! out again when it goes, changes, or stops working.

use super::{
    App, Event, PRETENDING,
    remote::{Heard, Launch, Process, Proxy, Serving, Shared},
};
use crate::{front, power::is_real};
use quartz_core::{
    approval,
    flyout::{Act, Ink, Kind, Look, Part, Role, Sheet},
    lay::{self, Column},
    panel::Rect,
    pe, registry,
    remote::{Down, Policy, Up},
    settings::Item,
    widget::{Spec, State, User},
};
use quartz_platform::{library, sandbox, update::sha256};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime},
};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

/// Wakes us when one that owes an answer has had long enough.
pub const WATCH: usize = 19;
/// How long that is, and within how long a second failure turns one off.
const ANSWER: Duration = Duration::from_secs(5);
const AGAIN: Duration = Duration::from_secs(600);
/// The most that are looked at, and the largest one.
const MOST: usize = 50;
const LARGEST: u64 = 32 << 20;
/// The process of those that ask for nothing. A widget's name can't have the mark.
const SHARED: &str = "_shared";

/// A file that has been read, on a thread of its own.
pub struct Looked {
    file: String,
    found: Option<Found>,
}

/// What a file was found to be, kept until it's written again.
struct Found {
    size: u64,
    written: Option<SystemTime>,
    hash: &'static str,
    spec: &'static Spec,
}

#[derive(Default)]
pub struct Dropped {
    found: BTreeMap<&'static str, Found>,
    /// Files that are being read, each with its size and time, so that none is read twice.
    reading: HashMap<String, (u64, Option<SystemTime>)>,
    proxies: HashMap<Item, Rc<RefCell<Proxy>>>,
    processes: HashMap<String, Process>,
    /// Those that have been asked about, so that one that's waved away stays away.
    asked: HashSet<&'static str>,
    /// When each failed lately.
    failed: HashMap<Item, Vec<Instant>>,
    /// Those that are off for it.
    broken: HashSet<Item>,
    loads: u32,
    runs: u32,
}

/// One that can't run still has a name and a reason to show.
fn unfit(name: &str, file: &str, hash: &'static str, why: String) -> Option<Spec> {
    let manifest = serde_json::json!({"abi": 1, "title": name, "icon": [["box", 4, 4, 20, 20, 3]]});
    let state = State::Unfit(why.leak());
    let user = User {
        file: file.to_owned().leak(),
        hash,
        state,
    };
    Spec::read_user(name, &manifest.to_string(), user).ok()
}

/// What a file is, without running any of it. `None` if its name can't be a widget's.
fn look(path: &Path, name: &str, file: &str) -> Option<(&'static str, Spec)> {
    let mut bytes = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(LARGEST + 1).read_to_end(&mut bytes));
    if read.is_err() {
        return None;
    }
    let hash: &'static str = hex(&sha256(&bytes)).leak();
    let spec = (|| {
        if bytes.len() as u64 > LARGEST {
            return Err("it's too large".to_owned());
        }
        let imports = pe::imports(&bytes).ok_or("it isn't a DLL Quartz can read")?;
        if let Some(one) = pe::unusable(&imports) {
            return Err(format!("it needs {one}, which a widget can't have"));
        }
        let manifest =
            library::manifest(path).map_err(|_| "it has no widget.json inside".to_owned())?;
        let user = User {
            file: file.to_owned().leak(),
            hash,
            state: State::Waiting,
        };
        Spec::read_user(name, &manifest, user)
    })();
    let spec = match spec {
        Ok(spec) => spec,
        Err(why) => unfit(name, file, hash, why)?,
    };
    Some((hash, spec))
}

/// Puts a file that was allowed where it's run from, if it's still the one, and lets the sandbox read it.
fn ready(from: &Path, to: &Path, hash: &str) -> Result<(), String> {
    let copy = || -> std::io::Result<()> {
        if to.exists() {
            return Ok(());
        }
        let bytes = fs::read(from)?;
        if hex(&sha256(&bytes)) != hash {
            return Err(std::io::Error::other("it has changed since"));
        }
        fs::create_dir_all(to.parent().unwrap_or(to))?;
        fs::write(to, bytes)
    };
    copy().map_err(|error| error.to_string())?;
    sandbox::allow_read(to).map_err(|error| error.message())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The same with another state. One that hasn't changed stays the very same.
fn stated(spec: &'static Spec, state: State) -> &'static Spec {
    let Some(user) = &spec.user else {
        return spec;
    };
    if user.state == state || matches!(user.state, State::Unfit(_)) {
        return spec;
    }
    let mut new = spec.clone();
    new.user = Some(User { state, ..*user });
    Box::leak(Box::new(new))
}

impl App {
    fn approved_file(&self) -> PathBuf {
        self.files.home.join("approved.json")
    }

    fn answers(&self) -> approval::Approved {
        approval::read(&fs::read_to_string(self.approved_file()).unwrap_or_default())
    }

    /// Where the copy that runs is, which only the file that was allowed is put into.
    fn copy_of(&self, hash: &str) -> PathBuf {
        self.files.home.join("approved").join(format!("{hash}.dll"))
    }

    /// Looks at the folder and makes what runs match it.
    pub(super) fn find_widgets(&mut self) {
        let answers = self.answers();
        let mut found = BTreeMap::new();
        for (path, size, written) in self.files.dropped().into_iter().take(MOST) {
            let Some(file) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let name = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            let name = name.to_ascii_lowercase().replace('_', "-");
            let kept = self.dropped.found.remove(name.as_str());
            let same = kept.as_ref().is_some_and(|one| {
                (one.size, one.written) == (size, written)
                    && one.spec.user.as_ref().is_some_and(|user| user.file == file)
            });
            if !same {
                self.read_widget(path.clone(), name, file.to_owned(), size, written);
            }
            // One that's being read anew stays as it was until then.
            let Some(mut one) = kept else {
                continue;
            };
            let broken =
                Item::named(one.spec.name).is_some_and(|item| self.dropped.broken.contains(&item));
            let state =
                match approval::state(&answers, one.spec.name, one.hash, one.spec.permissions) {
                    State::Allowed if broken => State::Broken,
                    state => state,
                };
            one.spec = stated(one.spec, state);
            found.insert(one.spec.name, one);
        }
        self.dropped.found = found;
        let specs: Vec<_> = self.dropped.found.values().map(|one| one.spec).collect();
        let before = registry::changes();
        registry::set_user(&specs);
        if registry::changes() != before {
            self.other_widgets();
        }
        self.run_dropped();
    }

    /// Reads a file that's new or written again. It can take a while, as antivirus looks at it first.
    fn read_widget(
        &mut self,
        path: PathBuf,
        name: String,
        file: String,
        size: u64,
        written: Option<SystemTime>,
    ) {
        if self.dropped.reading.insert(file.clone(), (size, written)) == Some((size, written)) {
            return;
        }
        let send = (self.send)();
        std::thread::spawn(move || {
            let found = look(&path, &name, &file).map(|(hash, spec)| Found {
                size,
                written,
                hash,
                spec: Box::leak(Box::new(spec)),
            });
            send(Event::Looked(Looked { file, found }));
        });
    }

    pub(super) fn take_looked(&mut self, looked: Looked) {
        let Looked { file, found } = looked;
        self.dropped.reading.remove(&file);
        let Some(one) = found else {
            self.files.log(&format!(
                "widgets: {file} can't be read, or has a name that can't be a widget's"
            ));
            return;
        };
        if registry::find(one.spec.name)
            .and_then(registry::spec)
            .is_some_and(|other| other.user.is_none())
        {
            self.files.log(&format!(
                "widgets: {file} has the name of one of Quartz's own"
            ));
            return;
        }
        self.dropped.found.insert(one.spec.name, one);
        self.find_widgets();
    }

    /// Another set of widgets is there, or one of them stands elsewhere.
    fn other_widgets(&mut self) {
        let items: Vec<Item> = Item::all()
            .iter()
            .copied()
            .filter(|item| item.widget().is_some_and(|spec| spec.user.is_some()))
            .collect();
        self.widgets
            .retain(|(item, _)| !self.dropped.proxies.contains_key(item) || items.contains(item));
        self.dropped.proxies.retain(|item, _| items.contains(item));
        for item in items {
            let Some(spec) = item.widget() else {
                continue;
            };
            match self.dropped.proxies.get(&item) {
                Some(proxy) => proxy.borrow_mut().set_spec(spec),
                None => {
                    self.dropped.loads += 1;
                    let proxy = Rc::new(RefCell::new(Proxy::new(self.dropped.loads, spec)));
                    self.widgets.push((item, Box::new(Shared(proxy.clone()))));
                    self.dropped.proxies.insert(item, proxy);
                }
            }
        }
        // The file's text means something else now.
        self.adopt(self.text.clone());
        self.stale = true;
        if let Some(panel) = &mut self.panel {
            panel.other_widgets();
        }
    }

    /// Starts, restarts and ends the processes, so that each holds just what it should.
    fn run_dropped(&mut self) {
        let mut wanted: BTreeMap<String, Vec<(Item, &'static Spec)>> = BTreeMap::new();
        for one in self.dropped.found.values() {
            let spec = one.spec;
            let Some(item) = Item::named(spec.name) else {
                continue;
            };
            if spec
                .user
                .as_ref()
                .is_some_and(|user| user.state == State::Allowed)
            {
                let key = match spec.permissions.is_empty() {
                    true => SHARED.to_owned(),
                    false => spec.name.to_owned(),
                };
                wanted.entry(key).or_default().push((item, spec));
            }
        }
        // A file that's replaced makes for another spec, and so does one that's allowed less.
        let same = |process: &Process, key: &str| {
            let now = wanted.get(key).map(Vec::as_slice).unwrap_or_default();
            now.len() == process.members.len()
                && now.iter().all(|(item, spec)| {
                    process.members.iter().any(|(id, member)| {
                        member == item
                            && self
                                .dropped
                                .proxies
                                .get(item)
                                .is_some_and(|proxy| proxy.borrow().runs(*id, spec))
                    })
                })
        };
        let gone: Vec<String> = self
            .dropped
            .processes
            .iter()
            .filter(|(key, process)| !same(process, key))
            .map(|(key, _)| key.clone())
            .collect();
        for key in gone {
            self.end_process(&key);
        }
        for (key, members) in wanted {
            if !self.dropped.processes.contains_key(&key) {
                self.start_process(&key, &members);
            }
        }
    }

    fn end_process(&mut self, key: &str) {
        if let Some(process) = self.dropped.processes.remove(key) {
            process.end();
            for item in process.members.values() {
                if let Some(proxy) = self.dropped.proxies.get(item) {
                    proxy.borrow_mut().unloaded();
                }
            }
        }
    }

    fn start_process(&mut self, key: &str, members: &[(Item, &'static Spec)]) {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                return self
                    .files
                    .log(&format!("widgets: their process can't be started: {error}"));
            }
        };
        let files: Vec<(PathBuf, PathBuf, &str)> = members
            .iter()
            .filter_map(|(_, spec)| {
                let user = spec.user.as_ref()?;
                Some((
                    self.files.widgets().join(user.file),
                    self.copy_of(user.hash),
                    user.hash,
                ))
            })
            .collect();
        // Only a test's stand-ins are any of its business.
        let variables: Vec<(OsString, OsString)> = std::env::vars_os()
            .filter(|(name, _)| !is_real() && name.to_string_lossy().starts_with("QUARTZ_"))
            .collect();
        let send = Mutex::new((self.send)());
        let tell = move |heard| {
            let send = send.lock().unwrap_or_else(PoisonError::into_inner);
            send(Event::Hosted(heard));
        };
        self.dropped.runs += 1;
        let launch = Launch {
            exe: exe.clone(),
            key: key.into(),
            run: self.dropped.runs,
            variables,
        };
        let prepare = move || {
            sandbox::allow_read(&exe).map_err(|error| error.message())?;
            files
                .iter()
                .try_for_each(|(from, to, hash)| ready(from, to, hash))
        };
        let mut process = Process::start(launch, prepare, tell);
        for &(item, spec) in members {
            let (Some(user), Some(proxy)) = (&spec.user, self.dropped.proxies.get(&item).cloned())
            else {
                continue;
            };
            let path = self.copy_of(user.hash);
            let kept = self
                .files
                .home
                .join("kept")
                .join(format!("{}.json", spec.name));
            let policy = Policy::of(spec.permissions, !is_real());
            let mut proxy = proxy.borrow_mut();
            // A new number, so that nothing said by or to an earlier one is taken for this one's.
            self.dropped.loads += 1;
            proxy.id = self.dropped.loads;
            let load = Down::Load {
                id: proxy.id,
                path: path.to_string_lossy().into_owned(),
                name: spec.name.into(),
                real: is_real(),
                kept: fs::read_to_string(&kept).ok(),
            };
            process.serve(
                proxy.id,
                item,
                Serving::new(spec, policy, kept, self.files.clone()),
            );
            let line = process.line();
            if let Ok(load) = serde_json::to_vec(&load) {
                _ = line.send(load);
            }
            proxy.loaded(line, spec);
        }
        self.dropped.processes.insert(key.into(), process);
    }

    /// From a process. Whether the screen has to be looked at again.
    pub(super) fn heard(&mut self, heard: Heard) -> bool {
        let (key, run, told) = match heard {
            Heard::Told(key, run, told) => (key, run, Some(told)),
            Heard::Gone(key, run) => (key, run, None),
            Heard::Ready(key, run, pid) => {
                self.started(&key, run, pid);
                return false;
            }
            Heard::Failed(key, run, why) => {
                let process = self
                    .dropped
                    .processes
                    .get(&key)
                    .filter(|process| process.run == run);
                let guilty: Vec<Item> = process
                    .map(|process| process.members.values().copied().collect())
                    .unwrap_or_default();
                if guilty.is_empty() {
                    return false;
                }
                self.failed(
                    &key,
                    &guilty,
                    &format!("its process can't be started: {why}"),
                );
                return true;
            }
        };
        let Some(process) = self
            .dropped
            .processes
            .get(&key)
            .filter(|process| process.run == run)
        else {
            return false;
        };
        let Some(told) = told else {
            // With none that it could be, it was any of them.
            let waiting =
                |item: &Item| Some(self.dropped.proxies.get(item)?.borrow().waiting_since()?);
            let oldest = process
                .members
                .values()
                .filter_map(|item| Some((waiting(item)?, *item)))
                .min_by_key(|one| one.0);
            let guilty = match oldest {
                Some(one) => vec![one.1],
                None => process.members.values().copied().collect(),
            };
            self.failed(&key, &guilty, "its process ended");
            return true;
        };
        let Some(&item) = process.members.get(&told.from) else {
            return false;
        };
        let Some(proxy) = self.dropped.proxies.get(&item).cloned() else {
            return false;
        };
        let (state, to_top, set, trouble) = match told.msg {
            Up::State(state) => (Some(*state), false, None, None),
            Up::Done {
                n,
                state,
                to_top,
                set,
                trouble,
            } => {
                proxy.borrow_mut().answered(n);
                (state.map(|state| *state), to_top, set, trouble)
            }
            Up::Crash(why) => {
                self.failed(&key, &[item], &why);
                return true;
            }
            _ => return false,
        };
        if let Some(why) = trouble {
            self.refused = Some(why);
        }
        if let Some((key, value)) = set {
            self.set_of_widget(item, &key, value);
        }
        if to_top
            && let Some(open) = self.flyouts.last_mut()
            && let Err(error) = open.to_top()
        {
            self.files.log(&format!("{}: {error}", item.name()));
        }
        let Some(state) = state else {
            self.watch_dropped();
            return false;
        };
        if !proxy.borrow_mut().show(state, item) {
            self.failed(&key, &[item], "it showed what Quartz can't draw");
            return true;
        }
        let before = self.faces;
        self.look_at_widgets();
        let shown = self.panel.is_some() || self.open_flyout().is_some() || self.opening.is_some();
        shown || before != self.faces
    }

    /// A process is there, so from now on what it owes is waited for.
    fn started(&mut self, key: &str, run: u32, pid: u32) {
        let Some(process) = self
            .dropped
            .processes
            .get_mut(key)
            .filter(|process| process.run == run)
        else {
            return;
        };
        process.ready = true;
        for item in process.members.values() {
            if let Some(proxy) = self.dropped.proxies.get(item) {
                proxy.borrow_mut().forgive();
            }
        }
        self.files
            .log(&format!("widgets: process {pid} runs {key}"));
        self.watch_dropped();
    }

    /// One crashed or hung. Its process is started once more, and the second time in a while it stays off.
    fn failed(&mut self, key: &str, guilty: &[Item], why: &str) {
        self.end_process(key);
        for &item in guilty {
            self.files.log(&format!("widgets: {}: {why}", item.name()));
            let times = self.dropped.failed.entry(item).or_default();
            times.retain(|time| time.elapsed() < AGAIN);
            times.push(Instant::now());
            if times.len() >= 2 {
                self.dropped.broken.insert(item);
            }
        }
        self.find_widgets();
        self.take_font();
        self.look_at_widgets();
    }

    /// Sets the timer for the one that has waited longest, if any waits.
    pub(super) fn watch_dropped(&self) {
        let running = self
            .dropped
            .processes
            .values()
            .filter(|process| process.ready);
        let oldest = running
            .flat_map(|process| process.members.values())
            .filter_map(|item| self.dropped.proxies.get(item)?.borrow().waiting_since())
            .min();
        unsafe {
            match oldest {
                Some(since) => {
                    let left = ANSWER.saturating_sub(since.elapsed()).as_millis() as u32 + 20;
                    SetTimer(Some(self.window), WATCH, left, None);
                }
                None => _ = KillTimer(Some(self.window), WATCH),
            }
        }
    }

    /// Ends those that haven't answered in time.
    pub(super) fn end_hung(&mut self) {
        let late = |item: &Item| {
            let since = self
                .dropped
                .proxies
                .get(item)
                .and_then(|proxy| proxy.borrow().waiting_since());
            since.is_some_and(|since| since.elapsed() >= ANSWER)
        };
        let hung: Vec<(String, Item)> = self
            .dropped
            .processes
            .iter()
            .filter(|(_, process)| process.ready)
            .filter_map(|(key, process)| {
                Some((
                    key.clone(),
                    *process.members.values().find(|item| late(item))?,
                ))
            })
            .collect();
        for (key, item) in hung {
            self.failed(&key, &[item], "it didn't answer");
        }
        self.watch_dropped();
    }

    /// How large their flyouts' text is to be.
    pub(super) fn size_dropped(&self) {
        for proxy in self.dropped.proxies.values() {
            proxy.borrow_mut().rem(self.settings.theme.font_size);
        }
    }

    /// The PC slept, which isn't the widgets' doing.
    pub(super) fn forgive_dropped(&mut self) {
        for proxy in self.dropped.proxies.values() {
            proxy.borrow_mut().forgive();
        }
    }

    /// The owner's yes or no.
    pub(super) fn allow(&mut self, item: Item, allow: bool) {
        let Some(one) = self.dropped.found.get(item.name()) else {
            return;
        };
        let mut answers = self.answers();
        approval::answer(
            &mut answers,
            one.spec.name,
            one.hash,
            one.spec.permissions,
            allow,
        );
        let written = serde_json::to_string_pretty(&answers)
            .map_err(std::io::Error::from)
            .and_then(|text| fs::write(self.approved_file(), text));
        if let Err(error) = written {
            self.files
                .log(&format!("widgets: your answer can't be written: {error}"));
        }
        self.try_again(item);
    }

    pub(super) fn try_again(&mut self, item: Item) {
        self.dropped.broken.remove(&item);
        self.dropped.failed.remove(&item);
        self.find_widgets();
        self.take_font();
        self.look_at_widgets();
    }

    /// Reads every file anew, and starts them all over.
    pub(super) fn reload_widgets(&mut self) {
        for key in self.dropped.processes.keys().cloned().collect::<Vec<_>>() {
            self.end_process(&key);
        }
        self.dropped.found.clear();
        self.dropped.reading.clear();
        self.dropped.broken.clear();
        self.dropped.failed.clear();
        self.find_widgets();
        self.take_font();
        self.look_at_widgets();
    }

    fn waiting(&self) -> impl Iterator<Item = &Found> {
        let waits = |one: &&Found| {
            one.spec
                .user
                .as_ref()
                .is_some_and(|user| user.state == State::Waiting)
        };
        self.dropped.found.values().filter(waits)
    }

    pub(super) fn widgets_wait(&self) -> bool {
        self.waiting().next().is_some()
    }

    /// Opens the question by itself when there's a new one, but not over a game, nor in place of what's open.
    pub(super) fn ask_about_widgets(&mut self) -> windows_core::Result<()> {
        // Its file may be taken away while it's asked about.
        if !self.widgets_wait()
            && self
                .open_flyout()
                .is_some_and(|open| open.kind == Kind::Approval)
        {
            return self.close_flyout(false);
        }
        if self.hidden || self.opening.is_some() || self.open_flyout().is_some() {
            return Ok(());
        }
        if self
            .waiting()
            .all(|one| self.dropped.asked.contains(one.hash))
        {
            return Ok(());
        }
        let free = |strip: &crate::strip::Strip| {
            let (_, front) = front::look(strip.screen.rect, false);
            strip.bar.warning_anchor().is_some()
                && (PRETENDING.get()
                    || !front.exclusive && (front.shell_or_ours || !front.fills_monitor))
        };
        let Some(at) = self.strips.iter().position(free) else {
            return Ok(());
        };
        let hashes: Vec<&'static str> = self.waiting().map(|one| one.hash).collect();
        self.dropped.asked.extend(hashes);
        self.toggle_flyout(Kind::Approval, at, false)
    }

    /// For each that waits: its name, what it asks for, and yes or no.
    pub(super) fn approval_sheet(&self) -> Sheet {
        let rem = self.settings.theme.font_size;
        let mut column = Column::wide(rem, 21.0);
        for one in self.waiting() {
            let spec = one.spec;
            let name = spec.name;
            let mut lines = vec![(spec.title.to_owned(), lay::TITLE, Ink::Text, true)];
            let file = spec.user.as_ref().map_or(name, |user| user.file);
            lines.push((
                format!("{file} runs someone's program"),
                lay::SMALL,
                Ink::Quiet,
                false,
            ));
            let asks = match spec.permissions.is_empty() {
                true => "It asks for no permissions",
                false => "It asks to:",
            };
            lines.push((asks.into(), 1.0, Ink::Text, false));
            let each = spec
                .permissions
                .iter()
                .map(|may| format!("• {}", may.shown_as()));
            lines.extend(each.map(|line| (line, 1.0, Ink::Text, false)));
            column.heading("New widget");
            let tall = |size: f32| 1.45 * size * rem;
            let inside: f32 = lines.iter().map(|line| tall(line.1)).sum();
            let tile = column.tile(inside + 2.0 * lay::PAD * rem, lay::NEAR);
            column.put(lay::part(
                &format!("{name} tile"),
                tile,
                Look::Tile { lit: false },
            ));
            let mut y = tile.y + lay::PAD * rem;
            for (at, (text, size, ink, strong)) in lines.iter().enumerate() {
                let rect = Rect::new(
                    tile.x + lay::PAD * rem,
                    y,
                    tile.width - 2.0 * lay::PAD * rem,
                    tall(*size),
                );
                let look = lay::aligned(lay::text(text, size * rem, *ink), *strong, 0.0);
                column.put(Part {
                    name: text.clone(),
                    role: Role::Text,
                    ..lay::part(&format!("{name} line {at}"), rect, look)
                });
                y += rect.height;
            }
            let row = column.tile(2.4 * rem, lay::APART);
            let wide = (row.width - lay::NEAR * rem) / 2.0;
            for (at, (says, yes)) in [("Allow", true), ("Deny", false)].into_iter().enumerate() {
                let x = row.x + at as f32 * (wide + lay::NEAR * rem);
                let rect = Rect::new(x, row.y, wide, row.height);
                column.put(Part {
                    name: format!("{says} {}", spec.title),
                    role: Role::Button,
                    act: Some(Act::Allow(name.into(), yes)),
                    ..lay::part(&format!("{name} {says}"), rect, Look::Tile { lit: yes })
                });
                let words = lay::aligned(lay::text(says, rem, Ink::Text), yes, 0.5);
                column.put(lay::part(&format!("{name} {says} words"), rect, words));
            }
        }
        column.end()
    }

    pub(super) fn answer_widget(&mut self, name: &str, allow: bool) {
        if let Some(item) = Item::named(name) {
            self.allow(item, allow);
        }
        if !self.widgets_wait()
            && self
                .open_flyout()
                .is_some_and(|open| open.kind == Kind::Approval)
            && let Err(error) = self.close_flyout(true)
        {
            self.files.log(&format!("widgets: {error}"));
        }
    }

    /// What the warning sign says of them.
    pub(super) fn widget_troubles(&self) -> Vec<String> {
        let said = |one: &Found| match one.spec.user.as_ref()?.state {
            State::Waiting => Some(format!("{} waits for your permission", one.spec.title)),
            State::Broken => Some(format!(
                "{} stopped working: Settings, Config",
                one.spec.title
            )),
            _ => None,
        };
        self.dropped.found.values().filter_map(said).collect()
    }
}
