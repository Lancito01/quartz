//! What AI programs on this PC keep about how much of their plans is used, and what the owner's own file or address says. The
//! thread sleeps until one of their folders changes, and rests while nothing shows any of it. Of what it reads, only the
//! limits stay.

use super::{
    account::{Account, Limit, Org, claude, claude_app, codex, codex_account, keep, merge, own},
    live::{self, Program},
};
use quartz_widget::{
    given::Address,
    json,
    private::http::{Host, request},
};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{ErrorKind, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0},
    Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW,
        FindNextChangeNotification,
    },
    System::Threading::{
        CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
    },
};
use windows_core::{HSTRING, PCWSTR};

/// Longer ones aren't read. A month of the Claude app's history is far from it.
const MOST: u64 = 4 << 20;
/// How much of the end of a log of Codex is read, which says its limits after every answer.
const END: u64 = 256 << 10;
/// A log that nothing was added to for so long says nothing of use.
const FRESH: Duration = Duration::from_secs(8 * 24 * 3600);
/// How many logs are read, and in how many of the newest folders, of which there's one for each day.
const LOGS: usize = 12;
const DAYS: usize = 60;
/// Programs write in several steps. Longer and longer while what changes in their folders is something else.
const SETTLE: Duration = Duration::from_secs(1);
const SETTLE_LONG: Duration = Duration::from_secs(10);
/// How often the owner's address is asked, and at most when the flyout opens.
const ASK: Duration = Duration::from_secs(5 * 60);
const ASK_AGAIN: Duration = Duration::from_secs(60);

pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs() as i64)
}

/// Where programs keep things.
#[derive(Clone, Debug, Default)]
pub struct Folders {
    /// The data folder of the Claude app is one of these, or in one of these.
    pub claude_app: Vec<PathBuf>,
    pub claude_apps: Vec<PathBuf>,
    pub codex: Option<PathBuf>,
    /// Where our status line for Claude Code leaves what it's told.
    pub claude_code: PathBuf,
    /// The programs that can be asked, in the order of `Program::ALL`.
    pub programs: [Option<PathBuf>; 2],
}

/// What to look at.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Look {
    pub claude_app: bool,
    pub codex: bool,
    /// Whether the programs themselves are asked.
    pub live: bool,
    pub file: Option<PathBuf>,
    pub address: Option<Address>,
}

/// All that's known, and what's wrong with the owner's own.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Known {
    pub accounts: Vec<Account>,
    pub file: Option<String>,
    pub address: Option<String>,
}

const FILE: &str = "the own file";
const ADDRESS: &str = "the own address";

enum Message {
    /// None while nothing shows it.
    Look(Option<Look>),
    /// Someone's looking closely, or the PC slept.
    Again,
}

/// Handles go to another thread, which Windows doesn't mind.
struct Bell(HANDLE);
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}

impl Drop for Bell {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.0) };
    }
}

pub struct Limits {
    tx: Option<Sender<Message>>,
    bell: std::sync::Arc<Bell>,
}

impl Drop for Limits {
    fn drop(&mut self) {
        self.tx = None;
        unsafe { _ = SetEvent(self.bell.0) };
    }
}

impl Limits {
    /// Reads nothing before it's told what to look at.
    pub fn start(
        folders: Folders,
        report: impl Fn(Known) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> windows_core::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let bell = Bell(unsafe { CreateEventW(None, false, false, PCWSTR::null())? });
        let bell = std::sync::Arc::new(bell);
        let heard = bell.clone();
        std::thread::spawn(move || {
            let mut reader = Reader::new(folders, Box::new(log));
            watch(&mut reader, &rx, &heard, &report);
        });
        Ok(Self { tx: Some(tx), bell })
    }

    fn send(&self, message: Message) {
        if let Some(tx) = &self.tx {
            _ = tx.send(message);
            unsafe { _ = SetEvent(self.bell.0) };
        }
    }

    pub fn look(&self, look: Option<Look>) {
        self.send(Message::Look(look));
    }

    pub fn again(&self) {
        self.send(Message::Again);
    }
}

