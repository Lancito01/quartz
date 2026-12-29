#![windows_subsystem = "windows"]

mod access;
mod bar;
mod bar_map;
mod beside;
mod capture;
mod clipboard;
mod dialog;
mod feeler;
mod files;
mod flyout;
mod front;
mod guard;
mod keys;
mod logo;
mod material;
mod meters;
mod outside;
mod pace;
mod panel;
mod parts;
mod pill;
mod player;
mod power;
mod screens;
mod shell;
mod strip;
mod tilemap;
mod tip;
mod typing;
mod view;

use files::Files;
use quartz_core::settings::Settings;
use serde_json::{Value, json};
use std::io::Write;

const HELP: &str = "\
quartz                      start the bar, or open its settings when it runs already
quartz settings             open the settings
quartz quit                 stop it
quartz status               say what it's doing
quartz hide|show            take the bar away for now, and bring it back
quartz click-through on|off|toggle
                            let every click through to what's behind the bar
quartz timer <time> [name]    like: window timer 5m Tea, or 1:30, or 90s
quartz skin glass|solid
quartz backdrop live|wallpaper|solid
quartz theme <name>
quartz set <setting> <value>   like: window set media.barArt center
quartz statusline           what Claude Code runs once it's connected in the settings";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args.is_empty() {
        std::panic::set_hook(Box::new(|info| {
            Files::open().log(&format!("crashed: {info}"))
        }));
        if let Err(error) = shell::run() {
            Files::open().log(&format!("stopped: {error}"));
            std::process::exit(1);
        }
        return;
    }
    // Claude Code waits for it, and reads what it says.
    if args == ["statusline"] {
        let kept = Files::open().limits();
        std::process::exit(quartz_platform::claude_code::run(&kept));
    }
    shell::attach_console();
    let answer = match args[..] {
        ["quit"] => shell::quit(),
        ["settings"] => shell::open_settings(),
        ["status"] => shell::status(),
        ["hide"] => shell::show(false),
        ["show"] => shell::show(true),
        ["click-through", how] => click_through(how),
        ["skin", skin] => set("skin", skin),
        ["backdrop", backdrop] => {
            set("glass.backdrop", backdrop).and_then(|_| set("skin", "glass"))
        }
        ["theme", theme] => set("theme.preset", theme),
        ["set", path, value] => set(path, value),
        // The old version, while it's changed for a new one.
        ["guard", pid, version] => guard::run(pid, version),
        ["timer", ..] => shell::home::timer(&args[1..].join(" ")),
        _ => Err(HELP.into()),
    };
    match answer {
        // Nobody has to be listening.
        Ok(text) => _ = writeln!(std::io::stdout(), "{text}"),
        Err(text) => {
            _ = writeln!(std::io::stderr(), "{text}");
            std::process::exit(1);
        }
    }
}

/// Works while the bar doesn't run too, as it's in the file.
fn click_through(how: &str) -> Result<String, String> {
    let on = match how {
        "on" => true,
        "off" => false,
        "toggle" => {
            !Settings::read(&Files::open().read_settings())
                .0
                .bar
                .click_through
        }
        _ => return Err(HELP.into()),
    };
    set("bar.clickThrough", if on { "true" } else { "false" })
}

/// Changes the file. The bar notices by itself.
fn set(path: &str, value: &str) -> Result<String, String> {
    let value = serde_json::from_str::<Value>(value).unwrap_or_else(|_| json!(value));
    let files = Files::open();
    let text = Settings::edit(&files.read_settings(), path, value)?;
    files
        .write_settings(&text)
        .map_err(|error| error.to_string())?;
    Ok("ok".into())
}
