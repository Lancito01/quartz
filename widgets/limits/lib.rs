//! What's left of the plans of AI programs: a ring for each account on the bar, what each limit says on the flyout, and
//! Claude Code's status line.

pub mod account;
pub mod claude_code;
pub mod command;
pub mod live;
pub mod reading;
pub mod status_line;

use account::{Account, Maker, Ring, Show, Style};
use claude_code::ClaudeCode;
use live::Program;
use quartz_widget::{
    Done, Face, Host, Input, News, Ringed, Symbol, Widget,
    flyout::Sheet,
    given,
    json::{Value, json},
    private::clock,
};
use reading::{Folders, Known, Limits, Look, now};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

/// The button that puts our command in Claude Code's status line, or takes it out.
const CLAUDE_CODE: &str = "claudeCode";

pub struct Plans {
    host: Host,
    claude_app: bool,
    codex: bool,
    live: bool,
    show: Show,
    file: String,
    address: String,
    /// Whether numbers are what's used, and not what's left.
    used: bool,
    low: f32,
    /// Only there once they were wanted, with what it was last told to look at.
    source: Option<Limits>,
    looked: Option<Look>,
    /// Whether the flyout is there or about to be.
    open: bool,
    /// Whether anything was said since it was wanted, even if that's nothing.
    known: bool,
    accounts: Vec<Account>,
    wrong: [Option<String>; 2],
    /// When something is different by itself, and who's told to wake us then.
    next: Option<i64>,
    alarm: Option<Sender<Option<i64>>>,
    /// Whether Claude Code's status line is ours, and why that couldn't be changed.
    connected: bool,
    trouble: Option<String>,
}

/// One of them starts over, or an open flyout says it's a minute later.
struct Turn;

pub fn make(host: Host) -> Plans {
    Plans {
        host,
        claude_app: true,
        codex: true,
        live: true,
        show: Show::Each,
        file: String::new(),
        address: String::new(),
        used: false,
        low: 20.0,
        source: None,
        looked: None,
        open: false,
        known: false,
        accounts: Vec::new(),
        wrong: [None, None],
        next: None,
        alarm: None,
        connected: false,
        trouble: None,
    }
}

/// Where programs keep things. A test, or a copy that could be one, has only stand-ins in the folder `QUARTZ_LIMITS` names.
struct Homes {
    folders: Folders,
    claude_code: ClaudeCode,
}

fn homes(real: bool, kept: PathBuf) -> Homes {
    let (claude, folders) = if real {
        let set = |name: &str| {
            std::env::var_os(name)
                .filter(|set| !set.is_empty())
                .map(PathBuf::from)
        };
        let under = |of: &str, name: &str| set(of).map(|folder| folder.join(name));
        let folders = Folders {
            claude_app: under("APPDATA", "Claude").into_iter().collect(),
            claude_apps: under("LOCALAPPDATA", "Claude-Data").into_iter().collect(),
            codex: set("CODEX_HOME").or_else(|| under("USERPROFILE", ".codex")),
            claude_code: kept.clone(),
            programs: Program::ALL.map(|program| {
                let path = std::env::var_os("PATH").unwrap_or_default();
                let local = under("USERPROFILE", ".local").map(|folder| folder.join("bin"));
                program.find(std::env::split_paths(&path).chain(local))
            }),
        };
        let claude = set("CLAUDE_CONFIG_DIR").or_else(|| under("USERPROFILE", ".claude"));
        (claude, folders)
    } else {
        let given = std::env::var_os("QUARTZ_LIMITS").map(PathBuf::from);
        let under = |name: &str| given.as_ref().map(|folder| folder.join(name));
        let folders = Folders {
            claude_app: Vec::new(),
            claude_apps: under("claude-data").into_iter().collect(),
            codex: under("codex"),
            claude_code: kept.clone(),
            // Only stand-ins, never the real ones.
            programs: Program::ALL.map(|program| program.find(under("programs"))),
        };
        (under("claude"), folders)
    };
    Homes {
        folders,
        claude_code: ClaudeCode {
            // Without a folder nothing is there.
            folder: claude.unwrap_or_default(),
            kept,
        },
    }
}

