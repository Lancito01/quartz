//! For tests: the network there is, from the file `QUARTZ_NETWORK` names, which can be changed, as the real one says
//! where this PC is. A `history` of rates there takes the place of what has been read.

use quartz_widget::{
    json::{self, Value},
    private::network::{Adapter, Kind, Reading},
};
use std::time::Duration;

/// Read often, for tests not to wait.
pub const EVERY: Duration = Duration::from_millis(100);

pub fn file() -> Option<String> {
    std::env::var("QUARTZ_NETWORK").ok()
}

/// With the rates from before as readings of their own.
pub fn read(file: &str) -> (Reading, Vec<Reading>) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let given: Value = json::from_str(&text).unwrap_or_default();
    let adapter = |given: &Value| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        let all = |name: &str| {
            let all = given[name].as_array().into_iter().flatten();
            all.filter_map(|one| one.as_str().map(str::to_owned)).collect()
        };
        let pair = |name: &str| given[name][0].as_u64().zip(given[name][1].as_u64());
        Adapter {
            name: text("name"),
            kind: match given["kind"].as_str() {
                Some("wired") => Kind::Wired,
                Some("wireless") => Kind::Wireless,
                Some("vpn") => Kind::Vpn,
                _ => Kind::Other,
            },
            main: given["main"] == true,
            ipv4: all("ipv4"),
            gateway: all("gateway"),
            dns: all("dns"),
            link: pair("link"),
            totals: pair("totals"),
            bars: given["bars"].as_u64().map(|bars| bars as u8),
        }
    };
    let rate = |of: &Value| of.as_f64().unwrap_or_default();
    let history = given["history"].as_array().into_iter().flatten();
    let reading = Reading {
        adapters: given["adapters"].as_array().into_iter().flatten().map(adapter).collect(),
        down: rate(&given["down"]),
        up: rate(&given["up"]),
    };
    let past = history.map(|one| Reading {
        down: rate(&one[0]),
        up: rate(&one[1]),
        ..Reading::default()
    });
    (reading, past.collect())
}
