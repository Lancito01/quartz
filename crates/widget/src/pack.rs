//! For a widget's `build.rs`: puts its `widget.json` into the DLL, as a resource that Quartz reads without running it.

use std::{env, fs, path::Path};

/// One entry of a `.res` file, which the linker takes as it is.
fn entry(kind: u16, name: &str, data: &[u8]) -> Vec<u8> {
    let mut names = Vec::new();
    names.extend([0xFFFF, kind].iter().flat_map(|part| part.to_le_bytes()));
    match name {
        "" => names.extend([0xFF, 0xFF, 0, 0]),
        name => names.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)),
    }
    names.resize(names.len().next_multiple_of(4), 0);
    let mut all = Vec::new();
    all.extend((data.len() as u32).to_le_bytes());
    all.extend((8 + names.len() as u32 + 16).to_le_bytes());
    all.extend(names);
    all.extend([0; 16]);
    all.extend(data);
    all.resize(all.len().next_multiple_of(4), 0);
    all
}

/// `manifest` is the path of the file, from the crate's folder.
pub fn manifest(manifest: &str) {
    println!("cargo:rerun-if-changed={manifest}");
    let text = fs::read(manifest).unwrap_or_else(|error| panic!("{manifest}: {error}"));
    // Every such file starts with an empty entry.
    let mut all = entry(0, "", &[]);
    // 10 is the kind for any bytes.
    all.extend(entry(10, "QUARTZ_WIDGET", &text));
    let out = Path::new(&env::var_os("OUT_DIR").expect("cargo sets it")).join("widget.res");
    fs::write(&out, all).expect("the output folder can be written");
    println!("cargo:rustc-link-arg-cdylib={}", out.display());
}
