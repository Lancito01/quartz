//! Made-up files of each version of neosoft, and Quartz's own.

use super::*;
use crate::{
    color::Rgb,
    settings::{AdaptiveBy, Skin},
};

fn none(_: &str) -> bool {
    false
}

fn taken(text: &str) -> (Plan, Settings) {
    let plan = plan(text.as_bytes(), "{}", &|font| font == "Segoe UI").unwrap();
    let (settings, ignored) = Settings::read(&plan.text);
    assert!(ignored.is_empty(), "{ignored:?}");
    (plan, settings)
}

fn value(settings: &Settings, path: &str) -> Value {
    form::value(settings, path)
}

fn left(plan: &Plan, path: &str) -> bool {
    let own = format!("{path}: ");
    plan.left_out.iter().any(|line| line.starts_with(&own))
}

#[test]
fn a_wave_stays_the_one_it_was() {
    let taken = |text: &str| json!(Settings::read(text).0)["media"]["progress"].clone();
    // Quartz's own toggle was the bars.
    assert_eq!(taken(r#"{"media":{"progressWave":true}}"#), "bars");
    assert_eq!(taken(r#"{"media":{"progressWave":false}}"#), "line");
    let edited = Settings::edit(
        r#"{"media":{"progressWave":true}}"#,
        "media.equalizer",
        false.into(),
    );
    assert_eq!(taken(&edited.unwrap()), "bars");
    // neosoft's was what flows.
    let file = br#"{"version":2,"media":{"progressWave":true}}"#;
    let plan = plan(file, "{}", &|_| true).unwrap();
    assert_eq!(taken(&plan.text), "wave", "{:?}", plan.left_out);
}

#[test]
fn every_setting_of_the_same_name_is_taken() {
    // Each with another value than Quartz starts with.
    let given: [(&str, Value); 68] = [
        ("bar.gradient", "top".into()),
        ("bar.attachSides", false.into()),
        ("bar.keepMiddleCentered", false.into()),
        ("bar.hoverFade", "always".into()),
        ("bar.hoverOpacity", 40.into()),
        ("theme.preset", "nord".into()),
        ("theme.adaptive", true.into()),
        ("theme.lightBackdropPreset", "rose-pine-dawn".into()),
        ("theme.darkBackdropPreset", "material".into()),
        ("theme.adaptiveThreshold", 65.into()),
        ("sections.cpu", true.into()),
        ("sections.memory", false.into()),
        ("sections.disk", "auto".into()),
        ("sections.battery", false.into()),
        ("sections.media", true.into()),
        ("sections.keyboard", true.into()),
        ("sections.volume", false.into()),
        ("sections.weather", false.into()),
        ("sections.power", false.into()),
        ("sections.tray", "auto".into()),
        ("tray.pinned", json!(["mail"])),
        ("tray.order", json!(["mail", "chat"])),
        ("tray.invertIcons", true.into()),
        ("workspaces.style", "keys".into()),
        ("workspaces.thinButtons", true.into()),
        ("workspaces.scrollToSwitch", false.into()),
        ("workspaces.dimEmpty", false.into()),
        ("workspaces.showIcons", false.into()),
        ("workspaces.clickToFocus", false.into()),
        ("workspaces.showPaused", false.into()),
        ("workspaces.showLayout", false.into()),
        ("power.delay", 30.into()),
        ("cpu.highUsage", 70.into()),
        ("memory.highUsage", 75.into()),
        ("disk.mountPoint", "D:\\".into()),
        ("disk.highUsage", 85.into()),
        ("battery.midCharge", 60.into()),
        ("battery.lowCharge", 25.into()),
        ("network.units", "bits".into()),
        ("network.dimBelow", 9.into()),
        ("volume.scrollStep", 2.into()),
        ("keyboard.format", "layout".into()),
        ("media.style", "pill".into()),
        ("media.equalizer", false.into()),
        ("media.appIcon", false.into()),
        ("media.scrollSessions", false.into()),
        ("media.albumArt", "off".into()),
        ("media.barArt", "left".into()),
        ("media.barArtSpin", false.into()),
        ("media.barArtSpinAll", true.into()),
        ("media.liveEqualizer", false.into()),
        ("weather.unit", "fahrenheit".into()),
        ("clock.use24h", true.into()),
        ("clock.showSeconds", true.into()),
        ("clock.fullDate", "preferred".into()),
        ("clock.dot", "both".into()),
        ("autoTiling", true.into()),
        ("tiling.layout", "grid".into()),
        ("tiling.splitByRatio", false.into()),
        ("tiling.minAspectRatio", 2.0.into()),
        ("tiling.master.side", "right".into()),
        ("tiling.master.size", 70.into()),
        ("tiling.master.count", 2.into()),
        ("tiling.newWindows", "first".into()),
        ("tiling.forceLayout", true.into()),
        (
            "tiling.workspaces",
            json!({"4": "columns", "5": {"layout": "master"}}),
        ),
        ("tiling.monitors", json!({"vertical": "rows"})),
        ("performance.animations", "none".into()),
    ];
    let mut names: Vec<_> = given.iter().map(|(path, _)| *path).collect();
    names.push("liveWindowSizes");
    for path in SAME {
        assert!(names.contains(&path), "{path} isn't tried");
    }
    let mut document = json!({"version": 3, "liveWindowSizes": true});
    for (path, given) in &given {
        let mut at = &mut document;
        for key in path.split('.') {
            at = &mut at[key];
        }
        *at = given.clone();
    }
    let (plan, settings) = taken(&document.to_string());
    assert_eq!(plan.left_out, Vec::<String>::new());
    assert_eq!(plan.from, "neosoft (version 3)");
    for (path, given) in &given {
        let now = value(&settings, path);
        if *path == "theme.preset" {
            // Not used there while it's adaptive, and here it's the palette of the dark one.
            assert_eq!(now, "material");
        } else if let Some(number) = given.as_f64() {
            assert_eq!(now.as_f64(), Some(number), "{path}");
        } else if path.starts_with("sections.") && *given == "auto" {
            assert_eq!(now, true, "{path}");
        } else if !path.starts_with("tiling.") || !given.is_object() {
            assert_eq!(now, *given, "{path}");
        }
    }
    assert!(settings.live_window_sizes);
    assert_eq!(settings.theme.adaptive_by, AdaptiveBy::Group);
    assert!(value(&settings, "tiling.workspaces")["4"].is_object());
    assert!(
        plan.takes_over.iter().any(|line| line.contains("arranges")),
        "{plan:?}"
    );
    // Said as the settings say it.
    for (all, line) in [
        (&plan.takes_over, "Tray: stands in for Windows' own tray"),
        (&plan.changes, "Tray: Hidden → On the bar"),
        (&plan.changes, "Color palette > Palette: tau → material"),
    ] {
        assert!(all.iter().any(|one| one == line), "{line}: {all:#?}");
    }
}

#[test]
fn what_is_written_another_way_is_turned_into_ours() {
    let (plan, settings) = taken(
        r##"{
            "version": 3,
            // neosoft allows comments, and a comma too many.
            "bar": {"direction": "top", "outerMarginLeft": "0.5rem", "outerMarginRight": "12px", "groupGap": "5rem",
                    "backgroundEffect": "mica", "primaryMonitorOnly": ["network", "heart", "buttons", "tray"],
                    "pinToCenter": "buttons",},
            "theme": {"fontSize": "16px", "radius": "0.5rem", "fontFamily": "'Nope', \"Segoe UI\", sans-serif",
                      "colors": {"accent": "300 100% 50%", "cpu": "var(--ws-2)", "text": "var(--rp-love)", "bg-focused": "0 0% 0% / 0.3"}},
            "sections": {"network": "statistics"},
            "workspaces": {"showLayout": false},
            "clickThroughByDefault": true, /* and this kind */
        }"##,
    );
    assert_eq!(value(&settings, "bar.direction"), "top");
    assert!(settings.bar.attached);
    assert_eq!(
        (
            settings.bar.outer_margin_left,
            settings.bar.outer_margin_right
        ),
        (8.0, 12.0)
    );
    assert_eq!(settings.bar.group_gap, 80.0);
    assert_eq!(settings.skin, Skin::Glass);
    assert_eq!(value(&settings, "glass.backdrop"), "wallpaper");
    assert_eq!(
        value(&settings, "bar.primaryMonitorOnly"),
        json!(["network", "power", "tray"])
    );
    assert_eq!(value(&settings, "bar.pinToCenter"), "power");
    assert_eq!(
        (settings.theme.font_size, settings.theme.radius),
        (16.0, 8.0)
    );
    assert_eq!(settings.theme.font_family, "Segoe UI");
    let theme = settings.theme();
    assert_eq!(theme.accent, Rgb(0xff00ff));
    assert_eq!(theme.cpu, theme.ws[1]);
    assert_eq!(theme.bg_focused, (Rgb(0), 0.3));
    assert_eq!(value(&settings, "sections.network"), true);
    assert!(left(&plan, "sections.network"));
    assert_eq!(value(&settings, "workspaces.showLayout"), false);
    assert!(settings.bar.click_through);
    assert!(plan.takes_over.iter().any(|line| line.contains("click")));
    let click = "Pointer > Click-through: off → on".to_owned();
    assert!(plan.changes.contains(&click), "{:#?}", plan.changes);
    // Floating hangs from nothing, and each effect has its backdrop.
    let (_, settings) =
        taken(r#"{"version":3,"bar":{"direction":"floating","backgroundEffect":"acrylic"}}"#);
    assert!(!settings.bar.attached);
    assert_eq!(value(&settings, "glass.backdrop"), "live");
    // Ours is the font neosoft has by itself.
    let (plan, settings) =
        taken(r#"{"version":3,"theme":{"fontFamily":"Figtree Variable","preset":"nord"}}"#);
    assert_eq!(
        (settings.theme.font_family.as_str(), plan.left_out.len()),
        ("", 0)
    );
}

#[test]
fn what_has_no_counterpart_is_said() {
    let (plan, _) = taken(
        r#"{"version":3,"theme":{"preset":"nord","customCss":".a{}","colors":{"border":"0 0% 0%","accent":"rgb(1,2,3)"},"fontFamily":"Comic"},
            "bar":{"transitionDuration":200,"fitWindowToGroups":true,"groupGap":"3vw"},
            "sections":{"settings":false,"heart":true,"clock":false},
            "network":{"graph":false},"media":{"titleOpensFlyout":false},"volume":{"micIndicator":true},
            "performance":{"keepFlyoutsReady":false},"clickThroughHidesButtons":false,
            "taskbarIntegration":{"enabled":true,"iconWidth":"40px"},
            "providers":{"logErrors":true,"refreshIntervals":{"cpu":500}},
            "disk":{"highUsage":400},"madeUp":1}"#,
    );
    for path in [
        "theme.customCss",
        "theme.colors.border",
        "theme.colors.accent",
        "theme.fontFamily",
        "bar.transitionDuration",
        "bar.fitWindowToGroups",
        "bar.groupGap",
        "sections.settings",
        "sections.heart",
        "sections.clock",
        "network.graph",
        "media.titleOpensFlyout",
        "volume.micIndicator",
        "performance.keepFlyoutsReady",
        "clickThroughHidesButtons",
        "taskbarIntegration.enabled",
        "taskbarIntegration.iconWidth",
        "providers.logErrors",
        "providers.refreshIntervals.cpu",
        "disk.highUsage",
        "madeUp",
    ] {
        assert!(left(&plan, path), "{path}: {:#?}", plan.left_out);
    }
    // What's off anyway goes without saying.
    let (plan, _) = taken(
        r#"{"version":3,"theme":{"preset":"nord","customCss":"","colors":{}},"sections":{"tray":false,"clock":true},"media":{"titleOpensFlyout":true},"taskbarIntegration":{"enabled":false}}"#,
    );
    assert_eq!(plan.left_out, Vec::<String>::new());
}

#[test]
fn a_file_of_the_first_version_is_upgraded() {
    let (plan, settings) = taken(
        r#"{"direction":"bottom","gradient":"disabled","attachSides":false,"backgroundEffect":"blur","transitionDuration":100,
            "use24hClock":false,"showSeconds":true,"enableAutoTiling":true,"showShutdownButton":true,"showHeartButton":false,
            "showCpuSection":false,"showMemorySection":true,"showBatterySection":false,"showNetworkSection":false,
            "showWeatherSection":false,"useThinnerWorkspaceButtons":true,"showFullDateByDefault":false,
            "extendVolumeSliderByDefault":true,"useCelsiusByDefault":false,
            "providersConfig":{"enableErrorLogging":true}}"#,
    );
    assert_eq!(plan.from, "neosoft (version 1)");
    for (path, wanted) in [
        ("bar.direction", json!("bottom")),
        ("bar.gradient", json!("disabled")),
        ("bar.attachSides", json!(false)),
        ("skin", json!("glass")),
        ("clock.use24h", json!(false)),
        ("clock.showSeconds", json!(true)),
        // On by default then: nobody chose it.
        ("autoTiling", json!(false)),
        ("sections.power", json!(true)),
        ("sections.memory", json!(true)),
        ("sections.cpu", json!(false)),
        ("sections.battery", json!(false)),
        ("sections.network", json!(false)),
        ("sections.weather", json!(false)),
        ("workspaces.thinButtons", json!(true)),
        ("clock.fullDate", json!("auto")),
        ("weather.unit", json!("fahrenheit")),
    ] {
        assert_eq!(value(&settings, path), wanted, "{path}");
    }
    assert!(left(&plan, "sections.heart") && left(&plan, "providers.logErrors"));
}

#[test]
fn the_equalizer_style_of_the_second_version_becomes_a_switch() {
    let (_, settings) = taken(r#"{"version":2,"media":{"style":"equalizer","equalizer":false}}"#);
    assert_eq!(value(&settings, "media.style"), "modern");
    assert_eq!(value(&settings, "media.equalizer"), true);
    let newer = plan(
        br#"{"version":9,"theme":{"preset":"nord"},"new":1}"#,
        "{}",
        &none,
    )
    .unwrap();
    assert!(newer.left_out[0].contains("newer"), "{newer:?}");
}

#[test]
fn the_groups_go_where_neosoft_had_them() {
    let names = |settings: &Settings| {
        let groups = settings.arrangement.groups();
        groups
            .iter()
            // Sections neosoft didn't have may be anywhere.
            .map(|group| {
                let theirs = |item: &&Item| {
                    [
                        "clock",
                        "workspaces",
                        "media",
                        "weather",
                        "keyboard",
                        "power",
                        "limits",
                        "network",
                        "volume",
                        "cpu",
                        "memory",
                        "disk",
                        "battery",
                        "tray",
                    ]
                    .contains(&item.name())
                        || **item == Item::Gear
                };
                let group: Vec<_> = group.iter().filter(theirs).collect();
                json!(group).to_string().replace('"', "")
            })
            .collect::<Vec<_>>()
    };
    let (_, settings) = taken(
        r#"{"version":3,"arrangement":{"left":["clock","tray"],"middle":["taskbar","workspaces"],"right":["buttons"]}}"#,
    );
    assert_eq!(settings.arrangement.counts(), [1, 1, 1]);
    assert_eq!(
        names(&settings),
        [
            "[clock,tray,cpu,memory,disk,battery,network]",
            "[workspaces]",
            "[power,media,volume,weather,keyboard,limits,gear]"
        ]
    );
    for (position, counts) in [
        ("left", [3, 0, 0]),
        ("center", [0, 3, 0]),
        ("right", [0, 0, 3]),
    ] {
        let (_, settings) = taken(&format!(
            r#"{{"version":3,"bar":{{"groupPlacement":"islands","islandsPosition":"{position}"}}}}"#
        ));
        assert_eq!(settings.arrangement.counts(), counts, "{position}");
    }
    // A file that says nothing about them leaves them as they are.
    let mine = r#"{"arrangement":{"left":[["clock"]],"middle":null,"right":null}}"#;
    let plan = plan(br#"{"version":3,"theme":{"preset":"nord"}}"#, mine, &none).unwrap();
    assert_eq!(plan.changes, ["Color palette > Palette: tau → nord"]);
}

#[test]
fn a_window_file_replaces_everything_and_comes_back_as_it_was() {
    let mine = r##"{"skin":"glass","keys":{"mute":"Ctrl+Alt+M"},"bar":{"reserveSpace":true},"theme":{"colors":{"accent":"#123456"}}}"##;
    let exported = export(mine);
    assert!(exported.contains("$window"));
    let there = plan(exported.as_bytes(), r#"{"theme":{"preset":"nord"}}"#, &none).unwrap();
    assert_eq!((there.from.as_str(), there.left_out.len()), ("Quartz", 0));
    assert_eq!(Settings::read(&there.text).0, Settings::read(mine).0);
    assert_eq!(there.takes_over.len(), 2, "{:?}", there.takes_over);
    assert!(
        there
            .changes
            .iter()
            .any(|line| line == "Color palette > Palette: nord → tau"),
        "{:?}",
        there.changes
    );
    assert!(
        there
            .changes
            .iter()
            .any(|line| line == "Colour of accent: none → #123456")
    );
    // With mistakes in it, what counts of it goes out.
    let broken = plan(export("{").as_bytes(), "{}", &none).unwrap();
    assert_eq!(broken.changes, Vec::<String>::new());
}

#[test]
fn bad_files_say_why() {
    let why = |bytes: &[u8]| plan(bytes, "{}", &none).unwrap_err();
    assert!(why(b"{\"theme\":{\"pre").contains("JSON"));
    assert!(why(b"[1]").contains("object"));
    assert!(why(&[0x80, 0x81]).contains("UTF"));
    assert!(why(&[0xff, 0xfe, 0x7b]).contains("UTF"));
    assert!(why(&vec![b' '; LARGEST + 1]).contains("large"));
    assert!(why(br#"{"something":"else"}"#).contains("nothing"));
    assert!(why(br#"{"version":3,"something":"else"}"#).contains("nothing"));
    // Marks and two bytes to a letter are fine.
    let text = r#"{"theme":{"preset":"nord"}}"#;
    for big in [false, true] {
        let units = std::iter::once(0xfeff).chain(text.encode_utf16());
        let bytes: Vec<u8> = units
            .flat_map(|unit: u16| {
                if big {
                    unit.to_be_bytes()
                } else {
                    unit.to_le_bytes()
                }
            })
            .collect();
        assert_eq!(plan(&bytes, "{}", &none).unwrap().changes.len(), 1);
    }
    let marked = format!("\u{feff}{text}");
    assert_eq!(
        plan(marked.as_bytes(), "\u{feff}{}", &none)
            .unwrap()
            .changes
            .len(),
        1
    );
}

#[test]
fn it_says_what_hiding_the_workspaces_takes_along() {
    let lines = |shown: &str| {
        let text = format!(r#"{{"$window":1,"sections":{{"workspaces":{shown}}}}}"#);
        plan(text.as_bytes(), "{}", &|_| true).unwrap().changes
    };
    let hidden = lines("false");
    assert!(hidden.len() == 1 && hidden[0].ends_with("the click-through icon goes with them"));
    // As it is by itself.
    assert!(lines("\"auto\"").is_empty());
}

/// `QUARTZ_IMPORT_CHECK=<file>` tries a real file. Only counts are printed.
#[test]
#[ignore]
fn a_file_that_is_named_is_read_without_errors() {
    let path = std::env::var("QUARTZ_IMPORT_CHECK").expect("QUARTZ_IMPORT_CHECK");
    let bytes = std::fs::read(path).unwrap();
    let plan = plan(&bytes, "{}", &|_| true).unwrap();
    let ignored = Settings::read(&plan.text).1;
    println!(
        "{}: {} changes, {} left out, {} take over, {} ignored after",
        plan.from,
        plan.changes.len(),
        plan.left_out.len(),
        plan.takes_over.len(),
        ignored.len()
    );
    assert!(ignored.is_empty());
}
