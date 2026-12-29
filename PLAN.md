# Quartz: plan

A native Windows 11 bar and shell in Rust. Everything neosoft does (including its `experimental` branch), then everything
Smooth does, with GlazeWM kept as the window manager. See `HANDOFF.md` for the decisions and findings.

## Rules

1. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. Sources announce changes; what has to be polled
   (processor load) is polled only while it's shown.
2. **The compositor moves things.** Springs, the turning cover, scrolling titles and blur run in Windows' compositor, without a
   frame of ours.
3. **What can be decided without Windows is in `core`** and has unit tests.
4. **Nothing replaces a part of the system unless the owner turns it on**: taskbar, keys, tray, starting with Windows.
5. **From scratch.** Zebar, GlazeWM and Smooth are read for ideas, not copied.

## Architecture

| Crate | What |
| --- | --- |
| `core` | Settings, themes, layout, springs, equalizer, GlazeWM's messages, tiling, later search. No Windows in it. |
| `platform` | GlazeWM, media, sound, wallpaper, clock, later network, sensors, tray, notifications. One sleeping thread per source. |
| `gfx` | Compositor: islands, glass, effects, movement, painted text. Knows nothing about the bar. |
| `app` | `quartz.exe`: windows, input, state, and the loop that ties them together. |

**Windows per monitor.** A `Strip` (`app/src/strip.rs`) is one monitor's bar. What's shown on all of them (`State`) is shared, and
workspaces and the pointer (`Here`) are each bar's own. A hidden window of the program's own hears about monitors, keys and
timers, as bars come and go with their monitors. Each bar has two windows, only as big as the bar: one shows it and lets every click through, the other is
invisible, takes the pointer, and has a region cut to the islands. Smooth's pair covers the whole screen instead. Panels that
grow out of the bar get their own pair, which exists only while one is open, so a video or a game never has a full-screen
layer over it.

**Drawing.** `Windows.UI.Composition`. Text and icons are painted with Direct2D on the software device, only when they change.

**Loop.** One thread owns the state and the visuals. Sources send messages and wake it. A view compares old and new and only
moves what changed.

**Settings.** One JSON file with neosoft's names, so its exports can be imported. It's reloaded when it changes. An invalid
value is ignored, reported, and everything else applies.

**Settings window.** Built from one table, `core/src/form.rs`. A new setting gets a row there and shows up by itself; a test
fails while any setting has none. It never changes a setting itself: it asks the owner of the state, so the bar, the file and
the window always agree. It exists only while it's open.

**Skins.** A skin decides the material (solid, live, wallpaper), rim and shadow. A theme decides the colours. They combine
freely, so all ten presets work in both skins.

### Done properly, now that Zebar isn't in the way

| neosoft had to | Quartz |
| --- | --- |
| Colour the title over a turning cover from a 144-frame picture drawn in JavaScript | An effect in the compositor reads what's behind each letter and picks light or dark. No work per track or per frame, and it can't get out of step. |
| Listen to a whole device for the equalizer | Records only the app that's playing, whatever device it uses, so a game doesn't move the bars. |
| Adaptive theme: copy strips of the screen *beside* the bar four times a second and flip the whole bar | Pictures of the window behind each island, only when it draws itself, and each island decides alone. See below. |
| Poll for the pointer in click-through mode | An invisible window over the islands notices the pointer and steps aside. A hook then follows it, only until it leaves. |
| Measure widths in the page and wait for frames to settle | One pure function places everything, and springs go to the result. |
| Turn the cover with script during ramps | One animation an hour long, and an exact model of the angle. |

**Adaptive theming.** Built (`platform/src/behind.rs`, `core/src/adaptive.rs`). Each island decides for itself, by the lightness of
what's really behind it, and nothing polls the screen.

- One thread finds the window under each island and asks Windows for pictures of that window alone, so the bar is never in them.
  They only come when the window draws itself, at most four times a second, and turn into one number at once. With no window
  there, the wallpaper counts. The thread sleeps otherwise, and only exists with the setting on.
- Both skins go by that. The first idea for glass, to let the compositor pick tint and text by itself, can't recolour the
  workspaces and meters, and our own backdrop can't be read back: a capture of it is black.
- Another window counts at once. A change within one has to last a second, so a flash in a video changes nothing. The threshold
  has 5 points of hysteresis either way, as in neosoft.
- A window that covers its whole monitor (a game, a film) is looked at once, not watched.
- Whole bar (`theme.adaptiveBy: "bar"`): one judge per bar on the average by width (`adaptive::average`); unseen and empty
  groups don't count. After a window changes it waits for every group's first picture, 0.5 s at most, so it changes once.
