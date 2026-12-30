//! What's known of the devices, and the flyout that sets them.

use quartz_widget::{
    Host,
    flyout::{Ink, Look, Part, Plate, Role, Sheet, Sign, Slide},
    lay::{BIG, Column, NEAR, PAD, SMALL, aligned, bold, part, press, text},
    Rect,
    private::sound::{Device, Form},
};

fn sign_of(form: Form, input: bool) -> Sign {
    match (form, input) {
        (Form::Plug, _) => Sign::Plug,
        (_, true) => Sign::Mic,
        (Form::Usual, _) => Sign::Speakers,
        (Form::Headphones, _) => Sign::Headphones,
        (Form::Screen, _) => Sign::Screen,
    }
}

/// How long a value someone set stays, in seconds, whatever Windows says meanwhile, as it says the ones on the way too.
const HELD: f64 = 0.5;

/// What's known of the devices, with what was just set.
#[derive(Clone, Debug, Default)]
pub struct Sound {
    pub devices: Vec<Device>,
    /// Whether Windows has said which there are.
    pub known: bool,
    /// The titles of the lists that show in full.
    unfolded: Vec<String>,
    held: Option<(String, f32, f64)>,
}

impl Sound {
    /// Takes over what Windows says. The order stays, or a device would jump away under the pointer when it's chosen. New ones
    /// come last, and at first the one that's used does.
    pub fn take(&mut self, mut devices: Vec<Device>, now: f64) {
        let before = |device: &Device| {
            let at = self.devices.iter().position(|old| old.id == device.id);
            at.unwrap_or(self.devices.len())
        };
        devices.sort_by_key(|device| (before(device), !device.default));
        (self.devices, self.known) = (devices, true);
        self.held.take_if(|(.., until)| *until <= now);
        if let Some((id, percent, _)) = self.held.clone() {
            self.put(&id, percent);
        }
    }

    fn put(&mut self, id: &str, percent: f32) {
        if let Some(device) = self.devices.iter_mut().find(|device| device.id == id) {
            device.percent = percent;
        }
    }

    /// Someone set it, and it shows at once. Gives the new value, and whether it has to be heard again: turning up what's
    /// muted is asking for that, but a microphone never opens by itself.
    pub fn set(&mut self, id: &str, percent: f32, now: f64) -> Option<(f32, bool)> {
        let percent = percent.round().clamp(0.0, 100.0);
        let device = self.devices.iter_mut().find(|device| device.id == id)?;
        let louder = percent > std::mem::replace(&mut device.percent, percent);
        let heard = louder && device.muted && !device.input;
        device.muted &= !heard;
        self.held = Some((id.into(), percent, now + HELD));
        Some((percent, heard))
    }

    /// The other way than it was, and gives which that is.
    pub fn mute(&mut self, id: &str) -> Option<bool> {
        let device = self.devices.iter_mut().find(|device| device.id == id)?;
        device.muted = !device.muted;
        Some(device.muted)
    }

    /// Makes it the one that's used. Without any other, or if it is already, there's nothing to do.
    pub fn choose(&mut self, id: &str) -> bool {
        let wanted = self.devices.iter().find(|d| d.id == id && !d.default);
        let Some(input) = wanted.map(|device| device.input) else {
            return false;
        };
        for device in self.devices.iter_mut().filter(|d| d.input == input) {
            device.default = device.id == id;
        }
        true
    }

    pub fn unfold(&mut self, title: &str) {
        let shown = self.unfolded.len();
        self.unfolded.retain(|open| open != title);
        if self.unfolded.len() == shown {
            self.unfolded.push(title.into());
        }
    }

    /// When what's held no longer is, for what Windows says to be asked for again.
    pub fn wait(&self, now: f64) -> Option<f64> {
        self.held.as_ref().map(|(.., until)| (until - now).max(0.0))
    }

    /// Lets go of what's held.
    pub fn believe(&mut self) {
        self.held = None;
    }

