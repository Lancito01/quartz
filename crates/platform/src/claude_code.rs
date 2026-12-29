//! What Claude Code says about its limits, which only its status line is told. For that, its settings can run
//! `quartz.exe statusline`, which keeps the limits and nothing else, and then does what the status line did before.

use crate::limits::now;
use quartz_core::{
    limits::{Limit, in_a_line, keep, status_line},
    status_line as line,
};
use std::{
    env, fs,
    io::{ErrorKind, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// What it said last, in our folder for limits.
pub const READING: &str = "claude-code.json";
/// What was set as its status line before, as it was written there.
const BEFORE: &str = "status-line.json";
const SETTINGS: &str = "settings.json";
const BACKUP: &str = "settings.json.quartz-backup";

pub struct ClaudeCode {
    /// Its own folder.
    pub folder: PathBuf,
    /// Ours for limits.
    pub kept: PathBuf,
}

/// Replaces a file in one step, so that nobody sees it half written.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(format!(".{}.new", std::process::id()));
    let done = fs::write(&new, text).and_then(|_| fs::rename(&new, path));
    if done.is_err() {
        _ = fs::remove_file(new);
    }
    done
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err("its settings.json can't be read, so nothing was changed".into()),
    }
}

impl ClaudeCode {
    /// The settings, also when what's in the folder only leads to them.
    fn settings(&self) -> PathBuf {
        let path = self.folder.join(SETTINGS);
        fs::canonicalize(&path).unwrap_or(path)
    }

    pub fn is_connected(&self) -> bool {
        let text = fs::read_to_string(self.settings());
        text.is_ok_and(|text| line::is_connected(&text))
    }

    /// Replaces the settings if they're still what was read.
    fn write(&self, path: &Path, before: Option<&str>, text: &str) -> Result<(), String> {
        if read(path)?.as_deref() != before {
            return Err("its settings.json was just changed by something else. Try again".into());
        }
        replace(path, text).map_err(|_| "its settings.json can't be written".into())
    }

    /// Has its status line run `program`, and keeps what it did.
    pub fn connect(&self, program: &Path) -> Result<(), String> {
        if !self.folder.is_dir() {
            return Err("it doesn't seem to be on this PC".into());
        }
        let path = self.settings();
        let text = read(&path)?;
        let (new, before) = line::connect(
            text.as_deref().unwrap_or_default(),
            &command(program, bash().is_some())?,
        )?;
        let keep = || -> std::io::Result<()> {
            fs::create_dir_all(&self.kept)?;
            match &before {
                Some(before) => replace(&self.kept.join(BEFORE), before)?,
                None => _ = fs::remove_file(self.kept.join(BEFORE)),
            }
            match &text {
                Some(text) => replace(&self.folder.join(BACKUP), text),
                None => Ok(()),
            }
        };
        keep()
            .map_err(|_| "a copy of its settings.json can't be written, so nothing was changed")?;
        self.write(&path, text.as_deref(), &new)
    }

    /// Puts back what was there, and leaves nothing behind.
    pub fn disconnect(&self) -> Result<(), String> {
        let path = self.settings();
        let backup = self.folder.join(BACKUP);
        if let Some(text) = read(&path)? {
            let before = fs::read_to_string(self.kept.join(BEFORE)).ok();
            if let Some(new) = line::disconnect(&text, before.as_deref())? {
                self.write(&path, Some(&text), &new)?;
                // Of use only for what's different from it.
                if fs::read_to_string(&backup).is_ok_and(|backup| backup == new) {
                    _ = fs::remove_file(backup);
                }
            }
        }
        for file in [BEFORE, READING] {
            _ = fs::remove_file(self.kept.join(file));
        }
        Ok(())
    }
}

