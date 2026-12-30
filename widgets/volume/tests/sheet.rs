use crate::widgets::volume::code::sheet::Sound;
use quartz_widget::{
    Host,
    flyout::{Look, Plate, Role, Sheet, Sign},
    private::sound::{Device, Form},
};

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
    assert_eq!(find("a level").act, Some(Host::act("level a")));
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
