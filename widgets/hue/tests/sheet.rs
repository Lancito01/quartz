//! What's read from the bridge, sent to it and shown of it.

use crate::widgets::hue::code::sheet::*;
use quartz_widget::{color::Rgb, flyout::Sign};

const ANSWER: &str = r#"{
    "2":{"name":"desk","state":{"on":true,"bri":127,"hue":0,"sat":254,"ct":300,"colormode":"hs","reachable":true}},
    "1":{"name":"Ceiling","state":{"on":false,"bri":254,"ct":370,"colormode":"ct","reachable":true}},
    "3":{"name":"Plug","state":{"on":true,"reachable":false}}
}"#;

fn three() -> Vec<Light> {
    lights(ANSWER).unwrap()
}

#[test]
fn reads_what_the_bridge_says() {
    let lights = three();
    let names: Vec<_> = lights.iter().map(|light| &light.name[..]).collect();
    assert_eq!(names, ["Ceiling", "desk", "Plug"]);
    assert_eq!(lights[1].bright, Some(50.0));
    assert_eq!(lights[1].rgb(), Rgb(0xff0000));
    assert!(lights[0].white && lights[0].color.is_none());
    assert_eq!(lights[2].bright, None);
    let refused = r#"[{"error":{"type":1,"description":"unauthorized user"}}]"#;
    assert_eq!(crate::widgets::hue::code::sheet::lights(refused), Err("unauthorized user".into()));
    assert_eq!(paired(r#"[{"error":{"type":101}}]"#), Ok(None));
    assert_eq!(paired(r#"[{"success":{"username":"k"}}]"#), Ok(Some("k".into())));
}

#[test]
fn switches_all_off_if_any_is_on() {
    let mut lights = three();
    assert_eq!(toggled(&lights, &None), Change::On(false));
    apply(&mut lights, &None, Change::On(false));
    // The plug is out of reach, and doesn't count.
    assert_eq!(toggled(&lights, &None), Change::On(true));
    assert_eq!(toggled(&lights, &Some("2".into())), Change::On(true));
    apply(&mut lights, &None, Change::On(true));
    assert_eq!(lights[1].bright, Some(50.0));
}

#[test]
fn sends_what_the_bridge_takes() {
    assert_eq!(body(Change::On(false)), r#"{"on":false}"#);
    assert_eq!(body(Change::Bright(0.0)), r#"{"bri":1,"on":true}"#);
    assert_eq!(body(Change::Color(360.0, 1.0)), r#"{"on":true,"xy":[0.6401,0.33]}"#);
    assert_eq!(body(Change::Color(240.0, 1.0)), r#"{"on":true,"xy":[0.15,0.06]}"#);
    assert_eq!(body(Change::Temp(900)), r#"{"ct":500,"on":true}"#);
    let wheel = Do::Wheel(Some("2".into()));
    assert_eq!(pointed(&wheel, 0.0, -0.5), Some((Some("2".into()), Change::Color(0.0, 0.5))));
    let whites = Do::Whites(None);
    assert_eq!(pointed(&whites, 0.0, -1.0), Some((None, Change::Temp(153))));
    assert_eq!(pointed(&whites, 0.3, 1.0), Some((None, Change::Temp(500))));
}

#[test]
fn lists_every_light_and_shows_one_in_full() {
    let lights = three();
    let shown = |page: Option<&Target>, shown: Shown| sheet(&lights, page, None, Sign::Lock, 16.0, shown);
    let usual = Shown::default();
    let all = shown(None, usual);
    for id in ["hue all power", "hue bright", "hue swatch 0", "hue light 3 power"] {
        assert!(all.find(id).is_some(), "{id}");
    }
    assert!(all.find("hue wheel").is_none());
    let two = Some("2".into());
    let desk = shown(Some(&two), usual);
    for id in ["hue back", "hue one power", "hue mode color", "hue mode white", "hue wheel", "hue bright"] {
        assert!(desk.find(id).is_some(), "{id}");
    }
    assert!(desk.find("hue whites").is_none());
    let whites = shown(Some(&two), Shown { white: Some(true), x: 0.0 });
    assert!(whites.find("hue whites").is_some() && whites.find("hue wheel").is_none());
    // Only what it can do: no colours, so no switch and no wheel.
    let ceiling = shown(Some(&Some("1".into())), usual);
    assert!(ceiling.find("hue whites").is_some() && ceiling.find("hue mode white").is_none());
    assert!(ceiling.find("hue wheel").is_none() && ceiling.find("hue swatch 0").is_none());
    assert!(ceiling.find("hue swatch 8").is_some());
    // A light that's gone leaves the list.
    assert!(shown(Some(&Some("9".into())), usual).find("hue all power").is_some());
}

#[test]
fn a_colour_set_as_a_point_is_that_point() {
    let text = r#"{"1":{"name":"A","state":{"on":true,"bri":127,"hue":8000,"sat":100,"colormode":"xy","xy":[0.64,0.33]}}}"#;
    let (hue, sat) = lights(text).unwrap()[0].color.unwrap();
    assert!(!(2.0..=358.0).contains(&hue) && sat > 0.98, "{hue} {sat}");
}

#[test]
fn what_is_shown_is_what_is_sent_and_what_the_lamp_says() {
    // The colours of a newer lamp, and of an older one that has no full green or blue.
    let gamuts = [
        "[[0.6915,0.3083],[0.17,0.7],[0.1532,0.0475]]",
        "[[0.675,0.322],[0.409,0.518],[0.167,0.04]]",
    ];
    let hues = (0..360).step_by(5).map(|hue| Change::Color(hue as f32, 1.0));
    for change in SWATCHES.iter().map(|swatch| swatch.1).chain(hues) {
        let Change::Color(..) = change else { continue };
        let sent: quartz_widget::json::Value = quartz_widget::json::from_str(&body(change)).unwrap();
        for gamut in gamuts {
            let light = |xy: &str| {
                format!(
                    r#"{{"1":{{"name":"A","state":{{"on":true,"bri":127,"hue":0,"sat":0,"colormode":"xy","xy":{xy}}},
                    "capabilities":{{"control":{{"colorgamut":{gamut}}}}}}}}}"#
                )
            };
            let mut shown = lights(&light("[0.3,0.3]")).unwrap();
            apply(&mut shown, &None, change);
            let said = lights(&light(&sent["xy"].to_string())).unwrap();
            let (Rgb(a), Rgb(b)) = (shown[0].rgb(), said[0].rgb());
            let near = [16, 8, 0].iter().all(|shift| (a >> shift & 0xff).abs_diff(b >> shift & 0xff) <= 6);
            assert!(near, "{change:?} {gamut}: {a:06x} {b:06x}");
        }
    }
}

#[test]
fn scrolling_dims_only_what_is_on() {
    let text = r#"{"1":{"name":"A","state":{"on":true,"bri":127}},"2":{"name":"B","state":{"on":false,"bri":127}},"3":{"name":"C","state":{"on":true,"bri":5}}}"#;
    let all = lights(text).unwrap();
    let changes = scrolled(&all, -1);
    assert_eq!(
        changes,
        [
            (Some("1".into()), Change::Bright(45.0)),
            (Some("3".into()), Change::Bright(1.0))
        ]
    );
    assert!(scrolled(&all[1..2], 1).is_empty());
}
