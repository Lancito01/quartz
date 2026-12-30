//! What it shows and does, with everything pretended: no player of this PC is asked or told anything.

use crate::widgets::media::code::{Media, make, stand_in};
use quartz_widget::{
    Face, Host, Input, Item, News, Outside, Widget,
    json::json,
    net::Net,
    private::image::Picture,
    track::{Bars, Control, Cover, Style, Track},
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Pretending(Mutex<Vec<String>>);

impl Outside for Pretending {
    fn post(&self, _: News) {}
    fn log(&self, _: &str) {}
    fn kept(&self) -> Option<String> {
        None
    }
    fn keep(&self, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn net(&self) -> Arc<dyn Net> {
        unimplemented!("it uses none")
    }
    fn pretend(&self, what: &str) -> bool {
        self.0.lock().unwrap().push(what.into());
        true
    }
}

/// Two songs, the first on the bar and the second paused.
fn songs() -> (Media, Arc<Pretending>) {
    let outside = Arc::new(Pretending::default());
    let mut media = make(Host::new(Item::default(), false, outside.clone()));
    let given = stand_in::read(
        r#"[{"app": "a", "title": "One", "position": 60, "end": 200},
            {"app": "b", "title": "Two", "position": 0, "end": 100, "paused": true}]"#,
    );
    media.play(Some(given[0].playing.clone()));
    media.given = Some(given);
    media.options(&json!({"style": "modern", "scrollSessions": true, "equalizer": true}));
    (media, outside)
}

fn track(media: &Media) -> Track {
    match media.face() {
        Some(Face::Track(track)) => *track,
        other => panic!("{other:?}"),
    }
}

fn act(media: &mut Media, does: &str) {
    media.input(Input::Act { does, middle: false });
}

#[test]
fn without_a_player_there_is_nothing_on_the_bar_nor_the_home_panel() {
    let (mut media, _) = songs();
    media.play(None);
    assert!(media.face().is_none() && media.card(14.0).is_none());
    assert_eq!(media.status()["title"], json!(null));
}

#[test]
fn the_bar_shows_it_as_the_settings_say() {
    let (mut media, _) = songs();
    let shown = track(&media);
    assert_eq!((shown.title.as_str(), shown.playing, shown.style), ("One", true, Style::Modern));
    assert_eq!((shown.bars, shown.program, shown.spins), (Some(Bars::Dance), None, false));
    media.options(&json!({
        "style": "pill", "appIcon": true, "equalizer": true, "liveEqualizer": true, "barArt": "full", "barArtSpin": true,
    }));
    let shown = track(&media);
    assert_eq!((shown.style, shown.cover, shown.spins), (Style::Pill, Cover::Full, true));
    assert_eq!((shown.bars, shown.program.as_deref()), (Some(Bars::Follow), Some("a")));
    media.options(&json!({}));
    assert_eq!(track(&media).bars, None);
}

#[test]
fn only_music_spins_unless_videos_should_too() {
    let (mut media, _) = songs();
    let mut film = media.given.as_ref().unwrap()[0].playing.clone();
    film.music = false;
    media.play(Some(film));
    for all in [false, true] {
        media.options(&json!({"barArtSpin": true, "barArtSpinAll": all}));
        assert_eq!(track(&media).spins, all);
    }
}

#[test]
fn buttons_keys_and_the_wheel_only_say_what_they_would_do() {
    let (mut media, outside) = songs();
    for which in Control::ALL {
        media.input(Input::Control(which));
    }
    media.input(Input::Middle);
    for key in ["toggle", "next", "previous"] {
        media.input(Input::Key(key));
    }
    media.input(Input::Wheel(0));
    media.input(Input::Wheel(1));
    media.options(&json!({"scrollSessions": false}));
    assert!(!media.wheels());
    media.input(Input::Wheel(1));
    let said = outside.0.lock().unwrap().join(", ");
    assert_eq!(
        said,
        "keys.previous, keys.playPause, keys.next, keys.playPause, keys.playPause, keys.next, keys.previous, another player"
    );
}

#[test]
fn the_flyout_works_each_player() {
    let (mut media, outside) = songs();
    assert!(!media.ready());
    media.wanted(true, true);
    assert!(media.ready() && media.programs() == ["a", "b"]);
    act(&mut media, "play b");
    assert!(media.players.find("b").unwrap().playing);
    act(&mut media, "next a");
    media.input(Input::Slide { does: "seek a", value: 100.0, done: false });
    media.input(Input::Slide { does: "seek a", value: 100.0, done: true });
    act(&mut media, "show b");
    assert_eq!(track(&media).title, "Two");
    // None of that is there.
    act(&mut media, "show c");
    let said = outside.0.lock().unwrap().join(", ");
    assert_eq!(said, "play b, next a, seek a 100, show b");
    // Nothing is kept of them once nobody sees them.
    media.wanted(true, false);
    assert!(!media.ready() && media.programs().is_empty());
}

#[test]
fn the_home_panel_has_a_card_of_it() {
    let (mut media, _) = songs();
    media.wanted(true, true);
    let card = media.card(14.0).unwrap();
    assert!(card.parts.iter().any(|part| part.name.contains("One")));
}

/// Whoever draws goes by the name alone.
#[test]
fn a_cover_keeps_its_name_and_another_has_another() {
    let (mut media, _) = songs();
    let mut given = media.given.clone().unwrap();
    for player in &mut given {
        let picture = Picture { width: 1, height: 1, pixels: vec![0; 4], original: (1, 1) };
        player.playing.cover = Some(Arc::new(picture));
    }
    media.play(Some(given[0].playing.clone()));
    let first = track(&media).picture.expect("it has a cover");
    media.play(Some(given[0].playing.clone()));
    assert_eq!(track(&media).picture.as_ref(), Some(&first));
    media.play(Some(given[1].playing.clone()));
    let names: Vec<_> = media.pictures().into_iter().map(|one| one.0).collect();
    assert_eq!(names, [track(&media).picture.unwrap()]);
    assert_ne!(names, [first]);
}
