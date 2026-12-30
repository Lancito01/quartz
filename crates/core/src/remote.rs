//! What passes between Quartz and a widget that isn't built in, what such a widget can ask for, and what Quartz takes from
//! it. All of it is JSON; unknown fields are ignored. Also what any widget, built in or not, does its networking with.

use crate::{
    flyout::{Disc, Look, Role, Sheet, Sign},
    settings::Item,
    tabs::Says,
    track::{Bars, Control},
    widget::{Face, Permission},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

/// From Quartz, to a widget or its host. The widget gets the bytes of `Load` when it's made, and of `Event` and `Reply`
/// after that; `Reply` can come on any thread, while the widget is busy.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Down {
    Load {
        id: u32,
        /// The DLL, where the owner allowed it from.
        path: String,
        name: String,
        /// `false` in a test: nothing of the owner's is to be touched then.
        real: bool,
        kept: Option<String>,
    },
    /// Each with a number that's answered with `Up::Done`. A wake of the widget's own has none.
    Event {
        id: u32,
        #[serde(default)]
        n: u32,
        event: Event,
    },
    Reply {
        id: u32,
        call: u32,
        result: Result<Reply, String>,
    },
    Drop {
        id: u32,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    Options(Value),
    /// Whether it shows on a bar and whether its flyout is open, which is laid out for text of this size.
    Wanted {
        on_bar: bool,
        open: bool,
        rem: f32,
    },
    Middle,
    Wheel(i32),
    Control(Control),
    /// One of its tabs or the words beside them, by its key.
    Tab(String),
    Key(String),
    Act {
        does: String,
        middle: bool,
    },
    Slide {
        does: String,
        value: f32,
        done: bool,
    },
    Point {
        does: String,
        x: f32,
        y: f32,
        done: bool,
    },
    Button(String),
    Woke,
    TimeChanged,
    Settings,
    Wake,
}

/// From a widget. Its host puts the number it was loaded with beside it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Up {
    /// What it was sent is dealt with.
    Done {
        n: u32,
        #[serde(default)]
        state: Option<Box<State>>,
        #[serde(default)]
        to_top: bool,
        /// A setting of its own it wants changed.
        #[serde(default)]
        set: Option<(String, Value)>,
        #[serde(default)]
        trouble: Option<String>,
    },
    /// What it shows is different, by something of its own.
    State(Box<State>),
    Call {
        call: u32,
        op: Op,
    },
    Keep(Option<String>),
    Log(String),
    Crash(String),
    /// One of its threads has something to say: its host sends it `Event::Wake`.
    Wake,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Told {
    pub from: u32,
    pub msg: Up,
}

/// All that Quartz shows of a widget, as it is now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub face: Option<Face>,
    pub idle: String,
    pub ready: bool,
    /// Only while its flyout is open.
    pub sheet: Option<Sheet>,
    pub notes: Vec<(String, String, bool)>,
    pub buttons: Vec<(String, String)>,
    pub status: Value,
}

const PARTS: usize = 500;
const TEXT: usize = 2000;

fn cut(text: &mut String) {
    if let Some((at, _)) = text.char_indices().nth(TEXT) {
        text.truncate(at);
    }
}

fn within(numbers: &[f32]) -> bool {
    numbers
        .iter()
        .all(|one| one.is_finite() && one.abs() <= 10_000.0)
}

