//! What programs keep about limits, in made-up folders, and against a stand-in for the owner's address.

#[path = "../../../crates/platform/tests/server/web.rs"]
#[allow(dead_code)]
mod web;

use crate::widgets::limits::code::reading::{Folders, Known, Limits, Look, now};
use quartz_widget::given::address;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    time::{Duration, Instant},
};
use web::Web;

/// The name of each account, and how much of its first limit is used.
fn short(known: &Known) -> Vec<(String, f32)> {
    let all = known.accounts.iter();
    all.map(|one| (one.name.clone(), one.limits[0].used))
        .collect()
}

fn until(rx: &Receiver<Known>, wanted: &[(&str, f32)]) -> Known {
    let start = Instant::now();
    let mut last = None;
    while start.elapsed() < Duration::from_secs(12) {
        if let Ok(known) = rx.recv_timeout(Duration::from_millis(100)) {
            let there = short(&known);
            if there
                .iter()
                .map(|(name, used)| (name.as_str(), *used))
                .eq(wanted.iter().copied())
            {
                return known;
            }
            last = Some(there);
        }
    }
    panic!("never saw {wanted:?}, but {last:?}");
}

struct Gone(PathBuf);

impl Drop for Gone {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn app(used: u32) -> String {
    let t = now() * 1000;
    format!(r#"{{"version":2,"samples":[{{"t":{t},"org":"a","u":{{"fh":{used},"sd":1}}}}]}}"#)
}

fn codex_line(used: u32) -> String {
    let end = now() + 3600;
    format!(
        r#"{{"timestamp":"2099-01-01T00:00:00Z","type":"event_msg","payload":{{"type":"token_count","rate_limits":{{"primary":{{"used_percent":{used},"window_minutes":300,"resets_at":{end}}}}}}}}}"#
    ) + "\n"
}

fn own(name: &str, used: u32) -> String {
    format!(r#"{{"name":"{name}","windows":[{{"label":"Tokens","used":{used}}}]}}"#)
}

#[test]
fn it_follows_what_programs_write_and_nothing_else() {
    let home = std::env::temp_dir().join(format!("quartz-limits-{}", std::process::id()));
    let _gone = Gone(home.clone());
    fs::create_dir_all(&home).unwrap();
    let folders = Folders {
        claude_app: Vec::new(),
        claude_apps: vec![home.join("claude-data")],
        codex: Some(home.join("codex")),
        claude_code: home.join("kept"),
        programs: Default::default(),
    };
    let (tx, rx) = channel();
    let log = Arc::new(Mutex::new(Vec::new()));
    let logged = log.clone();
    let limits = Limits::start(
        folders,
        move |known| _ = tx.send(known),
        move |text| logged.lock().unwrap().push(text),
    )
    .unwrap();
    let mut look = Look {
        claude_app: true,
        codex: true,
        live: true,
        file: Some(home.join("own.json")),
        address: None,
    };
    limits.look(Some(look.clone()));
    // Nothing is there yet, not even the folders.
    until(&rx, &[]);
    let history = home.join("claude-data/x.claude_1/plan-usage-history.json");
    write(&history, &app(10));
    until(&rx, &[("Claude", 10.0)]);

    // Only the end of a long log counts, and what's in it before is never read.
    let sessions = home.join("codex/sessions/2026/01/02");
    let log_file = sessions.join("rollout-a.jsonl");
    let filler = format!("{{\"text\":\"{}\"}}\n", "x".repeat(1000)).repeat(400);
    write(&log_file, &(codex_line(77) + &filler));
    write(
        &sessions.join("rollout-b.jsonl"),
        &(filler + &codex_line(20) + "{\"half\": \"written"),
    );
    until(&rx, &[("Claude", 10.0), ("Codex", 20.0)]);
    // One that's held open says nothing of it, so it's looked at when someone looks closely.
    let mut open = OpenOptions::new().append(true).open(&log_file).unwrap();
    open.write_all(codex_line(30).as_bytes()).unwrap();
    open.flush().unwrap();
    limits.again();
    until(&rx, &[("Claude", 10.0), ("Codex", 30.0)]);

    // What was there stays while a file is half written or someone else's, and it's said once at most.
    write(&history, &app(50)[..40]);
    write(&home.join("own.json"), &own("Mine", 5));
    let known = until(&rx, &[("Claude", 10.0), ("Codex", 30.0), ("Mine", 5.0)]);
    assert_eq!(known.file, None);
    write(&history, &app(60));
    until(&rx, &[("Claude", 60.0), ("Codex", 30.0), ("Mine", 5.0)]);
    let mut locked = OpenOptions::new()
        .write(true)
        .truncate(true)
        .share_mode(0)
        .open(home.join("own.json"))
        .unwrap();
    locked.write_all(own("Mine", 6).as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    drop(locked);
    until(&rx, &[("Claude", 60.0), ("Codex", 30.0), ("Mine", 6.0)]);
    let said = log.lock().unwrap().clone();
    assert_eq!(
        said,
        ["limits: the Claude app's history can't be used: it isn't as expected"]
    );

    // The address is asked once there's one, and says nothing about who asks.
    let web = Web::start();
    web.answer("/limits", 200, &own("Work", 40));
    let given = format!("http://localhost:{}/limits?of=me", web.port);
    look.address = address(&given).unwrap();
    (look.claude_app, look.codex) = (false, false);
    limits.look(Some(look.clone()));
    until(&rx, &[("Mine", 6.0), ("Work", 40.0)]);
    let asked = web.asked();
    assert_eq!(asked.len(), 1);
    let asked = asked[0].to_lowercase();
    assert!(
        ["cookie", "authorization", "referer"]
            .iter()
            .all(|header| !asked.contains(header)),
        "{asked}"
    );
    // Not as soon again, however often someone looks.
    limits.again();
    // Another one that doesn't work leaves nothing of the first.
    look.address = address(&format!("http://localhost:{}/other", web.port)).unwrap();
    limits.look(Some(look.clone()));
    let known = until(&rx, &[("Mine", 6.0)]);
    let known = known.address.as_ref().map_or_else(
        || rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        |_| known.clone(),
    );
    assert_eq!(known.address.as_deref(), Some("it answers 404"));
    assert_eq!(web.asked().len(), 2);
    let all = log.lock().unwrap().join("\n");
    assert!(
        !all.contains("localhost") && !all.contains("/other"),
        "{all}"
    );

    // Once nothing shows it, nothing is looked at.
    look.address = None;
    fs::remove_file(home.join("own.json")).unwrap();
    limits.look(Some(look));
    until(&rx, &[]);
    limits.look(None);
    // A look that has already begun is finished first.
    std::thread::sleep(Duration::from_millis(500));
    write(&home.join("own.json"), &own("Mine", 7));
    assert_eq!(
        rx.recv_timeout(Duration::from_millis(2500)),
        Err(RecvTimeoutError::Timeout)
    );
}

#[test]
fn the_programs_are_asked_when_wanted() {
    let home = std::env::temp_dir().join(format!("quartz-live-{}", std::process::id()));
    let _gone = Gone(home.clone());
    // Stand-ins that answer at once: one says its limits, the other that it's not signed in.
    let claude = home.join("claude.cmd");
    write(
        &claude,
        r#"@echo {"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"rate_limits":{"limits":[{"group":"session","percent":30,"resets_at":"2099-01-01T00:00:00+00:00","scope":null}]}}}}"#,
    );
    let codex = home.join("codex.cmd");
    write(&codex, r#"@echo {"id":2,"error":{"message":"sign in first"}}"#);
    let folders = Folders {
        claude_code: home.join("kept"),
        programs: [Some(claude), Some(codex)],
        ..Folders::default()
    };
    let (tx, rx) = channel();
    let log = Arc::new(Mutex::new(Vec::new()));
    let logged = log.clone();
    let limits = Limits::start(
        folders,
        move |known| _ = tx.send(known),
        move |text| logged.lock().unwrap().push(text),
    )
    .unwrap();
    let look = Look {
        codex: true,
        live: true,
        ..Look::default()
    };
    limits.look(Some(look));
    until(&rx, &[("Claude", 30.0)]);
    let start = Instant::now();
    while log.lock().unwrap().is_empty() && start.elapsed() < Duration::from_secs(12) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(*log.lock().unwrap(), ["limits: codex can't be used: sign in first"]);
}
