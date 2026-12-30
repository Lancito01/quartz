//! Talks to a Philips Hue bridge on the home network: finds it, gets a key from it, reads and switches its lights, and hears
//! when something changes there. One thread asks, which sleeps until it's told to, and one waits for the bridge to speak.

use super::sheet::{self as hue, Change, Light, Target};
use quartz_widget::net::{Net, Request};
use std::{
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

/// Where it is and what it knows us by.
#[derive(Clone, PartialEq)]
pub struct Bridge {
    pub address: String,
    pub key: String,
}

pub enum Ask {
    Read,
    /// With how many changes have been asked for, this one counted.
    Change(Target, Change, u64),
    /// Whether to look every few seconds, as while the flyout is open, for a bridge that says nothing by itself.
    Watch(bool),
}

/// All lights, or why they couldn't be had, and how many changes had been taken when they were asked for.
pub type Answer = (u64, Result<Vec<Light>, String>);

/// Where an address at home is on the web, with a port if it isn't the usual one. Nothing else gets the key.
pub fn base(address: &str) -> Result<String, String> {
    let (name, port) = match address.rsplit_once(':') {
        Some((name, port)) => (name, port.parse().map_err(|_| "not an address")?),
        None => (address, 443u16),
    };
    let ip: Option<Ipv4Addr> = name.parse().ok();
    let home = ip.is_some_and(|ip| ip.is_private() || ip.is_link_local() || ip.is_loopback());
    if !home && !name.ends_with(".local") && name != "localhost" {
        return Err("The address isn't one on your network".into());
    }
    // A stand-in on this PC speaks without a certificate.
    let scheme = if ip.is_some_and(|ip| ip.is_loopback()) {
        "http"
    } else {
        "https"
    };
    Ok(format!("{scheme}://{name}:{port}"))
}

fn ask(
    net: &dyn Net,
    address: &str,
    method: &str,
    path: &str,
    body: &str,
) -> Result<String, String> {
    let request = Request {
        method: method.into(),
        body: body.into(),
        own_certificate: true,
        ..Request::get(base(address)? + path)
    };
    let answer = net
        .http(&request)
        .map_err(|_| "The bridge doesn't answer")?;
    if answer.status != 200 {
        return Err(format!("The bridge answered with {}", answer.status));
    }
    Ok(String::from_utf8_lossy(&answer.body).into_owned())
}

fn read(net: &dyn Net, bridge: &Bridge) -> Result<Vec<Light>, String> {
    let path = format!("/api/{}/lights", bridge.key);
    hue::lights(&ask(net, &bridge.address, "GET", &path, "")?)
}

/// Asks for a key, which the bridge gives only for a while after its button was pressed. `None` until then.
pub fn pair(net: &dyn Net, address: &str) -> Result<Option<String>, String> {
    hue::paired(&ask(
        net,
        address,
        "POST",
        "/api",
        r#"{"devicetype":"quartz#pc"}"#,
    )?)
}

pub struct Hue {
    ask: Sender<Ask>,
    stop: Arc<AtomicBool>,
}

impl Hue {
    pub fn start(
        net: Arc<dyn Net>,
        bridge: Bridge,
        told: impl Fn(Answer) + Send + 'static,
    ) -> Self {
        let (ask, asked) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (listener, again, stopped) = (bridge.clone(), ask.clone(), stop.clone());
        let listening = net.clone();
        thread::spawn(move || listen(&*listening, &listener, &again, &stopped));
        thread::spawn(move || run(&*net, &bridge, &asked, told));
        _ = ask.send(Ask::Read);
        Self { ask, stop }
    }

    pub fn send(&self, ask: Ask) {
        _ = self.ask.send(ask);
    }
}

impl Drop for Hue {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // The listener holds a sender until it hears something or gives up, so this only stops the looking.
        _ = self.ask.send(Ask::Watch(false));
    }
}

/// How often it looks while it's watched.
const WATCHING: Duration = Duration::from_secs(3);
/// How long the bridge takes to say what a change has done.
const SETTLES: Duration = Duration::from_millis(600);

/// Only the last of each kind of change to the same lights counts, as a dragged slider asks far more often than the bridge can
/// take.
pub fn merge(changes: &mut Vec<(Target, Change)>, of: Target, change: Change) {
    changes.retain(|(other, earlier)| {
        *other != of || std::mem::discriminant(earlier) != std::mem::discriminant(&change)
    });
    changes.push((of, change));
}

fn run(net: &dyn Net, bridge: &Bridge, asked: &Receiver<Ask>, told: impl Fn(Answer)) {
    let (mut watched, mut look) = (false, None::<Instant>);
    let mut changes = Vec::new();
    let mut seen = 0;
    // Not before then, or the answer would be from before the last change.
    let mut settled = Instant::now();
    loop {
        let wait = look.map(|at| at.saturating_duration_since(Instant::now()));
        let next = if !changes.is_empty() {
            asked.try_recv().ok()
        } else {
            match wait {
                Some(wait) => match asked.recv_timeout(wait) {
                    Ok(ask) => Some(ask),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match asked.recv() {
                    Ok(ask) => Some(ask),
                    Err(_) => return,
                },
            }
        };
        match next {
            Some(Ask::Read) => look = Some(Instant::now().max(settled)),
            Some(Ask::Change(of, change, number)) => {
                seen = number;
                merge(&mut changes, of, change);
            }
            Some(Ask::Watch(on)) => {
                watched = on;
                look = on.then(Instant::now).or(look);
            }
            None if !changes.is_empty() => {
                let (of, change) = changes.remove(0);
                let path = match &of {
                    Some(id) => format!("/api/{}/lights/{id}/state", bridge.key),
                    None => format!("/api/{}/groups/0/action", bridge.key),
                };
                // One that fails shows as it really is with the next look.
                _ = ask(net, &bridge.address, "PUT", &path, &hue::body(change));
                // It takes about 10 changes of a light a second, and 1 of all of them.
                thread::sleep(Duration::from_millis(if of.is_some() { 100 } else { 500 }));
                settled = Instant::now() + SETTLES;
                look = Some(settled);
            }
            None => {
                told((seen, read(net, bridge)));
                look = watched.then(|| Instant::now() + WATCHING);
            }
        }
    }
}

/// The bridge sends a line for each change on one request that stays open, so nothing has to be asked while nothing happens.
fn listen(net: &dyn Net, bridge: &Bridge, ask: &Sender<Ask>, stop: &AtomicBool) {
    let Ok(base) = base(&bridge.address) else {
        return;
    };
    let request = Request {
        headers: format!(
            "hue-application-key: {}\r\nAccept: text/event-stream",
            bridge.key
        ),
        own_certificate: true,
        ..Request::get(base + "/eventstream/clip/v2")
    };
    let mut pause = Duration::from_secs(30);
    while !stop.load(Ordering::Relaxed) {
        // It says nothing for as long as nothing changes.
        let patience = Duration::from_secs(600);
        let heard = net.open(&request, patience).and_then(|(status, answer)| {
            let mut part = [0u8; 4096];
            while status == 200 && !stop.load(Ordering::Relaxed) {
                let length = answer.recv(&mut part, patience)?;
                if length == 0 {
                    break;
                }
                pause = Duration::from_secs(30);
                if part[..length].windows(5).any(|word| word == b"data:")
                    && ask.send(Ask::Read).is_err()
                {
                    break;
                }
            }
            Ok(status)
        });
        // One that has no such thing isn't asked again and again.
        if matches!(heard, Ok(404)) {
            return;
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_secs(600));
    }
}