/// A sheet as Quartz shows it: nothing that's too much to draw, and nobody else's pictures or icon.
fn safe_sheet(sheet: &mut Sheet, item: Item) -> bool {
    if sheet.parts.len() > PARTS || !within(&[sheet.width, sheet.height]) {
        return false;
    }
    // It wouldn't hear of the wheel there.
    sheet.pages = None;
    sheet.parts.iter_mut().all(|part| {
        cut(&mut part.id);
        cut(&mut part.name);
        part.tip.iter_mut().chain(&mut part.of).for_each(cut);
        let rect = part.rect;
        let place = within(&[rect.x, rect.y, rect.width, rect.height])
            && rect.width >= 0.0
            && rect.height >= 0.0;
        let own = |sign: &mut Sign| {
            if matches!(sign, Sign::Own(_)) {
                *sign = Sign::Own(item);
            }
        };
        let look = match &mut part.look {
            // Pictures are Quartz's, by names a widget has no business knowing.
            Look::Backdrop { .. } | Look::Picture { .. } => false,
            Look::Badge { icon, .. } => {
                *icon = None;
                true
            }
            Look::Icon { key } => {
                *key = None;
                true
            }
            Look::Round { sign, .. } => {
                own(sign);
                true
            }
            Look::Button { sign, label, .. } => {
                sign.iter_mut().for_each(own);
                cut(label);
                true
            }
            Look::Mark { text, size }
            | Look::Title { text, size }
            | Look::Text { text, size, .. }
            | Look::Row { text, size, .. } => {
                cut(text);
                within(&[*size]) && *size > 0.0 && *size <= 200.0
            }
            Look::Field {
                text, hint, size, ..
            } => {
                cut(text);
                cut(hint);
                within(&[*size]) && *size > 0.0 && *size <= 200.0
            }
            Look::Graph { lines, .. } => {
                lines.len() <= 4 && lines.iter().all(|line| line.points.len() <= 1000)
            }
            Look::Preview { areas, .. } => areas.len() <= 64,
            Look::Track { stops } => stops.len() <= 32,
            // It's painted pixel by pixel.
            Look::Disc(disc) => {
                rect.width.min(rect.height) <= 600.0
                    && match disc {
                        Disc::Wheel => true,
                        Disc::Ramp(stops) => (1..=32).contains(&stops.len()),
                    }
            }
            Look::Meter { share, .. } => within(&[*share]),
            Look::Press { radius, .. } => within(&[*radius]),
            Look::Range {
                from,
                to,
                stops,
                dot,
            } => stops.len() <= 32 && within(&[*from, *to, dot.unwrap_or_default()]),
            Look::Tiles { images, .. } => {
                images.len() <= 24
                    && images.iter().all(|one| {
                        let at = one.at;
                        one.png.len() <= 256 * 1024 && within(&[at.x, at.y, at.width, at.height])
                    })
            }
            Look::Film(film) => {
                let area = film.columns.saturating_mul(film.rows) as usize;
                within(&[film.seconds])
                    && film.line.len() != 1
                    && film.line.len() <= 97
                    && film.line.iter().all(|said| said.len() <= 64)
                    && (1..=4096).contains(&area)
                    && film.ramp.len() <= 16
                    && film.frames.len() <= 24
                    && film
                        .frames
                        .iter()
                        .all(|one| one.0.len() <= 64 && one.1.len() == area)
            }
            _ => true,
        };
        let spot = match &mut part.role {
            Role::Disc(spot) => {
                cut(&mut spot.said);
                within(&[spot.step]) && spot.at.is_none_or(|(x, y)| within(&[x, y]))
            }
            _ => true,
        };
        place && look && spot
    })
}

