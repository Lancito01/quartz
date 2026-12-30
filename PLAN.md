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
  flyout is a function that makes a sheet (as in `widgets/volume/sheet.rs` and `widgets/media/sheet.rs`), a `Kind`, and its case in `app/src/shell/flyouts.rs` (widgets need none of that, see Modular widgets), which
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

## Modular widgets (owner, 2026-12-30)

**Approved by the owner 2026-12-30. Steps 1 to 3 are built** (see Order); choices below are decided.

Asked: a widget is added without changing Quartz's code; almost anyone can; fully featured; no loss of speed, smoothness
or lightness. Decided: one folder layout; user widgets are DLLs (C interface, small Rust kit), isolated, approved.

### Folder

```
widgets\hue\                      built in: in the source, compiled into quartz.exe
~\.quartz\widgets\hue.dll         the user's: one file, dropped in, no rebuild of Quartz
widgets\hue\
  widget.json   name, icon (lines, boxes and arcs on a grid of 24), options, permissions, default place,
                when it gives way, interface version
  lib.rs ...    source
  tests\        its tests, every .rs file
```

- One source builds both ways: it uses only the kit, so it's a module of Quartz or a DLL. Hue proves it.
- `widget.json` is read without running anything: the settings list a widget and its options before it's approved. A
  user's DLL carries it inside (a resource, packed in by the kit; owner, 2026-12-30), so one file is shared. It reads with the DLL
  loaded as data only (checked in step 2; `platform/src/library.rs`).
- Settings stay Quartz's to save: no folder of configs, and a widget writes no file.
- New and changed DLLs are picked up by watching the folder, or by "Reload widgets" on Config, without restarting the bar
  (step 2); they still wait for approval.
- No central list: a `build.rs` in `crates/widgets` scans `widgets\*` and writes the registry and the test modules.
  Built-ins share that crate's dependencies; a new dependency is one line there.
- Options are rows as in `form.rs` (toggle, choice, number, text, button, note). Built-ins keep their names in
  `config.json` (`sections.clock`, ...); user ones are under `widgets.<name>`. A missing widget keeps its place and options.

### What a widget is

Messages in, messages out. It never draws and never sees a window.

| In | Out |
| --- | --- |
| start (options, saved data), options changed | bar face: icon, text, ring, meter, dots, picture; long and short form; or nothing |
| wanted or not (on a shown bar, flyout open) | flyout: today's `Sheet` (`Look` parts) |
| click (left, middle), wheel, slide, typed, key, settings button | settings note, greyed rows, tip, warning, log line, data to keep, `status` |

- Quartz draws with its own parts and animations, so themes, glass, contrast, keyboard and screen readers come for free.
  Own graphics only as a picture.
- A widget does its own I/O on its own threads, and nothing while not wanted.
- C interface: `qw_abi`, `qw_new(host, bytes)`, `qw_event(it, bytes)`, `qw_drop(it)`, and `host.send(bytes)`. Bytes are
  JSON; unknown fields are ignored. Any language that makes a DLL works. The Rust kit hides all of it behind one trait.
- Built-ins call that trait directly: no JSON, no process, no cost.
- "Almost anyone": `quartz.exe widget new <name>` writes a working template. Building it needs Rust and the MSVC linker.

As built (step 1): the trait is `crates/widget/src/lib.rs`, one method for each row above; a widget's threads `post` to
`told`. So far a face is a ring with an icon and a number (`core/src/widget.rs`): add kinds (text, meter, picture) with
the first widget that needs one. `widget.json` so far: `title`, `flyout`, `icon`, `after`, `showNote`, `options`
(`text`, `toggle`, `pick`, `number`, `button` rows), and for a DLL `abi`, `permissions`.

### In Quartz

- `Item` becomes a number for a name (still `Copy`); `Content`'s fields a list of faces; `GIVES_WAY` and default places
  come from `widget.json`; `Kind` and `Act` get one widget case each. Tray, layout, form and hints stop naming widgets.
