//! What Windows says about players, with a silent one of our own. No player is told to do anything.

use quartz_platform::{
    clock::ticks,
    media::{Media, Playing},
};
use std::{sync::mpsc, time::Duration};
use windows::{
    Foundation::TimeSpan,
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsTimelineProperties,
    },
    Win32::{System::WinRT::ISystemMediaTransportControlsInterop, UI::WindowsAndMessaging::*},
};
use windows_core::{HSTRING, factory, w};

fn span(seconds: i64) -> TimeSpan {
    TimeSpan {
        Duration: seconds * 10_000_000,
    }
}

/// Shows up beside the real players for a moment, so it only runs when asked for:
/// `cargo test -p quartz-platform --test media -- --ignored --nocapture`
#[test]
#[ignore = "adds a player to Windows' own list"]
fn a_player_says_how_far_it_is_and_others_can_be_picked() {
    let (tx, rx) = mpsc::channel::<Option<Playing>>();
    let media = Media::start(
        move |playing| _ = tx.send(playing),
        |text| println!("{text}"),
    );
    // Until nothing more comes.
    let last = || {
        let mut last = None;
        while let Ok(playing) = rx.recv_timeout(Duration::from_millis(700)) {
            last = Some(playing);
        }
        last.flatten()
    };
    let title = |playing: &Option<Playing>| playing.as_ref().map(|p| p.title.clone());
    let before = last();

    let window = unsafe {
        let hidden = WINDOW_EX_STYLE::default();
        let style = WS_OVERLAPPED;
        CreateWindowExW(
            hidden,
            w!("Static"),
            w!(""),
            style,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let interop: ISystemMediaTransportControlsInterop =
        factory::<SystemMediaTransportControls, _>().unwrap();
    let ours: SystemMediaTransportControls = unsafe { interop.GetForWindow(window) }.unwrap();
    ours.SetIsEnabled(true).unwrap();
    ours.SetIsPlayEnabled(true).unwrap();
    ours.SetIsPauseEnabled(true).unwrap();
    let about = ours.DisplayUpdater().unwrap();
    about.SetType(MediaPlaybackType::Music).unwrap();
    let properties = about.MusicProperties().unwrap();
    properties
        .SetTitle(&HSTRING::from("A silent test"))
        .unwrap();
    about.Update().unwrap();
    ours.SetPlaybackStatus(MediaPlaybackStatus::Playing)
        .unwrap();
    let time = SystemMediaTransportControlsTimelineProperties::new().unwrap();
    time.SetStartTime(span(0)).unwrap();
    time.SetEndTime(span(200)).unwrap();
    time.SetPosition(span(65)).unwrap();
    ours.UpdateTimelineProperties(&time).unwrap();

    // Windows may keep the other one in front. Then ours is a few steps away.
    let mut now = last().or(before.clone());
    let mut seen = vec![title(&now)];
    for _ in 0..4 {
        if title(&now).as_deref() == Some("A silent test") {
            break;
        }
        media.step(1);
        now = last().or(now);
        seen.push(title(&now));
    }
    println!("{} seen on the way", seen.len());
    let shown = now.filter(|p| p.title == "A silent test").expect("ours");
    let line = shown.timeline.expect("its time");
    assert_eq!(line.end, 200.0);
    let at = line.position(ticks(), shown.playing);
    assert!(
        shown.playing && (65.0..80.0).contains(&at),
        "it's at {at} of {line:?}"
    );

    // Paused without a word about the time, it stays where it was.
    ours.SetPlaybackStatus(MediaPlaybackStatus::Paused).unwrap();
    let paused = last().expect("it paused");
    assert_eq!(
        (paused.title.as_str(), paused.playing),
        ("A silent test", false)
    );
    let line = paused.timeline.unwrap();
    let stood = line.position(ticks(), false);
    assert!(
        (at..at + 5.0).contains(&stood),
        "it was at {at} and is at {stood}"
    );
    assert_eq!(line.position(ticks() + 100_000_000, false), stood);

    // On to another one, if there is any, and gone when it's gone.
    if title(&before).is_some_and(|title| !title.is_empty()) {
        media.step(1);
        let other = last();
        assert_ne!(title(&other).as_deref(), Some("A silent test"));
        assert!(other.is_some());
        media.step(-1);
        assert_eq!(title(&last()).as_deref(), Some("A silent test"));
    } else {
        println!("no other player, so there was nothing to step to");
    }
    ours.SetIsEnabled(false).unwrap();
    unsafe { DestroyWindow(window) }.unwrap();
    assert_ne!(title(&last()).as_deref(), Some("A silent test"));
}
