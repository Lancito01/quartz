//! The devices sound comes out of and goes into, and the flyout that sets them.

use crate::{
    flyout::{Act, Ink, Look, Part, Plate, Role, Sheet, Sign, Slide},
    lay::{BIG, Column, NEAR, PAD, SMALL, aligned, bold, part, press, text},
    panel::Rect,
};

/// What it is, as far as Windows knows and it makes a difference to the eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Form {
    /// Speakers, or a microphone.
    #[default]
    Usual,
    Headphones,
    Screen,
    /// A socket that anything can be plugged into.
    Plug,
}

impl Form {
    fn sign(self, input: bool) -> Sign {
        match (self, input) {
            (Self::Plug, _) => Sign::Plug,
            (_, true) => Sign::Mic,
            (Self::Usual, _) => Sign::Speakers,
            (Self::Headphones, _) => Sign::Headphones,
            (Self::Screen, _) => Sign::Screen,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    /// As Windows knows it.
    pub id: String,
    /// Like `Speakers`.
    pub name: String,
    /// What it's part of, like `Realtek(R) Audio`.
    pub about: String,
    pub form: Form,
    pub input: bool,
    /// From 0 to 100.
    pub percent: f32,
    pub muted: bool,
    /// Whether it's the one that's used by everything that doesn't say.
    pub default: bool,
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
            act: Some(Act::Unfold(title.into())),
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
        let act = Act::Use(device.id.clone());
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
        sign: device.form.sign(device.input),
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
        act: Some(Act::Mute(device.id.clone())),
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
        }),
        act: Some(Act::Level(device.id.clone())),
        ..part(&id("level"), level, look)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, input: bool, default: bool) -> Device {
        Device {
            id: id.into(),
            name: format!("Name of {id}"),
            about: "Some card".into(),
            form: Form::Usual,
            input,
            percent: 40.0,
            muted: false,
            default,
        }
    }

    fn some() -> Sound {
        let mut sound = Sound::default();
        let all = [("a", false), ("b", true), ("mic", true)];
        let all = all.map(|(id, default)| device(id, id == "mic", default));
        sound.take(all.to_vec(), 0.0);
        sound
    }

    fn sheet(sound: &Sound) -> Sheet {
        sound.sheet(14.0, false)
    }

    #[test]
    fn the_one_in_use_comes_first_and_nothing_jumps_after() {
        let mut sound = some();
        let order = |sound: &Sound| {
            let ids = sound.devices.iter().map(|device| device.id.clone());
            ids.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(order(&sound), "b mic a");
        assert!(sound.choose("a") && !sound.choose("a"));
        let used = |sound: &Sound| {
            let used = sound.devices.iter().filter(|device| device.default);
            used.map(|d| d.id.clone()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(used(&sound), "mic a");
        let all =
            ["a", "new", "b", "mic"].map(|id| device(id, id == "mic", id == "a" || id == "mic"));
        sound.take(all.to_vec(), 1.0);
        assert_eq!(order(&sound), "b mic a new");
        assert!(!sound.choose("gone"));
        assert_eq!(used(&sound), "mic a");
    }

    #[test]
    fn what_was_set_stays_while_windows_catches_up() {
        let mut sound = some();
        sound.set("a", 63.4, 10.0);
        let percent = |sound: &Sound| sound.devices.iter().find(|d| d.id == "a").unwrap().percent;
        assert_eq!(percent(&sound), 63.0);
        let old = vec![device("a", false, true)];
        sound.take(old.clone(), 10.4);
        assert_eq!(percent(&sound), 63.0);
        assert!(sound.wait(10.4).unwrap() < 0.11);
        sound.take(old, 10.6);
        assert_eq!((percent(&sound), sound.wait(10.6)), (40.0, None));
        assert_eq!(sound.mute("a"), Some(true));
        assert_eq!(sound.mute("a"), Some(false));
        assert_eq!(sound.mute("gone"), None);
        assert_eq!(sound.set("a", 400.0, 11.0), Some((100.0, false)));
        assert_eq!(sound.set("gone", 4.0, 11.0), None);
    }

    #[test]
    fn only_turning_a_speaker_up_ends_that_it_is_muted() {
        let mut sound = some();
        for (id, percent, heard) in [("a", 30.0, false), ("a", 50.0, true), ("mic", 90.0, false)] {
            let find = |sound: &Sound| sound.devices.iter().find(|d| d.id == id).unwrap().muted;
            if !find(&sound) {
                sound.mute(id);
            }
            assert_eq!(sound.set(id, percent, 0.0), Some((percent, heard)));
            assert_eq!(find(&sound), !heard, "{id} at {percent}");
        }
    }

    #[test]
    fn every_device_can_be_muted_set_and_chosen() {
        let mut sound = some();
        sound.mute("mic");
        let sheet = sheet(&sound);
        let find = |id: &str| sheet.find(id).unwrap_or_else(|| panic!("no {id}"));
        assert_eq!(find("b use").role, Role::Choice(true));
        assert_eq!(find("a use").role, Role::Choice(false));
        assert_eq!(find("a mute").name, "Mute Name of a, Some card");
        assert_eq!(find("a level").slide().unwrap().said, "40%");
        assert_eq!(find("a level").act, Some(Act::Level("a".into())));
        // With one there's nothing to choose.
        assert!(sheet.find("mic use").is_none());
        assert_eq!(find("mic name").name, "Name of mic, Some card");
        // Muted says so in words too.
        let about = |id: &str| match &find(id).look {
            Look::Text { text, .. } => text.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(about("mic about"), "Muted · Some card");
        assert_eq!(about("b about"), "Some card");
        // The big one has its number beside it, and the others show it on the slider.
        let bar = |off, numbered| Look::Bar { off, numbered };
        assert_eq!(find("b level").look, bar(false, false));
        assert_eq!(find("a level").look, bar(false, true));
        assert_eq!(find("mic level").look, bar(true, false));
        let wave = sound.sheet(14.0, true);
        let looks =
            ["b level", "a level", "mic level"].map(|id| wave.find(id).unwrap().look.clone());
        assert_eq!(
            looks,
            [
                Look::Wave { off: false },
                bar(false, true),
                Look::Wave { off: true }
            ]
        );
        // What mutes is a button, stands out while it's on, says what it does, and isn't the start of the slider.
        let button = |sign, plate| Look::Round { sign, plate };
        assert_eq!(find("b mute").look, button(Sign::Speaker(1), Plate::Soft));
        assert_eq!(find("mic mute").look, button(Sign::MicOff, Plate::Alert));
        assert_eq!(
            [find("b mute").tip(), find("mic mute").tip()],
            [Some("Mute"), Some("Unmute")]
        );
        for id in ["a", "b", "mic"] {
            let [mute, level] = ["mute", "level"].map(|part| find(&format!("{id} {part}")).rect);
            assert!(level.x - mute.end() >= 5.0 && mute.width >= 24.0);
        }
        assert!(sheet.find("b percent").is_some() && sheet.find("a percent").is_none());
        // What's used is lit, also once that isn't the first one any more.
        let lit =
            |sheet: &Sheet, id: &str| sheet.find(id).unwrap().look == Look::Tile { lit: true };
        assert_eq!(
            ["b tile", "a tile", "mic tile"].map(|id| lit(&sheet, id)),
            [true, false, true]
        );
        sound.choose("a");
        let after = self::sheet(&sound);
        assert_eq!(
            ["b tile", "a tile"].map(|id| lit(&after, id)),
            [false, true]
        );
        assert_eq!(after.find("a tile").unwrap().rect, find("a tile").rect);
        // The light of what chooses one is on its whole tile.
        assert_eq!(find("a use").whole(), find("a tile").rect);

        // Everything's inside, and nothing to click is over something else.
        let clicks: Vec<_> = sheet.parts.iter().filter(|p| p.act.is_some()).collect();
        for (index, part) in clicks.iter().enumerate() {
            let rect = part.rect;
            assert!(rect.x > 0.0 && rect.end() < sheet.width, "{}", part.id);
            assert!(rect.bottom() < sheet.height, "{}", part.id);
            for other in &clicks[index + 1..] {
                let o = other.rect;
                let apart = o.x >= rect.end()
                    || rect.x >= o.end()
                    || o.y >= rect.bottom()
                    || rect.y >= o.bottom();
                assert!(apart, "{} is over {}", part.id, other.id);
            }
        }
    }

    #[test]
    fn a_long_list_is_folded_but_never_hides_the_one_in_use() {
        let mut sound = Sound::default();
        let mut all: Vec<_> = (0..10)
            .map(|n| device(&n.to_string(), false, n == 0))
            .collect();
        all.extend((10..15).map(|n| device(&n.to_string(), true, n == 10)));
        sound.take(all, 0.0);
        let shown = |sound: &Sound| {
            let sheet = sheet(sound);
            let used = sheet
                .parts
                .iter()
                .filter_map(|part| part.id.strip_suffix(" use"));
            used.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(shown(&sound), "0 1 2 3 10 11 12 13 14");
        let short = sheet(&sound);
        assert_eq!(short.find("Output fold").unwrap().name, "Output: 6 more");
        assert!(short.find("Input fold").is_none());
        sound.choose("8");
        assert_eq!(shown(&sound), "0 1 2 3 8 10 11 12 13 14");
        sound.unfold("Output");
        assert_eq!(shown(&sound).split(' ').count(), 15);
        let long = sheet(&sound);
        assert_eq!(long.find("Output fold").unwrap().name, "Output: fewer");
        assert!(long.height > short.height + 100.0);
        // As many as on the owner's PC, folded, have to fit on 1080 pixels at 150% beside a bar.
        assert!(short.height < 640.0, "{}", short.height);
        sound.unfold("Output");
        assert_eq!(shown(&sound).split(' ').count(), 10);
    }

    #[test]
    fn without_devices_it_says_so() {
        let sheet = sheet(&Sound::default());
        assert_eq!(sheet.find("nothing").unwrap().name, "No sound devices");
        assert!(sheet.parts.iter().all(|part| part.act.is_none()));
    }
}