fn watch(reader: &mut Reader, rx: &Receiver<Message>, bell: &Bell, report: &dyn Fn(Known)) {
    let mut look: Option<Look> = None;
    let mut told: Option<Known> = None;
    let mut folders: Vec<Folder> = Vec::new();
    let (mut settle, mut rested) = (SETTLE, Instant::now());
    loop {
        loop {
            match rx.try_recv() {
                Ok(Message::Look(new)) => {
                    look = new;
                    // It's said again to whoever asks again.
                    told = None;
                }
                Ok(Message::Again) => {
                    reader.close_look();
                    settle = SETTLE;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        let Some(look) = &look else {
            folders.clear();
            unsafe { WaitForSingleObject(bell.0, INFINITE) };
            continue;
        };
        // Watched before they're read, so that nothing can be missed in between.
        follow(&mut folders, reader.places(look));
        let new = reader.read(look);
        if new {
            settle = SETTLE;
        }
        let mut tell = |known: Known| {
            if told.as_ref() != Some(&known) {
                told = Some(known.clone());
                report(known);
            }
        };
        tell(reader.known(look));
        // That can take a while.
        // Both are asked, whatever the first says.
        if reader.ask(look) | reader.ask_programs(look) {
            tell(reader.known(look));
        }
        let handles: Vec<_> = std::iter::once(bell.0)
            .chain(folders.iter().map(|folder| folder.handle))
            .collect();
        let until = reader.until(look);
        let until = until.map_or(INFINITE, |until| {
            until.as_millis().min(u128::from(INFINITE - 1)) as u32
        });
        let woken = unsafe { WaitForMultipleObjects(&handles, false, until) };
        if woken == WAIT_FAILED {
            // One of them is no good any more, and all are made again.
            folders.clear();
            std::thread::sleep(SETTLE);
        }
        let at = woken.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if at == 0 || at >= handles.len() {
            continue;
        }
        // Only folders in which something goes on all the time have to wait.
        settle = match rested.elapsed() > settle {
            true => SETTLE,
            false => (2 * settle).min(SETTLE_LONG),
        };
        unsafe {
            // Whoever wants something doesn't have to wait for that.
            if WaitForSingleObject(bell.0, settle.as_millis() as u32) == WAIT_OBJECT_0 {
                _ = SetEvent(bell.0);
            }
            rested = Instant::now();
            // What changed meanwhile isn't lost, and wakes it again. One that's gone is looked for again.
            folders.retain(|folder| {
                WaitForSingleObject(folder.handle, 0) != WAIT_OBJECT_0
                    || FindNextChangeNotification(folder.handle).is_ok()
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Place {
    folder: PathBuf,
    /// With everything in it.
    deep: bool,
    /// It's the nearest there is of one that isn't there, so only new folders matter.
    above: bool,
}

struct Folder {
    place: Place,
    handle: HANDLE,
}

impl Drop for Folder {
    fn drop(&mut self) {
        unsafe { _ = FindCloseChangeNotification(self.handle) };
    }
}

/// Watches these, and nothing else any more.
fn follow(folders: &mut Vec<Folder>, places: Vec<Place>) {
    folders.retain(|folder| places.contains(&folder.place));
    for place in places {
        if folders.len() > 30 || folders.iter().any(|folder| folder.place == place) {
            continue;
        }
        let changes = if place.above {
            FILE_NOTIFY_CHANGE_DIR_NAME
        } else {
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE
        };
        let name = HSTRING::from(place.folder.as_path());
        let handle = unsafe { FindFirstChangeNotificationW(&name, place.deep, changes) };
        if let Ok(handle) = handle {
            folders.push(Folder { place, handle });
        }
    }
}

/// The folder, or the nearest one above it.
fn place(folder: &Path, deep: bool) -> Option<Place> {
    let there = folder.ancestors().find(|folder| folder.is_dir())?;
    let above = there != folder;
    Some(Place {
        folder: there.into(),
        deep: deep && !above,
        above,
    })
}

/// How a file was when it was read.
type Stamp = (u64, SystemTime);

fn stamp(path: &Path) -> std::io::Result<Stamp> {
    let file = fs::metadata(path)?;
    Ok((file.len(), file.modified()?))
}

/// What a file of a few pages said, and what was made of it.
struct Kept<T> {
    from: Option<(PathBuf, Stamp)>,
    said: T,
}

impl<T: Default> Kept<T> {
    fn new() -> Self {
        Self {
            from: None,
            said: T::default(),
        }
    }

    /// Reads the file if it's another one by now. What it said last stays while it can't be read or understood, as it may be
    /// just being written. Whether there's something new.
    fn read(
        &mut self,
        path: Option<&Path>,
        parse: impl FnOnce(&str, i64) -> Result<T, String>,
    ) -> Result<bool, Problem> {
        let gone = |kept: &mut Self| {
            let new = kept.from.is_some();
            *kept = Self::new();
            Ok(new)
        };
        let Some(path) = path else {
            return gone(self);
        };
        if self.from.as_ref().is_some_and(|(from, _)| from != path) {
            *self = Self::new();
        }
        let now = match stamp(path) {
            Ok(now) => now,
            Err(error) if error.kind() == ErrorKind::NotFound => return gone(self),
            Err(_) => return Err(Problem::Locked),
        };
        if self.from.as_ref().is_some_and(|(_, from)| *from == now) {
            return Ok(false);
        }
        if now.0 > MOST {
            return Err(Problem::Wrong("it's too long".into()));
        }
        let text = fs::read(path).map_err(|_| Problem::Locked)?;
        let at = now
            .1
            .duration_since(UNIX_EPOCH)
            .map_or(0, |at| at.as_secs() as i64);
        let said = parse(&String::from_utf8_lossy(&text), at);
        // Not looked at again before it changes, whether it was right or wrong.
        self.from = Some((path.into(), now));
        self.said = said.map_err(Problem::Wrong)?;
        Ok(true)
    }
}

enum Problem {
    /// Someone else has it, for now.
    Locked,
    Wrong(String),
}

/// What one of the programs said when asked, and when that was. It's asked once, and then only when someone looks closely,
/// as it takes a lot of memory for a moment.
#[derive(Default)]
struct Asked {
    limits: Vec<Limit>,
    at: Option<Instant>,
    soon: bool,
}

struct Reader {
    programs: [Asked; 2],
    folders: Folders,
    log: Box<dyn Fn(String)>,
    app: Kept<Vec<Org>>,
    code: Kept<Vec<Limit>>,
    file: Kept<Vec<Account>>,
    /// How each log of Codex was, and what it said.
    logs: HashMap<PathBuf, (Stamp, Vec<Limit>)>,
    answer: Vec<Account>,
    asked: Option<(Address, Instant)>,
    /// Whether to ask again before it's time.
    soon: bool,
    failures: u32,
    /// The last thing that was wrong with each, so that it's only said once.
    problems: HashMap<&'static str, String>,
    /// When to look at what was locked again, and how often that was tried.
    retry: Option<Instant>,
    tries: u32,
}

impl Reader {
    fn new(folders: Folders, log: Box<dyn Fn(String)>) -> Self {
        Self {
            programs: Default::default(),
            folders,
            log,
            app: Kept::new(),
            code: Kept::new(),
            file: Kept::new(),
            logs: HashMap::new(),
            answer: Vec::new(),
            asked: None,
            soon: false,
            failures: 0,
            problems: HashMap::new(),
            retry: None,
            tries: 0,
        }
    }

    /// The address can be asked again sooner.
    fn close_look(&mut self) {
        self.soon = self
            .asked
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= ASK_AGAIN);
        for asked in &mut self.programs {
            asked.soon = asked.at.is_some_and(|at| at.elapsed() >= ASK_AGAIN);
        }
    }

    /// The one to ask, if it's to be asked at all.
    fn program(&self, look: &Look, program: Program) -> Option<&Path> {
        let wanted = look.live && (program != Program::Codex || look.codex);
        self.folders.programs[program as usize]
            .as_deref()
            .filter(|_| wanted)
    }

    /// Whether any was asked.
    fn ask_programs(&mut self, look: &Look) -> bool {
        let mut any = false;
        for program in Program::ALL {
            let at = program as usize;
            let Some(path) = self.program(look, program).map(Path::to_owned) else {
                self.programs[at] = Asked::default();
                continue;
            };
            let asked = &self.programs[at];
            if asked.at.is_some() && !asked.soon {
                continue;
            }
            // Our own folder, which has nothing that changes what they do.
            let answer = live::ask(program, &path, &self.folders.claude_code, now());
            let asked = &mut self.programs[at];
            (asked.at, asked.soon) = (Some(Instant::now()), false);
            let why = match answer {
                Ok(limits) => {
                    asked.limits = limits;
                    None
                }
                Err(why) => Some(why),
            };
            self.say(program.name(), why);
            any = true;
        }
        any
    }

    fn app_folders(&self) -> Vec<PathBuf> {
        let inside = |folder: &PathBuf| {
            let all = fs::read_dir(folder).into_iter().flatten().flatten();
            let named = all.filter(|one| {
                let name = one.file_name().to_string_lossy().to_lowercase();
                name.contains("claude") && one.path().is_dir()
            });
            named.map(|one| one.path()).collect::<Vec<_>>()
        };
        let mut all = self.folders.claude_app.clone();
        all.extend(self.folders.claude_apps.iter().flat_map(inside));
        all
    }

    fn places(&self, look: &Look) -> Vec<Place> {
        let mut all = vec![place(&self.folders.claude_code, false)];
        if look.claude_app {
            all.extend(self.app_folders().iter().map(|folder| place(folder, false)));
            // For the folder of another version.
            let above = |folder: &PathBuf| {
                place(folder, false).map(|place| Place {
                    above: true,
                    ..place
                })
            };
            all.extend(self.folders.claude_apps.iter().map(above));
        }
        if let Some(codex) = self.folders.codex.as_ref().filter(|_| look.codex) {
            all.push(place(&codex.join("sessions"), true));
        }
        all.push(
            look.file
                .as_deref()
                .and_then(Path::parent)
                .and_then(|folder| place(folder, false)),
        );
        let mut places: Vec<Place> = Vec::new();
        for one in all.into_iter().flatten() {
            if !places.contains(&one) {
                places.push(one);
            }
        }
        places
    }

    /// Reads what's different. Whether there was anything.
    fn read(&mut self, look: &Look) -> bool {
        let mut locked = false;
        let mut new = false;
        // Nothing of another address counts any more.
        if self.asked.is_some()
            && self.asked.as_ref().map(|(asked, _)| asked) != look.address.as_ref()
        {
            (self.answer, self.asked, self.failures) = (Vec::new(), None, 0);
            self.problems.remove(ADDRESS);
        }
        let mut done = |name: &'static str, done: Result<bool, Problem>| match done {
            Ok(is) => {
                new |= is;
                (is).then_some((name, None))
            }
            Err(Problem::Locked) => {
                locked = true;
                None
            }
            Err(Problem::Wrong(why)) => Some((name, Some(why))),
        };
        // The one that's used now, if there are several.
        let app = self.app_folders().into_iter().filter(|_| look.claude_app);
        let app = app.map(|folder| folder.join("plan-usage-history.json"));
        let app = app
            .filter_map(|path| Some((stamp(&path).ok()?.1, path)))
            .max();
        // Nothing of these is said in the log, only that they aren't as expected.
        let other = || "it isn't as expected".to_owned();
        let app = self
            .app
            .read(app.as_ref().map(|(_, path)| path.as_path()), |text, _| {
                claude_app(text).ok_or_else(other)
            });
        let code = self.folders.claude_code.join(super::claude_code::READING);
        let code = self.code.read(Some(&code), |text, _| {
            json::from_str(text).map_err(|_| other())
        });
        let file = self.file.read(look.file.as_deref(), own);
        let said = [
            done("the Claude app's history", app),
            done("what Claude Code said", code),
            done(FILE, file),
        ];
        new |= self.read_logs(look);
        for (name, why) in said.into_iter().flatten() {
            self.say(name, why);
        }
        if locked && self.tries < 6 {
            self.tries += 1;
            self.retry = Some(Instant::now() + Duration::from_secs(1 << self.tries));
        } else {
            self.retry = None;
            if !locked {
                self.tries = 0;
            }
        }
        new
    }

    fn say(&mut self, name: &'static str, why: Option<String>) {
        match why {
            None => _ = self.problems.remove(name),
            Some(why) if self.problems.get(name) != Some(&why) => {
                (self.log)(format!("limits: {name} can't be used: {why}"));
                self.problems.insert(name, why);
            }
            Some(_) => {}
        }
    }

    fn read_logs(&mut self, look: &Look) -> bool {
        let codex_home = self.folders.codex.as_ref().filter(|_| look.codex);
        let paths = codex_home
            .map(|home| recent(&home.join("sessions")))
            .unwrap_or_default();
        let before = self.logs.len();
        self.logs.retain(|path, _| paths.contains(path));
        let mut new = self.logs.len() != before;
        for path in paths {
            let known = self.logs.get(&path).map(|(stamp, _)| *stamp);
            // What's locked is looked at again with the next change.
            let Ok(Some((stamp, end))) = end_of(&path, known) else {
                continue;
            };
            let limits = codex(&end);
            new |= self.logs.get(&path).map(|(_, limits)| limits) != Some(&limits);
            // More may have been said since than what fits.
            let kept = self.logs.remove(&path).map(|(_, limits)| limits);
            let limits = if limits.is_empty() {
                kept.unwrap_or_default()
            } else {
                limits
            };
            self.logs.insert(path, (stamp, limits));
        }
        new
    }

    /// Whether it was asked, whatever came of it.
    fn ask(&mut self, look: &Look) -> bool {
        let Some(address) = &look.address else {
            return false;
        };
        let asked = self.asked.as_ref().filter(|_| !self.soon);
        if asked.is_some_and(|(_, at)| at.elapsed() < self.pause()) {
            return false;
        }
        let host = Host {
            name: address.host.clone(),
            port: address.port,
            secure: address.secure,
            strict: true,
        };
        let answer = match request(&host, &address.path) {
            Ok((200, text)) => own(&text, now()).map_err(|_| "its answer isn't as expected".into()),
            Ok((status, _)) => Err(format!("it answers {status}")),
            Err(_) => Err("it can't be reached".into()),
        };
        (self.asked, self.soon) = (Some((address.clone(), Instant::now())), false);
        match answer {
            Ok(answer) => {
                self.failures = 0;
                self.say(ADDRESS, None);
                self.answer = answer;
            }
            Err(why) => {
                self.failures += 1;
                self.say(ADDRESS, Some(why));
            }
        }
        true
    }

    /// Longer and longer while it doesn't work.
    fn pause(&self) -> Duration {
        ASK * (1 << self.failures.min(4))
    }

    /// How long until something has to be read without a change.
    fn until(&self, look: &Look) -> Option<Duration> {
        let asked = self.asked.as_ref().filter(|_| look.address.is_some());
        let ask = asked.map(|(_, at)| *at + self.pause());
        let next = [ask, self.retry].into_iter().flatten().min()?;
        Some(next.saturating_duration_since(Instant::now()) + Duration::from_millis(10))
    }

    fn known(&self, look: &Look) -> Known {
        let orgs: &[Org] = if look.claude_app { &self.app.said } else { &[] };
        let [claude_said, codex_said] = &self.programs;
        let code = keep(&self.code.said, claude_said.limits.clone(), now());
        let mut all = claude(orgs, &code);
        let logs = self.logs.values().map(|(_, limits)| limits.clone());
        all.extend(codex_account(logs.chain([codex_said.limits.clone()])));
        all.extend(self.file.said.iter().chain(&self.answer).cloned());
        let problem = |name| self.problems.get(name).cloned();
        Known {
            accounts: merge(all),
            file: problem(FILE),
            address: problem(ADDRESS),
        }
    }
}

/// The logs that were used last.
fn recent(sessions: &Path) -> Vec<PathBuf> {
    /// The newest first, as they're called like dates.
    fn newest(folder: &Path) -> Vec<PathBuf> {
        let all = fs::read_dir(folder).into_iter().flatten().flatten();
        let folders = all.filter(|one| one.file_type().is_ok_and(|kind| kind.is_dir()));
        let mut all: Vec<_> = folders.map(|one| one.path()).collect();
        all.sort_unstable_by(|a, b| b.cmp(a));
        all
    }
    let years = newest(sessions).into_iter();
    let months = years.flat_map(|year| newest(&year));
    let days = months.flat_map(|month| newest(&month)).take(DAYS);
    let logs = days.flat_map(|day| fs::read_dir(day).into_iter().flatten().flatten());
    let mut logs: Vec<_> = logs
        .filter_map(|log| {
            let path = log.path();
            let is = path.extension().is_some_and(|kind| kind == "jsonl");
            let at = log.metadata().ok()?.modified().ok()?;
            let fresh = at.elapsed().map_or(true, |gone| gone < FRESH);
            (is && fresh).then_some((at, path))
        })
        .collect();
    logs.sort_unstable_by(|a, b| b.cmp(a));
    logs.into_iter().take(LOGS).map(|(_, path)| path).collect()
}

/// How a file is and its end, unless it's as it was. Its folder doesn't know how long one is that's still open.
fn end_of(path: &Path, known: Option<Stamp>) -> std::io::Result<Option<(Stamp, String)>> {
    let mut file = File::open(path)?;
    let now = file.metadata()?;
    let now = (now.len(), now.modified()?);
    if known == Some(now) {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(now.0.saturating_sub(END)))?;
    let mut end = Vec::new();
    file.take(END).read_to_end(&mut end)?;
    Ok(Some((now, String::from_utf8_lossy(&end).into_owned())))
}
