use quartz_core::{
    import::{LARGEST, decode},
    settings::Item,
};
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

    /// Where a built-in widget keeps what it has.
    pub fn kept(&self, item: Item) -> PathBuf {
        let name = item
            .widget()
            .and_then(|spec| spec.keeps)
            .unwrap_or(item.name());
        self.home.join(format!("{name}.json"))
    }

    /// Whether it was explained how something is pinned to the center. It isn't a setting: undo and reset leave it.
    pub fn pins_explained(&self) -> bool {
        self.home.join("pins-explained").exists()
    }

    pub fn explained_pins(&self) {
        if let Err(error) = fs::write(self.home.join("pins-explained"), "") {
            self.log(&format!("settings: {error}"));
        }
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

    /// Where the owner drops widgets in.
    pub fn widgets(&self) -> PathBuf {
        self.home.join("widgets")
    }

    /// The DLLs there, each with its size and when it was written, in the order of their names.
    pub fn dropped(&self) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
        let all = fs::read_dir(self.widgets()).into_iter().flatten().flatten();
        let mut all: Vec<_> = all
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("dll"))
            })
            .filter_map(|entry| {
                let about = entry.metadata().ok()?;
                Some((entry.path(), about.len(), about.modified().ok()))
            })
            .collect();
        all.sort();
        all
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

    /// Calls `changed` when the settings are different, and `other` when the file may be that this widget keeps things in and
    /// others change too, from a thread that sleeps in between.
    pub fn watch(
        &self,
        changed: impl Fn(String) + Send + 'static,
        other: impl Fn(Item) + Send + 'static,
        widgets: impl Fn() + Send + 'static,
    ) {
        let files = self.clone();
        let mut last = self.read_settings();
        let written = |path: PathBuf| {
            let about = fs::metadata(path).ok()?;
            Some((about.len(), about.modified().ok()?))
        };
        let shared = Item::all()
            .iter()
            .filter(|item| item.widget().is_some_and(|spec| spec.keeps.is_some()));
        let mut kept: Vec<_> = shared
            .map(|item| (*item, written(self.kept(*item))))
            .collect();
        let mut dropped = self.dropped();
        // By the text alone, one that's put back right after we've written another would never be seen.
        let mut since = written(self.home.join("config.json"));
        _ = std::thread::Builder::new()
            .name("settings".into())
            .stack_size(256 << 10)
            .spawn(move || unsafe {
                let changes = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
                let Ok(handle) = FindFirstChangeNotificationW(
                    &HSTRING::from(files.home.as_path()),
                    // For the folder of widgets.
                    true,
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
                    for (item, before) in &mut kept {
                        let now = written(files.kept(*item));
                        if now != *before {
                            *before = now;
                            other(*item);
                        }
                    }
                    let now = files.dropped();
                    if now != dropped {
                        dropped = now;
                        widgets();
                    }
                    if FindNextChangeNotification(handle).is_err() {
                        return;
                    }
                }
            });
    }
}
