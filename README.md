<div align="center">
<img src="assets/logo.svg" width="88" alt="">

# Quartz

A native bar for Windows 11: smooth glass, live colours and music, at about 20 MB of memory.

[![Build and release](https://github.com/Lancito01/quartz/actions/workflows/release.yml/badge.svg)](https://github.com/Lancito01/quartz/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/Lancito01/quartz)](https://github.com/Lancito01/quartz/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

**[Download](https://github.com/Lancito01/quartz/releases/latest/download/quartz-setup.exe)** · [All releases](https://github.com/Lancito01/quartz/releases) · [Roadmap](PLAN.md)

<img src="docs/bar-mocha.png" alt="The bar in a dark glass theme, with the clock, music, network, processor and memory">

<img src="docs/bar-latte.png" alt="The same bar in a light glass theme">
</div>

Quartz is written from scratch in Rust and drawn by Windows' own compositor, with no browser engine inside. It sleeps when nothing happens. It works by itself, and with [GlazeWM](https://github.com/glzr-io/glazewm) it also shows workspaces and can tile windows for you.

> [!NOTE]
> Quartz is young and changes often. It's made and tested on one Windows 11 PC so far, so please [report](https://github.com/Lancito01/quartz/issues) what doesn't work on yours.

## Screenshots

| Weather: now, the hours and days ahead, and the rain on its way over a map |
| --- |
| <img src="docs/weather.png" alt="The weather panel for London, with a forecast and a rain map with a timeline"> |

| Clock panel | Sound | Processor |
| --- | --- | --- |
| <img src="docs/home.png" alt="Calendar, to-do, player, timers and focus"> | <img src="docs/volume.png" alt="Outputs and inputs with their levels"> | <img src="docs/system.png" alt="Processor graph, busiest programs and PC details"> |

| Arrange the bar by dragging | 15 palettes, or your own colours |
| --- | --- |
| <img src="docs/settings-sections.png" alt="The Sections page of the settings"> | <img src="docs/settings-themes.png" alt="The Appearance page of the settings"> |

## What it does

- **Sections you arrange yourself:** clock, music, volume, network, processor, memory, disk, battery, weather, keyboard layout, tray, AI limits, power, Philips Hue lights and workspaces, in as many groups as you like, on every monitor.
- **Widgets of your own:** drop in a DLL and it looks and moves like the rest of the bar. [How to make one](#make-a-widget).
- **Panels:** a click opens more: calendar, to-do, timers and focus; every player with something to play; sound devices and their levels; network, system and power.
- **Music:** cover art behind the title, a live equalizer that listens only to the app that's playing, and a clock and music section that can join into one.
- **Looks:** solid or glass, 15 colour palettes or your own, rounded, attached or floating shapes. Most palettes have a dark and a light side, some with several variants (Catppuccin Mocha, Macchiato, Frappé and Latte). With adaptive theming, each group turns light or dark by what's behind it.
- **GlazeWM:** workspaces with their windows, a map of the layout, and optional auto tiling.
- **Out of the way:** click-through mode, a key to hide the bar, and one to move it between top and bottom.
- **Settings with a live preview,** undo, import and export, usable by keyboard and screen reader.

Anything that takes over a part of Windows is off until you turn it on: starting with Windows, reserving screen space, keys and tiling.

## Install

1. Get [`quartz-setup.exe`](https://github.com/Lancito01/quartz/releases/latest/download/quartz-setup.exe) and run it. It installs for your user only and needs no administrator.
2. Start Quartz, then right-click the bar to open the settings.

You need 64-bit Windows 11. The installer isn't signed yet, so SmartScreen may warn about it. Each release has a `SHA256SUMS.txt` to check the download against, and a plain `quartz.exe` if you'd rather not install anything.

When there's a newer version, a small arrow appears on the bar and the settings say so on top of every page. Nothing is installed until you press **Update** there. Quartz then downloads it, checks that it's signed with the project's key, and restarts. If the new version doesn't start, the old one comes back. Versions up to 0.1.2 can't do this yet, so get the installer once more for those.

Uninstall it from Windows' settings. If you connected Claude Code to the AI limits section, disconnect it in Quartz first. Your settings stay in `%USERPROFILE%\.quartz`; delete that folder to remove them too.

## Use

| On a section | Does |
| --- | --- |
| Left click | Opens its panel |
| Middle click | Does something quick: mutes, plays or pauses, switches units |
| Right click | Opens its settings |
| Wheel | Changes the volume, the player or the workspace |

Keys are all unset at first. Set them in Settings > Keys.

`quartz.exe` also takes commands, for scripts and other programs. The installer puts it in `%LOCALAPPDATA%\Programs\Quartz` and doesn't add that to `PATH`:

```powershell
quartz settings                 # open the settings
quartz hide                     # and: quartz show
quartz click-through toggle
quartz timer 5m Tea
quartz theme catppuccin-mocha
quartz set bar.direction bottom
```

## Make a widget

Quartz is modular: every section, from the clock to Hue lights, lives in a folder of its own under [`widgets`](widgets), and yours can be one more without changing any of Quartz's code. A widget never draws. It says *what* to show (a ring, a label, a panel of rows, sliders and buttons), and Quartz draws it in your theme.

With [Rust](https://rustup.rs) and the Visual Studio C++ build tools, start from a widget that works:

```powershell
& "$env:LOCALAPPDATA\Programs\Quartz\quartz.exe" widget new water
```

Then make it yours. This `src\lib.rs` counts glasses of water: the wheel or a middle click over it adds them.

```rust
use quartz_widget::{Done, Face, Host, Input, Widget, flyout::Sheet, lay::Column};

struct Water {
    host: Host,
    glasses: u8,
}

fn make(host: Host) -> Water {
    // What was kept the last time.
    let glasses = host.kept().and_then(|text| text.parse().ok()).unwrap_or(0);
    Water { host, glasses }
}

impl Widget for Water {
    // It has nothing to run while nobody sees it.
    fn wanted(&mut self, _on_bar: bool, _open: bool) {}

    fn face(&self) -> Option<Face> {
        let percent = self.glasses.min(8) * 100 / 8;
        Some(Face::Ring { color: None, percent, number: self.glasses })
    }

    fn sheet(&self, rem: f32) -> Sheet {
        let mut column = Column::new(rem);
        column.heading(&format!("{} of 8 glasses", self.glasses));
        column.end()
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Middle => self.glasses = self.glasses.saturating_add(1),
            Input::Wheel(steps) => self.glasses = self.glasses.saturating_add_signed(steps as i8),
            _ => return Done::Nothing,
        }
        let _ = self.host.keep(&self.glasses.to_string());
        Done::Nothing
    }
}

quartz_widget::export!(make);
```

Build it and drop it in:

```powershell
cd water; cargo build --release
```

```powershell
copy target\release\water.dll $HOME\.quartz\widgets\
```

Quartz asks you to allow it, under the warning sign on the bar; after that drag it onto the bar in Settings > Sections. Widgets you add run in a sandboxed process of their own: no files, no other programs, and the network only if their `widget.json` asks and you allow it. [The full guide](docs/widgets.md) has the settings, panels, network and limits.

## Privacy

Quartz has no telemetry. Once a day it asks GitHub whether there's a newer version, which you can turn off with **Look for updates** on the Config page of the settings. Otherwise it only goes online for what you turn on: weather ([Open-Meteo](https://open-meteo.com), map squares from [OpenStreetMap](https://www.openstreetmap.org/copyright) while its panel is open, and geojs.io if you let it find your place by IP address), calendars you add by address, your Hue bridge on your own network, your own address for AI limits, and what a widget you allowed asks for. That section also reads files that Claude and Codex keep on your PC, and, while **Ask for live numbers** is on, starts Claude Code and Codex to ask them; they go online with your own sign-in, which Quartz never reads.

## Build

With [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```powershell
cargo build --release -p quartz
cargo test -p quartz-core
```

The program is then `target\release\quartz.exe`. The tests of the other crates need a real desktop and show bars on it for a few minutes. For the installer, run [Inno Setup](https://jrsoftware.org/isinfo.php) on `installer\quartz.iss`.

| Crate | What's in it |
| --- | --- |
| `core` | Settings, themes, layout and tiling: everything that can be decided without Windows |
| `platform` | What Windows and GlazeWM say: media, sound, network, windows |
| `gfx` | The compositor: glass, effects, movement and text |
| `app` | `quartz.exe` itself |
| `widget` | The kit widgets are written against |
| `widgets` | Builds the folders under `widgets` into `quartz.exe` |

Every merge to `main` is built, tested and published as a release by [GitHub Actions](.github/workflows/release.yml).

## Thanks

To [neosoft-zebar](https://github.com/blaiyz/neosoft-zebar) by blaiyz, [Zebar and GlazeWM](https://github.com/glzr-io) by glzr.io, and [Smooth](https://github.com/fursonek/smooth) by fursonek, whose ideas Quartz is built on. [NOTICE.md](NOTICE.md) says what comes from where.

## License

[GPL-3.0](LICENSE)
