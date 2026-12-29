//! Changing to a newer version, with a copy of the real program and a stand-in for GitHub: what's signed by someone else, came
//! broken or doesn't start changes nothing.

mod common;

use common::{Running, alone, click_at, handle, monitor, numbers};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

type Answers = Arc<Mutex<HashMap<String, Vec<u8>>>>;

fn serve(answers: Answers) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let (mut text, mut part) = (String::new(), [0; 1024]);
            while !text.contains("\r\n\r\n") {
                match stream.read(&mut part) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => text += &String::from_utf8_lossy(&part[..count]),
                }
            }
            let path = text.split(' ').nth(1).unwrap_or_default();
            let body = answers.lock().unwrap().get(path).cloned();
            let status = if body.is_some() { 200 } else { 404 };
            let body = body.unwrap_or_default();
            _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            _ = stream.write_all(&body);
        }
    });
    port
}

/// A private key in the form `tools/sign.ps1` takes, and its public half as the program does.
fn keys() -> [(String, String); 2] {
    let make = "foreach ($i in 1, 2) { $k = [Security.Cryptography.ECDsa]::Create([Security.Cryptography.ECCurve+NamedCurves]::nistP256); \
        $q = $k.ExportParameters($false).Q; [Convert]::ToHexString($q.X + $q.Y); $k.ExportPkcs8PrivateKeyPem() -replace \"`n\", '|' }";
    let made = Command::new("pwsh")
        .args(["-NoProfile", "-Command", make])
        .output()
        .unwrap();
    let text = String::from_utf8(made.stdout).unwrap();
    let lines: Vec<_> = text.lines().collect();
    let pair = |at: usize| (lines[at + 1].replace('|', "\n"), lines[at].to_owned());
    [pair(0), pair(2)]
}

struct Github {
    answers: Answers,
    folder: PathBuf,
}

impl Github {
    /// This is the newest from now on, signed by the script that signs the real ones.
    fn release(&self, version: &str, program: &[u8], key: &str) {
        let (exe, out) = (self.folder.join("made.exe"), self.folder.join("update.txt"));
        fs::write(&exe, program).unwrap();
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/sign.ps1");
        let signed = Command::new("pwsh")
            .args(["-NoProfile", "-File", script, "-Version", version, "-Exe"])
            .arg(&exe)
            .arg("-Out")
            .arg(&out)
            .env("UPDATE_KEY", key)
            .status();
        assert!(signed.unwrap().success());
        let releases = "/Lancito01/quartz/releases";
        let mut answers = self.answers.lock().unwrap();
        answers.insert(
            format!("{releases}/latest/download/update.txt"),
            fs::read(out).unwrap(),
        );
        answers.insert(
            format!("{releases}/download/v{version}/quartz.exe"),
            program.to_vec(),
        );
    }

    fn sends(&self, version: &str, program: &[u8]) {
        let path = format!("/Lancito01/quartz/releases/download/v{version}/quartz.exe");
        self.answers.lock().unwrap().insert(path, program.to_vec());
    }
}

/// Stops whichever bar runs by the end, as it isn't the one that was started, and takes the folder away.
struct Cleanup<'a>(&'a Running, &'a Path);

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        _ = self.0.ask(&["quit"]);
        std::thread::sleep(Duration::from_millis(300));
        _ = fs::remove_dir_all(self.1);
    }
}

