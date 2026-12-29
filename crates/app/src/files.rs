use quartz_core::import::{LARGEST, decode};
use quartz_platform::clock;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindFirstChangeNotificationW,
    FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows_core::HSTRING;

/// The log starts again when it's this long.
const LOG_MAX: u64 = 256 << 10;

/// The settings and the log, in `.quartz` in the user's folder, or where `QUARTZ_HOME` says.
#[derive(Clone)]
pub struct Files {
    pub home: PathBuf,
}

impl Files {
    pub fn open() -> Self {
        let home = std::env::var_os("QUARTZ_HOME").map_or_else(
            || {
                PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_else(|| ".".into()))
                    .join(".quartz")
            },
            PathBuf::from,
        );
        // One spelling, as a running bar is found by it.
        let home = std::path::absolute(&home).unwrap_or(home);
        _ = fs::create_dir_all(&home);
        Self { home }
    }

    /// Empty when there's no file yet.
    pub fn read_settings(&self) -> String {
        let Ok(file) = fs::File::open(self.home.join("config.json")) else {
            return String::new();
        };
        let mut bytes = Vec::new();
        _ = file.take(LARGEST as u64 + 1).read_to_end(&mut bytes);
        if bytes.len() > LARGEST {
            return "the file is too large".into();
        }
        // In UTF-16 too, as some editors write it. What's neither still has to be seen to be wrong.
        decode(&bytes).unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Replaces the file in one step, so that it's never seen half written.
    pub fn write_settings(&self, text: &str) -> std::io::Result<()> {
        let new = self.home.join("config.json.new");
        fs::write(&new, text)?;
        fs::rename(new, self.home.join("config.json"))
    }

    /// Timers and the to-do list, which nobody but their owner should see.
    pub fn at_home(&self) -> PathBuf {
        self.home.join("home.json")
    }

    /// The version that was tried last and didn't start.
    pub fn last_failed_update(&self) -> Option<String> {
        let text = fs::read_to_string(self.home.join("update-failed.txt")).ok()?;
        Some(text.trim().into())
    }

    pub fn failed_update(&self, version: &str) {
        if let Err(error) = fs::write(self.home.join("update-failed.txt"), version) {
            self.log(&format!("update: {error}"));
        }
    }

    pub fn status(&self) -> PathBuf {
        self.home.join("status.json")
    }

    /// What's known of limits that nobody else keeps.
    pub fn limits(&self) -> PathBuf {
        self.home.join("limits")
    }

    pub fn log(&self, line: &str) {
        let path = self.home.join("quartz.log");
        let long = fs::metadata(&path).is_ok_and(|file| file.len() > LOG_MAX);
        let file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(!long)
            .truncate(long)
            .open(path);
        if let Ok(mut file) = file {
            _ = writeln!(file, "{}  {line}", clock::stamp());
        }
    }

    /// Calls `changed` when the settings are different, and `other` when the timers and the list may be, from a thread that
    /// sleeps in between.
    pub fn watch(
        &self,
        changed: impl Fn(String) + Send + 'static,
        other: impl Fn() + Send + 'static,
    ) {
        let files = self.clone();
        let mut last = self.read_settings();
        let written = |path: PathBuf| {
            let about = fs::metadata(path).ok()?;
            Some((about.len(), about.modified().ok()?))
        };
        let mut before = written(self.at_home());
        // By the text alone, one that's put back right after we've written another would never be seen.
        let mut since = written(self.home.join("config.json"));
        _ = std::thread::Builder::new()
            .name("settings".into())
            .stack_size(256 << 10)
            .spawn(move || unsafe {
                let changes = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
                let Ok(handle) = FindFirstChangeNotificationW(
                    &HSTRING::from(files.home.as_path()),
                    false,
                    changes,
                ) else {
                    return;
                };
                loop {
                    WaitForSingleObject(handle, INFINITE);
                    // Editors write in several steps.
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    let at = written(files.home.join("config.json"));
                    let text = files.read_settings();
                    if text != last || at != since {
                        since = at;
                        last.clone_from(&text);
                        changed(text);
                    }
                    let now = written(files.at_home());
                    if now != before {
                        before = now;
                        other();
                    }
                    if FindNextChangeNotification(handle).is_err() {
                        return;
                    }
                }
            });
    }
}
