//! What a widget is written against. It only says what to show and hears what's done to it: Quartz draws.
//!
//! A widget lives on one thread. What its own threads find out comes back through `Host::post` to `Widget::told`. The same
//! source is built into Quartz, or into a DLL of its own with `export!`.

pub mod dll;
pub mod pack;
/// Windows itself, for built-in widgets: a DLL can't have this, so whatever uses it doesn't build as one.
#[cfg(feature = "private")]
pub mod private {
    pub use quartz_core::widget::program;
    pub use quartz_platform::{clock, http, image, keyboard, load};

    /// Standing in for Windows' tray.
    pub mod tray {
        pub use quartz_core::tray::{Icon, Trouble, wire::Owner};
        pub use quartz_platform::{
            takeover::Yes,
            tray::{Stand, Told, trouble},
        };

        /// Only for the owner's own copy. `test` is the caller's own `cfg!(test)`.
        pub fn may(test: bool) -> Option<Yes> {
            quartz_platform::takeover::ask(test)
        }
    }

    /// The workspaces and windows of each monitor, as GlazeWM has them. Quartz has the line to it, and `Host::manage` sends it
    /// a command.
    pub mod desk {
        pub use quartz_core::{
            glaze::{Desk, Mode, Monitor, Window, Workspace},
            tiling::map::Map,
        };

        /// The bar a face is for.
        pub struct Bar<'a> {
            /// What GlazeWM calls the device it's on.
            pub monitor: &'a str,
            /// Whether clicks go through it.
            pub through: bool,
            /// Where the windows of a workspace are, or would be by its layout.
            pub map: &'a dyn Fn(&Workspace) -> Map,
        }
    }

    /// Dates, as Windows says them here.
    pub mod calendar {
        pub use quartz_core::{calendar::Words, settings::Show as Hours};
        pub use quartz_platform::calendar::{Region, today};
    }

    /// Who uses the microphone or a camera.
    pub mod capture {
        pub use quartz_core::capture::{User, is_quiet, joined, seen, turned};
        pub use quartz_platform::capture::Capture;
    }

    /// Sounds, for the owner's own copy only.
    pub mod chime {
        pub use quartz_core::chime::Chime;
        pub use quartz_platform::chime::{play, ring, stop};
    }

    /// What plays, in whichever program, and the sound of one.
    pub mod media {
        pub use quartz_core::equalizer::BARS;
        pub use quartz_platform::{
            audio::Audio,
            media::{Command, Media, Playing},
            sessions::{Player, Sessions},
        };
    }

    /// The volume, and every device sound comes out of or goes into.
    pub mod sound {
        pub use quartz_core::sound::{Device, Form};
        pub use quartz_platform::{
            devices::Devices,
            volume::{Level, Volume},
        };
    }
    #[path = "../system.rs"]
    pub mod system;

    /// The adapters there are.
    pub mod network {
        pub use quartz_core::network::*;
        pub use quartz_platform::network::*;
    }

    /// Locking, restarting and so on.
    pub mod power {
        pub use quartz_platform::power::{Do, Outcome, now};
        use quartz_platform::{power, takeover};

        /// Only for the owner's own copy.
        pub fn may() -> Option<takeover::Yes> {
            takeover::ask(cfg!(test))
        }

        pub fn run(ask: Do) -> Outcome {
            may().map_or(Outcome::Refused, |yes| power::run(ask, yes))
        }
    }
}

pub use quartz_core::{
    calendar::Day,
    color, disc, field, flyout, given, graph,
    keys::Combo,
    lay,
    line::{Drain, Keeps, Line, Pill},
    load,
    panel::Rect,
    players::Timeline,
    remote as net,
    settings::{Item, NetworkUnits as RateUnits},
    system::duration,
    tabs::{self, Tabs},
    track::{self, Track},
    widget::{Click, Face, Figure, Mini, Nudge, Ringed, Sky, Symbol},
};
pub use serde_json as json;