impl State {
    /// What Quartz takes of it, for the widget that is `item`. `None` if it's out of all measure.
    pub fn safe(mut self, item: Item) -> Option<Self> {
        if self.notes.len() > 32
            || self.buttons.len() > 32
            || self.status.to_string().len() > 16 * 1024
        {
            return None;
        }
        cut(&mut self.idle);
        for (_, said, _) in &mut self.notes {
            cut(said);
        }
        match &mut self.face {
            Some(Face::Ring { percent, .. }) => *percent = (*percent).min(100),
            Some(Face::Label { text, .. } | Face::Words { text }) => cut(text),
            Some(Face::Gauge { percent, .. }) => *percent = (*percent).min(100),
            Some(Face::Button { ring }) => *ring = ring.map(|part| part.min(100)),
            Some(Face::Bare { number, .. }) => *number = (*number).min(100),
            Some(Face::Rings(all)) => {
                all.truncate(4);
                for one in all {
                    one.percent = one.percent.min(100);
                }
            }
            Some(Face::Figures { room, figures }) => {
                figures.truncate(4);
                let each = figures
                    .iter_mut()
                    .flat_map(|one| [&mut one.number, &mut one.unit]);
                each.chain([&mut room.0, &mut room.1]).for_each(cut);
            }
            Some(Face::Track(track)) => {
                cut(&mut track.of);
                cut(&mut track.title);
                // These are of Windows, or by something only a built-in one can say.
                (track.picture, track.program) = (None, None);
                track.bars = track.bars.map(|_| Bars::Dance);
                track.line = track.line.filter(|line| {
                    line.position.is_finite() && line.end.is_finite() && line.end > 0.0
                });
            }
            Some(Face::Tabs(tabs)) => {
                tabs.tabs.truncate(30);
                for tab in &mut tabs.tabs {
                    [&mut tab.key, &mut tab.label].into_iter().for_each(cut);
                }
                tabs.notes.truncate(10);
                for note in &mut tabs.notes {
                    cut(&mut note.key);
                    if let Says::Words(text) = &mut note.says {
                        cut(text);
                    }
                    // It gives way like everyone else's.
                    note.stays = false;
                }
                // Only a built-in one knows of windows.
                (tabs.map, tabs.windows) = (None, Vec::new());
            }
            Some(Face::Line(line)) => {
                [&mut line.short, &mut line.long].into_iter().for_each(cut);
                line.signs.clear();
                if let Some(pill) = &mut line.pill {
                    [&mut pill.key, &mut pill.title, &mut pill.widest]
                        .into_iter()
                        .chain(&mut pill.left)
                        .for_each(cut);
                    pill.share = if pill.share.is_finite() {
                        pill.share.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }
            }
            // Only a built-in one has pictures.
            Some(Face::Icons { .. }) => self.face = None,
            None => {}
        }
        let fits = self
            .sheet
            .as_mut()
            .is_none_or(|sheet| safe_sheet(sheet, item));
        fits.then_some(self)
    }
}

/// Something over the web: `url` begins with `http://`, `https://`, `ws://` or `wss://`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub method: String,
    pub url: String,
    /// Lines like `name: value`.
    pub headers: String,
    #[serde(with = "base64")]
    pub body: Vec<u8>,
    /// Takes a certificate nobody can vouch for, as a device at home has one of its own.
    pub own_certificate: bool,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: "GET".into(),
            url: url.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub status: u32,
    #[serde(with = "base64")]
    pub body: Vec<u8>,
}

/// What a widget asks Quartz to do on the network. `handle` is what `Open`, `WebSocket`, `Tcp` or `Udp` answered with.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    Http(Request),
    /// The same, to be read as it comes.
    Open(Request, u64),
    WebSocket(Request, u64),
    Tcp(String, u16),
    Udp,
    Send {
        handle: u32,
        #[serde(with = "base64")]
        data: Vec<u8>,
        /// Where to, for UDP, as `address:port`.
        to: Option<String>,
    },
    Recv {
        handle: u32,
        ms: u64,
    },
    Close(u32),
    /// Who at home offers this, like `_hue._tcp.local`, waiting so long.
    Mdns(String, u64),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reply {
    Http(Response),
    Opened(u32, u32),
    Data {
        #[serde(with = "base64")]
        data: Vec<u8>,
        from: Option<String>,
    },
    Found(Vec<String>),
    Done,
}

/// One that's open. What's read of a web answer or a TCP connection is 0 long once there's no more.
/// One thread can wait for what comes while another sends.
pub trait Socket: Send + Sync {
    fn send(&self, data: &[u8]) -> Result<(), String>;
    fn recv(&self, into: &mut [u8], patience: Duration) -> Result<usize, String>;
}

pub trait Datagram: Send + Sync {
    fn send_to(&self, data: &[u8], to: &str) -> Result<(), String>;
    /// `None` if nothing came in that time.
    fn recv_from(
        &self,
        into: &mut [u8],
        patience: Duration,
    ) -> Result<Option<(usize, String)>, String>;
}

