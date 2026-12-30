//! What's on the flyout: a graph of what comes and goes, the two rates, the connection that's used and the others there
//! are.

use quartz_widget::{
    RateUnits,
    flyout::{Ink, Line, Sheet, Sign},
    graph::{self, History},
    lay::{Column, Stat},
    load,
    private::network::{Adapter, Kind, Reading},
};

fn words(kind: Kind) -> &'static str {
    match kind {
        Kind::Wired => "Ethernet",
        Kind::Wireless => "Wi-Fi",
        Kind::Vpn => "VPN or dial-up",
        Kind::Mobile => "Mobile broadband",
        Kind::Other => "Other",
    }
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
    let (number, unit) = load::rate(bytes as f64, RateUnits::Bytes);
    format!("{number} {}", unit.trim_end_matches("/s"))
}

fn facts(of: &Adapter) -> Vec<(&'static str, String)> {
    let mut all = vec![("Type", words(of.kind).to_owned())];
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

fn graph_tile(column: &mut Column, history: &History, units: RateUnits) {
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

pub fn sheet(reading: &Reading, history: &History, rem: f32, units: RateUnits) -> Sheet {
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
