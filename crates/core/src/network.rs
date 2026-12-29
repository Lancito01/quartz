//! What's on the network's flyout: a graph of what comes and goes, the two rates, the connection that's used and the
//! others there are.

use crate::{
    flyout::{Ink, Line, Sheet, Sign},
    graph::{self, History},
    lay::{Column, Stat},
    load,
    settings::NetworkUnits,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    Wired,
    Wireless,
    Vpn,
    Mobile,
    #[default]
    Other,
}

impl Kind {
    fn words(self) -> &'static str {
        match self {
            Self::Wired => "Ethernet",
            Self::Wireless => "Wi-Fi",
            Self::Vpn => "VPN or dial-up",
            Self::Mobile => "Mobile broadband",
            Self::Other => "Other",
        }
    }
}

/// One that's up and has an address, or the one everything goes through.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Adapter {
    /// What Windows calls it, which someone may have chosen.
    pub name: String,
    pub kind: Kind,
    /// The way to the internet.
    pub main: bool,
    pub ipv4: Vec<String>,
    pub gateway: Vec<String>,
    pub dns: Vec<String>,
    /// Bits a second it can take in and send, if it says.
    pub link: Option<(u64, u64)>,
    /// Bytes since it came up, of the main one.
    pub totals: Option<(u64, u64)>,
    /// Of Wi-Fi, from 0 to 5.
    pub bars: Option<u8>,
}

/// What was found at one look.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Reading {
    pub adapters: Vec<Adapter>,
    /// Bytes a second of the main one.
    pub down: f64,
    pub up: f64,
}

/// The height of the graph, by the font size.
const GRAPH: f32 = 7.5;

/// A link's speed, as they're sold.
fn speed(bits: u64) -> String {
    if bits >= 1_000_000_000 {
        format!("{:.1} Gbps", bits as f64 / 1e9)
    } else {
        format!("{:.0} Mbps", bits as f64 / 1e6)
    }
}

fn amount(bytes: u64) -> String {
    let (number, unit) = load::rate(bytes as f64, NetworkUnits::Bytes);
    format!("{number} {}", unit.trim_end_matches("/s"))
}

fn facts(of: &Adapter) -> Vec<(&'static str, String)> {
    let mut all = vec![("Type", of.kind.words().to_owned())];
    if let Some(bars) = of.bars {
        all.push(("Signal", format!("{bars} of 5 bars")));
    }
    all.extend(of.ipv4.iter().map(|address| ("IPv4", address.clone())));
    all.extend(
        of.gateway
            .iter()
            .map(|address| ("Gateway", address.clone())),
    );
    all.extend(of.dns.iter().map(|address| ("DNS", address.clone())));
    if let Some((down, up)) = of.link {
        all.push(("Link speed", format!("{} / {}", speed(down), speed(up))));
    }
    if let Some((received, sent)) = of.totals {
        all.push(("Received", amount(received)));
        all.push(("Sent", amount(sent)));
    }
    all
}

fn graph_tile(column: &mut Column, history: &History, units: NetworkUnits) {
    let (top, said) = graph::top(history.peak(), units);
    let scale = format!("Scale to {said}");
    let lines = [Ink::Accent, Ink::Second].into_iter().enumerate();
    let lines = lines.map(|(which, ink)| Line {
        points: history.line(which, top),
        ink,
    });
    column.graph(
        "net",
        GRAPH,
        [("Last 2 minutes", "span"), (&scale, "scale")],
        lines.collect(),
        true,
        "Graph of download above and upload below",
    );
}

pub fn sheet(reading: &Reading, history: &History, rem: f32, units: NetworkUnits) -> Sheet {
    let mut column = Column::new(rem);
    graph_tile(&mut column, history, units);
    let [down, up] = history.last().map(|bytes| {
        let (number, unit) = load::rate(bytes, units);
        format!("{number} {unit}")
    });
    column.numbers(&[
        Stat {
            id: "down",
            label: "↓ Download",
            value: &down,
            ink: Ink::Accent,
        },
        Stat {
            id: "up",
            label: "↑ Upload",
            value: &up,
            ink: Ink::Second,
        },
    ]);
    column.apart();
    match reading.adapters.iter().find(|one| one.main) {
        Some(main) => {
            column.heading(&main.name);
            column.rows("main", &facts(main), 0.34);
        }
        None => column.nothing(Sign::Offline, "Not connected"),
    }
    let others: Vec<_> = reading
        .adapters
        .iter()
        .filter(|one| !one.main)
        .map(|one| {
            (
                one.name.as_str(),
                one.ipv4.first().cloned().unwrap_or_default(),
            )
        })
        .collect();
    if !others.is_empty() {
        column.apart();
        column.heading("Other connections");
        column.rows("other", &others, 0.6);
    }
    column.end()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flyout::Look;

    fn said(sheet: &Sheet, id: &str) -> String {
        match &sheet.find(id).unwrap_or_else(|| panic!("no {id}")).look {
            Look::Text { text, .. } => text.clone(),
            other => panic!("{id} is {other:?}"),
        }
    }

    fn adapter(name: &str, main: bool) -> Adapter {
        Adapter {
            name: name.into(),
            kind: Kind::Wired,
            main,
            ipv4: vec!["192.0.2.10".into()],
            gateway: vec!["192.0.2.1".into()],
            dns: vec!["192.0.2.53".into(), "198.51.100.53".into()],
            link: Some((2_500_000_000, 100_000_000)),
            totals: main.then_some((5 << 30, 1536)),
            bars: None,
        }
    }

    #[test]
    fn it_says_what_there_is_to_know() {
        let reading = Reading {
            adapters: vec![adapter("Spare", false), adapter("Cable", true)],
            ..Reading::default()
        };
        let mut history = History::default();
        history.push(1.0, [3.0 * 1024.0 * 1024.0 * 1024.0, 1000.0]);
        let sheet = sheet(&reading, &history, 14.0, NetworkUnits::Bytes);
        assert_eq!(said(&sheet, "net scale"), "Scale to 5 GiB/s");
        assert_eq!(said(&sheet, "down"), "3.00 GiB/s");
        assert_eq!(said(&sheet, "up"), "0.98 KiB/s");
        let rows = (0..8).map(|row| said(&sheet, &format!("main {row} value")));
        assert_eq!(
            rows.collect::<Vec<_>>(),
            [
                "Ethernet",
                "192.0.2.10",
                "192.0.2.1",
                "192.0.2.53",
                "198.51.100.53",
                "2.5 Gbps / 100 Mbps",
                "5.00 GiB",
                "1.50 KiB",
            ]
        );
        assert!(sheet.find("main 8 value").is_none());
        assert_eq!(said(&sheet, "other 0 label"), "Spare");
        assert_eq!(said(&sheet, "other 0 value"), "192.0.2.10");
        let gone = self::sheet(
            &Reading::default(),
            &History::default(),
            14.0,
            NetworkUnits::Bits,
        );
        assert_eq!(said(&gone, "nothing"), "Not connected");
        assert_eq!(said(&gone, "down"), "0 b/s");
        assert_eq!(said(&gone, "net scale"), "Scale to 10 Mb/s");
        assert!(gone.height < sheet.height);
    }
}