/// A widget's way to the network. It blocks, so it's for threads of the widget's own.
pub trait Net: Send + Sync {
    fn http(&self, request: &Request) -> Result<Response, String>;
    /// The status and the answer to read as it comes, waiting `patience` for each piece.
    fn open(&self, request: &Request, patience: Duration)
    -> Result<(u32, Box<dyn Socket>), String>;
    fn websocket(&self, request: &Request, patience: Duration) -> Result<Box<dyn Socket>, String>;
    fn tcp(&self, host: &str, port: u16) -> Result<Box<dyn Socket>, String>;
    fn udp(&self) -> Result<Box<dyn Datagram>, String>;
    fn mdns(&self, service: &str, patience: Duration) -> Result<Vec<String>, String>;
}

/// Where an address is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// This PC, where other programs listen who trust whoever is on it.
    Here,
    Home,
    Internet,
    Nowhere,
}

pub fn reach(address: IpAddr) -> Reach {
    let v4 = |ip: Ipv4Addr| {
        let [first, second, ..] = ip.octets();
        if ip.is_loopback() {
            Reach::Here
        } else if first == 0 {
            Reach::Nowhere
        } else if ip.is_private()
            || ip.is_link_local()
            || ip.is_multicast()
            || ip.is_broadcast()
            || (first == 100 && (64..128).contains(&second))
        {
            Reach::Home
        } else {
            Reach::Internet
        }
    };
    match address {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(ip) => v4(ip),
            None if ip.is_loopback() => Reach::Here,
            None if ip.is_unspecified() => Reach::Nowhere,
            None if ip.is_multicast()
                || ip.segments()[0] & 0xfe00 == 0xfc00
                || ip.segments()[0] & 0xffc0 == 0xfe80 =>
            {
                Reach::Home
            }
            None => Reach::Internet,
        },
    }
}

/// Where a widget may go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Policy {
    pub home: bool,
    pub internet: bool,
    /// Only for Quartz's own, and for stand-ins in tests.
    pub here: bool,
}

impl Policy {
    pub const ALL: Self = Self {
        home: true,
        internet: true,
        here: true,
    };

    pub fn of(permissions: &[Permission], test: bool) -> Self {
        Self {
            home: permissions.contains(&Permission::HomeNetwork),
            internet: permissions.contains(&Permission::Internet),
            here: test && !permissions.is_empty(),
        }
    }

    pub fn allows(self, address: IpAddr) -> bool {
        match reach(address) {
            Reach::Here => self.here,
            Reach::Home => self.home,
            Reach::Internet => self.internet,
            Reach::Nowhere => false,
        }
    }

    pub fn any(self) -> bool {
        self.home || self.internet || self.here
    }
}

/// The most that one message between Quartz and a widget can be.
pub const MESSAGE: usize = 8 * 1024 * 1024;

/// Sends one with its length before it.
pub fn write_frame(to: &mut impl std::io::Write, bytes: &[u8]) -> std::io::Result<()> {
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|length| *length as usize <= MESSAGE);
    let length = length.ok_or(std::io::ErrorKind::InvalidData)?;
    to.write_all(&[&length.to_le_bytes()[..], bytes].concat())
}

/// The next one. `None` once there's no more, or if it's too long to be right.
pub fn read_frame(from: &mut impl std::io::Read) -> Option<Vec<u8>> {
    let mut length = [0; 4];
    from.read_exact(&mut length).ok()?;
    let length = u32::from_le_bytes(length) as usize;
    let mut bytes = vec![0; (length <= MESSAGE).then_some(length)?];
    from.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// The parts of a web address: whether it's secure, the host, the port and the rest.
pub fn parts(url: &str) -> Option<(bool, &str, u16, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let secure = match scheme {
        "https" | "wss" => true,
        "http" | "ws" => false,
        _ => return None,
    };
    let at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(at);
    // A name and password there would be a way to make it look like another host.
    if authority.contains('@') || url.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(inside) => {
            let (host, port) = inside.split_once(']')?;
            (host, port.strip_prefix(':'))
        }
        None => match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        },
    };
    let port = match port {
        Some(port) => port.parse().ok()?,
        None if secure => 443,
        None => 80,
    };
    let path = if path.is_empty() { "/" } else { path };
    (!host.is_empty() && path.starts_with('/')).then_some((secure, host, port, path))
}