- What only Workspaces, Tray, Clock and Media need (window icons, carrying, joining) stays private to built-ins, and
  moves into the interface only when a user widget could use it.
- **Two joined sections** (owner, 2026-12-30: clock and music "act as one single widget"): joining is Quartz's, not either
  widget's. The pill is one input area: what the half under the pointer has no use for goes to the other (wheel: the
  clock takes it only with pills to turn through, else it switches players). Widgets don't know each other. Built: a widget
  says whether it has a use for the wheel (`wheels`); the pair is named only in `joins` of the one's `widget.json`.
- **Only declared pairs join** (owner, 2026-12-30; now just music + clock). Design: `widget.json` names the partner;
  Quartz does the joining: one shape, input falls through, and a half may offer a background (media: the cover, if set)
  that Quartz paints across both, so the other widget never gets the picture. The same for user DLLs through the kit.
  No visible change to today's joined look.
- **A new widget starts hidden** (owner, 2026-12-30: "should spawn ... in the hidden group"), user or future built-in,
  also after Allow: the owner drags it where wanted. Today's built-ins keep their defaults (`"onBar": true` in
  `widget.json`, ignored for a DLL).

### Weather flyout (owner, 2026-12-30; after step 3, in `widgets\weather`)

- About as big as Home's, no scrolling, nothing clickable, Quartz's glass look, own icons. Copy Apple Weather's ideas.
- Now; hour by hour (icon, rain %, temperature) for as many hours as fit, into tomorrow if need be; as many days as fit
  and are reliable: name, icon, rain % if any, low, range bar coloured by temperature on one shared scale (dot for now
  today), high. Wind, gusts, direction with a compass if it fits.
- A map on the place (typed, else geojs.io) with a "My location" bubble showing the temperature, place names, thin
  roads: dark grey dry, blue, purple, yellow heavy; readable by itself; the next 5 hours over about 5 s.
- Open-Meteo for all data, the map too (hourly precipitation and cloud cover on a grid; RainViewer dropped free nowcast
  and satellite in 2026). Free: non-commercial, 10,000 calls a day, 600 a minute; budget every grid point as a call;
  CC BY 4.0, so credit it.
- Base map: OSM tiles are allowed for what's viewed (no prefetch), with a User-Agent naming the app and nothing
  personal, no Referer, cached 7 days or as the headers say, "© OpenStreetMap contributors" shown. Recolouring isn't
  addressed. The tiles carry their own names and roads.
- Fetches and animates only while open; still with animations off. What Quartz lacks (map, film, range bar) goes into
  Quartz and the kit first.

### Built-ins as examples (owner, 2026-12-30)

**All built-ins move to the widget system**, and serve as examples for writing new ones.

- Each folder is readable on its own: small files, a short `README.md` saying what it shows, asks for and uses.
- Private-only features are marked, in the README and where used (`use quartz_widget::private`, which doesn't build for
  a DLL), so nobody copies what won't work.
- Not every built-in runs as a user widget as it stands: one that reaches Windows itself (volume, media, system readings)
  would ask Quartz through a permission instead. Its README says so. Hue is the one proven to build both ways.
- Quartz is GPL-3.0: a shared widget made from a built-in's code is GPL too.

### Protection (user widgets only)

Host processes, `quartz.exe` or a small exe (measure), load the DLLs and pass bytes over two pipes. **User widgets are
to be as light as built-ins** (owner, 2026-12-30), so: all widgets without permissions share one host; each with a
permission has its own, so none can use another's permission or read its keys. A crash or hang takes down only its host:
the widgets in it start again, and the one at fault is switched off. (Replaces one host for each; picked under that rule.)
Strict sandbox, always: **AppContainer**, **no win32k** (user32 and gdi32 can't load) and a **job object** (UI limits,
ends with Quartz, no child processes, capped memory and processor). Such a DLL must not import them: said at approval.

### Permissions (owner, 2026-12-30)

