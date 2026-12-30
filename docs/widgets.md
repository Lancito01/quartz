# Writing a widget

A widget is one DLL. You say what it shows; Quartz draws it, so it looks like the rest of the bar in every theme.

## Start

With [Rust](https://rustup.rs) and the Visual Studio build tools installed:

```powershell
quartz widget new my-widget
```

```powershell
cd my-widget; cargo build --release
```

```powershell
copy target\release\my_widget.dll $HOME\.quartz\widgets\
```

Quartz then asks by itself, under the warning sign on the bar: Allow or Deny. A new widget then waits in the box of hidden parts (Settings, Sections): drag it onto the bar where you want it. To change your answer later, open the settings, Config. Copy a newer build over it and Quartz picks it up, asking again.

## What's in the folder

- `src\lib.rs`: the widget, a counter to change into yours.
- `widget.json`: what it is. It goes into the DLL, so there's only one file to share.

| Key | What |
|---|---|
| `abi` | `1` |
| `title`, `flyout` | its name, and its flyout's |
| `heading` | over its settings, if not the title |
| `icon` | strokes on a 24 by 24 grid: `["line", x, y, x, y, …]`, `["box", left, top, right, bottom, corner]`, `["arc", x, y, radius, from, to]` |
| `after` | the section it stands after at first, like `"limits"` |
| `givesWay` | when it goes from a full bar: `"early"`, `"late"`, `"last"`, or after this section (else after the one in `after`) |
| `joins` | `{"with": "clock", "setting": "joinClock", "called": "music"}`: beside that section they can be one piece, by a `toggle` row of yours. A click on either then opens the other section's flyout, and yours gets the middle button and the wheel on the clock (unless that has pills to turn through). A lit pill takes the middle button on itself, and only there |
| `card` | `true`: `card` gives a small sheet for a flyout that takes others' (`cards`), like the clock's (built-in ones only) |
| `first`, `perMonitor`, `saysThrough` | `true`: it's first on the bar, shows something else on each monitor (`face_on`), has the sign that clicks go through (built-in ones only) |
| `always` | `true`: it can't be hidden (built-in ones only) |
| `leavesFocus` | `true`: its flyout leaves the focus where it is until someone types in it, see Typing (built-in ones only) |
| `keeps` | the name of the file it keeps things in, if not its own (built-in ones only) |
| `permissions` | `"internet"`, `"home-network"` or none |
| `options` | `{"rows"}`: its settings, on the Sections page. A row is `text`, `toggle`, `pick`, `number`, `drive` or `button`, with `label` and `note`. `usual` is what a `pick` is at first, if not the first of them (its values are texts, `true` or `false`); `"when": {"other": true}` or `{"other": ["a", "b"]}` only shows a row while another setting is that. A `text` that `takes` `"sources"` is checked to be addresses or files with `;` between. `"more": {"heading", "rows"}` is a second group |

A `button` row's id also goes after `make` in `quartz_widget::export!(make, "id")`.

The DLL's file name is the widget's name: small letters, digits and hyphens (`_` counts as `-`).

## The code

Implement `Widget`:

| Method | When |
|---|---|
| `options` | its settings changed |
| `wanted(on_bar, open)` | do nothing that nobody sees |
| `face` | on the bar: `Face::Ring` (your icon in a ring, with a number), `Face::Gauge` (a ring in a colour of the theme) or `Face::Label` (a `Symbol` and words), `Face::Bare` (a `Symbol` alone, its number under the pointer), `Face::Track` (what's playing: title, time, controls, moving bars), `Face::Tabs` (a row of names with a current one, in one of four styles, and signs and words beside it; the map and the windows are for built-in ones), `Face::Line` (words with a longer form for when there's room, dots, and a pill for what runs; `drain` for time that runs out, drawn as a line around the whole group that goes on by itself; signs for built-in ones); `None` takes it off |
| `sheet(rem)` | the flyout. `lay::Column` builds it in Quartz's style |
| `input` | a click, the wheel, a slider, a button, a `Control` of a track, a `Tab` by its key, or `Woke` after sleep. `Done::Set(key, value)` changes a setting of yours |
| `told` | what one of your threads posted with `host.post` |
| `notes`, `button`, `idle`, `status` | said under settings, on buttons, when it shows nothing, and in `quartz status` |

`Look::Number` is bold digits that roll to the next as they change. A `Look::Meter` that's set every second moves evenly.
`Look::Disc` is a round field to point at: `Disc::Wheel` (every colour, white in the middle) or `Disc::Ramp` (colours from
top to bottom). Give it `Role::Disc(Spot { at, step, said })`; its pointer, arrow keys and screen reader come with it, and
you get `Input::Point { x, y, done }`, from the middle with the rim at 1. `disc::colour` and `disc::of_colour` turn a place
on a wheel into hue and saturation and back.

`host.keep` and `host.kept` remember things between runs; it's never exported with the settings. `host.net()` has HTTP, WebSocket,
TCP, UDP and mDNS. It blocks, so call it from a thread of your own.

`widgets\hue` in Quartz's source is a complete one.

## Built-in ones only

- `polls`: read on Quartz's one 2 s timer (`Input::Tick`); a DLL uses a thread. `due`: `Input::Due` after so many ms.
- `owed`: something to say beside the bar once no game or film fills the screen, then `Input::Said`.
- `sheet_on(room)` instead of `sheet`: with the width there is and, if `cards` is `true`, the cards of others.
- `Sheet::pages`: where the wheel (and the arrow keys) turn pages, `Input::Page`. `Part::of`: parts that are dragged as one row.
- `command.rs` with `NAME`, `HELP` and `run(kept, typed) -> Ran`: a word after `quartz.exe`. `Ran::Told` hands it to the running
  one as `Input::Command`.
- **Typing** (`leavesFocus`): the widget has a `field::Field` for each line and says so with `types`. It gets `Letters`, `Press`,
  `Place`, `Word`, `Roll`, `Beside`, and `Seen`/`Closed`; `Done::Pass` leaves a key to the flyout, `GoTo` puts the keyboard on
  a part, `Copy` and `Paste` ask for the clipboard, which Quartz has. `is_private` keeps a part's text out of `status`.
  `widgets\clock` does all of it.

## What it can't do

It runs in a sandboxed process of its own, apart from the bar:

- It reaches no files, no network and no other programs by itself. The network goes through Quartz, only where its permissions say.
- It can't open windows or draw, and can't use `user32`, `gdi32`, `ole32` or `shell32`: a DLL that needs them isn't run.
- If it crashes, or doesn't answer within 5 seconds, it's started once more. A second time within 10 minutes turns it off until
  "Try again". The bar carries on meanwhile.
