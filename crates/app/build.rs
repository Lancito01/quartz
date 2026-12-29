//! Puts the logo and the name into quartz.exe. The linker takes a file of resources as it is, so this writes one, without any tool for it.

use std::{env, fs, path::Path};

const ICON: u16 = 3;
const GROUP: u16 = 14;
const VERSION: u16 = 16;
const MANIFEST: u16 = 24;

/// Has Windows use its newer heap. The usual one keeps the holes that closed windows leave: 4-5 MB after opening a flyout often.
const SETUP: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
<heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
</windowsSettings></application></assembly>"#;

/// One resource with a number for its kind and one for itself.
fn add(all: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    all.extend((data.len() as u32).to_le_bytes());
    all.extend(32u32.to_le_bytes());
    for number in [0xffff, kind, 0xffff, id] {
        all.extend(number.to_le_bytes());
    }
    // Its version and such, which nobody asks for.
    all.extend([0; 16]);
    all.extend(data);
    all.resize(all.len().next_multiple_of(4), 0);
}

/// A piece of what Windows calls version information, with others in it: how long it is, how long its value is, whether that's
/// text, and its key.
fn piece(key: &str, value: &[u8], text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let long = if text { value.len() / 2 } else { value.len() };
    let mut all = vec![0; 2];
    all.extend((long as u16).to_le_bytes());
    all.extend(u16::from(text).to_le_bytes());
    all.extend(wide(key));
    all.resize(all.len().next_multiple_of(4), 0);
    all.extend(value);
    for one in inside {
        all.resize(all.len().next_multiple_of(4), 0);
        all.extend(one);
    }
    let length = all.len() as u16;
    all[..2].copy_from_slice(&length.to_le_bytes());
    all
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The name is what the taskbar calls the program.
fn version() -> Vec<u8> {
    let number = env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts = number
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let (high, low) = (next() << 16 | next(), next() << 16);
    // The mark, the layout's version, the file's and the product's, and that it's a program for Windows.
    let fixed = [
        0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ];
    let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();
    let texts = [
        ("FileDescription", "Quartz"),
        ("ProductName", "Quartz"),
        ("FileVersion", &number),
    ];
    let texts = texts.map(|(key, text)| piece(key, &wide(text), true, &[]));
    // English, in Unicode.
    let table = piece("040904B0", &[], true, &texts);
    let info = piece("StringFileInfo", &[], true, &[table]);
    let language = piece("Translation", &[0x09, 0x04, 0xb0, 0x04], false, &[]);
    let languages = piece("VarFileInfo", &[], true, &[language]);
    piece("VS_VERSION_INFO", &fixed, false, &[info, languages])
}

/// Puts in an icon file, whose pictures are numbered from `first`. Gives the number after them.
fn logo(all: &mut Vec<u8>, id: u16, first: u16, from: &Path) -> u16 {
    let ico = fs::read(from).unwrap();
    let number = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    for at in 0..count {
        let entry = 6 + 16 * usize::from(at);
        let (length, start) = (number(entry + 8), number(entry + 12));
        add(all, ICON, first + at, &ico[start..start + length]);
        // The same as in the file, but for where it is.
        group.extend(&ico[entry..entry + 12]);
        group.extend((first + at).to_le_bytes());
    }
    add(all, GROUP, id, &group);
    first + count
}

fn main() {
    let (from, themes) = ("../../assets/logo.ico", "../../assets/logos");
    println!("cargo:rerun-if-changed={from}");
    println!("cargo:rerun-if-changed={themes}");
    println!("cargo:rerun-if-changed=build.rs");
    let mut all = Vec::new();
    // Every such file starts with an empty one.
    add(&mut all, 0, 0, &[]);
    // The first is the one Windows shows for the file, and then one for each theme, by name.
    let mut next = logo(&mut all, 1, 1, Path::new(from));
    let files = fs::read_dir(themes).unwrap();
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|file| file.extension().is_some_and(|kind| kind == "ico"));
    files.sort_by_key(|file| file.file_stem().map(|name| name.to_owned()));
    let mut names = Vec::new();
    for (id, file) in (2..).zip(&files) {
        next = logo(&mut all, id, next, file);
        names.push(file.file_stem().unwrap().to_str().unwrap());
    }
    let to = Path::new(&env::var("OUT_DIR").unwrap()).join("logos.rs");
    fs::write(to, format!("&{names:?}")).unwrap();
    add(&mut all, VERSION, 1, &version());
    add(&mut all, MANIFEST, 1, SETUP.as_bytes());
    let to = Path::new(&env::var("OUT_DIR").unwrap()).join("logo.res");
    fs::write(&to, all).unwrap();
    println!("cargo:rustc-link-arg-bins={}", to.display());
}