use flyout::{Act, Part, Sheet, Sign};
use net::Net;
use serde_json::Value;
use std::{any::Any, path::PathBuf, sync::Arc};

/// What one of its threads has to say.
pub type News = Box<dyn Any + Send>;

/// Whoever runs the widget: Quartz itself, or the kit's end of the line to it.
pub trait Outside: Send + Sync {
    fn post(&self, news: News);
    fn log(&self, text: &str);
    fn kept(&self) -> Option<String>;
    /// `None` forgets it.
    fn keep(&self, text: Option<&str>) -> Result<(), String>;
    fn net(&self) -> Arc<dyn Net>;
    /// Only built-in ones are heard with these two.
    fn ask(&self, _request: Request) {}
    fn pretend(&self, _what: &str) -> bool {
        false
    }
    /// Where a built-in one can keep files, for what one text isn't enough for.
    fn folder(&self) -> Option<PathBuf> {
        None
    }
    /// The file with what it keeps.
    fn kept_at(&self) -> Option<PathBuf> {
        None
    }
}

/// What a built-in widget can have Quartz do at any time.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    CloseFlyout,
    /// Its own, where one is open that has its card. Another of its own closes.
    OpenFlyout,
    /// How high the bars of its track are, from 0 to 1.
    Heights([f32; quartz_core::equalizer::BARS]),
    Quit,
    /// Beside the bar, about its section, unless its flyout is open.
    Say(String),
    /// A command for GlazeWM.
    Manage(String),
}

/// What a widget can ask of Quartz.
#[derive(Clone)]
pub struct Host {
    item: Item,
    real: bool,
    outside: Arc<dyn Outside>,
}

impl Host {
    pub fn new(item: Item, real: bool, outside: Arc<dyn Outside>) -> Self {
        Self {
            item,
            real,
            outside,
        }
    }

    /// `false` in a test, or a copy that could be one: nothing of the owner's is to be touched then.
    pub fn is_real(&self) -> bool {
        self.real
    }

    /// Its own icon, to put on its flyout.
    pub fn sign(&self) -> Sign {
        Sign::Own(self.item)
    }

    /// What a part of its flyout does when it's used, written as the widget likes.
    pub fn act(does: impl Into<String>) -> Act {
        Act::Widget(does.into())
    }

    pub fn post(&self, news: impl Any + Send) {
        self.outside.post(Box::new(news));
    }

    pub fn log(&self, text: &str) {
        self.outside.log(text);
    }

    /// What it last kept. It's never exported.
    pub fn kept(&self) -> Option<String> {
        self.outside.kept()
    }

    pub fn keep(&self, text: &str) -> Result<(), String> {
        self.outside.keep(Some(text))
    }

    pub fn forget(&self) -> Result<(), String> {
        self.outside.keep(None)
    }

    /// The file that is in, for one that reads and writes it by itself, as others may change it too.
    #[cfg(feature = "private")]
    pub fn kept_at(&self) -> Option<PathBuf> {
        self.outside.kept_at()
    }

    #[cfg(feature = "private")]
    pub fn close_flyout(&self) {
        self.outside.ask(Request::CloseFlyout);
    }

    /// For its card on another flyout.
    #[cfg(feature = "private")]
    pub fn open_flyout(&self) {
        self.outside.ask(Request::OpenFlyout);
    }

    /// Moves the bars of its track, which are to be [`track::Bars::Follow`]. From any thread, and nothing else is looked at.
    #[cfg(feature = "private")]
    pub fn heights(&self, heights: [f32; quartz_core::equalizer::BARS]) {
        self.outside.ask(Request::Heights(heights));
    }

    #[cfg(feature = "private")]
    pub fn quit(&self) {
        self.outside.ask(Request::Quit);
    }

    #[cfg(feature = "private")]
    pub fn say(&self, text: &str) {
        self.outside.ask(Request::Say(text.into()));
    }

