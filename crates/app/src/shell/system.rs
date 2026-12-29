//! What the flyouts of the processor, the memory, the disks and the battery show: who reads it while one is there, and the
//! graphs, which the bar's readings fill meanwhile.

use super::{App, Event, LOAD_EVERY};
use quartz_core::{
    graph::History,
    settings::Item,
    system::{self, Battery, Disk, Process, Reading, Style},
};
use quartz_platform::{
    load::Load,
    network::Watch,
    system::{Reader, disks},
};
use serde_json::Value;
use std::time::Duration;

/// Drives fill slowly, and asking can keep them awake.
const DISKS_EVERY: Duration = Duration::from_secs(10);
/// A stand-in is read often, for tests not to wait.
pub const STAND_IN_EVERY: Duration = Duration::from_millis(100);

/// While the flyout of a section is there, who reads and what was found.
pub struct Source {
    pub of: Item,
    _watch: Watch,
    pub reading: Option<Reading>,
    pub disks: Option<Vec<Disk>>,
}

/// For tests: the PC there is, from the file `QUARTZ_SYSTEM` names, which can be changed, as the real one names programs,
/// drives and the PC. Its battery is the bar's too.
fn stand_in() -> Option<String> {
    std::env::var("QUARTZ_SYSTEM").ok()
}

/// A `history` of percentages there takes the place of what has been read.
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

/// For tests, what the bar shows of a stand-in instead of this PC.
pub fn pretend(load: &mut Load) {
    if let Some(file) = stand_in() {
        let battery = read_stand_in(&file).0.battery;
        load.battery = battery.map(|one| (one.charge, one.plugged));
    }
}

fn start(of: Item, send: impl Fn(Event) + Send + 'static) -> Source {
    let _watch = match (of, stand_in()) {
        (Item::Disk, given) => {
            let send = move |all| send(Event::Disks(all));
            match given {
                Some(file) => Watch::start(STAND_IN_EVERY, move || read_stand_in(&file).1, send),
                None => Watch::start(DISKS_EVERY, disks, send),
            }
        }
        (_, given) => {
            let send = move |(reading, past)| send(Event::System(of, Box::new(reading), past));
            match given {
                Some(file) => {
                    let read = move || {
                        let (reading, _, past) = read_stand_in(&file);
                        (reading, past)
                    };
                    Watch::start(STAND_IN_EVERY, read, send)
                }
                None => {
                    let mut reader = Reader::default();
                    let every = Duration::from_millis(LOAD_EVERY.into());
                    Watch::start(every, move || (reader.read(of), Vec::new()), send)
                }
            }
        }
    };
    Source {
        of,
        _watch,
        reading: None,
        disks: None,
    }
}

/// Which of the two graphs a section has, if any.
fn graph(of: Item) -> Option<usize> {
    [Item::Cpu, Item::Memory].iter().position(|one| *one == of)
}

impl App {
    /// Starts reading for the flyouts that are wanted, and stops for any other.
    pub(super) fn system_sources(&mut self, wanted: &[Item]) {
        self.system.retain(|source| wanted.contains(&source.of));
        for of in wanted {
            if !self.system.iter().any(|source| source.of == *of) {
                self.system.push(start(*of, (self.send)()));
            }
        }
    }

    /// Whether there's enough to open it.
    pub(super) fn system_known(&self, of: Item) -> bool {
        let mut system = self.system.iter();
        system.any(|one| one.of == of && (one.reading.is_some() || one.disks.is_some()))
    }

    pub(super) fn take_system(&mut self, of: Item, reading: Reading, past: Vec<[f64; 2]>) {
        let (given, now) = (stand_in().is_some(), self.mover.now());
        // It can still come after what wanted it has closed.
        let Some(system) = self.system.iter_mut().find(|system| system.of == of) else {
            return;
        };
        let (used, all) = reading.memory;
        let used = (100.0 * used as f64 / all.max(1) as f64).round();
        let found = [f64::from(reading.processor.round()), used];
        let measured = [self.wanted.processor, self.wanted.memory];
        if let Some(at) = graph(of) {
            let history = &mut self.busy[at];
            if !past.is_empty() {
                // As if read at the usual times, up to now.
                *history = History::default();
                let every = f64::from(LOAD_EVERY) / 1000.0;
                for (place, one) in past.iter().enumerate() {
                    let ago = (past.len() - 1 - place) as f64 * every;
                    history.push(now - ago, [one[at], 0.0]);
                }
            } else if !measured[at] || given {
                history.push(now, [found[at], 0.0]);
            }
        }
        system.reading = Some(reading);
    }

    pub(super) fn take_disks(&mut self, all: Vec<Disk>) {
        let mut system = self.system.iter_mut();
        if let Some(disks) = system.find(|system| system.of == Item::Disk) {
            disks.disks = Some(all);
        }
    }

    /// Adds what the bar has measured to the graphs, and says whether an open flyout has to follow.
    pub(super) fn keep_load(&mut self) -> bool {
        if stand_in().is_some() {
            return false;
        }
        let load = &self.state.load;
        let measured = [
            (self.wanted.processor, load.processor),
            (self.wanted.memory, load.memory),
        ];
        let now = self.mover.now();
        for (history, (wanted, percent)) in self.busy.iter_mut().zip(measured) {
            if wanted {
                history.push(now, [percent.into(), 0.0]);
            }
        }
        self.system.iter().any(|system| graph(system.of).is_some())
    }

    pub(super) fn system_sheet(&self, of: Item) -> Option<quartz_core::flyout::Sheet> {
        let system = self.system.iter().find(|system| system.of == of)?;
        let (reading, none) = (system.reading.as_ref(), Reading::default());
        Some(system::sheet(
            of,
            // The disks come alone.
            reading.unwrap_or(&none),
            system.disks.as_deref().unwrap_or_default(),
            &self.busy[graph(of).unwrap_or(0)],
            Style::of(&self.settings),
        ))
    }
}
