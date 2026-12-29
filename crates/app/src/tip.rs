//! A line of text beside the bar, in a small window of its own that's there only as long as the text.

use quartz_core::presets::Theme;
use quartz_gfx::{
    color,
    moves::{Mover, OPACITY},
    paint::Painter,
    shapes::Round,
};
use windows::{
    UI::Composition::Desktop::DesktopWindowTarget,
    Win32::{
        Foundation::{HWND, RECT},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::WindowsAndMessaging::*,
    },
};
use windows_core::{Interface, PCWSTR, Result, w};
use windows_numerics::{Vector2, Vector3};

/// The class of its windows.
pub const CLASS: PCWSTR = w!("Quartz.Tip");

pub struct Tip {
    pub text: String,
    window: HWND,
    _target: DesktopWindowTarget,
}

/// Where a line of this size goes: around `x`, on the side of the bar that has room, and on the monitor as a whole.
fn place(monitor: RECT, bar: RECT, x: i32, (width, height): (i32, i32), gap: i32) -> (i32, i32) {
    let left = (x - width / 2).clamp(
        monitor.left + gap,
        (monitor.right - width - gap).max(monitor.left + gap),
    );
    let above = bar.top - gap - height;
    (
        left,
        if above >= monitor.top {
            above
        } else {
            bar.bottom + gap
        },
    )
}

impl Tip {
    /// `x` is the middle of what it's about, and `bar` the islands, both in screen pixels.
    pub fn new(
        class: PCWSTR,
        mover: &Mover,
        painter: &Painter,
        theme: &Theme,
        text: String,
        (monitor, bar, x): (RECT, RECT, i32),
    ) -> Result<Self> {
        let laid = text.lines().map(|line| painter.text(line, 13.0, false));
        let laid = laid.collect::<Result<Vec<_>>>()?;
        let tall: f32 = laid.iter().map(|line| line.height).sum();
        let wide = laid.iter().map(|line| line.width).fold(0.0, f32::max);
        let (side, line) = (painter.px(12.0), painter.px(1.0).max(1.0));
        let height = (tall + painter.px(14.0)).max(painter.px(30.0)).round();
        let width = wide + 2.0 * side;
        let size = (width as i32, height as i32);
        let (left, top) = place(monitor, bar, x, size, painter.px(8.0) as i32);
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                class,
                None,
                WS_POPUP,
                left,
                top,
                size.0,
                size.1,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        let compositor = &mover.compositor;
        let target = unsafe {
            compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(window, true)
        };
        let tip = Self {
            text,
            window,
            _target: target?,
        };
        let root = compositor.CreateContainerVisual()?;
        let whole = Vector2 {
            X: width,
            Y: height,
        };
        root.SetSize(whole)?;
        let radius = painter.px(10.0);
        let ground = theme.bg.mix(theme.text, 0.06);
        Round::new(
            mover,
            &root,
            (0.0, 0.0),
            (width, height),
            radius,
            color(ground, 1.0),
        )?;
        let front = compositor.CreateSpriteVisual()?;
        front.SetSize(whole)?;
        let rim = painter.surface(width, height, |canvas| {
            canvas.rim(width, height, radius, line, theme.text, 0.16, 0.16)
        })?;
        front.SetBrush(&painter.brush(&rim)?)?;
        root.Children()?.InsertAtTop(&front)?;
        let mut y = ((height - tall) / 2.0).round();
        for line in &laid {
            let words = compositor.CreateSpriteVisual()?;
            words.SetSize(Vector2 {
                X: line.width,
                Y: line.height,
            })?;
            words.SetOffset(Vector3 {
                X: side,
                Y: y,
                Z: 0.0,
            })?;
            words.SetBrush(&painter.text_brush(line, theme.text)?)?;
            root.Children()?.InsertAtTop(&words)?;
            y += line.height;
        }
        root.SetOpacity(0.0)?;
        tip._target.SetRoot(&root)?;
        mover.ease(&root.cast()?, OPACITY, 1.0, 0.15)?;
        unsafe { _ = ShowWindow(window, SW_SHOWNOACTIVATE) };
        Ok(tip)
    }
}

impl Drop for Tip {
    fn drop(&mut self) {
        unsafe { _ = DestroyWindow(self.window) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_on_the_monitor_and_off_the_bar() {
        let monitor = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let bar = |top| RECT {
            left: -1500,
            right: -400,
            top,
            bottom: top + 40,
        };
        let size = (300, 30);
        assert_eq!(place(monitor, bar(1032), -900, size, 8), (-1050, 994));
        assert_eq!(place(monitor, bar(8), -900, size, 8), (-1050, 56));
        assert_eq!(place(monitor, bar(8), -10, size, 8).0, -308);
        assert_eq!(place(monitor, bar(8), -1910, size, 8).0, -1912);
        // Wider than the monitor, it starts where it can be read.
        assert_eq!(place(monitor, bar(8), -900, (4000, 30), 8).0, -1912);
    }
}
