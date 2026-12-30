// Sections are named like the variants they were, also in patterns.
#![allow(non_upper_case_globals)]
#![windows_subsystem = "windows"]

mod access;
mod bar;
mod bar_map;
mod beside;
mod clipboard;
mod dialog;
mod feeler;
mod figures;
mod files;
mod flyout;
mod front;
mod guard;
mod host;
mod keys;
mod logo;
mod material;
mod meters;
mod outside;
mod pace;
mod panel;
mod parts;
mod pill;
mod power;
mod screens;
mod shell;
mod signs;
mod strip;
mod template;
mod tilemap;
mod tip;
mod track;
mod typing;
mod view;

use files::Files;
use quartz_core::settings::Settings;
use quartz_widget::Ran;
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
quartz skin glass|solid
quartz backdrop live|wallpaper|solid
quartz theme <name>
quartz set <setting> <value>   like: quartz set media.barArt center
quartz widget new <name>     start a widget of your own, in a folder of that name";

/// With what's for widgets.
fn help() -> String {
    [&[HELP], quartz_widgets::HELP].concat().join("\n")
}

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
    // A sandboxed process of our own, which talks through its pipes.
    if args == ["widget-host"] {
        host::run();
        return;
    }
    // What's for a widget. Whoever waits for it may read what it says, so there's no console yet.
    let ran = args.split_first().and_then(|(word, rest)| {
        let (name, run) = quartz_widgets::command(word)?;
        let typed = rest.join(" ");
        Some((name, run(&Files::open().home.join(name), &typed), typed))
    });
    if let Some((_, Ran::Ended(code), _)) = ran {
        std::process::exit(code);
    }
    shell::attach_console();
    let answer = match args[..] {
        _ if let Some((name, ran, typed)) = ran => match ran {
            Ran::Told(said) => shell::command(name, &typed).map(|()| said),
            Ran::Wrong(why) => Err(why),
            Ran::Ended(_) => return,
        },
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
        ["widget", "new", name] => template::new(name),
        _ => Err(help()),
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
        _ => return Err(help()),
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
