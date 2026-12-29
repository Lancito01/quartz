//! The client against a small stand-in for GlazeWM's IPC server.

mod server;

use quartz_platform::glaze::{Glaze, Update, Where};
use server::{Client, WAIT, event, modes, monitors, paused, sizes};
use std::{net::TcpListener, sync::mpsc};

#[test]
fn follows_events_sends_commands_and_reconnects() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (tx, rx) = mpsc::channel();
    let port = listener.local_addr().unwrap().port().to_string();
    let glaze = Glaze::start(Where::decide(Some(&port), true), move |update| {
        drop(tx.send(update))
    });
    let name = |rx: &mpsc::Receiver<Update>| match rx.recv_timeout(WAIT).unwrap() {
        Update::Monitors(monitors) => monitors[0].workspaces[0].name.clone(),
        _ => panic!("the monitors were next"),
    };

    let mut client = Client::accept(&listener);
    assert!(client.next().starts_with("sub -e focus_changed "));
    assert_eq!(client.next(), "query binding-modes");
    assert_eq!(client.next(), "query paused");
    assert_eq!(client.next(), "sub -e window_resized");
    assert_eq!(client.next(), "query monitors");
    // It was only to see whether it can, so it ends right away.
    client.send(&sizes(true));
    let sizes_known = |rx: &mpsc::Receiver<Update>| match rx.recv_timeout(WAIT).unwrap() {
        Update::Sizes(known) => known,
        _ => panic!("that was next"),
    };
    assert!(sizes_known(&rx));
    assert_eq!(client.next(), "unsub --id 5-a");
    // One that's on already is no key that was pressed.
    client.send(&modes(&["ct"]));

    // Several events before the answer make one more question, not several.
    client.send(&event().repeat(3));
    client.send(&monitors("D", &["1"], "1"));
    assert_eq!(name(&rx), "1");
    assert_eq!(client.next(), "query monitors");
    // The same answer isn't reported again, and the next thing the server hears is the command.
    client.send(&monitors("D", &["1"], "1"));
    client.send(&event());
    assert_eq!(client.next(), "query monitors");
    client.send(&monitors("D", &["2"], "2"));
    assert_eq!(name(&rx), "2");
    glaze.send("command focus --workspace 3");
    assert_eq!(client.next(), "command focus --workspace 3");

    // One press of the key is two events, and holding a mode is one press.
    for names in [
        &[][..],
        &["ct"],
        &[],
        &["resize"],
        &["resize", "ct"],
        &["ct"],
        &[],
    ] {
        client.send(&modes(names));
    }
    client.send(&paused(true));
    let heard = || match rx.recv_timeout(WAIT).unwrap() {
        Update::ClickThrough => "key".into(),
        Update::Modes(modes) => modes.iter().map(|mode| mode.label()).collect(),
        Update::Paused(paused) => format!("{paused}"),
        _ => panic!("nothing else happened"),
    };
    let all: Vec<String> = (0..5).map(|_| heard()).collect();
    assert_eq!(all, ["key", "resize", "key", "", "true"]);

    drop(client);
    assert!(matches!(rx.recv_timeout(WAIT).unwrap(), Update::Gone(_)));
    glaze.send("dropped");
    let mut client = Client::accept(&listener);
    client.greet();
    // Another GlazeWM may be there now.
    client.send(&sizes(false));
    assert!(!sizes_known(&rx));
    client.send(&monitors("D", &["4"], "4"));
    assert_eq!(name(&rx), "4");
}
