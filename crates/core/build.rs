//! Finds the built-in widgets, so that none is listed anywhere.

use std::{env, fs, path::Path};

fn main() {
    let home = env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let all = Path::new(&home).join("../../widgets");
    println!("cargo:rerun-if-changed={}", all.display());
    let mut names: Vec<_> = fs::read_dir(&all)
        .expect("the folder of widgets is there")
        .filter_map(|entry| {
            let entry = entry.ok()?;
            entry
                .path()
                .join("widget.json")
                .is_file()
                .then(|| entry.file_name())
        })
        .filter_map(|name| name.into_string().ok())
        .collect();
    names.sort();
    let lines: String = names
        .iter()
        .map(|name| {
            let file = all.join(name).join("widget.json");
            println!("cargo:rerun-if-changed={}", file.display());
            let file = file.display().to_string().replace('\\', "/");
            format!("    ({name:?}, include_str!({file:?})),\n")
        })
        .collect();
    let out = Path::new(&env::var("OUT_DIR").expect("cargo sets it")).join("manifests.rs");
    fs::write(out, format!("&[\n{lines}]\n")).expect("the output folder can be written");
}
