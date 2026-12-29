//! Puts a new version in the place of this one, and this one back if the new one doesn't start.

use crate::{files::Files, shell};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};

/// How long the new one has to start in, and how long it then has to go on.
const STARTS: Duration = Duration::from_secs(20);
const HOLDS: Duration = Duration::from_secs(3);
/// How long the old one has to stop in.
const STOPS: Duration = Duration::from_secs(15);

fn old(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}

pub fn new(exe: &Path) -> PathBuf {
    exe.with_extension("new.exe")
}

/// Changes the files, and has the old program wait for this one to end. It's up to the caller to end it then.
pub fn swap(version: &str) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let (old, new) = (old(&exe), new(&exe));
    match fs::remove_file(&old) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    // Windows lets a program that runs have another name, but not be written to.
    fs::rename(&exe, &old)?;
    let guard = fs::rename(&new, &exe).and_then(|()| {
        Command::new(&old)
            .args(["guard", &std::process::id().to_string(), version])
            .spawn()
    });
    if let Err(error) = guard {
        _ = fs::remove_file(&exe);
        fs::rename(&old, &exe)?;
        return Err(error);
    }
    Ok(())
}

/// Run from the old program: starts the new one once the bar has ended.
pub fn run(pid: &str, version: &str) -> Result<String, String> {
    let files = Files::open();
    let old = std::env::current_exe().map_err(|error| error.to_string())?;
    // `quartz.old.exe` goes with `quartz.exe`.
    let exe = old.with_extension("").with_extension("exe");
    if exe == old || !exe.exists() {
        return Err("This is only for updates".into());
    }
    let pid = pid.parse().map_err(|_| "That's no process")?;
    if !shell::ended(pid, STOPS) {
        files.log("update: the bar didn't stop, so it stays as it is");
        return put_back(&old, &exe).map_err(|error| error.to_string());
    }
    let why = match Command::new(&exe).spawn() {
        Ok(mut child) => {
            if holds(&mut child) {
                files.log(&format!("updated to {version}"));
                return Ok("updated".into());
            }
            _ = child.kill();
            _ = child.wait();
            "it didn't start".to_owned()
        }
        Err(error) => error.to_string(),
    };
    files.log(&format!("update: {version} is taken back: {why}"));
    files.failed_update(version);
    let back = put_back(&old, &exe).map_err(|error| error.to_string());
    if let Err(error) = &back {
        files.log(&format!("update: it can't be taken back: {error}"));
    }
    // The old one runs from its other name too, if it has to.
    let start = if back.is_ok() { &exe } else { &old };
    Command::new(start)
        .spawn()
        .map_err(|error| error.to_string())?;
    back
}

/// Whether the bar of this process comes and stays.
fn holds(child: &mut Child) -> bool {
    let start = Instant::now();
    let mut since = None;
    while start.elapsed() < STARTS + HOLDS {
        std::thread::sleep(Duration::from_millis(100));
        if !matches!(child.try_wait(), Ok(None)) {
            return false;
        }
        if shell::answers(child.id()) {
            if since.get_or_insert_with(Instant::now).elapsed() >= HOLDS {
                return true;
            }
        } else {
            since = None;
        }
    }
    false
}

fn put_back(old: &Path, exe: &Path) -> io::Result<String> {
    let start = Instant::now();
    loop {
        // A copy, as this one runs from it. A program that has just ended can still be held for a moment.
        match fs::copy(old, exe) {
            Err(_) if start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(200));
            }
            done => return done.map(|_| "taken back".into()),
        }
    }
}
