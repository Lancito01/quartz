//! Asking Claude Code and Codex themselves, which sign in with what they have: nothing of that is read here. Each runs
//! hidden for the few seconds its answer takes, and ends with everything it started.

use super::account::{Limit, claude_live, codex_live};
use quartz_widget::json::{self, Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{JobObjects::*, Threading::CREATE_NO_WINDOW},
};
use windows_core::PCWSTR;

/// Longer isn't waited for.
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Program {
    ClaudeCode,
    Codex,
}

impl Program {
    pub const ALL: [Self; 2] = [Self::ClaudeCode, Self::Codex];

    pub fn name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
        }
    }

    /// The first there is in these folders.
    pub fn find(self, folders: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
        folders.into_iter().find_map(|folder| {
            ["exe", "cmd"]
                .iter()
                .map(|kind| folder.join(format!("{}.{kind}", self.name())))
                .find(|path| path.is_file())
        })
    }

    fn arguments(self) -> &'static [&'static str] {
        match self {
            // No settings, so no hooks or servers of the owner's start, and no session is kept.
            Self::ClaudeCode => &[
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--setting-sources",
                "",
            ],
            Self::Codex => &["app-server"],
        }
    }

    fn questions(self) -> Vec<Value> {
        let control = |id: &str, subtype: &str| {
            json!({"type": "control_request", "request_id": id, "request": {"subtype": subtype}})
        };
        match self {
            Self::ClaudeCode => vec![control("start", "initialize"), control("usage", "get_usage")],
            Self::Codex => vec![
                json!({"id": 1, "method": "initialize",
                    "params": {"clientInfo": {"name": "quartz", "version": env!("CARGO_PKG_VERSION")}}}),
                json!({"method": "initialized"}),
                json!({"id": 2, "method": "account/rateLimits/read"}),
            ],
        }
    }

    /// What a line says, if it's the answer.
    fn answer(self, line: &Value, now: i64) -> Option<Result<Vec<Limit>, String>> {
        match self {
            Self::ClaudeCode => {
                let said = &line["response"];
                let ours = line["type"] == "control_response" && said["request_id"] == "usage";
                ours.then(|| match said["subtype"].as_str() {
                    Some("success") => Ok(claude_live(&said["response"], now)),
                    _ => Err("it doesn't say them".into()),
                })
            }
            Self::Codex => (line["id"] == 2).then(|| match line.get("result") {
                Some(result) => Ok(codex_live(result, now)),
                None => Err(line["error"]["message"]
                    .as_str()
                    .unwrap_or("it doesn't say them")
                    .chars()
                    .take(100)
                    .collect()),
            }),
        }
    }
}

/// Everything in it ends when it's dropped, also if Quartz ends first.
struct Job(HANDLE);

impl Job {
    fn holding(child: &Child) -> windows_core::Result<Self> {
        unsafe {
            let job = Self(CreateJobObjectW(None, PCWSTR::null())?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
            Ok(job)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.0) };
    }
}

/// Runs it in `folder`, asks, and ends it. Blocks until then.
pub fn ask(program: Program, path: &Path, folder: &Path, now: i64) -> Result<Vec<Limit>, String> {
    _ = std::fs::create_dir_all(folder);
    let mut child = Command::new(path)
        .args(program.arguments())
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|_| "it can't be started")?;
    let job = Job::holding(&child);
    let answer = converse(program, &mut child, now);
    drop(job);
    _ = child.kill();
    _ = child.wait();
    answer
}

fn converse(program: Program, child: &mut Child, now: i64) -> Result<Vec<Limit>, String> {
    let (mut stdin, stdout) = child
        .stdin
        .take()
        .zip(child.stdout.take())
        .ok_or("it can't be spoken to")?;
    for question in program.questions() {
        // One that ended already says why below, or nothing.
        _ = writeln!(stdin, "{question}");
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    while let Ok(line) = rx.recv_timeout(PATIENCE.saturating_sub(start.elapsed())) {
        let line = json::from_str(&line).ok();
        if let Some(answer) = line.and_then(|line| program.answer(&line, now)) {
            return answer;
        }
    }
    Err("it didn't answer".into())
}
