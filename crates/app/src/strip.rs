//! The bar of one monitor with its windows. One shows it and lets everything through, and one is invisible and takes the
//! pointer.

use crate::{
    bar::{Bar, Here, State, window_rect},
    feeler::Feeler,
    screens::Screen,
    shell::{INPUT, SHOW, cut_to},
};
use quartz_core::{
    arrangement::MOST_GROUPS,
    colors,
    layout::{Hit, Span},
    settings::{Item, Settings},
};
use quartz_gfx::{moves::Mover, paint::Painter};
use serde_json::{Value, json};
use std::time::Instant;
use windows::{
    UI::Composition::Desktop::DesktopWindowTarget,
    Win32::{
        Foundation::*,
        Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::WindowsAndMessaging::*,
    },
};
use windows_core::{Interface, PCWSTR, Result, h};

pub struct Strip {
    pub screen: Screen,
    pub bar: Bar,
    pub here: Here,
    pub show: HWND,
    pub input: HWND,
    _target: DesktopWindowTarget,
    region: Vec<(RECT, bool)>,
    /// Whether the input window is there now.
    pub clickable: bool,
    /// Where the pointer is along the bar's window.
    pub pointer: Option<i32>,
    pub feeler: Option<Feeler>,
    /// How light it is behind each island, as last heard.
    pub lightness: [Option<f32>; MOST_GROUPS],
    /// When the bar was last built, to know whether it's behind the settings.
    pub built: Instant,
}

impl Drop for Strip {
    fn drop(&mut self) {
        unsafe {
            _ = DestroyWindow(self.input);
            _ = DestroyWindow(self.show);
        }
    }
}

impl Strip {
    pub fn new(
        mover: &Mover,
        painter: &Painter,
        settings: &Settings,
        screen: Screen,
        main: bool,
    ) -> Result<Self> {
        let rect = window_rect(settings, screen.rect, screen.scale);
        let (show, input) = create_windows(rect)?;
        let build = || -> Result<_> {
            let target = unsafe {
                mover
                    .compositor
                    .cast::<ICompositorDesktopInterop>()?
                    .CreateDesktopWindowTarget(show, true)?
            };
            let bar = Bar::new(mover, painter, &target, settings, screen.rect, screen.scale)?;
            Ok((target, bar))
        };
        let (target, bar) = build().inspect_err(|_| unsafe {
            _ = DestroyWindow(input);
            _ = DestroyWindow(show);
        })?;
        Ok(Self {
            screen,
            bar,
            here: Here {
                main,
                ..Here::default()
            },
            show,
            input,
            _target: target,
            region: Vec::new(),
            clickable: false,
            pointer: None,
            feeler: None,
            lightness: [None; MOST_GROUPS],
            built: Instant::now(),
        })
    }

    /// Builds it again for other settings, or because its monitor changed.
    pub fn rebuild(&mut self, settings: &Settings, screen: Screen, state: &State) -> Result<()> {
        self.screen = screen;
        let (rect, scale) = (self.screen.rect, self.screen.scale);
        self.bar.rebuild(settings, rect, scale, state, &self.here)?;
        self.region.clear();
        self.stand()
    }

    /// Puts the windows where they belong. Windows moves them itself when a monitor goes.
    pub fn stand(&self) -> Result<()> {
        let to = self.bar.window();
        for window in [self.show, self.input] {
            let (width, height) = (to.right - to.left, to.bottom - to.top);
            unsafe {
                SetWindowPos(
                    window,
                    Some(HWND_TOPMOST),
                    to.left,
                    to.top,
                    width,
                    height,
                    SWP_NOACTIVATE,
                )?
            };
        }
        Ok(())
    }

    /// Has Windows look anew at what's behind the glass.
    pub fn freshen(&self) {
        freshen(self.show);
    }

    /// Shows the state, and takes clicks where the islands are now.
    pub fn refresh(&mut self, state: &State) -> Result<()> {
        self.bar.update(state, &self.here)?;
        let region = self.bar.region();
        if region != self.region {
            cut_to(self.input, &region);
            self.region = region;
        }
        Ok(())
    }

    /// The islands on the screen.
    pub fn areas(&self) -> Vec<RECT> {
        self.bar.spots().into_iter().map(|(_, rect)| rect).collect()
    }

    pub fn hit(&self, x: i32) -> Option<Hit> {
        self.bar.places().hit(x as f32, self.here.on_media())
    }

