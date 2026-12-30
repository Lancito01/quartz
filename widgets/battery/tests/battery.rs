use super::super::code::{face, sheet::sheet};
use quartz_widget::{
    Face, Symbol,
    flyout::{Look, Sheet},
    private::system::Battery,
};

fn said(sheet: &Sheet, id: &str) -> String {
    match &sheet.find(id).unwrap_or_else(|| panic!("no {id}")).look {
        Look::Text { text, .. } => text.clone(),
        other => panic!("{id} is {other:?}"),
    }
}

fn headings(sheet: &Sheet) -> Vec<String> {
    let words = ["Processor", "Memory", "Disks", "Battery", "This PC"];
    let parts = sheet.parts.iter().filter(|part| words.contains(&part.id.as_str()));
    parts.map(|part| part.id.clone()).collect()
}

#[test]
fn it_shows_the_charge_and_the_battery_s_age() {
    let none = sheet(None, 14.0, 20.0);
    assert_eq!(headings(&none), ["Battery"]);
    assert_eq!(said(&none, "nothing"), "No battery");
    let one = Battery { charge: 15, left: Some(1500), health: Some(91), cycles: Some(120), ..Battery::default() };
    let with = sheet(Some(&one), 14.0, 20.0);
    assert_eq!(headings(&with), ["Battery"]);
    assert_eq!((said(&with, "charge"), said(&with, "time")), ("15%".into(), "25 min".into()));
    assert_eq!(said(&with, "battery 1 value"), "120");
}

#[test]
fn its_colour_says_how_much_is_left() {
    let look = |percent, charging| match face((percent, charging), 50.0, 20.0) {
        Face::Gauge { color, alert, symbol, .. } => (color.into_owned(), alert, symbol),
        other => panic!("{other:?}"),
    };
    assert_eq!(look(51, false), ("battery-good".into(), false, None));
    assert_eq!(look(50, false), ("battery-mid".into(), true, None));
    assert_eq!(look(20, false), ("battery-low".into(), true, None));
    assert_eq!(look(5, true), ("battery-good".into(), false, Some(Symbol::Charging)));
}
