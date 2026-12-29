use quartz_core::{
    glaze::{self, Message, Mode, Monitor},
    tiling::engine::{Engine, Setup},
    ws::{self, Decoder, Frame},
};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    os::windows::io::AsRawSocket,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::{
    Networking::WinSock::{POLLRDNORM, SOCKET, WSAPOLLFD, WSAPoll},
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

/// Where GlazeWM listens.
const PORT: u16 = 6123;
/// How long a command can take.
const ANSWER: Duration = Duration::from_secs(2);
/// How often to look whether a window is still being dragged, which no event says.
const DRAG: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(2);
const RETRY_MAX: Duration = Duration::from_secs(15);

pub enum Update {
    Monitors(Vec<Monitor>),
    /// The modes that are on, without the one that's only a key.
    Modes(Vec<Mode>),
    /// Whether it leaves windows alone.
    Paused(bool),
    /// Someone pressed the key that switches click-through in neosoft.
    ClickThrough,
    /// Whether this GlazeWM can say when a window is resized, once each connection.
    Sizes(bool),
    /// It can't be reached, said once each time.
    Gone(String),
    /// Something for the log.
    Note(String),
}

/// Which GlazeWM to talk to, and whether its windows may be tiled. Only `decide` makes one, so that no test can ever move
/// the windows of whoever runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Where {
    port: u16,
    may_tile: bool,
}

impl Where {
    /// `given` is the port someone asked for. A test has to give one, and not the real one's.
    pub fn decide(given: Option<&str>, test: bool) -> Self {
        let given = given.and_then(|port| port.trim().parse().ok());
        let given = given.filter(|port| *port != 0);
        Self {
            port: given.unwrap_or(PORT),
            may_tile: !test || given.is_some_and(|port| port != PORT),
        }
    }

    pub fn from_env() -> Self {
        let set = |name| std::env::var_os(name).is_some();
        let test = cfg!(test) || set("QUARTZ_HOME") || set("QUARTZ_PRETEND");
        Self::decide(std::env::var("QUARTZ_GLAZEWM_PORT").ok().as_deref(), test)
    }
}

#[derive(Default)]
struct Shared {
    stream: Option<TcpStream>,
    tiler: Engine,
    /// Whether this connection was asked to say when a window is resized.
    hears_sizes: bool,
    /// Whether it still has to answer if it can.
    asks_sizes: bool,
}

impl Shared {
    /// Without a connection it's dropped, as doing it later would surprise.
    fn send(&mut self, frame: &[u8]) -> std::io::Result<()> {
        self.stream
            .as_mut()
            .map_or(Ok(()), |stream| stream.write_all(frame))
    }

    /// Asks for what the tiler needs now.
    fn wake(&mut self) -> std::io::Result<()> {
        if self.stream.is_none() {
            return Ok(());
        }
        if self.tiler.is_live() && !self.hears_sizes {
            self.hears_sizes = true;
            self.send(&ws::text(glaze::SUBSCRIBE_SIZES))?;
        }
        if self.tiler.wants() {
            self.tiler.asked();
            self.send(&ws::text(glaze::QUERY))?;
        }
        Ok(())
    }
}

/// A connection to GlazeWM that comes back by itself.
#[derive(Clone)]
pub struct Glaze {
    shared: Arc<Mutex<Shared>>,
    may_tile: bool,
}

impl Glaze {
    /// Calls `report` with the monitors when they change, and with what else happens.
    pub fn start(at: Where, report: impl Fn(Update) + Send + 'static) -> Self {
        let glaze = Self {
            shared: Arc::default(),
            may_tile: at.may_tile,
        };
        let shared = glaze.shared.clone();
        std::thread::Builder::new()
            .name("glazewm".into())
            .stack_size(512 << 10)
            .spawn(move || {
                let mut wait = RETRY;
                let mut told = false;
                loop {
                    let mut connected = false;
                    let error = run(at.port, &shared, &mut |update| {
                        connected = true;
                        report(update);
                    });
                    shared.lock().unwrap().stream = None;
                    if connected || !told {
                        report(Update::Gone(error));
                    }
                    told = true;
                    wait = if connected {
                        RETRY
                    } else {
                        (wait * 2).min(RETRY_MAX)
                    };
                    std::thread::sleep(wait);
                }
            })
            .expect("a thread can be started");
        glaze
    }

    /// Sends a command. Without a connection it's dropped.
    pub fn send(&self, message: &str) {
        let _ = self.shared.lock().unwrap().send(&ws::text(message));
    }