    /// The flyout, for a font size of `rem`. With `wave`, the slider of the first one is that.
    pub fn sheet(&self, rem: f32, wave: bool) -> Sheet {
        let mut column = Column::new(rem);
        for (title, input) in [("Output", false), ("Input", true)] {
            let devices = self.devices.iter().filter(|device| device.input == input);
            let devices: Vec<_> = devices.collect();
            if !devices.is_empty() {
                let open = self.unfolded.iter().any(|open| open == title);
                group(&mut column, (title, &devices), open, wave);
            }
        }
        if self.devices.is_empty() {
            column.nothing(Sign::SpeakerOff, "No sound devices");
        }
        column.end()
    }
}

/// Lengths by the font size. First of the one that was in use when it opened: its sign, and its slider.
const SIGN: f32 = 2.6;
const BAR: f32 = 2.2;
/// The line with the name of a device, and the one with what it's part of.
const NAME: f32 = 1.35;
const ABOUT: f32 = 1.1;
/// Then of the others, which have a line each.
const ROW: f32 = 2.75;
const SMALL_SIGN: f32 = 2.0;
const SMALL_BAR: f32 = 1.75;
const SHORT: f32 = 5.1;
const PERCENT: f32 = 3.9;
/// How many of a longer list show until someone wants to see the others.
const SHOWN: usize = 4;
const BUTTON: f32 = 1.9;

fn group(column: &mut Column, (title, devices): (&str, &[&Device]), open: bool, wave: bool) {
    let rem = column.rem;
    column.heading(title);
    // One more would take as much room as the line that says so.
    let folds = devices.len() > SHOWN + 1;
    let shown =
        |(index, device): &(usize, &&Device)| !folds || open || *index < SHOWN || device.default;
    let hidden = devices.len() - devices.iter().enumerate().filter(shown).count();
    for (index, device) in devices.iter().enumerate().filter(shown) {
        // The one that was in use when it opened has the most room, and the others a line each, as a PC can have many. It
        // stays that way when another is chosen, or everything would move away under the pointer.
        self::device(column, device, (index == 0, devices.len() > 1), wave);
    }
    if folds {
        let label = if open {
            "Fewer".into()
        } else {
            format!("{hidden} more")
        };
        let rect = column.tile(BUTTON * rem, NEAR);
        let look = Look::Button {
            sign: None,
            label: label.clone(),
            lit: None,
        };
        column.put(Part {
            name: format!("{title}: {}", label.to_lowercase()),
            role: Role::Button,
            act: Some(Host::act(format!("unfold {title}"))),
            ..part(&format!("{title} fold"), rect, look)
        });
    }
    column.apart();
}

