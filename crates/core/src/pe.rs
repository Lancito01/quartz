//! Which DLLs a Windows program or DLL asks for, read from its file without loading it.

/// The names of those it imports from, at once or later, in small letters. `None` if it's no such file.
pub fn imports(file: &[u8]) -> Option<Vec<String>> {
    let u16_at = |at: usize| {
        Some(u16::from_le_bytes(
            file.get(at..at.checked_add(2)?)?.try_into().ok()?,
        ))
    };
    let u32_at = |at: usize| {
        Some(u32::from_le_bytes(
            file.get(at..at.checked_add(4)?)?.try_into().ok()?,
        ))
    };
    let header = u32_at(0x3c)? as usize;
    if file.get(..2)? != b"MZ" || file.get(header..header.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let sections = usize::from(u16_at(header + 6)?);
    let optional = header + 24;
    // Where the list of directories begins, for 64-bit and 32-bit ones.
    let directories = match u16_at(optional)? {
        0x20b => optional + 112,
        0x10b => optional + 96,
        _ => return None,
    };
    let table = optional + usize::from(u16_at(header + 20)?);
    // From an address in memory to one in the file.
    let place = |address: u32| {
        (0..sections.min(96)).find_map(|number| {
            let section = table + 40 * number;
            let (size, start, from) = (
                u32_at(section + 16)?,
                u32_at(section + 12)?,
                u32_at(section + 20)?,
            );
            let offset = address.checked_sub(start).filter(|offset| *offset < size)?;
            Some(from.checked_add(offset)? as usize)
        })
    };
    let name = |address: u32| {
        let text = file.get(place(address)?..)?;
        let end = text.iter().take(256).position(|byte| *byte == 0)?;
        Some(String::from_utf8_lossy(&text[..end]).to_ascii_lowercase())
    };
    let mut all = Vec::new();
    // The imports and the delayed ones: which directory, how long each entry is, and where the name is in it.
    for (directory, long, at) in [(1, 20, 12), (13, 32, 4)] {
        let address = u32_at(directories + 8 * directory)?;
        if address == 0 {
            continue;
        }
        let start = place(address)?;
        for number in 0..200 {
            let named = u32_at(start + long * number + at)?;
            if named == 0 {
                break;
            }
            all.push(name(named)?);
        }
    }
    Some(all)
}

/// What a widget's DLL can't ask for: none of these load in its sandbox.
pub fn unusable(imports: &[String]) -> Option<&str> {
    const WINDOWS_AND_DRAWING: [&str; 13] = [
        "user32", "gdi32", "ole32", "shell32", "shlwapi", "comdlg32", "uxtheme", "dwmapi", "d2d1",
        "d3d11", "dwrite", "imm32", "winmm",
    ];
    imports
        .iter()
        .find(|name| WINDOWS_AND_DRAWING.contains(&name.trim_end_matches(".dll")))
        .map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_a_program_asks_for() {
        let own = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        assert!(
            imports(&own)
                .unwrap()
                .iter()
                .any(|name| name == "kernel32.dll")
        );
        assert_eq!(
            unusable(&["kernel32.dll".into(), "user32.dll".into()]),
            Some("user32.dll")
        );
        assert_eq!(imports(b"MZ"), None);
        for length in 0..600 {
            _ = imports(&own[..length]);
        }
    }
}
