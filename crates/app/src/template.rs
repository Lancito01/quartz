//! `quartz widget new <name>`: a widget that works, to start one's own from.

use quartz_core::{registry, widget::Spec};
use std::{fs, path::Path};

const FILES: [(&str, &str); 6] = [
    ("Cargo.toml", include_str!("../template/Cargo.toml.in")),
    ("build.rs", include_str!("../template/build.rs.in")),
    ("widget.json", include_str!("../template/widget.json.in")),
    (
        ".cargo/config.toml",
        include_str!("../template/config.toml.in"),
    ),
    (".gitignore", "/target\n"),
    ("src/lib.rs", include_str!("../template/lib.rs.in")),
];

/// Where the kit is got from. `QUARTZ_KIT` is for a copy of Quartz's source on this PC.
fn kit() -> String {
    match std::env::var("QUARTZ_KIT") {
        Ok(path) => format!("{{ path = {:?} }}", path.replace('\\', "/")),
        Err(_) => "{ git = \"https://github.com/Lancito01/quartz\" }".into(),
    }
}

/// Makes the folder `name` where the command is run.
pub fn new(name: &str) -> Result<String, String> {
    let letter = name.starts_with(|c: char| c.is_ascii_lowercase());
    let manifest = include_str!("../template/widget.json.in").replace("__NAME__", name);
    // The same rules as for the file once it's dropped in.
    Spec::read(name, &manifest)?;
    if !letter || registry::find(name).is_some() {
        return Err(
            "take another name: it starts with a letter, and Quartz hasn't a widget of it".into(),
        );
    }
    let folder = Path::new(name);
    if folder.exists() {
        return Err(format!("there's a {name} here already"));
    }
    let kit = kit();
    for (file, text) in FILES {
        let path = folder.join(file);
        let text = text.replace("__NAME__", name).replace("__KIT__", &kit);
        let made = fs::create_dir_all(path.parent().unwrap_or(folder))
            .and_then(|()| fs::write(&path, text));
        made.map_err(|error| format!("{}: {error}", path.display()))?;
    }
    let dll = name.replace('-', "_");
    Ok(format!(
        "made {name}\\. Next, with Rust installed:\n\
         cd {name}\n\
         cargo build --release\n\
         copy target\\release\\{dll}.dll $HOME\\.quartz\\widgets\\\n\
         Quartz then asks you to allow it, under the warning sign on the bar."
    ))
}
