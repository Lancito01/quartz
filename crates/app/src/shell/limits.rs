//! What's left of the plans of AI programs: where that's looked for, when it's different by itself, and Claude Code's status
//! line.

use super::{App, Event};
use crate::power::is_real;
use quartz_core::{
    flyout::{Kind, Sheet},
    limits::{self, Account, Style},
    settings::{Item, LimitCount, Show},
};
use quartz_platform::{
    claude_code::ClaudeCode,
    clock,
    limits::{Folders, Known, Limits, Look, now},
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

/// One of them starts over, or an open flyout says it's a minute later.
pub const TURN: usize = 17;

#[derive(Default)]
pub struct Plans {
    /// Only there once they were wanted, with what it was last told to look at.
    source: Option<Limits>,
    looked: Option<Look>,
    /// Whether the flyout is there or about to be.
    open: bool,
    /// Whether anything was said since it was wanted, even if that's nothing.
    pub known: bool,
    accounts: Vec<Account>,
    wrong: [Option<String>; 2],
    /// When something is different by itself.
    next: Option<i64>,
    /// Whether Claude Code's status line is ours, and why that couldn't be changed.
    pub claude_code: bool,
    pub trouble: Option<String>,
}

/// Where programs keep things. A test, or a copy that could be one, has only stand-ins in the folder `QUARTZ_LIMITS` names.
struct Homes {
    folders: Folders,
    claude_code: ClaudeCode,
}

fn homes(kept: PathBuf) -> Homes {
    let (claude, folders) = if is_real() {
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

impl App {
    fn homes(&self) -> Homes {
        homes(self.files.limits())
    }

    /// Looks for limits only while something shows them, or would once there are any.
    pub(super) fn look_at_limits(&mut self) {
        let settings = &self.settings.limits;
        let on = self.settings.sections.limits != Show::Never;
        let shown =
            !self.hidden && on && (self.state.limits.is_empty() || self.on_a_bar(Item::Limits));
        let wanted = (shown || self.plans.open).then(|| Look {
            claude_app: settings.claude_app,
            codex: settings.codex,
            file: limits::path(&settings.file)
                .ok()
                .flatten()
                .map(|path| Path::new(path).into()),
            address: limits::address(&settings.address).ok().flatten(),
        });
        if wanted == self.plans.looked {
            return;
        }
        self.plans.known = false;
        self.plans.looked.clone_from(&wanted);
        if self.plans.source.is_none() {
            let (send, log) = ((self.send)(), self.files.clone());
            let source = Limits::start(
                self.homes().folders,
                move |known| send(Event::Limits(known)),
                move |text| log.log(&text),
            );
            match source {
                Ok(source) => self.plans.source = Some(source),
                Err(error) => self.files.log(&format!("limits: {error}")),
            }
        }
        match &self.plans.source {
            Some(source) => source.look(wanted),
            None => self.plans.known = true,
        }
    }

    /// The flyout is there, or about to be, or neither any more.
    pub(super) fn open_limits(&mut self, open: bool) {
        if open == self.plans.open {
            return;
        }
        self.plans.open = open;
        // It counts the minutes only while it's there.
        self.plans.next = None;
        self.look_at_limits();
        self.count_limits();
        // Not everything says when it changes.
        if let Some(source) = self.plans.source.as_ref().filter(|_| open) {
            source.again();
        }
    }

    pub(super) fn take_limits(&mut self, known: Known) {
        self.plans.accounts = known.accounts;
        self.plans.wrong = [known.file, known.address];
        self.plans.known = true;
    }

    /// It's later, or another time than was thought. After a sleep, more may have changed than that.
    pub(super) fn limits_turn(&mut self, woke: bool) {
        self.plans.next = None;
        if let Some(source) = self.plans.source.as_ref().filter(|_| woke) {
            source.again();
        }
    }

    /// Puts on the bar what's left now, and wakes up again when that changes. Whether it has.
    pub(super) fn count_limits(&mut self) -> bool {
        let on = self.settings.sections.limits != Show::Never;
        let accounts: &[Account] = if on { &self.plans.accounts } else { &[] };
        let now = now();
        let rings = limits::rings(accounts, now, self.settings.limits.low);
        let watched = self.plans.looked.is_some();
        let next = limits::next(&self.plans.accounts, now).filter(|_| watched);
        let minute = self.plans.open.then(|| (now / 60 + 1) * 60);
        let next = next.into_iter().chain(minute).min();
        if next != self.plans.next {
            self.plans.next = next;
            unsafe {
                match next {
                    // A day at most, as Windows doesn't count further than some weeks.
                    Some(next) => {
                        let wait = (next - now).clamp(1, 86_400) as u32 * 1000;
                        SetTimer(Some(self.window), TURN, wait, None);
                    }
                    None => _ = KillTimer(Some(self.window), TURN),
                }
            }
        }
        let changed = rings != self.state.limits;
        self.state.limits = rings;
        changed
    }

    pub(super) fn limits_sheet(&self) -> Sheet {
        let use24h = self.settings.clock.use24h;
        let style = Style {
            rem: self.settings.theme.font_size,
            now: now(),
            used: self.settings.limits.count == LimitCount::Used,
            low: self.settings.limits.low,
            when: &|at| clock::moment(at, use24h),
        };
        limits::sheet(&self.plans.accounts, style)
    }

    /// What to say about the owner's file and address in the settings.
    pub(super) fn about_limits(&self) -> [(&'static str, (String, bool)); 2] {
        let settings = &self.settings.limits;
        let about = |given: &str, wrong: &Option<String>, without: &str, with: &str| match wrong {
            _ if given.trim().is_empty() => (without.to_owned(), false),
            Some(wrong) => (format!("Can't be used: {wrong}"), true),
            None => (with.to_owned(), false),
        };
        let [file, address] = &self.plans.wrong;
        let file = about(
            &settings.file,
            file,
            "Your own limits, as JSON",
            "Read whenever it changes",
        );
        let address = about(
            &settings.address,
            address,
            "Gives the same JSON. Nothing is asked without one",
            "Asked every 5 minutes while limits show",
        );
        [("limits.file", file), ("limits.address", address)]
    }

    /// For the settings, once they open.
    pub(super) fn look_at_claude_code(&mut self) {
        self.plans.claude_code = self.homes().claude_code.is_connected();
        self.plans.trouble = None;
    }

    /// Connects it, or takes that back.
    pub(super) fn connect_claude_code(&mut self) {
        let claude_code = self.homes().claude_code;
        let connected = claude_code.is_connected();
        let done = if connected {
            claude_code.disconnect()
        } else {
            let program = std::env::current_exe().map_err(|error| error.to_string());
            program.and_then(|program| claude_code.connect(&program))
        };
        self.files.log(match (&done, connected) {
            (Ok(()), true) => "limits: Claude Code was disconnected",
            (Ok(()), false) => "limits: Claude Code was connected",
            (Err(_), _) => "limits: Claude Code couldn't be connected or disconnected",
        });
        self.plans.trouble = done.err().map(|why| format!("Claude Code: {why}"));
        self.plans.claude_code = claude_code.is_connected();
    }

    pub(super) fn report_limits(&self) -> Value {
        let rings = self.state.limits.iter();
        let rings =
            rings.map(|ring| json!({"name": ring.name, "left": ring.left, "low": ring.low}));
        json!({
            "rings": rings.collect::<Vec<_>>(),
            "looking": self.plans.looked.is_some(),
            "claudeCode": self.plans.claude_code,
            "trouble": self.plans.trouble,
            "open": self.open_flyout().is_some_and(|open| open.kind == Kind::Limits),
        })
    }
}
