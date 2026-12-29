//! Windows' dialogs for a file to save to or to read, on a thread of their own, so that nothing waits for them. In a test,
//! `QUARTZ_DIALOG` names a file that says which path was picked, and an empty one is a cancel.

use quartz_core::import::LARGEST;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    },
    UI::Shell::{
        Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog,
        IFileSaveDialog, SIGDN_FILESYSPATH,
    },
};
use windows_core::{Interface, Result, w};

/// What came of it.
pub enum Chosen {
    /// Whether it was written. None when cancelled.
    Exported(Option<std::result::Result<(), String>>),
    /// What's in the file. None when cancelled.
    Imported(Option<std::result::Result<Vec<u8>, String>>),
}

/// Saves `text` where the owner picks.
pub fn export(
    owner: HWND,
    text: String,
    pretending: bool,
    done: impl FnOnce(Chosen) + Send + 'static,
) {
    on_a_thread(owner, true, pretending, move |path| {
        done(Chosen::Exported(path.map(|path| write(&path, &text))));
    });
}

/// Reads the file the owner picks.
pub fn import(owner: HWND, pretending: bool, done: impl FnOnce(Chosen) + Send + 'static) {
    on_a_thread(owner, false, pretending, move |path| {
        done(Chosen::Imported(path.map(|path| read(&path))));
    });
}

fn on_a_thread(
    owner: HWND,
    saving: bool,
    pretending: bool,
    then: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    let owner = owner.0 as isize;
    _ = std::thread::Builder::new()
        .name("dialog".into())
        .spawn(move || {
            let path = match std::env::var_os("QUARTZ_DIALOG") {
                Some(file) => {
                    let said = fs::read_to_string(file).unwrap_or_default();
                    Some(said.trim())
                        .filter(|path| !path.is_empty())
                        .map(PathBuf::from)
                }
                // A test never gets a real one.
                None if pretending => None,
                None => pick(HWND(owner as *mut _), saving).ok(),
            };
            then(path);
        });
}

fn pick(owner: HWND, saving: bool) -> Result<PathBuf> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let picked = (|| {
            let dialog: IFileDialog = if saving {
                CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?
                    .cast()?
            } else {
                CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?
                    .cast()?
            };
            dialog.SetFileTypes(&[
                COMDLG_FILTERSPEC {
                    pszName: w!("Settings"),
                    pszSpec: w!("*.json"),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("All files"),
                    pszSpec: w!("*.*"),
                },
            ])?;
            dialog.SetDefaultExtension(w!("json"))?;
            if saving {
                dialog.SetFileName(w!("quartz-settings.json"))?;
            }
            dialog.Show(Some(owner))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            CoTaskMemFree(Some(name.0.cast()));
            Ok(PathBuf::from(path?))
        })();
        CoUninitialize();
        picked
    }
}

/// Whether a path is in a folder of neosoft's, which is never written to.
fn is_neosofts(path: &Path, appdata: Option<&Path>) -> bool {
    let lower = |path: &Path| path.to_string_lossy().to_lowercase().replace('/', "\\");
    let text = lower(path);
    text.split('\\').any(|part| part == ".glzr")
        || appdata.is_some_and(|data| text.starts_with(&format!("{}\\zebar\\", lower(data))))
        // What Zebar runs says so beside it.
        || path.ancestors().skip(1).any(|folder| folder.join("zpack.json").is_file())
}

fn write(path: &Path, text: &str) -> std::result::Result<(), String> {
    let path = std::path::absolute(path).map_err(|error| error.to_string())?;
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    if is_neosofts(&path, appdata.as_deref()) {
        return Err("that folder is neosoft's, which is left as it is".into());
    }
    fs::write(path, text).map_err(|error| error.to_string())
}

/// No more than one byte over what's read as settings, so that a huge file costs nothing.
fn read(path: &Path) -> std::result::Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LARGEST as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neosofts_folders_are_left_alone() {
        let appdata = Some(Path::new(r"C:\Users\a\AppData\Roaming"));
        for theirs in [
            r"C:\Users\a\.glzr\zebar\neosoft\config.json",
            "C:/Users/a/.GLZR/settings.yaml",
            r"C:\Users\a\AppData\Roaming\zebar\downloads\x\config.json",
        ] {
            assert!(is_neosofts(Path::new(theirs), appdata), "{theirs}");
        }
        for fine in [
            r"C:\Users\a\Documents\quartz-settings.json",
            r"D:\zebar\x.json",
        ] {
            assert!(!is_neosofts(Path::new(fine), appdata), "{fine}");
        }
    }
}