    /// Keeps the windows in their layouts from now on, or leaves them alone. Gives whether it may, which a test only does
    /// with a stand-in for GlazeWM. This is the only way to turn it on.
    pub fn tile(&self, setup: Option<Setup>) -> bool {
        let refused = setup.is_some() && !self.may_tile;
        let mut shared = self.shared.lock().unwrap();
        shared.tiler.set(setup.filter(|_| self.may_tile));
        let _ = shared.wake();
        !refused
    }

    /// Puts the windows of a workspace back in their layout, by its id.
    pub fn reset(&self, workspace: &str) {
        let mut shared = self.shared.lock().unwrap();
        shared.tiler.reset(workspace);
        let _ = shared.wake();
    }

    /// Whether windows of a workspace were moved by hand, so that its layout waits for a reset.
    pub fn is_by_hand(&self, workspace: &str) -> bool {
        self.shared.lock().unwrap().tiler.is_by_hand(workspace)
    }
}

/// Whether a window of ours has the focus, which GlazeWM doesn't know of and shouldn't take away.
fn is_ours_in_front() -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process)) };
    process == std::process::id()
}

/// Whether there's something to read within this time. A read that's cut short can lose what was arriving.
fn is_readable(stream: &TcpStream, within: Duration) -> std::io::Result<bool> {
    let mut asked = [WSAPOLLFD {
        fd: SOCKET(stream.as_raw_socket() as usize),
        events: POLLRDNORM,
        revents: Default::default(),
    }];
    match unsafe { WSAPoll(asked.as_mut_ptr(), 1, within.as_millis() as i32) } {
        0 => Ok(false),
        // Whatever is wrong with it, reading says so.
        count if count > 0 => Ok(true),
        _ => Err(std::io::Error::last_os_error()),
    }
}

fn run(port: u16, shared: &Mutex<Shared>, report: &mut dyn FnMut(Update)) -> String {
    match talk(port, shared, report) {
        Ok(()) => "GlazeWM closed the connection".into(),
        Err(error) => error.to_string(),
    }
}