/// Posts a `Turn` when it's time, and sleeps otherwise. Ends with the widget.
fn alarm(host: Host, times: Receiver<Option<i64>>) {
    let mut at: Option<i64> = None;
    loop {
        let heard = match at {
            None => times.recv().ok(),
            Some(then) => {
                // A day at most, so that a clock set forward isn't waited out for weeks.
                let wait = (then - now()).clamp(1, 86_400) as u64;
                match times.recv_timeout(Duration::from_secs(wait)) {
                    Ok(next) => Some(next),
                    Err(RecvTimeoutError::Timeout) => {
                        host.post(Turn);
                        Some(None)
                    }
                    Err(RecvTimeoutError::Disconnected) => None,
                }
            }
        };
        match heard {
            Some(next) => at = next,
            None => return,
        }
    }
}

impl Plans {
    fn homes(&self) -> Homes {
        homes(self.host.is_real(), self.host.folder().unwrap_or_default())
    }

    fn rings(&self) -> Vec<Ring> {
        account::rings(&self.accounts, self.show, now(), self.low)
    }

    /// Looks only at what's wanted, and nothing while nothing is.
    fn look(&mut self, wanted: bool) {
        let wanted = wanted.then(|| Look {
            claude_app: self.claude_app,
            codex: self.codex,
            live: self.live,
            file: given::path(&self.file)
                .ok()
                .flatten()
                .map(|path| Path::new(path).into()),
            address: given::address(&self.address).ok().flatten(),
        });
        if wanted == self.looked {
            return;
        }
        self.known = false;
        self.looked.clone_from(&wanted);
        if self.source.is_none() {
            let (post, log) = (self.host.clone(), self.host.clone());
            let source = Limits::start(
                self.homes().folders,
                move |known| post.post(known),
                move |text| log.log(&text),
            );
            match source {
                Ok(source) => self.source = Some(source),
                Err(error) => self.host.log(&format!("limits: {error}")),
            }
        }
        match &self.source {
            Some(source) => source.look(wanted),
            None => self.known = true,
        }
    }

    /// Has itself woken when something is next different by itself.
    fn time(&mut self) {
        let now = now();
        let next = account::next(&self.accounts, now).filter(|_| self.looked.is_some());
        let minute = self.open.then(|| (now / 60 + 1) * 60);
        let next = next.into_iter().chain(minute).min();
        if next == self.next {
            return;
        }
        self.next = next;
        let host = &self.host;
        let alarm = self.alarm.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let host = host.clone();
            thread::spawn(move || alarm(host, rx));
            tx
        });
        _ = alarm.send(next);
    }

    /// It's later, or another time than was thought.
    fn turn(&mut self) {
        self.next = None;
        self.time();
    }

    /// Connects Claude Code, or takes that back.
    fn connect(&mut self) {
        let claude_code = self.homes().claude_code;
        let connected = claude_code.is_connected();
        let done = if connected {
            claude_code.disconnect()
        } else {
            let program = std::env::current_exe().map_err(|error| error.to_string());
            program.and_then(|program| claude_code.connect(&program))
        };
        self.host.log(match (&done, connected) {
            (Ok(()), true) => "limits: Claude Code was disconnected",
            (Ok(()), false) => "limits: Claude Code was connected",
            (Err(_), _) => "limits: Claude Code couldn't be connected or disconnected",
        });
        self.trouble = done.err().map(|why| format!("Claude Code: {why}"));
        self.connected = claude_code.is_connected();
    }
}