/// Like `until`, for what takes as long as starting a program and seeing that it stays.
fn before_long(bar: &Running, what: &str, there: impl Fn() -> bool) {
    let start = Instant::now();
    while !there() {
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "never saw {what}\n{}",
            bar.log()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "Defender takes the unsigned debug build for a trojan when it replaces itself, and quarantines it"]
fn a_newer_version_is_offered_and_changed_to() {
    let _alone = alone();
    let folder = std::env::temp_dir().join(format!("quartz-updates-{}", std::process::id()));
    let home = folder.join("home");
    fs::create_dir_all(&home).unwrap();
    let exe = folder.join("quartz.exe");
    fs::copy(env!("CARGO_BIN_EXE_quartz"), &exe).unwrap();
    let first = fs::read(&exe).unwrap();
    let github = Github {
        answers: Answers::default(),
        folder: folder.clone(),
    };
    let port = serve(github.answers.clone());
    let [(ours, public), (theirs, _)] = keys();
    github.release("99.0.0", &first, &theirs);
    let process = Command::new(&exe)
        .env("QUARTZ_HOME", &home)
        .env("QUARTZ_MONITOR", monitor().0)
        .env("QUARTZ_SETTINGS_MONITOR", "pointer")
        .env("QUARTZ_GLAZEWM_PORT", "1")
        .env("QUARTZ_PRETEND", "pointer")
        .env("QUARTZ_PLAYING", "[]")
        .env("QUARTZ_UPDATE_PORT", port.to_string())
        .env("QUARTZ_UPDATE_KEY", public)
        .spawn()
        .unwrap();
    let bar = Running { home, process };
    let _cleanup = Cleanup(&bar, &folder);
    let none = |s: &Value| s["update"]["version"].is_null() && s["warning"].is_null();
    let pid = || bar.until("a bar", |_| true)["pid"].as_u64().unwrap();
    // It asks when it's turned on, and then not for a day.
    let look = || {
        bar.set("updates.check", "false");
        bar.until("no more looking", |s| {
            s["update"]["looking"] == false && none(s)
        });
        bar.set("updates.check", "true");
    };

    // On by default, but not for what someone else signed.
    bar.soon("why not", || bar.log().contains("it isn't signed by us"));
    assert!(none(&bar.status()));

    github.release("99.0.0", &first, &ours);
    look();
    let status = bar.until("the sign", |s| {
        s["update"]["version"] == "99.0.0" && s["warning"].is_array()
    });
    bar.settled();
    bar.picture("sign");
    let [x, width] = [0, 1].map(|at| status["warning"][at].as_f64().unwrap());
    let middle = numbers(&status["window"])[3] / 2;
    click_at(handle(&status["input"]), (x + width / 2.0) as i32, middle);
    bar.until("the settings", |s| !s["settings"].is_null());
    for page in [
        "appearance",
        "sections",
        "layout",
        "tiling",
        "keys",
        "config",
    ] {
        bar.click(&format!("page {page}"));
        let status = bar.until(page, |s| s["settings"]["page"] == page);
        let places = &status["settings"]["places"];
        assert!(places["update.apply"].is_array(), "{page}: {places:#}");
        std::thread::sleep(Duration::from_millis(400));
        bar.settings_picture(&format!("offered-{page}"));
    }

    if std::env::var_os("TEST_PICTURES").is_some() {
        for theme in [
            "tau",
            "nord",
            "catppuccin-mocha",
            "catppuccin-latte",
            "rose-pine-dawn",
        ] {
            bar.set("theme.preset", theme);
            bar.until(theme, |s| s["theme"] == theme);
            std::thread::sleep(Duration::from_millis(500));
            bar.settings_picture(&format!("theme-{theme}"));
        }
    }

    // What's broken on the way changes nothing.
    let before = pid();
    github.sends("99.0.0", &first[..first.len() - 1]);
    bar.click("update.apply");
    bar.until("why not", |s| {
        s["update"]["said"]
            .to_string()
            .contains("isn't what was signed")
    });
    std::thread::sleep(Duration::from_millis(400));
    bar.settings_picture("failed");
    assert_eq!((pid(), fs::read(&exe).unwrap() == first), (before, true));

    // One that ends at once is taken back, and not offered again.
    let other = fs::read(r"C:\Windows\System32\where.exe").unwrap();
    github.release("98.0.0", &other, &ours);
    look();
    bar.until("it", |s| s["update"]["version"] == "98.0.0");
    bar.click("update.apply");
    before_long(&bar, "it taken back", || {
        bar.log().contains("98.0.0 is taken back")
    });
    before_long(&bar, "the old one", || {
        bar.log().matches("started on").count() == 2
    });
    let back = pid();
    assert!(back != before && fs::read(&exe).unwrap() == first);
    bar.until("it looking", |s| s["update"]["looking"] == true);
    std::thread::sleep(Duration::from_millis(500));
    assert!(none(&bar.status()));

    // And one that's fine stays. It's the same program, but another file.
    let written = || fs::metadata(&exe).unwrap().modified().unwrap();
    let was = written();
    github.release("99.0.0", &first, &ours);
    look();
    bar.until("it again", |s| s["update"]["version"] == "99.0.0");
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| {
        s["settings"]["places"]["update.apply"].is_array()
    });
    bar.click("update.apply");
    before_long(&bar, "the new one", || {
        bar.log().contains("updated to 99.0.0")
    });
    assert!(pid() != back && written() > was);
    assert!(fs::read(&exe).unwrap() == first);
    assert_eq!(fs::read(folder.join("quartz.old.exe")).unwrap(), first);
}