/// How the program is called by the shell Claude Code uses, which is Git's if that's there, and PowerShell otherwise. The
/// latter only waits for a program with windows if its output goes on to something.
fn command(program: &Path, bash: bool) -> Result<String, String> {
    let path = program.to_string_lossy().replace('\\', "/");
    if path.contains('\'') {
        return Err(
            "Quartz is in a folder with a ' in its name, which can't be written there".into(),
        );
    }
    let plain = path
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b":/._-".contains(&b));
    Ok(match (plain, bash) {
        (true, true) => format!("{path} statusline"),
        (false, true) => format!("'{path}' statusline"),
        (true, false) => format!("{path} statusline | Write-Output"),
        (false, false) => format!("& '{path}' statusline | Write-Output"),
    })
}

/// Git's shell, found like Claude Code does.
fn bash() -> Option<PathBuf> {
    let given = env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from);
    let path = env::var_os("PATH").unwrap_or_default();
    let with_git = env::split_paths(&path).filter(|folder| folder.join("git.exe").is_file());
    let near = with_git.filter_map(|folder| Some(folder.parent()?.join("bin/bash.exe")));
    let usual =
        env::var_os("ProgramFiles").map(|folder| Path::new(&folder).join("Git/bin/bash.exe"));
    given
        .into_iter()
        .chain(near)
        .chain(usual)
        .find(|path| path.is_file())
}

/// What `quartz.exe statusline` does. The code to end with is that of the old status line.
pub fn run(kept: &Path) -> i32 {
    /// What it's given is a few thousand bytes.
    const MOST: u64 = 4 << 20;
    let mut given = Vec::new();
    _ = std::io::stdin().take(MOST).read_to_end(&mut given);
    let limits = save(kept, &given);
    let before = fs::read_to_string(kept.join(BEFORE)).ok();
    let Some(command) = before.as_deref().and_then(line::old_command) else {
        _ = writeln!(std::io::stdout(), "{}", in_a_line(&limits, now(), false));
        return 0;
    };
    let mut shell = match bash() {
        Some(bash) => {
            let mut shell = Command::new(bash);
            shell.arg("-c");
            shell
        }
        None => {
            let mut shell = Command::new("powershell.exe");
            shell.args(["-NoProfile", "-Command"]);
            shell
        }
    };
    let child = shell
        .arg(command)
        .stdin(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn();
    let Ok(mut child) = child else {
        return 1;
    };
    // It doesn't have to read it, and it ends for the child here.
    if let Some(mut input) = child.stdin.take() {
        _ = input.write_all(&given);
    }
    child.wait().ok().and_then(|end| end.code()).unwrap_or(1)
}

/// Keeps the limits of what a session says, and nothing else of it. Written only if there's something new.
fn save(kept: &Path, given: &[u8]) -> Vec<Limit> {
    let path = kept.join(READING);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let before: Vec<Limit> = serde_json::from_str(&text).unwrap_or_default();
    let now = now();
    let given = serde_json::from_slice(given).unwrap_or_default();
    let all = keep(&before, status_line(&given, now), now);
    if all != before
        && let Ok(text) = serde_json::to_string(&all)
    {
        _ = fs::create_dir_all(kept);
        _ = replace(&path, &text);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_is_written_for_each_shell() {
        let of = |path: &str, bash| command(Path::new(path), bash);
        assert_eq!(
            of(r"C:\a\quartz.exe", true).unwrap(),
            "C:/a/quartz.exe statusline"
        );
        assert_eq!(
            of(r"C:\a b\quartz.exe", true).unwrap(),
            "'C:/a b/quartz.exe' statusline"
        );
        assert_eq!(
            of(r"C:\a\quartz.exe", false).unwrap(),
            "C:/a/quartz.exe statusline | Write-Output"
        );
        assert_eq!(
            of(r"C:\$a\quartz.exe", false).unwrap(),
            "& 'C:/$a/quartz.exe' statusline | Write-Output"
        );
        assert!(of(r"C:\it's\quartz.exe", true).is_err());
    }
}