impl Widget for Plans {
    fn options(&mut self, options: &Value) {
        self.claude_app = options["claudeApp"] == true;
        self.codex = options["codex"] == true;
        self.live = options["live"] == true;
        self.show = Show::named(options["ring"].as_str().unwrap_or_default());
        self.file = options["file"].as_str().unwrap_or_default().to_owned();
        self.address = options["address"].as_str().unwrap_or_default().to_owned();
        self.used = options["count"] == "used";
        self.low = options["low"].as_f64().unwrap_or(20.0) as f32;
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        let changed = open != self.open;
        // It counts the minutes only while it's there.
        self.open = open;
        self.look(on_bar || open);
        self.time();
        // Not everything says when it changes.
        if let Some(source) = self.source.as_ref().filter(|_| changed && open) {
            source.again();
        }
    }

    fn told(&mut self, news: News) {
        let news = match news.downcast::<Known>() {
            Ok(known) => {
                self.accounts = known.accounts;
                self.wrong = [known.file, known.address];
                self.known = true;
                return self.time();
            }
            Err(news) => news,
        };
        if news.is::<Turn>() {
            self.turn();
        }
    }

    fn face(&self) -> Option<Face> {
        let rings: Vec<_> = self
            .rings()
            .into_iter()
            .map(|ring| Ringed {
                symbol: match ring.maker {
                    Maker::Claude => Symbol::Spark,
                    Maker::Codex => Symbol::Prompt,
                    Maker::Own => Symbol::Gauge,
                },
                percent: ring.left,
                number: if self.used { 100 - ring.left } else { ring.left },
                alert: ring.low,
            })
            .collect();
        (!rings.is_empty()).then_some(Face::Rings(rings))
    }

    fn idle(&self) -> &'static str {
        "no program has said anything about them"
    }

    fn ready(&self) -> bool {
        self.known
    }

    fn sheet(&self, rem: f32) -> Sheet {
        let style = Style {
            rem,
            now: now(),
            used: self.used,
            low: self.low,
            when: &clock::said,
        };
        account::sheet(&self.accounts, style)
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Middle => {
                return Done::Set("count".into(), json!(if self.used { "left" } else { "used" }));
            }
            Input::Settings => {
                self.connected = self.homes().claude_code.is_connected();
                self.trouble = None;
            }
            Input::Button(CLAUDE_CODE) => {
                self.connect();
                if let Some(why) = &self.trouble {
                    return Done::Trouble(why.clone());
                }
            }
            // After a sleep, more may have changed than the time.
            Input::Woke => {
                if let Some(source) = &self.source {
                    source.again();
                }
                self.turn();
            }
            Input::TimeChanged => self.turn(),
            _ => {}
        }
        Done::Nothing
    }

    /// What to say about the owner's file and address in the settings.
    fn notes(&self) -> Vec<(&'static str, String, bool)> {
        let about = |key, given: &str, wrong: &Option<String>, without: &str, with: &str| match wrong {
            _ if given.trim().is_empty() => (key, without.to_owned(), false),
            Some(wrong) => (key, format!("Can't be used: {wrong}"), true),
            None => (key, with.to_owned(), false),
        };
        let [file, address] = &self.wrong;
        vec![
            about("file", &self.file, file, "Your own limits, as JSON", "Read whenever it changes"),
            about(
                "address",
                &self.address,
                address,
                "Gives the same JSON. Nothing is asked without one",
                "Asked every 5 minutes while limits show",
            ),
        ]
    }

    fn button(&self, id: &str) -> Option<&'static str> {
        (id == CLAUDE_CODE && !self.connected).then_some("Connect")
    }

    fn status(&self) -> Value {
        let rings: Vec<_> = self
            .rings()
            .into_iter()
            .map(|ring| json!({"name": ring.name, "left": ring.left, "low": ring.low}))
            .collect();
        json!({
            "rings": rings,
            "looking": self.looked.is_some(),
            "claudeCode": self.connected,
            "trouble": self.trouble,
        })
    }
}
