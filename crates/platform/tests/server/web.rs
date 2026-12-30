//! A stand-in for the weather services, for tests.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Shared {
    /// The first line and the headers of everything that was asked.
    asked: Vec<String>,
    /// What to answer to paths that start like this.
    answers: Vec<(String, u16, String)>,
    /// How long before anything is answered.
    held: std::time::Duration,
}

#[derive(Clone)]
pub struct Web {
    pub port: u16,
    shared: Arc<Mutex<Shared>>,
}

impl Web {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let web = Self {
            port: listener.local_addr().unwrap().port(),
            shared: Arc::default(),
        };
        let shared = web.shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let (mut text, mut part) = (String::new(), [0; 1024]);
                while !text.contains("\r\n\r\n") {
                    match stream.read(&mut part) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => text += &String::from_utf8_lossy(&part[..count]),
                    }
                }
                let path = text.split(' ').nth(1).unwrap_or_default().to_owned();
                let mut shared = shared.lock().unwrap();
                let answer = shared.answers.iter().find(|a| path.starts_with(&a.0));
                let (status, body) = answer.map_or((404, String::new()), |a| (a.1, a.2.clone()));
                shared.asked.push(text);
                let held = shared.held;
                drop(shared);
                std::thread::sleep(held);
                _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        web
    }

    /// From now on, this is the answer to paths that start like that.
    pub fn answer(&self, path: &str, status: u16, body: &str) {
        let mut shared = self.shared.lock().unwrap();
        shared.answers.retain(|answer| answer.0 != path);
        shared.answers.push((path.into(), status, body.into()));
    }

    /// From now on, answers come only after this long.
    #[allow(dead_code)] // Not every test that has this server holds it.
    pub fn hold(&self, held: std::time::Duration) {
        self.shared.lock().unwrap().held = held;
    }

    pub fn asked(&self) -> Vec<String> {
        self.shared.lock().unwrap().asked.clone()
    }

    /// Only the paths, up to what's asked about.
    pub fn paths(&self) -> Vec<String> {
        let asked = self.asked();
        let path = |text: &String| text.split(' ').nth(1).unwrap_or_default().to_owned();
        asked.iter().map(path).collect()
    }
}

pub fn weather(celsius: f32, code: u32, day: bool) -> String {
    format!(
        r#"{{"current":{{"interval":900,"temperature_2m":{celsius},"weather_code":{code},"is_day":{}}}}}"#,
        u8::from(day)
    )
}

pub const OSLO: &str = r#"{"results":[{"name":"Oslo","latitude":59.91273,"longitude":10.74609,"country":"Norway","country_code":"NO","admin1":"Oslo"}]}"#;
