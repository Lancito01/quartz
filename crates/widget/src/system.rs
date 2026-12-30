//! What a flyout reads of the PC while it's there, and for tests the PC there is in its place: the file `QUARTZ_SYSTEM`
//! names, which can be changed, as the real one names programs, drives and the PC.

pub use quartz_core::{graph::History, system::*};
pub use quartz_platform::{
    network::Watch,
    system::{Of, disks},
};

use quartz_platform::system::Reader;
use serde_json::Value;
use std::time::Duration;

/// How often what's used is read, on the bar and for a flyout.
const EVERY: Duration = Duration::from_secs(2);
/// Drives fill slowly, and asking can keep them awake.
const DISKS_EVERY: Duration = Duration::from_secs(10);
/// A stand-in is read often, for tests not to wait.
const STAND_IN_EVERY: Duration = Duration::from_millis(100);

/// What one look found, and a stand-in's graphs of the processor and the memory.
pub struct Seen {
    pub reading: Reading,
    past: Vec<[f64; 2]>,
}

impl Seen {
    /// Fills a graph with `found`, at `now` in seconds. While the bar's readings do that (`measured`), this one is left
    /// out. A stand-in's history takes the place of all of it: the processor's is its `column` 0, the memory's 1.
    pub fn graph(
        &self,
        history: &mut History,
        column: usize,
        now: f64,
        found: f64,
        measured: bool,
    ) {
        if !self.past.is_empty() {
            // As if read at the usual times, up to now.
            *history = History::default();
            let every = EVERY.as_secs_f64();
            for (place, one) in self.past.iter().enumerate() {
                let ago = (self.past.len() - 1 - place) as f64 * every;
                history.push(now - ago, [one[column], 0.0]);
            }
        } else if !measured || pretended() {
            history.push(now, [found, 0.0]);
        }
    }
}

pub fn pretended() -> bool {
    std::env::var_os("QUARTZ_SYSTEM").is_some()
}

/// The stand-in as it is now: the reading, the drives and the history.
pub fn stand_in() -> Option<(Reading, Vec<Disk>, Vec<[f64; 2]>)> {
    std::env::var("QUARTZ_SYSTEM")
        .ok()
        .map(|file| read_stand_in(&file))
}

fn read_stand_in(file: &str) -> (Reading, Vec<Disk>, Vec<[f64; 2]>) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let given: Value = serde_json::from_str(&text).unwrap_or_default();
    let text = |of: &Value| of.as_str().unwrap_or_default().to_owned();
    let number = |of: &Value| of.as_u64().unwrap_or_default();
    let pair = |of: &Value| of[0].as_u64().zip(of[1].as_u64());
    let all = |of: &str| given[of].as_array().into_iter().flatten();
    let battery = Some(&given["battery"]).filter(|one| !one.is_null());
    let reading = Reading {
        processor: given["processor"].as_f64().unwrap_or_default() as f32,
        speed: given["speed"].as_u64().map(|mhz| mhz as u32),
        cores: number(&given["cores"]) as u32,
        threads: number(&given["threads"]) as u32,
        memory: pair(&given["memory"]).unwrap_or_default(),
        swap: pair(&given["swap"]),
        processes: all("processes")
            .map(|one| Process {
                name: text(&one[0]),
                count: number(&one[1]) as u32,
                cpu: one[2].as_f64().unwrap_or_default() as f32,
                memory: number(&one[3]),
            })
            .collect(),
        battery: battery.map(|one| Battery {
            charge: number(&one["charge"]) as u8,
            plugged: one["plugged"] == true,
            left: one["left"].as_u64(),
            full_in: one["fullIn"].as_u64(),
            health: one["health"].as_u64().map(|health| health as u8),
            cycles: one["cycles"].as_u64().map(|cycles| cycles as u32),
        }),
        name: text(&given["name"]),
        system: text(&given["system"]),
        uptime: number(&given["uptime"]),
    };
    let drives = all("disks")
        .map(|one| Disk {
            letter: text(&one["letter"]),
            name: text(&one["name"]),
            space: one["free"].as_u64().zip(one["total"].as_u64()),
        })
        .collect();
    let past = all("history")
        .map(|one| [0, 1].map(|at| one[at].as_f64().unwrap_or_default()))
        .collect();
    (reading, drives, past)
}

/// Reads what a flyout of this shows, on a thread of its own, until what's given is dropped.
pub fn watch(of: Of, send: impl Fn(Seen) + Send + 'static) -> Watch {
    let send = move |(reading, past)| send(Seen { reading, past });
    if pretended() {
        let read = move || {
            let (reading, _, past) = stand_in().unwrap_or_default();
            (reading, past)
        };
        Watch::start(STAND_IN_EVERY, read, send)
    } else {
        let mut reader = Reader::default();
        Watch::start(EVERY, move || (reader.read(of), Vec::new()), send)
    }
}

/// The same for the drives.
pub fn watch_disks(send: impl Fn(Vec<Disk>) + Send + 'static) -> Watch {
    if pretended() {
        Watch::start(STAND_IN_EVERY, || stand_in().unwrap_or_default().1, send)
    } else {
        Watch::start(DISKS_EVERY, disks, send)
    }
}