/// `several` is whether there are others to choose instead.
fn device(column: &mut Column, device: &Device, (first, several): (bool, bool), wave: bool) {
    let rem = column.rem;
    let id = |part: &str| format!("{} {part}", device.id);
    let called = match device.about.as_str() {
        "" => device.name.clone(),
        about => format!("{}, {about}", device.name),
    };
    let height = if first {
        2.0 * PAD + SIGN + 0.65 + BAR
    } else {
        ROW
    };
    let tile = column.tile(height * rem, NEAR);
    column.put(part(
        &id("tile"),
        tile,
        Look::Tile {
            lit: device.default,
        },
    ));
    let sign = if first { SIGN } else { SMALL_SIGN } * rem;
    let pad = if first {
        PAD * rem
    } else {
        (tile.height - sign) / 2.0
    };
    let bar = if first { BAR } else { SMALL_BAR } * rem;
    let inside = Rect::new(tile.x + pad, tile.y + pad, tile.width - 2.0 * pad, sign);

    // The button that mutes is clear of the slider, or it would look like a low volume.
    let (gap, y) = if first {
        (0.55, tile.bottom() - pad - bar)
    } else {
        (0.4, tile.y + (tile.height - bar) / 2.0)
    };
    let beside = bar + gap * rem;
    let mute = if first {
        inside.x
    } else {
        inside.end() - SHORT * rem - beside
    };
    let mute = Rect::new(mute, y, bar, bar);
    let level = Rect::new(mute.x + beside, y, inside.end() - mute.x - beside, bar);
    let end = if first {
        inside.end() - PERCENT * rem
    } else {
        mute.x - 0.5 * rem
    };
    if several {
        let rect = if first {
            Rect {
                height: mute.y - tile.y - 0.2 * rem,
                ..tile
            }
        } else {
            Rect {
                width: mute.x - tile.x - 0.2 * rem,
                ..tile
            }
        };
        let role = Role::Choice(device.default);
        let act = Host::act(format!("use {}", device.id));
        column.put(press(
            &id("use"),
            rect,
            tile,
            rem,
            called.clone(),
            role,
            act,
        ));
    }
    let look = Look::Round {
        sign: sign_of(device.form, device.input),
        plate: if device.default {
            Plate::Accent
        } else {
            Plate::Soft
        },
    };
    column.put(part(
        &id("sign"),
        Rect {
            width: sign,
            ..inside
        },
        look,
    ));

    // Quiet ones can't be read on a tile that's lit.
    let quiet = if device.default {
        Ink::Text
    } else {
        Ink::Quiet
    };
    let x = inside.x + sign + 0.7 * rem;
    let about = match (device.muted, device.about.as_str()) {
        (false, about) => about.to_owned(),
        (true, "") => "Muted".into(),
        (true, about) => format!("Muted · {about}"),
    };
    let lines = if about.is_empty() { NAME } else { NAME + ABOUT } * rem;
    let y = tile.y + pad + (sign - lines) / 2.0;
    let name = Rect::new(x, y, end - x, NAME * rem);
    let look = if first || device.default { bold } else { text };
    column.put(Part {
        name: called.clone(),
        // What can be chosen says it already.
        role: if several { Role::None } else { Role::Text },
        ..part(&id("name"), name, look(&device.name, rem, Ink::Text))
    });
    if !about.is_empty() {
        let rect = Rect::new(x, name.bottom(), end - x, ABOUT * rem);
        column.put(part(&id("about"), rect, text(&about, SMALL * rem, quiet)));
    }
    let off = device.muted;
    let said = format!("{:.0}%", device.percent);
    if first {
        let rect = Rect::new(
            inside.end() - PERCENT * rem,
            inside.y,
            PERCENT * rem,
            inside.height,
        );
        let ink = if off { quiet } else { Ink::Text };
        let look = aligned(text(&said, BIG * rem, ink), true, 1.0);
        column.put(part(&id("percent"), rect, look));
    }
    let look = Look::Round {
        sign: match (device.input, off) {
            (false, true) => Sign::SpeakerOff,
            (false, false) => Sign::Speaker(match device.percent {
                p if p < 1.0 => 0,
                p if p < 50.0 => 1,
                _ => 2,
            }),
            (true, true) => Sign::MicOff,
            (true, false) => Sign::Mic,
        },
        plate: if off { Plate::Alert } else { Plate::Soft },
    };
    column.put(Part {
        name: format!("Mute {called}"),
        role: Role::Toggle(off),
        act: Some(Host::act(format!("mute {}", device.id))),
        ..part(&id("mute"), mute, look)
    });
    let look = if first && wave {
        Look::Wave { off }
    } else {
        Look::Bar {
            off,
            numbered: !first,
        }
    };
    column.put(Part {
        name: format!("Volume of {called}"),
        role: Role::Slider(Slide {
            value: device.percent,
            end: 100.0,
            step: 1.0,
            page: 5.0,
            said,
            still: false,
        }),
        act: Some(Host::act(format!("level {}", device.id))),
        ..part(&id("level"), level, look)
    });
}
