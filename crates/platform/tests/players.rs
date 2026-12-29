//! All players at once, with a silent one of our own. Only that one is told to do anything.

use quartz_platform::{
    media::Command,
    sessions::{Player, Sessions},
};
use std::{sync::mpsc, time::Duration};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::*,
    Win32::{System::WinRT::ISystemMediaTransportControlsInterop, UI::WindowsAndMessaging::*},
};
use windows_core::{HSTRING, factory, w};

/// Shows up beside the real players for a moment, so it only runs when asked for:
/// `cargo test -p quartz-platform --test players -- --ignored --nocapture`
#[test]
#[ignore = "adds a player to Windows' own list"]
fn a_player_is_told_what_is_meant_for_it() {
    let window = unsafe {
        let (none, style) = (WINDOW_EX_STYLE::default(), WS_OVERLAPPED);
        CreateWindowExW(
            none,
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
    ours.SetIsNextEnabled(true).unwrap();
    let about = ours.DisplayUpdater().unwrap();
    about.SetType(MediaPlaybackType::Music).unwrap();
    let properties = about.MusicProperties().unwrap();
    properties
        .SetTitle(&HSTRING::from("A silent test"))
        .unwrap();
    properties
        .SetAlbumTitle(&HSTRING::from("An album"))
        .unwrap();
    about.Update().unwrap();
    ours.SetPlaybackStatus(MediaPlaybackStatus::Paused).unwrap();
    let time = SystemMediaTransportControlsTimelineProperties::new().unwrap();
    let span = |seconds: i64| TimeSpan {
        Duration: seconds * 10_000_000,
    };
    time.SetEndTime(span(200)).unwrap();
    time.SetMaxSeekTime(span(200)).unwrap();
    time.SetPosition(span(65)).unwrap();
    ours.UpdateTimelineProperties(&time).unwrap();
    let (heard, told) = mpsc::channel();
    let button = heard.clone();
    ours.ButtonPressed(&TypedEventHandler::<
        _,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, event| {
        _ = button.send(format!("{:?}", event.unwrap().Button()?.0));
        Ok(())
    }))
    .unwrap();
    ours.PlaybackPositionChangeRequested(&TypedEventHandler::<
        _,
        PlaybackPositionChangeRequestedEventArgs,
    >::new(move |_, event| {
        let to = event.unwrap().RequestedPlaybackPosition()?.Duration;
        _ = heard.send(format!("{} s", to / 10_000_000));
        Ok(())
    }))
    .unwrap();

    let (tx, rx) = mpsc::channel::<Vec<Player>>();
    let sessions = Sessions::start(move |all| _ = tx.send(all), |text| println!("{text}"));
    let mut last = None;
    while let Ok(all) = rx.recv_timeout(Duration::from_millis(700)) {
        last = all
            .into_iter()
            .find(|one| one.playing.title == "A silent test");
    }
    let player = last.expect("ours among them");
    println!("{}: seek {}", player.id, player.seek);
    assert_eq!(
        (player.album.as_str(), player.playing.playing),
        ("An album", false)
    );
    assert!(player.next && !player.previous && player.seek);

    // What's pressed is numbered by Windows: play is 0 and next 6.
    let hear = || {
        told.recv_timeout(Duration::from_secs(3))
            .unwrap_or_default()
    };
    sessions.send(&player.id, Command::Next);
    assert_eq!(
        hear(),
        (SystemMediaTransportControlsButton::Next.0).to_string()
    );
    sessions.send(&player.id, Command::Toggle);
    assert_eq!(
        hear(),
        (SystemMediaTransportControlsButton::Play.0).to_string()
    );
    sessions.seek(&player.id, 120.0);
    assert_eq!(hear(), "120 s");
    drop(sessions);
    ours.SetIsEnabled(false).unwrap();
    unsafe { DestroyWindow(window) }.unwrap();
}
