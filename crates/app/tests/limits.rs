//! Claude Code's status line, with the real program and a made-up folder.

use quartz_widgets::widgets::limits::code::claude_code::ClaudeCode;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

struct Gone(PathBuf);

impl Drop for Gone {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

/// What a shell says to a session's report, and the code it ends with.
fn run(home: &Path, shell: &[&str], command: &str, given: &Value) -> (String, i32) {
    let mut child = Command::new(shell[0])
        .args(&shell[1..])
        .arg(command)
        .env("QUARTZ_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(given.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (said, output.status.code().unwrap())
}

#[test]
fn claude_code_can_be_connected_and_disconnected() {
    const BASH: &str = r"C:\Program Files\Git\bin\bash.exe";
    let home = std::env::temp_dir().join(format!("quartz-claude-{}", std::process::id()));
    let _gone = Gone(home.clone());
    let claude_code = ClaudeCode {
        folder: home.join("claude"),
        kept: home.join("limits"),
    };
    let program = Path::new(env!("CARGO_BIN_EXE_quartz"));
    assert!(claude_code.connect(program).is_err() && !home.exists());

    // What it did goes on, with all it's given and with its code.
    let settings = claude_code.folder.join("settings.json");
    let old = "{\n  \"model\": \"x\",\n  \"statusLine\": {\"type\": \"command\", \"command\": \"grep -o 'secret' | head -1; exit 3\", \"padding\": 1},\n  \"env\": {}\n}\n";
    fs::create_dir_all(&claude_code.folder).unwrap();
    fs::write(&settings, old).unwrap();
    claude_code.connect(program).unwrap();
    assert!(claude_code.is_connected() && claude_code.connect(program).is_err());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let given = |used: f64| {
        json!({"session_id": "secret", "cwd": "C:/secret", "rate_limits": {
            "five_hour": {"used_percentage": used, "resets_at": now + 3600},
        }})
    };
    let command = || {
        let settings: Value =
            serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(settings["statusLine"]["type"], "command");
        settings["statusLine"]["command"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (bash, kept) = (
        Path::new(BASH).exists(),
        claude_code.kept.join("claude-code.json"),
    );
    if bash {
        assert_eq!(
            run(&home, &[BASH, "-c"], &command(), &given(41.5)),
            ("secret".into(), 3)
        );
        // Of all that, only the limit stays.
        let text = fs::read_to_string(&kept).unwrap();
        let limits: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            (&limits[0]["used"], limits.as_array().unwrap().len()),
            (&json!(41.5), 1)
        );
        assert!(!text.contains("secret"));
    }
    claude_code.disconnect().unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), old);
    let left = |folder: &Path| fs::read_dir(folder).unwrap().count();
    assert_eq!(left(&claude_code.folder), 1);
    assert_eq!(left(&claude_code.kept), 0);

    // Without one before, it says something itself, in either shell, also to what makes no sense.
    fs::write(&settings, "{}").unwrap();
    claude_code.connect(program).unwrap();
    let plain = format!(
        "{} statusline",
        program.to_string_lossy().replace('\\', "/")
    );
    if bash {
        assert_eq!(
            run(&home, &[BASH, "-c"], &command(), &given(20.0)),
            ("5 hours 80% left".into(), 0)
        );
        assert_eq!(command(), plain);
    }
    let shell = ["powershell.exe", "-NoProfile", "-Command"];
    let piped = format!("{plain} | Write-Output");
    assert_eq!(
        run(&home, &shell, &piped, &given(21.0)).0,
        "5 hours 79% left"
    );
    assert_eq!(run(&home, &shell, &piped, &json!([])).0, "5 hours 79% left");
    // Changed by hand since, it stays.
    fs::write(&settings, r#"{"statusLine": {"command": "mine"}}"#).unwrap();
    claude_code.disconnect().unwrap();
    assert_eq!(command_of(&settings), "mine");
    assert!(!kept.exists());
}

fn command_of(settings: &Path) -> String {
    let settings: Value = serde_json::from_str(&fs::read_to_string(settings).unwrap()).unwrap();
    settings["statusLine"]["command"]
        .as_str()
        .unwrap()
        .to_owned()
}
