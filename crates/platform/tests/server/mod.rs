//! A stand-in for GlazeWM, for tests.

use quartz_core::ws::{Decoder, Frame};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

pub const WAIT: Duration = Duration::from_secs(8);

/// An unmasked frame, as a server sends it.
pub fn frame(text: &str) -> Vec<u8> {
    let mut bytes = vec![0x81, 126];
    bytes.extend((text.len() as u16).to_be_bytes());
    bytes.extend(text.as_bytes());
    bytes
}

#[allow(dead_code)]
pub fn event() -> Vec<u8> {
    frame(r#"{"messageType":"event_subscription","data":{"eventType":"focus_changed"}}"#)
}

/// Which modes are on now.
#[allow(dead_code)]
pub fn modes(names: &[&str]) -> Vec<u8> {
    let modes: Vec<String> = names
        .iter()
        .map(|name| format!(r#"{{"name":"{name}","displayName":null,"keybindings":[]}}"#))
        .collect();
    frame(&format!(
        r#"{{"messageType":"event_subscription","data":{{"eventType":"binding_modes_changed","newBindingModes":[{}]}}}}"#,
        modes.join(",")
    ))
}

/// One monitor with these workspaces, of which one is shown.
pub fn monitors(device: &str, names: &[&str], shown: &str) -> Vec<u8> {
    on_monitors(&[(device, names, shown)])
}

/// Several, each with its name, its workspaces and the shown one.
pub fn on_monitors(all: &[(&str, &[&str], &str)]) -> Vec<u8> {
    let monitor = |(device, names, shown): &(&str, &[&str], &str)| {
        let workspaces: Vec<String> = names
            .iter()
            .map(|name| {
                let on = name == shown;
                format!(r#"{{"id":"id-{name}","name":"{name}","displayName":null,"isDisplayed":{on},"hasFocus":{on},"children":[]}}"#)
            })
            .collect();
        format!(
            r#"{{"deviceName":"{}","children":[{}]}}"#,
            device.replace('\\', r"\\"),
            workspaces.join(",")
        )
    };
    let monitors: Vec<String> = all.iter().map(monitor).collect();
    frame(&format!(
        r#"{{"messageType":"client_response","clientMessage":"query monitors","error":null,"success":true,
           "data":{{"monitors":[{}]}}}}"#,
        monitors.join(",")
    ))
}

pub struct Client {
    stream: TcpStream,
    decoder: Decoder,
}

/// What an answer says, which is all of a workspace's children.
#[allow(dead_code)]
pub fn window(id: &str, handle: isize, focused: bool) -> String {
    format!(
        r#"{{"type":"window","id":"{id}","handle":{handle},"hasFocus":{focused},"processName":"x"}}"#
    )
}

/// Whether it can say when a window is resized, as GlazeWM answers with and without that event.
#[allow(dead_code)]
pub fn sizes(known: bool) -> Vec<u8> {
    let (data, error) = if known {
        (r#"{"subscriptionId":"5-a"}"#, "null")
    } else {
        ("null", r#""error: invalid value 'window_resized'""#)
    };
    frame(&format!(
        r#"{{"messageType":"client_response","clientMessage":"sub -e window_resized","data":{data},"error":{error},"success":{known}}}"#
    ))
}

/// Whether windows are left alone.
#[allow(dead_code)]
pub fn paused(on: bool) -> Vec<u8> {
    frame(&format!(
        r#"{{"messageType":"event_subscription","data":{{"eventType":"pause_changed","isPaused":{on}}}}}"#
    ))
}

/// One monitor whose first workspace is shown and has these windows, going this way.
#[allow(dead_code)]
pub fn with_windows(device: &str, direction: &str, windows: &[String]) -> Vec<u8> {
    let workspace = |name: &str, on: bool, windows: &str| {
        format!(
            r#"{{"id":"id-{name}","name":"{name}","displayName":null,"isDisplayed":{on},"hasFocus":{on},"tilingDirection":"{direction}","children":[{windows}]}}"#
        )
    };
    frame(&format!(
        r#"{{"messageType":"client_response","clientMessage":"query monitors","error":null,"success":true,
           "data":{{"monitors":[{{"deviceName":"{}","children":[{},{}]}}]}}}}"#,
        device.replace('\\', r"\\"),
        workspace("1", true, &windows.join(",")),
        workspace("2", false, "")
    ))
}

impl Client {
    /// Takes in what a new connection asks, up to the monitors.
    #[allow(dead_code)]
    pub fn greet(&mut self) {
        while self.next() != "query monitors" {}
    }

    pub fn accept(listener: &TcpListener) -> Self {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        assert!(
            String::from_utf8(request)
                .unwrap()
                .contains("Upgrade: websocket")
        );
        stream
            .write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n")
            .unwrap();
        Self {
            stream,
            decoder: Decoder::default(),
        }
    }

    /// How long it can be quiet before `hear` takes it for gone. Only on this very stream, as a clone keeps its own.
    #[allow(dead_code)]
    pub fn wait_for(&self, time: Duration) {
        self.stream.set_read_timeout(Some(time)).unwrap();
    }

    /// To say something unasked from elsewhere.
    #[allow(dead_code)]
    pub fn writer(&self) -> TcpStream {
        self.stream.try_clone().unwrap()
    }

    pub fn next(&mut self) -> String {
        self.hear()
            .expect("it's still connected, and says something")
    }

    /// None once it's gone, or says nothing for long.
    pub fn hear(&mut self) -> Option<String> {
        loop {
            if let Some(Frame::Text(text)) = self.decoder.next().unwrap() {
                return Some(text);
            }
            let mut bytes = [0; 512];
            let count = self
                .stream
                .read(&mut bytes)
                .ok()
                .filter(|count| *count > 0)?;
            self.decoder.push(&bytes[..count]);
        }
    }

    pub fn send(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).unwrap();
    }
}