`widget.json` lists what it needs, from our list only; an unknown one and it doesn't run. Without any, it can draw
through Quartz, keep its own data and compute. Each permission is enforced by Windows, or done by Quartz for the widget.

| Permission | Shown as | Enforced by |
| --- | --- | --- |
| `internet` | Connect to the internet | Quartz does it |
| `home-network` | Talk to devices on your network | Quartz does it, home addresses only |
| `media` / `media-control` | See what's playing / control it | Quartz does it |
| `volume` | See and change the volume | Quartz does it (see below) |
| `system` | See processor and memory use | Quartz does it |
| `notify` | Show notifications | Quartz does it |
| `open` | Open a web page when you click | Quartz does it |
| `clipboard-write` / `clipboard-read` | Copy / see what you copy | Quartz does it |

- Start with what Hue needs (`home-network`); add one when a widget needs it. Never offered: screen, keys, other windows
  or programs, your files, starting programs.
- **Asked once, before it first runs:** never a popup taking focus; the warning sign says a widget is waiting, the
  settings show its name, folder, permissions and "runs someone's program on your PC". Allow or Deny, all or nothing.
  Allowed: not asked again until its files change or it wants more. Denied: never runs, not asked again. Either can be
  changed in the settings. Never granted by import or by a widget. Built-ins aren't asked.
- The files are copied to `~\.quartz\approved\<hash>` and loaded from there, so what was approved is what runs;
  `approved.json` holds hash and permissions.
- **Kept data** goes through Quartz, so a widget has no folder to write to and can't read another's key.
- **Crash or hang:** Quartz never waits for a widget; it draws what came last. A crash, or no answer in 5 s to something
  sent: ended and started once more; a second time within 10 minutes: off, in the warning sign, "Try again" in settings.
  Too much or malformed output counts as a crash. No heartbeats.
- **Not protected:** a widget with a network permission can send away anything it's given or typed into it; it can show
  false things in its own flyout (which carries its name); Windows' own holes. Pictures must be computed by the widget.

What the sandbox stops, tried 2026-12-30 (yes = the widget can):

| | No sandbox | AppContainer alone | Strict |
| --- | --- | --- | --- |
| Screen copy, clipboard, keyboard hook | yes | **yes** | no |
| Other windows' titles | yes | yes | no |
| Read or write the user's files | yes | no | no |
| Start programs (job object) | no | no | no |
| Router and internet, without / with capability | yes | no / yes | no / yes |
| Read the volume | yes | yes | ole32 won't load |
| Processes it can list | 340 | 3 | 3 |

- The keyboard hook installed; whether it'd get keys wasn't tried (no real input).
- **Networked widget, tried 2026-12-30** (throwaway DLL with Quartz's `http.rs` and Hue's `find`, strict sandbox, own
  threads): mDNS finds the bridge, HTTPS with its own certificate, the event-stream address (403 without a key), and
  HTTPS to the internet all work, at unboxed speed. With no capability, all fail.
- **So Quartz does the networking** (picked for the owner, 2026-12-30). Windows can't tell home from internet on a
  network marked Public: `privateNetworkClientServer` alone reaches nothing and `internetClient` alone
  reaches the bridge. No widget gets a network capability; Quartz makes the requests (HTTP, its streams, mDNS), holds
  `home-network` to home addresses, and loads WinHTTP once for all. A widget reaches any server it has permission for (owner, 2026-12-30): besides HTTP, Quartz passes WebSockets and plain TCP and UDP bytes, so any protocol works (step 2; untried).
- **Unchecked, before promising:** sound, media and other COM through `combase` without ole32 (LPAC shut the volume off
  but broke sockets without more capabilities); `privateNetworkClientServer` on a network marked Private; pairing and
  an event stream with a key; registry reads. localhost is blocked in an AppContainer, so tests with stand-in servers
  need the host unboxed, under `QUARTZ_HOME` only.

Cost (throwaway, release, a 160 KB DLL with a JSON reader):

