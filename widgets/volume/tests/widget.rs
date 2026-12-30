//! What it shows and does, with everything pretended: nothing of this PC is read or changed.

use crate::widgets::volume::code::{Heard, Volume, make};
use quartz_widget::{
    Face, Host, Input, Item, News, Outside, Symbol, Widget,
    flyout::Ink,
    json::{Value, json},
    net::Net,
    private::sound::Level,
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

fn heard(percent: u8, muted: bool) -> (Volume, Arc<Pretending>) {
    let outside = Arc::new(Pretending::default());
    let mut volume = make(Host::new(Item::default(), false, outside.clone()));
    volume.told(Box::new(Heard(Some(Level { percent, muted }))));
    (volume, outside)
}

fn face(percent: u8, muted: bool) -> (Symbol, Ink, bool) {
    match heard(percent, muted).0.face() {
        Some(Face::Bare { symbol, number, ink, alert }) => {
            assert_eq!(number, percent);
            (symbol, ink, alert)
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn its_picture_goes_with_how_loud_it_is() {
    for (percent, symbol) in [
        (0, Symbol::SpeakerOff),
        (1, Symbol::Speaker(0)),
        (34, Symbol::Speaker(1)),
        (67, Symbol::Speaker(2)),
    ] {
        assert_eq!(face(percent, false), (symbol, Ink::Text, false), "{percent}");
    }
    assert_eq!(face(40, true), (Symbol::SpeakerOff, Ink::Start, true));
}

#[test]
fn the_wheel_the_middle_button_and_keys_only_say_what_they_would_do() {
    let (mut volume, outside) = heard(40, false);
    volume.input(Input::Middle);
    assert_eq!(volume.status(), json!({"percent": 40, "muted": true}));
    volume.input(Input::Key("mute"));
    assert_eq!(volume.status()["muted"], Value::Bool(false));
    volume.input(Input::Wheel(0));
    volume.input(Input::Wheel(-2));
    volume.input(Input::Key("up"));
    volume.input(Input::Key("down"));
    let said = outside.0.lock().unwrap().join(", ");
    assert_eq!(said, "keys.mute, keys.mute, wheel, keys.volumeUp, keys.volumeDown");
}

#[test]
fn without_a_device_there_is_nothing_on_the_bar() {
    let (mut volume, _) = heard(40, false);
    volume.told(Box::new(Heard(None)));
    assert_eq!(volume.face(), None);
    assert_eq!(volume.status(), json!({}));
}
