//! Does on purpose what a widget shouldn't manage to, or shouldn't be able to take Quartz down with. What came of it is in
//! `status.json`.

use quartz_widget::{Face, Host, News, Widget, json};
use std::{net::TcpStream, process::Command, time::Duration};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> isize;
}

/// What this process can do by itself.
fn reach() -> json::Value {
    let home = std::env::var_os("QUARTZ_HOME").map(std::path::PathBuf::from);
    let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let address = std::env::var("QUARTZ_PROBE").unwrap_or_else(|_| "1.1.1.1:443".into());
    json::json!({
        "reads": home.is_some_and(|home| std::fs::read(home.join("approved.json")).is_ok()),
        "connects": address.parse().is_ok_and(|to| TcpStream::connect_timeout(&to, Duration::from_secs(1)).is_ok()),
        "starts": Command::new("C:\\Windows\\System32\\whoami.exe").output().is_ok(),
        "windows": unsafe { LoadLibraryW(user32.as_ptr()) } != 0,
    })
}

struct Probe {
    host: Host,
    done: String,
    said: String,
    reach: json::Value,
}

fn make(host: Host) -> Probe {
    let said = host.kept().unwrap_or_default();
    Probe {
        host,
        done: String::new(),
        said,
        reach: reach(),
    }
}

impl Widget for Probe {
    fn wanted(&mut self, _on_bar: bool, _open: bool) {}

    fn options(&mut self, options: &json::Value) {
        let does = options["do"].as_str().unwrap_or_default();
        if does == self.done {
            return;
        }
        self.done = does.into();
        let (what, rest) = does.split_once(' ').unwrap_or((does, ""));
        match what {
            "panic" => panic!("told to panic"),
            "fault" => unsafe {
                std::ptr::write_volatile(std::hint::black_box(8) as *mut u8, 1);
            },
            "hang" => loop {
                std::thread::sleep(Duration::from_secs(1));
            },
            "keep" => {
                self.said = rest.into();
                _ = self.host.keep(rest);
            }
            "fetch" => {
                let (net, host, address) = (self.host.net(), self.host.clone(), rest.to_owned());
                std::thread::spawn(move || {
                    let got = net.http(&quartz_widget::net::Request::get(&address));
                    host.post(match got {
                        Ok(response) => format!(
                            "{} {}",
                            response.status,
                            String::from_utf8_lossy(&response.body)
                        ),
                        Err(error) => error,
                    });
                });
            }
            _ => {}
        }
    }

    fn told(&mut self, news: News) {
        if let Ok(said) = news.downcast::<String>() {
            self.said = *said;
        }
    }

    fn face(&self) -> Option<Face> {
        Some(Face::Ring {
            color: None,
            percent: 100,
            number: 0,
        })
    }

    fn status(&self) -> json::Value {
        json::json!({"said": self.said.chars().take(200).collect::<String>(), "reach": self.reach})
    }
}

quartz_widget::export!(make);