fn talk(
    port: u16,
    shared: &Mutex<Shared>,
    report: &mut dyn FnMut(Update),
) -> Result<(), Box<dyn std::error::Error>> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))?;
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(ws::handshake(&address.to_string()).as_bytes())?;

    let mut bytes = vec![0; 16 << 10];
    let mut answer = Vec::new();
    let mut decoder = Decoder::default();
    loop {
        let count = stream.read(&mut bytes)?;
        if count == 0 {
            return Ok(());
        }
        answer.extend(&bytes[..count]);
        if let Some(end) = ws::handshake_end(&answer) {
            decoder.push(&answer[end?..]);
            break;
        }
        if answer.len() > 16 << 10 {
            return Err("the answer to the handshake is too long".into());
        }
    }
    drop(answer);
    // From here on it only speaks when something happens.
    stream.set_read_timeout(None)?;
    let started = Instant::now();
    let send = |frame: Vec<u8>| shared.lock().unwrap().send(&frame);
    {
        let mut shared = shared.lock().unwrap();
        shared.stream = Some(stream.try_clone()?);
        (shared.hears_sizes, shared.asks_sizes) = (false, true);
        shared.tiler.restart();
        // The last one only to see whether it's refused, whatever is set.
        for question in [
            glaze::SUBSCRIBE,
            glaze::QUERY_MODES,
            glaze::QUERY_PAUSED,
            glaze::SUBSCRIBE_SIZES,
        ] {
            shared.send(&ws::text(question))?;
        }
        shared.tiler.asked();
        shared.send(&ws::text(glaze::QUERY))?;
        shared.wake()?;
    }

    // One question at a time: whatever happens before the answer asks once more after it.
    let (mut asked, mut stale) = (true, false);
    let mut last = Vec::new();
    let mut sent = started;
    // None before the first answer, as a mode that was on already isn't a key that was pressed.
    let mut before: Option<Vec<Mode>> = None;
    loop {
        while let Some(frame) = decoder.next()? {
            let text = match frame {
                Frame::Text(text) => text,
                Frame::Ping(payload) => {
                    send(ws::pong(&payload))?;
                    continue;
                }
                Frame::Close => return Ok(()),
            };
            match glaze::parse(&text)? {
                Message::Monitors(monitors) => {
                    asked = false;
                    let mut shared = shared.lock().unwrap();
                    if shared.tiler.is_on() {
                        let may_focus = !is_ours_in_front();
                        shared.tiler.look(&monitors, may_focus, started.elapsed());
                    }
                    drop(shared);
                    if monitors != last {
                        last.clone_from(&monitors);
                        report(Update::Monitors(monitors));
                    }
                }
                Message::Event(event) => stale |= shared.lock().unwrap().tiler.hear(&event),
                Message::Done(asked, error) => {
                    shared.lock().unwrap().tiler.done(&asked, error.as_deref());
                }
                Message::Modes(modes) => {
                    let is_key = |mode: &Mode| mode.name == glaze::CLICK_THROUGH;
                    let through = |modes: &[Mode]| modes.iter().any(is_key);
                    // It turns it on and right off again, so only its start counts.
                    if through(&modes) && before.as_deref().is_some_and(|last| !through(last)) {
                        report(Update::ClickThrough);
                    }
                    let others = |modes: &[Mode]| -> Vec<Mode> {
                        let others = modes.iter().filter(|mode| !is_key(mode));
                        others.cloned().collect()
                    };
                    let shown = others(&modes);
                    if shown != before.as_deref().map(others).unwrap_or_default() {
                        report(Update::Modes(shown));
                    }
                    before = Some(modes);
                }
                Message::Paused(paused) => {
                    shared.lock().unwrap().tiler.pause(paused);
                    report(Update::Paused(paused));
                }
                Message::Sizes(id) => {
                    let mut shared = shared.lock().unwrap();
                    // The tiler's own is another one, and stays.
                    if std::mem::take(&mut shared.asks_sizes) {
                        if let Some(end) = id.as_deref().and_then(glaze::unsubscribe) {
                            shared.send(&ws::text(&end))?;
                        }
                        drop(shared);
                        report(Update::Sizes(id.is_some()));
                    }
                }
                Message::Failed(_) | Message::Other => {}
            }
            act(shared, &mut asked, &mut stale, &mut sent, report)?;
        }
        let wait = {
            let tiler = &shared.lock().unwrap().tiler;
            match (tiler.is_busy(), tiler.is_held()) {
                (true, _) => Some(ANSWER.saturating_sub(sent.elapsed())),
                (_, true) => Some(DRAG),
                _ => None,
            }
        };
        if let Some(wait) = wait
            && (wait.is_zero() || !is_readable(&stream, wait)?)
        {
            let mut there = shared.lock().unwrap();
            if there.tiler.is_busy() {
                there.tiler.give_up_waiting();
            } else {
                there.tiler.stir();
            }
            drop(there);
            act(shared, &mut asked, &mut stale, &mut sent, report)?;
            continue;
        }
        let count = stream.read(&mut bytes)?;
        if count == 0 {
            return Ok(());
        }
        decoder.push(&bytes[..count]);
    }
}

/// Sends the tiler's next command, or asks how things are now if anyone wants to know. Not in the middle of its commands,
/// as each of them changes that.
fn act(
    shared: &Mutex<Shared>,
    asked: &mut bool,
    stale: &mut bool,
    sent: &mut Instant,
    report: &mut dyn FnMut(Update),
) -> std::io::Result<()> {
    let mut shared = shared.lock().unwrap();
    if let Some(command) = shared.tiler.next() {
        shared.send(&ws::text(&command))?;
        *sent = Instant::now();
    }
    if !*asked && !shared.tiler.is_busy() && (*stale || shared.tiler.wants()) {
        (*asked, *stale) = (true, false);
        shared.tiler.asked();
        shared.send(&ws::text(glaze::QUERY))?;
    }
    let notes = shared.tiler.notes();
    drop(shared);
    notes
        .into_iter()
        .for_each(|note| report(Update::Note(note)));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_only_tiles_a_stand_in() {
        let may = |given, test| Where::decide(given, test).may_tile;
        for real in [
            None,
            Some(""),
            Some("0"),
            Some("x"),
            Some("99999"),
            Some("6123"),
            Some(" 6123 "),
        ] {
            assert!(!may(real, true), "{real:?}");
            assert_eq!(Where::decide(real, true).port, PORT);
        }
        assert!(may(Some("50123"), true) && may(None, false) && may(Some("6123"), false));
        // This is a test itself, and whoever runs it may have a real one.
        let dead = Where {
            port: 1,
            may_tile: false,
        };
        let glaze = Glaze::start(dead, |_| {});
        let setup = Setup {
            tiling: Default::default(),
            live: false,
        };
        assert!(!glaze.tile(Some(setup)) && glaze.tile(None));
        assert!(!glaze.shared.lock().unwrap().tiler.is_on());
    }
}