    pub fn report(&self) -> Value {
        let window = self.bar.window();
        let rect = |r: &RECT| {
            json!([
                r.left + window.left,
                r.top + window.top,
                r.right - r.left,
                r.bottom - r.top
            ])
        };
        let places = self.bar.places();
        // On the screen, from the left.
        let start = places.item(Item::Workspaces).and_then(|placed| {
            let island = places.islands[placed.island]?;
            Some(window.left as f32 + island.x + placed.span.x)
        });
        let at = |span: Span| [span.x + start.unwrap_or_default(), span.width];
        let groups = places.islands.len();
        let themes: Vec<_> = (0..groups)
            .map(|group| self.bar.theme(group).name)
            .collect();
        let spots = self.bar.spots();
        let theme = self.bar.theme(0);
        let drawn = [theme.text, theme.bg, theme.accent].map(colors::hex);
        json!({
            "monitor": self.screen.name,
            "main": self.here.main,
            "scale": self.screen.scale,
            "input": self.input.0 as isize,
            "show": self.show.0 as isize,
            "window": [window.left, window.top, window.right - window.left, window.bottom - window.top],
            "islands": self.bar.islands().iter().map(rect).collect::<Vec<_>>(),
            // Which group each of those is, as one with nothing to show isn't there.
            "groups": spots.iter().map(|(group, _)| group).collect::<Vec<_>>(),
            "curves": self.bar.curves(),
            "background": places.background.map(|span| [span.x, span.width]),
            "warning": places.warning.map(|(island, span)| {
                let start = places.islands[island].map_or(0.0, |island| island.x);
                [start + span.x, span.width]
            }),
            // As the first group is drawn.
            "colors": drawn,
            "pressed": self.here.pressed.map(|hit| format!("{hit:?}")),
            "faded": self.bar.faded(),
            "themes": themes,
            "lightness": self.lightness[..groups],
            "beside": {
                "layout": places.beside.layout.map(at),
                "through": places.beside.through.map(at),
                "paused": places.beside.paused.map(at),
                "modes": places.beside.modes.iter().map(|span| at(*span)).collect::<Vec<_>>(),
                "windows": places.beside.windows.iter().map(|span| at(*span)).collect::<Vec<_>>(),
                "more": places.beside.more.map(at),
            },
            "tray": self.bar.tray_drawn(),
            "map": self.bar.mapped(),
            "capture": self.bar.capture(),
            // Without its title, which is its owner's.
            "pill": self.bar.pill().map(|look| json!({
                "left": look.pill.left, "share": look.pill.share, "paused": look.pill.paused, "lit": look.pill.lit,
            })),
            "date": places.clock.date,
            "controls": places.media.as_ref().map(|media| {
                media.parts(self.here.on_media()).controls.map(|control| control.map(|span| [span.x, span.width]))
            }),
            "workspaces": self.here.workspaces.iter().map(|w| json!({"name": w.name, "shown": w.is_displayed})).collect::<Vec<_>>(),
            "items": places.items.iter().map(|placed| json!({
                "item": placed.item, "island": placed.island, "x": placed.span.x, "width": placed.span.width,
            })).collect::<Vec<_>>(),
        })
    }
}

fn create_windows(rect: RECT) -> Result<(HWND, HWND)> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let create = |name: PCWSTR, title, more| {
            CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_NOREDIRECTIONBITMAP
                    | more,
                name,
                title,
                WS_POPUP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                None,
                None,
                Some(instance),
                None,
            )
        };
        let show = create(SHOW, h!("Quartz"), WS_EX_TRANSPARENT | WS_EX_LAYERED)?;
        let on = TRUE;
        DwmSetWindowAttribute(
            show,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&raw const on).cast(),
            size_of_val(&on) as u32,
        )?;
        Ok((show, create(INPUT, h!("Quartz"), WINDOW_EX_STYLE(0))?))
    }
}

/// Windows keeps an old picture of what's behind a window with glass until that window moves or the one behind draws. So it
/// moves by a pixel and back, before anything is shown of it.
pub fn freshen(window: HWND) {
    let mut at = RECT::default();
    unsafe {
        if !IsWindowVisible(window).as_bool() || GetWindowRect(window, &mut at).is_err() {
            return;
        }
        let how = SWP_NOACTIVATE
            | SWP_NOZORDER
            | SWP_NOOWNERZORDER
            | SWP_NOSIZE
            | SWP_NOREDRAW
            | SWP_NOSENDCHANGING;
        for by in [1, 0] {
            _ = SetWindowPos(window, None, at.left, at.top + by, 0, 0, how);
        }
    }
}