/// Bytes as text in JSON.
pub mod base64 {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(data: &[u8]) -> String {
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for chunk in data.chunks(3) {
            let all = chunk
                .iter()
                .chain([0, 0].iter())
                .take(3)
                .fold(0u32, |all, byte| all << 8 | u32::from(*byte));
            for at in 0..4 {
                out.push(if at <= chunk.len() {
                    char::from(LETTERS[(all >> (18 - 6 * at)) as usize & 63])
                } else {
                    '='
                });
            }
        }
        out
    }

    pub fn decode(text: &str) -> Option<Vec<u8>> {
        let text = text.trim_end_matches('=');
        let mut out = Vec::with_capacity(text.len() * 3 / 4);
        let (mut all, mut bits) = (0u32, 0);
        for letter in text.bytes() {
            all = (all << 6 | LETTERS.iter().position(|one| *one == letter)? as u32) & 0xfff;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((all >> bits) as u8);
            }
        }
        Some(out)
    }

    pub fn serialize<S: Serializer>(data: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&encode(data))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        decode(&String::deserialize(from)?).ok_or_else(|| D::Error::custom("that's not base64"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flyout::{Act, Ink, Part, Plate, Role};
    use crate::settings::test_items::clock;
    use crate::{
        panel::Rect,
        players::Timeline,
        tabs::{Note, Tab, Tabs, Window},
        track::{Cover, Style, Track},
    };

    #[test]
    fn bytes_go_there_and_back() {
        for length in 0..70 {
            let data: Vec<u8> = (0..length).map(|at| (at * 37 + 11) as u8).collect();
            assert_eq!(base64::decode(&base64::encode(&data)).unwrap(), data);
        }
        assert_eq!(base64::encode(b"hi"), "aGk=");
        assert_eq!(base64::decode("a!"), None);
    }

    #[test]
    fn home_the_internet_and_this_pc_are_apart() {
        for (address, is) in [
            ("127.0.0.1", Reach::Here),
            ("::1", Reach::Here),
            ("::ffff:127.0.0.1", Reach::Here),
            ("0.0.0.0", Reach::Nowhere),
            ("192.168.1.2", Reach::Home),
            ("10.1.1.1", Reach::Home),
            ("169.254.3.3", Reach::Home),
            ("224.0.0.251", Reach::Home),
            ("fe80::1", Reach::Home),
            ("::ffff:192.168.1.2", Reach::Home),
            ("8.8.8.8", Reach::Internet),
            ("2001:4860::1", Reach::Internet),
        ] {
            assert_eq!(reach(address.parse().unwrap()), is, "{address}");
        }
        let home = Policy::of(&[Permission::HomeNetwork], false);
        assert!(home.allows("192.168.1.2".parse().unwrap()));
        assert!(
            !home.allows("8.8.8.8".parse().unwrap()) && !home.allows("127.0.0.1".parse().unwrap())
        );
        assert!(!Policy::of(&[], true).any());
    }

    #[test]
    fn a_web_address_is_taken_apart() {
        assert_eq!(
            parts("https://a.example/x?y=1"),
            Some((true, "a.example", 443, "/x?y=1"))
        );
        assert_eq!(
            parts("ws://10.0.0.2:81"),
            Some((false, "10.0.0.2", 81, "/"))
        );
        assert_eq!(
            parts("http://[fe80::1]:8/a"),
            Some((false, "fe80::1", 8, "/a"))
        );
        for wrong in [
            "ftp://a",
            "http://",
            "http://a@b/",
            "http://a b/",
            "http://a:x/",
            "a/b",
        ] {
            assert_eq!(parts(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_track_of_one_has_no_pictures_nor_icons_of_programs() {
        let track = Track {
            of: "a".into(),
            title: "A".into(),
            playing: true,
            line: Some(Timeline {
                position: 1.0,
                end: 0.0,
                at: 0,
            }),
            style: Style::Pill,
            picture: Some("cover 1".into()),
            cover: Cover::Full,
            spins: true,
            program: Some("b".into()),
            bars: Some(Bars::Follow),
        };
        let state = State {
            face: Some(Face::Track(Box::new(track))),
            ..State::default()
        };
        let Some(Face::Track(track)) = state.safe(clock()).unwrap().face else {
            panic!("it's still one");
        };
        assert!(track.picture.is_none() && track.program.is_none() && track.line.is_none());
        assert_eq!(track.bars, Some(Bars::Dance));
    }

    #[test]
    fn tabs_of_one_have_no_map_or_windows_and_give_way() {
        let tab = |key: &str| Tab {
            key: key.into(),
            label: "x".repeat(9999),
            color: "accent".into(),
            current: false,
            dim: false,
        };
        let tabs = Tabs {
            tabs: (0..99).map(|n| tab(&n.to_string())).collect(),
            map: Some(Default::default()),
            notes: vec![Note {
                key: "a".into(),
                says: Says::Words("y".repeat(9999)),
                stays: true,
            }],
            windows: vec![Window {
                key: "w".into(),
                handle: 1,
                focused: true,
            }],
            ..Tabs::default()
        };
        let state = State {
            face: Some(Face::Tabs(Box::new(tabs))),
            ..State::default()
        };
        let Some(Face::Tabs(tabs)) = state.safe(clock()).unwrap().face else {
            panic!("it's still one");
        };
        assert!(tabs.tabs.len() < 99 && tabs.tabs[0].label.len() < 9999);
        assert!(tabs.map.is_none() && tabs.windows.is_empty() && !tabs.notes[0].stays);
        assert!(matches!(&tabs.notes[0].says, Says::Words(text) if text.len() < 9999));
    }

    #[test]
    fn only_a_widgets_own_things_are_taken_from_it() {
        let item = clock();
        let part = |look, act| Part {
            id: "a".into(),
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            look,
            name: "A".into(),
            role: Role::Button,
            act,
            tip: None,
            of: None,
            slides: false,
        };
        let state = |part| State {
            sheet: Some(Sheet {
                width: 100.0,
                height: 50.0,
                parts: vec![part],
                turned: 0,
                pages: None,
            }),
            ..State::default()
        };
        let good = state(part(
            Look::Round {
                sign: Sign::Own(Item::Gear),
                plate: Plate::Bare,
            },
            Some(Act::Widget("x".into())),
        ));
        let text = serde_json::to_string(&good).unwrap();
        let taken = serde_json::from_str::<State>(&text)
            .unwrap()
            .safe(item)
            .unwrap();
        let look = &taken.sheet.unwrap().parts[0].look;
        assert!(matches!(look, Look::Round { sign: Sign::Own(own), .. } if *own == item));
        // Anything else a click could do stays with Quartz.
        let other = state(part(Look::Strip, Some(Act::Tiling)));
        assert!(serde_json::to_string(&other).is_err());
        let picture = state(part(
            Look::Picture {
                key: "cover".into(),
            },
            None,
        ));
        assert!(picture.safe(item).is_none());
        let mut huge = part(
            Look::Text {
                text: "x".repeat(5000),
                size: 14.0,
                bold: false,
                ink: Ink::Text,
                align: 0.0,
            },
            None,
        );
        let taken = state(huge.clone()).safe(item).unwrap();
        assert!(
            matches!(&taken.sheet.unwrap().parts[0].look, Look::Text { text, .. } if text.len() == 2000)
        );
        huge.rect.width = f32::NAN;
        assert!(state(huge).safe(item).is_none());
    }
}
