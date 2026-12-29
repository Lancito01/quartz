//! Own colours, the font, the warning about mistakes, and export and import, on the real program. The dialogs for files are
//! stood in for.

mod common;

use common::{Running, alone, click_at, handle, numbers};
use serde_json::Value;
use std::{fs, net::TcpListener, path::PathBuf};
use windows::Win32::{
    Foundation::*,
    System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows_core::Interface;

/// Clicks something wherever on the page it is.
fn click(bar: &Running, name: &str) {
    let up = WPARAM((2400u16 as usize) << 16);
    unsafe { SendMessageW(bar.settings(), WM_MOUSEWHEEL, Some(up), Some(LPARAM(0))) };
    bar.click(name);
}

fn has(status: &Value, place: &str) -> bool {
    status["settings"]["places"][place].is_array()
}

fn post(window: HWND, message: u32, value: usize) {
    unsafe { PostMessageW(Some(window), message, WPARAM(value), LPARAM(0)).unwrap() };
}

/// The names a screen reader finds, after it has turned the warnings off and on.
fn spoken(window: HWND) -> Vec<String> {
    let window = window.0 as isize;
    let used = std::thread::spawn(move || unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).unwrap();
        let root = automation
            .ElementFromHandle(HWND(window as *mut _))
            .unwrap();
        let every = automation.CreateTrueCondition().unwrap();
        let all = root.FindAll(TreeScope_Children, &every).unwrap();
        let mut names = Vec::new();
        for index in 0..all.Length().unwrap() {
            let element = all.GetElement(index).unwrap();
            let name = element.CurrentName().unwrap().to_string();
            if name == "Warn about mistakes" {
                let toggle: IUIAutomationTogglePattern = element
                    .GetCurrentPattern(UIA_TogglePatternId)
                    .unwrap()
                    .cast()
                    .unwrap();
                toggle.Toggle().unwrap();
            }
            names.push(name);
        }
        names
    });
    used.join().unwrap()
}

#[test]
fn colours_font_warning_export_and_import() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let folder = std::env::temp_dir().join(format!("quartz-looks-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let picked = folder.join("picked");
    let pick = |path: &PathBuf| fs::write(&picked, path.to_string_lossy().as_bytes()).unwrap();
    let bar = Running::start(
        port,
        &[
            ("QUARTZ_PRETEND", "pointer"),
            // Nothing that's really playing gets on it.
            ("QUARTZ_PLAYING", "[]"),
            ("QUARTZ_DIALOG", picked.to_str().unwrap()),
        ],
    );
    let file = || {
        let text = fs::read_to_string(bar.home.join("config.json")).unwrap_or_default();
        serde_json::from_str::<Value>(&text).unwrap_or_default()
    };
    bar.until("the bar", |_| true);
    bar.settled();
    assert!(bar.ask(&["settings"]).0);
    let status = bar.until("the settings", |s| has(s, "theme.colors=accent"));
    assert!(!has(&status, "colour.hex"));
    let accent = status["colors"][2].clone();

    click(&bar, "theme.colors=accent");
    bar.until("the picker", |s| has(s, "colour.field"));
    bar.settings_picture("picker");
    click(&bar, "colour.field");
    bar.until("a colour from the field", |s| s["colors"][2] != accent);
    click(&bar, "colour.hex=record");
    let panel = bar.settings();
    (0..12).for_each(|_| post(panel, WM_KEYDOWN, VK_DELETE.0.into()));
    (0..12).for_each(|_| post(panel, WM_KEYDOWN, VK_BACK.0.into()));
    "#ff2288"
        .chars()
        .for_each(|c| post(panel, WM_CHAR, c as usize));
    post(panel, WM_KEYDOWN, VK_RETURN.0.into());
    bar.until("the code that was typed", |s| s["colors"][2] == "#ff2288");
    bar.picture("own-accent");
    click(&bar, "colour.refs=cpu");
    bar.until("another colour's", |_| {
        file()["theme"]["colors"]["accent"] == "var(--cpu)"
    });
    click(&bar, "colour.reset");
    bar.until("the theme's own", |s| s["colors"][2] == accent);

    let narrow = bar.settled()["islands"].clone();
    click(&bar, "theme.fontFamily=");
    bar.until("the fonts", |s| has(s, "theme.fontFamily=Courier New"));
    bar.settings_picture("fonts");
    click(&bar, "theme.fontFamily=Courier New");
    bar.until("another font", |s| {
        s["islands"] != narrow && s["saved"] == true
    });
    assert_eq!(file()["theme"]["fontFamily"], "Courier New");
    bar.picture("courier");

    bar.set("theme.fontFamily", "No Such Font");
    let status = bar.until("the warning", |s| s["warning"].is_array());
    let window = numbers(&status["window"]);
    let input = handle(&status["input"]);
    let [x, width] = [0, 1].map(|at| status["warning"][at].as_f64().unwrap());
    let x = (x + width / 2.0) as i32;
    bar.picture("warning");
    post(panel, WM_CLOSE, 0);
    bar.until("them closed", |s| s["settings"].is_null());
    click_at(input, x, window[3] / 2);
    bar.until("the mistakes", |s| {
        has(s, "mistakes.lines") && s["settings"]["page"] == "config"
    });
    bar.settings_picture("mistakes");
    let names = spoken(bar.settings());
    for name in ["Close", "Warn about mistakes", "Save a copy: Export…"] {
        assert!(names.iter().any(|one| one == name), "{name}: {names:?}");
    }
    bar.until("no sign", |s| s["warning"].is_null() && s["saved"] == true);
    bar.set("theme.fontFamily", "");
    bar.until("nothing wrong", |s| !has(s, "mistakes.lines"));

    let out = folder.join("out.json");
    pick(&out);
    click(&bar, "Save a copy");
    bar.soon("the copy", || {
        fs::read_to_string(&out).is_ok_and(|text| text.contains("$window"))
    });
    let theirs = folder.join("theirs.json");
    let neosoft =
        r#"{"version":3,"theme":{"preset":"nord","customCss":"a{}"},"clickThroughByDefault":true}"#;
    fs::write(&theirs, neosoft).unwrap();
    let before = file();
    pick(&theirs);
    click(&bar, "Take settings from a file");
    bar.until("what it would do", |s| has(s, "import.apply"));
    assert_eq!(file(), before);
    bar.settings_picture("import");
    click(&bar, "import.apply");
    bar.until("theirs", |s| s["theme"] == "nord" && s["saved"] == true);
    let kept = fs::read_to_string(bar.home.join("config.json.before-import")).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&kept).unwrap(), before);
    click(&bar, "Undo the last change");
    bar.until("all of it back", |s| {
        s["theme"] != "nord" && s["saved"] == true
    });
    assert_eq!(file(), before);
    // Still there, and quits with nothing wrong.
    assert!(!bar.log().contains("failed"), "{}", bar.log());
    _ = fs::remove_dir_all(&folder);
}