- Light and dark presets and the threshold are settings, off by default.
- Glass without it: what's behind is held back just enough (`color::through_glass`) that the theme's own text keeps a contrast
  of 4.5 over anything.

**Shapes.** `core/src/layout.rs` places the islands, their curves into the edge and the background as numbers, and
`gfx/src/outline.rs` makes one outline of an island and its curves. Glass, rim, shadow and the clickable region all use that one.

**Groups** (`core/src/arrangement.rs`). The bar has a left side, a center and a right side, each with any number of groups from
none, and at least one in total. There are no empty ones: they come and go as parts are moved. One with only
hidden parts isn't seen, but kept (`hidden::seen_sides`). Nothing counts to three: the layout gives a list, and everything on the
bar goes by a group's number from the left. What only matters at a side (`Settings::has`) goes by what's seen.

**Icons of windows and players** (`platform/src/icons.rs`) come from a thread that starts with the first one wanted. **Which
player shows and how far it is** is decided in `core/src/players.rs`. The bar wakes up for the progress only while something
plays and the progress is on the screen: about 200 times for a whole song around the ring, or once a second for the numbers.

**Reserving space** (`platform/src/space.rs`, `core/src/space.rs`) asks Windows the way a taskbar does, for each bar, from a
thread that exists only while it's on. Windows gives the space back when the program ends in any way, so nothing guards it.

**Flyouts.** One window for all of them (`app/src/flyout.rs`), made when it opens and freed when it has closed.

- What's on it is a `Sheet`, a list of parts that say everything about themselves: place, look, name, role and what using them does
  (`core/src/flyout.rs`). Drawing (`app/src/parts.rs`), clicking, the keyboard and screen readers all go by that list, so a new
  flyout is a function that makes a sheet (as in `core/src/sound.rs` and `core/src/media.rs`), a `Kind`, and its case in `app/src/shell/flyouts.rs`, which
  opens and closes them, does what's clicked, and starts and stops the source.
- They share their look: `core/src/lay.rs` lays out headings and tiles, and the kinds of parts (`Look`) are the same for all. HANDOFF.md,
  "How the flyouts look", says what to use for what.
- A source that only a flyout needs runs only while that's open. It opens once the source has answered, so it doesn't grow under the
  pointer.
- Colours of texts are moved towards the theme's own text until they reach a contrast of 4.5 on whatever can be behind them
  (`Ink::on`), as many accents are too faint for that. A cover behind a text is held back the same way.
- It takes the focus and gives it back, also to a game that minimized itself. In tests it leaves the focus alone, unless
  `QUARTZ_FLYOUTS=focus` is set.
- **Screen readers** (`app/src/access.rs`): Windows' UI Automation, told by a `Page` of nodes and answered with a `Wish`. It knows
  nothing about flyouts, so the settings window can use it too. Nothing of it is loaded before a program asks.

**Custom CSS** has no equivalent. Proposal: colours, sizes, opacity, rim and shadow as settings under `theme`. Owner decides.

## Testing

- `core`: unit tests for every decision.
- `platform`: GlazeWM client against a stand-in server; decoders with made-up files.
- `gfx`: every effect graph and island built on a real compositor, and text rendered off screen.
- `app`: `crates/app/tests/whole.rs` starts the real program with a stand-in GlazeWM and checks windows, click areas, clicks,
  scrolling, the backdrops, one other theme and skin, bad settings, reconnecting, and that it quits cleanly.
  It also clicks, drags and types through the settings window, with the weather from a stand-in server (`QUARTZ_WEATHER_PORT`).
  Every style, theme, cover and sky is built in a test in `view.rs`, and every settings page in every look in `panel.rs`, off the screen.
  `clicks.rs` does the same for clicks, tips, click-through, fading, hiding and the page for keys, with `QUARTZ_PRETEND` so that the
  sound and the player stay as they are. Both leave the focus and the pointer alone. `cargo test -p quartz --test clicks -- --ignored --nocapture` uses the real mouse and keys on a
  stand-in game: it waits until nobody has touched the PC for four seconds, and clicks only on its own windows.
  `groups.rs` drags parts and groups so that groups come and go on two bars at once, and shows as many as there can be.
  `flyouts.rs` does it for the flyouts, with stand-in devices (`QUARTZ_DEVICES`), and reads and works them as a screen reader
  would. `tools/flyout.ps1` takes a picture of one.
- One on-screen check at a time, also between two copies of the project: the tests wait for their turn by themselves, and
  scripts that show something run inside `tools/alone.ps1 { ... }`.