| Per user widget | Plain process | Strict sandbox |
| --- | --- | --- |
| Private memory (working set / commit) | 1.26 / 1.78 MB | 0.98 / 1.36 MB |
| Start to first answer (median of 7) | 45 ms | 34 ms |
| Processor per message, widget / Quartz | 15 / 12 µs | 15 / 12 µs |
| Processor, idle, 10 s | 0 cycles | 0 cycles |

- There and back: 0.03 ms busy, 0.06 ms after 0.5 s idle (worst 0.3). Parsing a flyout of 100 parts (13 KB): 0.3-0.5 ms.
- Checking an approval at each start (read and SHA-256): 1.3 ms for 1 MB, 12 ms for 10 MB. A permission check on a
  message is a comparison (not measured). Built-ins and no user widgets: nothing.
- Five DLLs in one process: 1.00 MB against 0.98 for one, so sharing saves about 1 MB for each widget after the first.
  A widget with HTTPS will take more than all this (not measured).

### Order

1. **Done.** Kit, registry, `Item` by name; Hue moved into `widgets\hue`, built in.
2. **Done.** Host, approval, AppContainer; the same Hue source as a DLL; a template and `docs/widgets.md`.
3. **Done.** All the others, clock last. Left for user widgets: typing on a flyout, icons, cards and faces per monitor are still
   built-in only.

**Tests** (owner, 2026-12-30): in `widgets\<name>\tests\*`, on-screen ones too.

- Found by `build.rs`, no list to edit: a new file or widget is run by the next suite.
- The full suite (`cargo test --workspace`) runs them all. One widget's alone: `cargo test --workspace widgets::<name>::`.
- Plain ones run against a stand-in Quartz from the kit; `tests\screen\*` starts the real bar with the app's harness, under
  the same rules as now (one at a time, no focus, no sound).
- None names all widgets.
- A user widget's tests are its author's to run, in its folder: Quartz's suite never runs them.

As built (step 2):

- The host is `quartz.exe widget-host` (`app/src/host.rs`), its GUI DLLs delay-loaded (`app/build.rs`), as win32k is off.
  AppContainer needs a registered profile and `LOCALAPPDATA` in its environment.
- Quartz side: `app/src/shell/dropped.rs` (folder, approval, processes, strikes, watchdog), `shell/remote.rs` (pipes,
  calls, the stand-in among the widgets). Protocol: `core/src/remote.rs`. Sandbox: `platform/src/sandbox.rs`.
  Network: `platform/src/net.rs`. DLL end: `widget/src/dll.rs`; `export!(make, "buttonId")`.
- Imports are read before anything is loaded (`core/src/pe.rs`): a DLL that needs user32, ole32 and the like is Unfit.
- A widget removed, changed or stopped: its process is restarted with the rest.
- A sheet is kept while the widget is on the bar, so a flyout opens with its rows.
- `crates/hue-widget` is Hue's source as a DLL; `crates/probe-widget` crashes, hangs and tries to get out, for
  `app/tests/dropped.rs`.
- The template takes the kit from the GitHub repository: it works for others once this is pushed. `QUARTZ_KIT=<path to
  crates\widget>` takes a local one.

### Owner's choices (2026-12-30)

A process for each user widget; only our permission list, always sandboxed (no "Full access"); all built-ins become
widgets; script widgets later.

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
- [x] Philips Hue lights (owner, 2026-12-30; neither neosoft nor Smooth): widget, flyout for all and each; not tried on a real bridge
- [x] AI limits: Claude Code (through its status line, connected and disconnected in the settings), Claude app, Codex, own file or address (T3 Code not built: no file with limits is documented); several accounts, the same one from two sources counted once; left or used
- [ ] Agent status; auto-hide; floating panels; every screen or main only
- [ ] Taskbar hidden with guard and restore; keys, each optional
- [ ] Languages; screen reader names; keyboard everywhere; no movement when Windows says so
- [ ] Install, uninstall, updates with roll back (built; an update between two releases not tried yet)
