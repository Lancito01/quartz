//! What calendars are read from.

use crate::widgets::clock::code::agenda::*;
use quartz_widget::{Day, given::sources};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

fn calendar(title: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261228T090000\nSUMMARY:{title}\nEND:VEVENT\nEND:VCALENDAR\n"
    )
}

#[test]
fn files_and_servers_are_read_and_a_failure_keeps_what_there_was() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // More than any other answer may be.
    let long = calendar(&"x".repeat(400_000));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut stream, mut asked) = (stream.unwrap(), [0; 2048]);
            let size = stream.read(&mut asked).unwrap();
            let asked = String::from_utf8_lossy(&asked[..size]);
            let (status, body) = match asked.starts_with("GET /secret.ics ") {
                true => ("200 OK", long.as_str()),
                false => ("404 Not Found", ""),
            };
            let length = body.len();
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            );
            _ = stream.write_all((head + body).as_bytes());
        }
    });
    let path = std::env::temp_dir().join(format!("quartz-agenda-{}.ics", std::process::id()));
    std::fs::write(&path, calendar("From a file")).unwrap();
    let (tx, rx) = mpsc::channel();
    let agendas = Agendas::start(move |agenda| _ = tx.send(agenda));
    let next = || rx.recv_timeout(Duration::from_secs(20)).unwrap();
    let look = |given: &str| agendas.look(Some((sources(given).unwrap(), true)));
    let titles = |agenda: &Agenda| -> Vec<String> {
        let day = Day::new(2026, 12, 28);
        let all = agenda
            .feeds
            .iter()
            .flat_map(|feed| feed.between(day, day, &|at| at));
        all.map(|entry| entry.title.chars().take(11).collect())
            .collect()
    };
    let file = path.to_str().unwrap();
    look(&format!("{file}; http://localhost:{port}/secret.ics"));
    let both = next();
    assert_eq!(titles(&both), ["From a file", "xxxxxxxxxxx"]);
    assert_eq!(both.trouble, None);
    // Again at once from what it has, and later from what's in the file by then.
    look(file);
    assert_eq!(titles(&next()), ["From a file"]);
    std::fs::write(&path, calendar("Another one")).unwrap();
    assert_eq!(titles(&next()), ["Another one"]);
    std::fs::write(&path, "nothing").unwrap();
    let wrong = next();
    assert_eq!(titles(&wrong), ["Another one"]);
    let name = path.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        wrong.trouble.unwrap(),
        format!("{name}: it isn't a calendar")
    );
    // Its path isn't told.
    look(&format!("http://localhost:{port}/other.ics"));
    let trouble = next().trouble.unwrap();
    assert_eq!(trouble, "localhost: it answers 404");
    agendas.look(None);
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    std::fs::remove_file(path).unwrap();
}