- **Which monitor, as the owner asked:** bars are tested on the main monitor, and the settings window on the one with the
  pointer, where it opens in the program too (`QUARTZ_SETTINGS_MONITOR=pointer`; a monitor's name also works). In tests it opens
  without taking the focus, but can be clicked into, typed in and moved. `place.rs` tests that window, and is the one that lets it
  have the focus, for about two seconds (`QUARTZ_SETTINGS=focus`). `TEST_MONITOR` names another for bars. Only
  `every_monitor_has_a_bar` shows something on the other monitors, for a second. Monitors that come, go, swap or change their
  scaling are pretended (`QUARTZ_SCREENS`), as halves of the main one. Tests wait while a game seems to be in front.
  `adaptive.rs` checks the adaptive theme over a stand-in window of its own.
- `tools/measure.ps1`: processor, memory and graphics card for any program, so neosoft and Quartz are measured the same way.
  `tools/dwm.ps1`: what Quartz adds to `dwm.exe`. `tools/look.ps1`: a picture of the bar.
- **Quick by design, as the owner asked:** one run of the bar covers as much as it can, tests wait for a condition in the status
  (`until`, `settled`, `soon`) rather than for a time, and the screen isn't used for what a unit test proves. While working, run
  only the tests of what changed, and the whole suite once for each finished item.
- Every milestone is measured before the next begins.

## Roadmap

In order. Each step is tested, looked at on screen and measured before the next one starts. Only what's bold replaces a part
of Windows, and all of that is off until the owner turns it on.

| | Step | What it brings |
| --- | --- | --- |
| x | 1. Trial | Workspaces, clock, media; neosoft and glass skins |
| x | 2. Settings window | Live preview, undo, keyboard; grows with every step |
| x | 3. Meters | Volume, network, CPU, memory, disk, battery; dragging sections on a small map of the bar |
| x | 4. The rest of the bar | A bar on every monitor, adaptive theming, weather, keyboard layout, bar shapes (attached, spread, gradients, pinned to the center), app icons on workspaces, media styles, hover fade, click-through, a page for keys, hiding the bar. **Reserving space on the screen** |
| x | 5a. Adaptive: each group or the whole bar | Settings > Appearance > "Adapts": "Each group" (default) or "Whole bar", the average lightness behind its groups by width; each monitor's bar alone |
| | 5. Flyouts | Done: the flyout itself, volume and devices, player with seeking, calendar, network, system, power, with keyboard and screen readers |
| | 5b. Flyouts that look like Smooth's | Done for volume and player; later ones start from `core/src/lay.rs`. Asked for by the owner on 2026-12-27: its look and detail where it applies, with our themes and skins; first volume and player, then every later flyout. Look only, no code from it (GPL) |
| x | 5c. Any number of groups | Asked for by the owner on 2026-12-27: more than three islands, with a number for the left, the center and the right, 0 allowed (2/0/2). That replaces the choice between "Together" and "Spread out": 0/3/0 is the one and 1/1/1 the other. Whole groups can be dragged on the map. Later the owner had the numbers taken out: groups come and go by dragging parts |
| x | 6. AI limits | A small mark on the bar with a ring per account that empties as the plan is used, quiet until little is left. A click shows each limit, when it starts over, and whether it lasts at this pace. Read from what Claude Code, the Claude app, Codex and T3 Code already keep on the PC, or a file or address of the owner's; never signs in or asks for a password |
| x | 7a. Auto-tiler | neosoft's 8 layouts, per workspace and monitor, a settings page and keys; off by default. `core/src/tiling` decides, `platform/src/glaze.rs` sends |
| x | 7b. The map | Of the workspace's windows on the bar, and a flyout to pick a layout |
| x | 8. **neosoft can go** | Import of its settings, export, own colours, tray, starting with Windows |
| x | 9a. The pill and home panel | Timer, focus, to-do, player; on the clock since 2026-12-28, no home button |
| | 9b. More for them | Calendar feeds, mic and camera in use done; still notifications, login codes |
| | 10. Clipboard, stash, screenshots, quick settings | Wi-Fi, Bluetooth, volume per app, brightness, night light |
| | 11. Start, search, Alt+Tab, dock | **Keys**, each on its own switch |
| | 12. **Taskbar and tray replacement** | With a guard process that always brings the taskbar back |
| | 13. Extras and release | Agent status, GitHub, screen time, languages, updates, signing. |

## Checklist: neosoft

Bar
- [x] Floating, top or bottom; islands; radius; margins; gap
- [x] Attached with inverted corners; spread groups; gradients; background span; attach sides; outer margins
- [x] Groups on the left, in the center and on the right, any number of each; keep the middle centered; pin a section to center
- [x] Arrange sections by dragging
- [x] Primary-monitor-only sections; a bar on every monitor
- [x] Sections hide by priority (`auto`)
- [x] Sections shorten before that; `preferred` date
- [x] Clicks pass between groups
- [x] Hover fade (`clickthrough`, `always`); click-through, also through GlazeWM's `ct` mode
- [x] Buttons that skip tracks hide in click-through
- [x] Hide and show by key (`PageUp` in the owner's Zebar; not set here)
- [x] Reserving its space on the screen, off by default (neosoft can't)
- [ ] Taskbar integration

Looks
- [x] 10 presets
- [x] Own colours with references; font family
- [x] Adaptive light and dark, for each island
- [x] Adaptive for the whole bar at once
- [x] Font size and radius
- [x] Animations: `all`, `interactive`, `none`: `interactive` is only what someone sets off
- [ ] Acrylic, blur and mica (glass covers the first two); custom CSS (needs a decision)

Sections
- [x] Workspaces: four styles, click, scroll, dim empty, colour by number
- [x] Workspaces: thin buttons, process icons with focus and click, `+N`, binding modes, tiling map and click-through sign (in place of the tiling direction), numbers can be off, hiding it is asked first, paused
- [x] Clock: date, seconds, system format
- [x] Clock: forced 12 or 24 hours, dot, right click switches the date
- [x] Media: title, scrolling, equalizer, live equalizer, controls on hover (`modern`), cover on the bar with four fades, colour
      drain, readable title, spin for music or everything
- [x] Media: `pill`, `tucked`, `capsule`; app icon; progress and time; switch players by scrolling
- [x] Volume with scroll and mute, network with units, CPU, memory, disk, battery
- [x] Weather (Open-Meteo, only once a place is set or finding it by IP address is switched on), keyboard layout
- [ ] Mic mark, network graph on the bar, names of Wi-Fi networks (Windows asks for location access for that)
- [x] Power button
- [ ] Settings and heart buttons
- [x] Tray with pinning and dragging (8b; not yet tried on the real tray)

Flyouts
- [x] Audio devices, with volume, mute and the default
- [x] Media players with cover, progress, wave and seeking
- [x] Calendar with week numbers
- [x] Network with a graph
- [x] System: one flyout each for processor, memory, disks, battery
- [x] Power with delay and cancel
- [x] Tray, layouts

Tiling
- [x] Dwindle, spiral, master, center, columns, rows, grid, smart; per workspace and monitor; force; live window sizes; keys
- [x] Map on the bar, with its layouts flyout (7b)

Settings
- [x] File that's reloaded live, mistakes ignored with a warning in the log
- [x] Keys for twenty actions, recorded in the window, with what's wrong with them; none set by default
- [x] Quartz with live preview, undo, reset, keyboard control, the file's mistakes shown, the map of the bar with a box of hidden parts, greyed settings that say why, a logo per theme
- [x] Export and import; warning mark on the bar; neosoft's 1.x and 2.x files; screen reader names

## Checklist: Smooth

- [x] Glass islands: live, wallpaper, solid
- [ ] Glass that grows from pill to panel; light from clicks; calm style; three speeds; colours from the wallpaper
- [x] Home panel: player, timer, focus, to-do (9a)
- [x] Calendar with `.ics`, with today's and tomorrow's events (9b)
- [ ] Home panel: stash (10), notifications, calendar quick add (9b)
- [x] Pill: timer, focus (9a), next event (9b)
- [x] Mic and camera in use: a sign beside the clock, who on its panel (9b)
- [ ] Pill: music, notification, volume, login code (9b)
- [ ] Clipboard history with search and pinned items; file stash; screenshots with drawing
- [ ] Start and search: apps, games, settings, files, sums, words, web; pin, run as administrator, uninstall
- [ ] Alt+Tab with live windows, filter, close
- [ ] Dock: live previews, drag to move, media controls in previews, attention, middle click
- [ ] Quick settings: Wi-Fi, Bluetooth, output, volume per app, brightness, power mode, colour picker, night light
- [ ] Islands: apps, date and weather, memory, processor, disks, network, GitHub, screen time, wallpaper, show desktop
- [x] AI limits: Claude Code (through its status line, connected and disconnected in the settings), Claude app, Codex, own file or address (T3 Code not built: no file with limits is documented); several accounts, the same one from two sources counted once; left or used
- [ ] Agent status; auto-hide; floating panels; every screen or main only
- [ ] Taskbar hidden with guard and restore; keys, each optional
- [ ] Languages; screen reader names; keyboard everywhere; no movement when Windows says so
- [ ] Install, uninstall, updates with roll back (built; an update between two releases not tried yet)
