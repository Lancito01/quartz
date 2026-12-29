use crate::image::{self, Picture};
use quartz_core::{adaptive, blur::blur};
use std::path::{Path, PathBuf};
use windows::Win32::{
    Foundation::RECT,
    System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
    UI::Shell::{DesktopWallpaper, IDesktopWallpaper},
};
use windows_core::{HSTRING, Result};

/// How much smaller than the screen it's painted. The blur hides the difference.
pub const SHRINK: u32 = 8;
const RADIUS: usize = 4;

/// The wallpaper behind `band` (in screen pixels) on the monitor at `monitor`, blurred and `SHRINK` times smaller. Pictures
/// are taken to fill the screen, which is the default. `None` without a picture, as with a plain colour.
pub fn behind(monitor: RECT, band: RECT) -> Result<Option<Picture>> {
    let path = path_for(monitor)?;
    path.map(|path| read(&path, monitor, band)).transpose()
}

fn read(path: &Path, monitor: RECT, band: RECT) -> Result<Picture> {
    let (width, height) = (
        (monitor.right - monitor.left) as u32,
        (monitor.bottom - monitor.top) as u32,
    );
    let mut whole = image::from_file(path, width.div_ceil(SHRINK), height.div_ceil(SHRINK))?;
    blur(
        &mut whole.pixels,
        whole.width as usize,
        whole.height as usize,
        RADIUS,
    );

    let row = |y: i32| ((y - monitor.top).max(0) as u32 / SHRINK).min(whole.height - 1);
    let (top, bottom) = (row(band.top), row(band.bottom - 1) + 1);
    let stride = whole.width as usize * 4;
    let pixels = whole.pixels[top as usize * stride..bottom as usize * stride].to_vec();
    Ok(Picture {
        pixels,
        height: bottom - top,
        ..whole
    })
}

/// The wallpaper behind a band of a monitor, by its file, the monitor, and the band's top and bottom.
type Known = ((PathBuf, RECT, (i32, i32)), Picture);

/// How light the desktop is. Remembers the last few pictures, as reading one takes long.
#[derive(Default)]
pub struct Desk(Vec<Known>);

impl Desk {
    /// The wallpaper may be another one in the same file.
    pub fn forget(&mut self) {
        self.0.clear();
    }

    /// How light it is behind `part` of the monitor, from 0 to 100.
    pub fn lightness(&mut self, monitor: RECT, part: RECT) -> Result<f32> {
        let Some(path) = path_for(monitor)? else {
            // A plain colour, with red first.
            let desktop: IDesktopWallpaper =
                unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)? };
            let [red, green, blue, _] = unsafe { desktop.GetBackgroundColor()? }.0.to_le_bytes();
            return Ok(adaptive::lightness([blue, green, red]));
        };
        let key = (path, monitor, (part.top, part.bottom));
        let at = match self.0.iter().position(|(known, _)| *known == key) {
            Some(at) => at,
            None => {
                let picture = read(&key.0, monitor, part)?;
                if self.0.len() == 4 {
                    self.0.remove(0);
                }
                self.0.push((key, picture));
                self.0.len() - 1
            }
        };
        Ok(light(&self.0[at].1, monitor, part))
    }
}

fn light(picture: &Picture, monitor: RECT, part: RECT) -> f32 {
    let column =
        |x: i32| ((x - monitor.left).max(0) as usize / SHRINK as usize).min(picture.width as usize);
    let (from, to) = (
        column(part.left) * 4,
        column(part.right).max(column(part.left) + 1) * 4,
    );
    let rows = picture.pixels.chunks_exact(picture.width as usize * 4);
    let pixels = rows.flat_map(|row| {
        row[from.min(row.len())..to.min(row.len())]
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2], 255])
    });
    adaptive::light_of(pixels).unwrap_or_default()
}

fn path_for(monitor: RECT) -> Result<Option<PathBuf>> {
    unsafe {
        let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        for index in 0..desktop.GetMonitorDevicePathCount()? {
            let id = desktop.GetMonitorDevicePathAt(index)?;
            let name = HSTRING::from_wide(id.as_wide());
            CoTaskMemFree(Some(id.0.cast()));
            // Fails for one that isn't connected.
            if desktop
                .GetMonitorRECT(&name)
                .is_ok_and(|rect| rect == monitor)
            {
                let path = desktop.GetWallpaper(&name)?;
                let text = String::from_utf16_lossy(path.as_wide());
                CoTaskMemFree(Some(path.0.cast()));
                return Ok((!text.is_empty()).then(|| text.into()));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use windows::Win32::{
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
        UI::WindowsAndMessaging::*,
    };

    /// With the wallpaper of whoever runs it.
    #[test]
    fn the_desktop_is_read_once_for_all_groups() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let [right, bottom] = [SM_CXSCREEN, SM_CYSCREEN].map(|of| unsafe { GetSystemMetrics(of) });
        let monitor = RECT {
            right,
            bottom,
            ..Default::default()
        };
        let mut desk = Desk::default();
        let mut look = |forget| {
            [0, 1, 2].map(|part| {
                if forget {
                    desk.forget();
                }
                let start = Instant::now();
                let (left, right) = (right * part / 3, right * (part + 1) / 3);
                let part = RECT {
                    left,
                    top: 14,
                    right,
                    bottom: 59,
                };
                let light = desk.lightness(monitor, part).unwrap();
                println!("{light:.1} in {:?}", start.elapsed());
                light
            })
        };
        assert_eq!(look(true), look(false));
        assert!(desk.0.len() <= 1);
    }
}
