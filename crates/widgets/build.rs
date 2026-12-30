//! Puts every folder of `widgets\\` into the program, and its tests into the tests.

use std::{env, fs, path::Path};

fn main() {
    let home = env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let all = Path::new(&home).join("../../widgets");
    println!("cargo:rerun-if-changed={}", all.display());
    let slashes = |path: &Path| path.display().to_string().replace('\\', "/");
    let mut names: Vec<String> = fs::read_dir(&all)
        .expect("the folder of widgets is there")
        .filter_map(|entry| {
            let entry = entry.ok()?;
            entry
                .path()
                .join("lib.rs")
                .is_file()
                .then(|| entry.file_name())
        })
        .filter_map(|name| name.into_string().ok())
        .collect();
    names.sort();
    let (mut modules, mut arms, mut words, mut helps) =
        (String::new(), String::new(), String::new(), String::new());
    for name in &names {
        let folder = all.join(name);
        let module = name.replace('-', "_");
        let code = slashes(&folder.join("lib.rs"));
        let tests = folder.join("tests");
        println!("cargo:rerun-if-changed={}", tests.display());
        let mut files: Vec<_> = fs::read_dir(&tests)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
            .collect();
        files.sort();
        let tests: String = files
            .iter()
            .filter_map(|file| {
                let name = file.file_stem()?.to_str()?;
                Some(format!("#[path = {:?}] mod {name};\n", slashes(file)))
            })
            .collect();
        modules += &format!(
            "pub mod {module} {{\n#[path = {code:?}] pub mod code;\n#[cfg(test)] mod tests {{\n{tests}}}\n}}\n"
        );
        if folder.join("command.rs").is_file() {
            words += &format!(
                "widgets::{module}::code::command::NAME => Some(({name:?}, widgets::{module}::code::command::run)),\n"
            );
            helps += &format!("widgets::{module}::code::command::HELP,\n");
        }
        arms += &format!("{name:?} => Some(Box::new(widgets::{module}::code::make(host))),\n");
    }
    let text = format!(
        "pub mod widgets {{\n{modules}}}\n\n\
         /// The built-in widget of this name.\n\
         pub fn make(name: &str, host: Host) -> Option<Box<dyn Widget>> {{\nmatch name {{\n{arms}_ => None,\n}}\n}}\n\n\
         /// A word after `quartz.exe` that a widget runs: its folder's name, and what runs with that folder and what comes\n\
         /// after the word.\n\
         pub fn command(word: &str) -> Option<(&'static str, fn(&std::path::Path, &str) -> quartz_widget::Ran)> {{\n\
         match word {{\n{words}_ => None,\n}}\n}}\n\n\
         /// What to say of those words.\n\
         pub const HELP: &[&str] = &[\n{helps}];\n"
    );
    let out = Path::new(&env::var("OUT_DIR").expect("cargo sets it")).join("widgets.rs");
    fs::write(out, text).expect("the output folder can be written");
}