    /// Has GlazeWM do this, if it's there.
    #[cfg(feature = "private")]
    pub fn manage(&self, command: impl Into<String>) {
        self.outside.ask(Request::Manage(command.into()));
    }

    /// In a test with pretended devices this writes down what would have been done, and gives `true`: don't do it then.
    #[cfg(feature = "private")]
    pub fn pretend(&self, what: &str) -> bool {
        self.outside.pretend(what)
    }

    /// A folder of its own, which only a built-in one has. It may not be there yet.
    pub fn folder(&self) -> Option<PathBuf> {
        self.outside.folder()
    }

    /// The way to the network, for threads of its own: it blocks.
    pub fn net(&self) -> Arc<dyn Net> {
        self.outside.net()
    }
}

/// What's done to it.
#[derive(Debug)]
pub enum Input<'a> {
    /// The middle button, or the wheel by so many notches, over it on the bar.
    Middle,
    Wheel(i32),
    /// One of the controls of its track on the bar was clicked.
    Control(track::Control),
    /// One of its tabs was clicked, or the words of a note beside them, by its key.
    Tab(&'a str),
    /// The icon of one of the windows beside its tabs was clicked, by its key.
    Window(&'a str),
    /// The wheel over one that shows something else on each monitor, on the bar of this one.
    Turn {
        on: &'a str,
        steps: i32,
    },
    /// One of Quartz's keys that is this widget's was pressed, by what it's for.
    Key(&'a str),
    /// A part of its flyout was clicked, with the middle button if `middle`.
    Act {
        does: &'a str,
        middle: bool,
    },
    /// A slider of its flyout is at this value. Not `done` while it's still being dragged.
    Slide {
        does: &'a str,
        value: f32,
        done: bool,
    },
    /// A disc of its flyout is pointed at here, from its middle, with the rim at 1 and `y` going down. Not `done` while
    /// it's still being dragged.
    Point {
        does: &'a str,
        x: f32,
        y: f32,
        done: bool,
    },
    /// A button of its settings, by its id.
    Button(&'a str),
    /// Time for a built-in one that [`Widget::polls`] to read.
    Tick,
    /// One of its icons, by its key, was clicked on the bar or its flyout. `at` is where on the screen, and `place` where the
    /// icon is: left, top, right, bottom.
    Icon {
        key: &'a str,
        click: Click,
        at: (i32, i32),
        place: [i32; 4],
    },
    /// An icon of its flyout goes with the pointer, which is here on the sheet.
    Carry {
        key: &'a str,
        at: (f32, f32),
    },
    /// It's let go: where it was carried to if it `stays`, or back.
    Drop {
        stays: bool,
    },
    /// An icon is moved by keys.
    Nudge {
        key: &'a str,
        way: Nudge,
    },
    /// The PC slept, and time went on without its threads.
    Woke,
    /// The clock or the time zone was changed.
    TimeChanged,
    /// The settings are opening, so what they say of it should be looked up.
    Settings,
    /// What [`Widget::due`] said is over. This and all that follow only come to a built-in one, and those about what's done on
    /// its flyout, but for `Page`, only with `leavesFocus` in its `widget.json`.
    Due,
    /// Its flyout has just opened, or someone did something there, if only by the pointer. `Done::Redraw` says that this is news.
    Seen,
    /// Its flyout is closing, whoever closed it.
    Closed,
    /// So many pages on, on a sheet with [`Sheet::pages`], or back, or with 0 to the first.
    Page(i32),
    /// The wheel by so many notches over a line to type in. `Done::Pass` leaves it to the flyout, which scrolls.
    Roll {
        on: &'a Part,
        steps: i32,
    },
    /// A key while its flyout is open, and what the keyboard is on there. `Done::Pass` leaves it to the flyout. Then, if it was
    /// in the middle of something typed, that goes on in the next line to type in if the key went there.
    Press {
        combo: Combo,
        on: Option<&'a Part>,
    },
    /// Typed or pasted while the keyboard is on this, or written there by a program for someone, instead of `all` there was.
    Letters {
        text: &'a str,
        on: Option<&'a Part>,
        all: bool,
    },
    /// The button went down on this letter of a line to type in, or `extends` what's selected up to there.
    Place {
        does: &'a str,
        letter: usize,
        extends: bool,
    },
    /// Twice on the word there.
    Word {
        does: &'a str,
        letter: usize,
    },
    /// While something was typed, the button went down where nothing is.
    Beside,
    /// What it had copied is in the clipboard.
    Copied,
    /// What it had said with [`Widget::owed`] is being said.
    Said,
    /// Someone else changed the file with what it keeps.
    Kept,
    /// What someone gave its command, which has seen that it can be read.
    Command(&'a str),
}

/// What Quartz does after an input.
#[derive(Debug, Default, PartialEq)]
pub enum Done {
    #[default]
    Nothing,
    /// The flyout shows another page, from its top.
    ToTop,
    /// One of its own settings is to be this from now on, by its key in `widget.json`.
    Set(String, Value),
    /// What was asked for couldn't be done, and why: the settings say it.
    Trouble(String),
    /// The flyout is to be drawn again.
    Redraw,
    /// Several of its settings at once, by their keys, and then the flyout is drawn again. Lists are only set this way.
    SetAll(Vec<(String, Value)>),
    /// What was done isn't for it.
    Pass,
    /// The flyout is drawn again, and then the keyboard goes to this part there.
    GoTo(String),
    /// This goes to the clipboard, after which it gets [`Input::Copied`], or what's there is wanted, as [`Input::Letters`].
    Copy(String),
    Paste,
}

/// What came of a word after `quartz.exe`, for a built-in one with a `command.rs`.
#[derive(Debug, PartialEq)]
pub enum Ran {
    /// All is done and said, with this code to end with.
    Ended(i32),
    /// The running Quartz tells its widget with [`Input::Command`]. Then this is said.
    Told(String),
    /// Why it can't be.
    Wrong(String),
}

/// What a sheet is laid out for.
#[cfg(feature = "private")]
#[derive(Clone, Copy)]
pub struct Room<'a> {
    /// The font's size, by which all lengths go.
    pub rem: f32,
    /// How wide it can be on the monitor it's for.
    pub width: f32,
    /// What others have for it, if it has [`Widget::cards`].
    pub cards: &'a [Sheet],
}

pub trait Widget {
    /// Its settings, at the start and whenever they may have changed: an object by the keys of `widget.json`.
    fn options(&mut self, _options: &Value) {}

    /// Whether it shows on a bar, or would with something to show, and whether its flyout is open or about to be. Nothing
    /// may run while neither is so. Its face stays as it was: without one it counts as waiting to show.
    fn wanted(&mut self, on_bar: bool, open: bool);

    /// Whether it reads something every 2 s, on Quartz's one timer: [`Input::Tick`] then, and soon after this becomes so.
    /// Only built-in ones are asked.
    #[cfg(feature = "private")]
    fn polls(&self) -> bool {
        false
    }

    /// Whether its section is on, seen or not. Only for what can't miss anything while it isn't wanted.
    fn switched(&mut self, _on: bool) {}

    /// The font's size, and the largest scaling of a monitor with a bar: what pictures are to be made for.
    fn shown_at(&mut self, _rem: f32, _scale: f32) {}

    /// The pictures its face and its flyout name.
    #[cfg(feature = "private")]
    fn pictures(&self) -> Vec<(String, Arc<quartz_platform::image::Picture>)> {
        Vec::new()
    }

    /// The programs whose icons its flyout has now: Quartz looks them up, and a `Badge` has one by [`private::program`]. The
    /// one of its track is known already.
    #[cfg(feature = "private")]
    fn programs(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether things on the bar may move, by the owner's setting. Quartz sees to that itself for all that it draws.
    #[cfg(feature = "private")]
    fn animated(&mut self, _on: bool) {}

    /// While its flyout is open: takes note of the time that went by, and says in how many milliseconds something else is to
    /// be seen on it.
    #[cfg(feature = "private")]
    fn going_on(&mut self) -> Option<u32> {
        None
    }

    /// In how many milliseconds something else is to be seen of it or done by it, whatever is open: [`Input::Due`] then. Asked
    /// again after each input.
    #[cfg(feature = "private")]
    fn due(&self) -> Option<u32> {
        None
    }

    /// Something to say beside a bar as soon as no game or film fills the monitor. It gets [`Input::Said`] once it is.
    #[cfg(feature = "private")]
    fn owed(&self) -> Option<String> {
        None
    }

    /// Whether someone types on its flyout, which has the focus then, and all keys go to it.
    #[cfg(feature = "private")]
    fn types(&self) -> bool {
        false
    }

    /// Whether what this part of its flyout says is the owner's, by its id. The status leaves that out.
    #[cfg(feature = "private")]
    fn is_private(&self, _part: &str) -> bool {
        false
    }

    /// Whether its flyout has the cards of others on it.
    #[cfg(feature = "private")]
    fn cards(&self) -> bool {
        false
    }

    /// What it has on the flyout of one with [`Widget::cards`], if its `widget.json` says that it has a `card` there: a sheet with
    /// a tile. It's told that its flyout is open while that shows, and it's waited for too.
    #[cfg(feature = "private")]
    fn card(&self, _rem: f32) -> Option<Sheet> {
        None
    }

    /// Whether the wheel does something over it. Of two that are one piece the other has it if not.
    #[cfg(feature = "private")]
    fn wheels(&self) -> bool {
        true
    }

    /// What keeps its section from working, for the switch of it in the settings, and whether that can't be used then.
    fn hint(&self) -> Option<(String, bool)> {
        None
    }

    /// Whether what its icons are called and say is the owner's, and left out of the status.
    fn private_names(&self) -> bool {
        false
    }

    /// What one of its threads posted.
    fn told(&mut self, _news: News) {}

    /// What's on the bar, if anything.
    fn face(&self) -> Option<Face>;

    /// What's on this bar, if anything, for one that has `perMonitor` in its `widget.json`. Its `face` isn't asked for then.
    #[cfg(feature = "private")]
    fn face_on(&self, _bar: &private::desk::Bar) -> Option<Face> {
        None
    }

    /// The workspaces and windows there are, at the start and whenever they changed.
    #[cfg(feature = "private")]
    fn desk(&mut self, _desk: &Arc<private::desk::Desk>) {}

    /// Whether what it shows is only what's left of it, so that the settings say why as if it had no face.
    #[cfg(feature = "private")]
    fn is_partial(&self) -> bool {
        false
    }

    /// Why it has no face, for the settings.
    fn idle(&self) -> &'static str {
        "it has nothing to show"
    }

    /// Whether its flyout can open: it waits for this, so as not to grow under the pointer.
    fn ready(&self) -> bool {
        true
    }

    fn sheet(&self, _rem: f32) -> Sheet {
        Sheet::default()
    }

    /// The same for one that goes by more than the size.
    #[cfg(feature = "private")]
    fn sheet_on(&self, room: Room) -> Sheet {
        self.sheet(room.rem)
    }

    fn input(&mut self, _input: Input) -> Done {
        Done::Nothing
    }

    /// Lines under its settings, each by the key or button id it belongs to, and whether something's wrong.
    fn notes(&self) -> Vec<(&'static str, String, bool)> {
        Vec::new()
    }

    /// What a button of its settings says now, if not as in `widget.json`.
    fn button(&self, _id: &str) -> Option<&'static str> {
        None
    }

    /// For `quartz.exe status`. No names, secrets or anything of the owner's.
    fn status(&self) -> Value {
        Value::Object(Default::default())
    }
}
