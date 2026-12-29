//! The icons of apps, from their own files. They're looked up once, on a thread that sleeps otherwise.

use crate::{
    image::{self, Picture},
    processes,
};
use quartz_core::music::process_names;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
};
use windows::{
    ApplicationModel::AppInfo,
    Foundation::Size,
    Win32::{
        Foundation::{E_FAIL, HWND},
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
        UI::WindowsAndMessaging::{
            DestroyIcon, FindWindowExW, GetWindowThreadProcessId, HICON, IsWindow,
            PrivateExtractIconsW,
        },
    },
};
use windows_core::{HSTRING, Interface, PCWSTR, Result, w};

/// Whose icon.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Of {
    /// The app of a window, which GlazeWM gives a name, as Windows uses its numbers again.
    Window(String, isize),
    /// The player with this id.
    Player(String),
}

/// None for an app without one, or one that can't be read.
pub type Icon = Option<Arc<Picture>>;

/// Where an app has its icon.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Source {
    file: Option<String>,
    /// The id of a packaged app.
    package: Option<String>,
}

const LOGO_BYTES_MAX: u64 = 4 << 20;

pub struct Icons(Sender<(Of, u32)>);

impl Icons {
    pub fn start(report: impl Fn(Of, Icon) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<(Of, u32)>();
        std::thread::Builder::new()
            .name("icons".into())
            .stack_size(256 << 10)
            .spawn(move || {
                unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
                // Many windows can be of one app.
                let mut known: HashMap<(Source, u32), Icon> = HashMap::new();
                while let Ok((of, size)) = rx.recv() {
                    let icon = source(&of).and_then(|source| {
                        let read = || read(&source, size).ok().map(Arc::new);
                        known
                            .entry((source.clone(), size))
                            .or_insert_with(read)
                            .clone()
                    });
                    report(of, icon);
                    // One of another size won't be asked for again.
                    known.retain(|(_, other), _| *other == size);
                }
            })
            .expect("a thread can be started");
        Self(tx)
    }

    /// Asks for one, this many pixels wide.
    pub fn ask(&self, of: Of, size: u32) {
        _ = self.0.send((of, size));
    }
}

fn source(of: &Of) -> Option<Source> {
    let of_process = |pid: u32| Source {
        file: processes::path(pid),
        package: processes::package(pid),
    };
    let source = match of {
        Of::Window(_, handle) => {
            let window = HWND(*handle as *mut _);
            if !unsafe { IsWindow(Some(window)) }.as_bool() {
                return None;
            }
            // The frame of some packaged apps belongs to Windows, and what's in it to the app.
            let core = w!("Windows.UI.Core.CoreWindow");
            let inside = unsafe { FindWindowExW(Some(window), None, core, PCWSTR::null()) };
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(inside.unwrap_or(window), Some(&mut pid)) };
            of_process(pid)
        }
        Of::Player(id) => {
            let process = processes::find(&process_names(id));
            Source {
                file: process.and_then(processes::path),
                package: id.contains('!').then(|| id.clone()),
            }
        }
    };
    (source.file.is_some() || source.package.is_some()).then_some(source)
}

/// That of the file, as a package's own has room around it, or a tile behind it.
fn read(source: &Source, size: u32) -> Result<Picture> {
    let none = || Err(E_FAIL.into());
    let file = source
        .file
        .as_ref()
        .map_or_else(none, |path| of_file(path, size));
    file.or_else(|_| {
        let package = source.package.as_ref();
        package.map_or_else(none, |id| of_package(id, size))
    })
}

fn of_package(id: &str, size: u32) -> Result<Picture> {
    let side = Size {
        Width: 150.0,
        Height: 150.0,
    };
    let logo = AppInfo::GetFromAppUserModelId(&HSTRING::from(id))?
        .DisplayInfo()?
        .GetLogo(side)?;
    // It has a lot of room around it.
    image::from_stream(&logo.cast()?, LOGO_BYTES_MAX, 150, 150)?.trimmed(size)
}

fn of_file(path: &str, size: u32) -> Result<Picture> {
    // Twice as big at least, and one of those that files have, so that it's made smaller and not bigger.
    let side = [32, 48, 64, 128]
        .into_iter()
        .find(|side| *side >= 2 * size as i32)
        .unwrap_or(256);
    let mut name = [0; 260];
    let path: Vec<u16> = path.encode_utf16().collect();
    if path.len() >= name.len() {
        return Err(E_FAIL.into());
    }
    name[..path.len()].copy_from_slice(&path);
    let mut icons = [HICON::default()];
    unsafe { PrivateExtractIconsW(&name, 0, side, side, Some(&mut icons), None, 0) };
    if icons[0].is_invalid() {
        return Err(E_FAIL.into());
    }
    let picture = image::from_icon(icons[0], size);
    unsafe { _ = DestroyIcon(icons[0]) };
    picture
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::Win32::UI::WindowsAndMessaging::GetShellWindow;

    #[test]
    fn a_window_has_the_icon_of_its_app() {
        let (tx, rx) = mpsc::channel();
        let icons = Icons::start(move |of, icon| _ = tx.send((of, icon)));
        let asked = |of: Of, size| {
            icons.ask(of.clone(), size);
            let (told, icon) = rx.recv_timeout(Duration::from_secs(8)).unwrap();
            assert_eq!(told, of);
            icon
        };
        // The desktop is Explorer's.
        let desktop = unsafe { GetShellWindow() }.0 as isize;
        let icon = asked(Of::Window("a".into(), desktop), 20).unwrap();
        assert_eq!((icon.width, icon.height), (20, 20));
        let alphas = || icon.pixels.chunks(4).map(|pixel| pixel[3]);
        assert!(
            alphas().any(|a| a == 255) && alphas().any(|a| a == 0),
            "it isn't cut out"
        );
        let same = asked(Of::Window("b".into(), desktop), 20).unwrap();
        assert!(Arc::ptr_eq(&icon, &same), "it was read twice");
        assert_eq!(asked(Of::Player("Explorer.EXE".into()), 20).unwrap(), icon);
        assert_eq!(asked(Of::Window("gone".into(), 0), 20), None);
        assert_eq!(asked(Of::Player("Nobody.Nothing_123!App".into()), 20), None);
    }
}
