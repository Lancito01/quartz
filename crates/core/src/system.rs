//! What's on the flyouts of the processor, with the PC itself, the memory, the drives and the battery.

use crate::{
    flyout::{Ink, Line, Look, Part, Role, Sheet, Sign},
    graph::History,
    lay::{self, Column, NEAR, PAD, SMALL, Stat},
    load,
    panel::Rect,
    settings::{Item, NetworkUnits, Settings},
};

/// Processes of one name, as one.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Process {
    pub name: String,
    pub count: u32,
    /// Percent of all of the processor.
    pub cpu: f32,
    /// Bytes only it holds.
    pub memory: u64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    /// Like `C:`.
    pub letter: String,
    /// The volume's own name, if it has one.
    pub name: String,
    /// Free and all, in bytes. None when it doesn't answer.
    pub space: Option<(u64, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Battery {
    pub charge: u8,
    pub plugged: bool,
    /// Seconds until it's empty, or full.
    pub left: Option<u64>,
    pub full_in: Option<u64>,
    /// What it holds of what it was made to, in percent.
    pub health: Option<u8>,
    pub cycles: Option<u32>,
}

impl Battery {
    /// Fills in what its counters say: what it was made to hold and holds now, what's in it, all in mWh, and mW going in.
    pub fn count(&mut self, designed: u32, full: u32, now: Option<u32>, rate: Option<i32>) {
        if designed > 0 && full > 0 {
            self.health = Some(
                (100.0 * f64::from(full) / f64::from(designed))
                    .round()
                    .min(100.0) as u8,
            );
        }
        if let Some((now, rate)) = now.zip(rate)
            && self.plugged
            && rate > 0
            && full > now
        {
            self.full_in = Some(u64::from(full - now) * 3600 / rate as u64);
        }
    }
}

/// What was found at one look, of what the flyout that asked shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Reading {
    /// Percent.
    pub processor: f32,
    /// MHz it's made for.
    pub speed: Option<u32>,
    pub cores: u32,
    pub threads: u32,
    /// Used and all, in bytes.
    pub memory: (u64, u64),
    pub swap: Option<(u64, u64)>,
    pub processes: Vec<Process>,
    pub battery: Option<Battery>,
    pub name: String,
    pub system: String,
    /// Seconds since it started.
    pub uptime: u64,
}

/// One for each name, however it's written.
pub fn grouped(all: impl IntoIterator<Item = (String, f32, u64)>) -> Vec<Process> {
    let mut found = std::collections::HashMap::<String, Process>::new();
    for (name, cpu, memory) in all {
        let one = found.entry(name.to_lowercase()).or_insert_with(|| Process {
            name,
            ..Process::default()
        });
        one.count += 1;
        one.cpu += cpu;
        one.memory += memory;
    }
    found.into_values().collect()
}

/// How many processes are listed under the processor and the memory.
const MOST: usize = 5;

fn busiest(all: &[Process], by_memory: bool) -> Vec<&Process> {
    let mut all: Vec<_> = all.iter().collect();
    all.sort_by(|a, b| {
        let cpu = b.cpu.total_cmp(&a.cpu);
        let memory = b.memory.cmp(&a.memory);
        let first = if by_memory {
            memory.then(cpu)
        } else {
            cpu.then(memory)
        };
        first.then_with(|| a.name.cmp(&b.name))
    });
    all.truncate(MOST);
    all
}

fn title(process: &Process) -> String {
    match process.count {
        0 | 1 => process.name.clone(),
        count => format!("{} ×{count}", process.name),
    }
}

/// To three digits, like `19.6 GiB`.
pub fn amount(bytes: u64) -> String {
    const TIB: f64 = (1u64 << 40) as f64;
    if bytes as f64 >= TIB {
        return format!("{:.2} TiB", bytes as f64 / TIB);
    }
    let (number, unit) = load::rate(bytes as f64, NetworkUnits::Bytes);
    format!("{number} {}", unit.trim_end_matches("/s"))
}

pub fn duration(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86400, seconds / 3600 % 24, seconds / 60 % 60);
    if days > 0 {
        format!("{days} d {hours} h")
    } else if hours > 0 {
        format!("{hours} h {minutes} min")
    } else {
        format!("{minutes} min")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub rem: f32,
    /// Percentages from which something is in the colour of a warning, and the charge up to which.
    pub cpu_high: f32,
    pub memory_high: f32,
    pub disk_high: f32,
    pub low_charge: f32,
}

impl Style {
    pub fn of(settings: &Settings) -> Self {
        Self {
            rem: settings.theme.font_size,
            cpu_high: settings.cpu.high_usage,
            memory_high: settings.memory.high_usage,
            disk_high: settings.disk.high_usage,
            low_charge: settings.battery.low_charge,
        }
    }
}

fn warn(high: bool, usual: Ink) -> Ink {
    if high { Ink::Alert } else { usual }
}

fn graph(column: &mut Column, id: &str, what: &str, history: &History, ink: Ink) {
    let line = Line {
        points: history.levels(0, 100.0),
        ink,
    };
    column.graph(
        id,
        4.0,
        [("Last 2 minutes", "span"), ("100%", "scale")],
        vec![line],
        false,
        &format!("Graph of {what}"),
    );
}

fn processor(column: &mut Column, style: Style, reading: &Reading, history: &History) {
    column.heading("Processor");
    graph(column, "cpu", "processor use", history, Ink::Accent);
    let usage = history.last()[0] as f32;
    let speed = reading
        .speed
        .map(|mhz| format!("{:.2} GHz", f64::from(mhz) / 1000.0));
    let said = format!("{usage:.0}%");
    let mut stats = vec![Stat {
        id: "cpu use",
        label: "Usage",
        value: &said,
        ink: warn(usage >= style.cpu_high, Ink::Accent),
    }];
    if let Some(speed) = &speed {
        stats.push(Stat {
            id: "cpu speed",
            label: "Base speed",
            value: speed,
            ink: Ink::Text,
        });
    }
    column.numbers(&stats);
    let (cores, threads) = (reading.cores, reading.threads);
    column.rows(
        "cores",
        &[("Cores", format!("{cores} cores, {threads} threads"))],
        0.3,
    );
    let rows: Vec<_> = busiest(&reading.processes, false)
        .into_iter()
        .map(|one| {
            let share = if one.cpu >= 9.95 {
                format!("{:.0}%", one.cpu)
            } else {
                format!("{:.1}%", one.cpu)
            };
            (title(one), share)
        })
        .collect();
    if !rows.is_empty() {
        column.rows("cpu top", &rows, 0.75);
    }
}

fn memory(column: &mut Column, style: Style, reading: &Reading, history: &History) {
    column.heading("Memory");
    graph(column, "memory", "memory use", history, Ink::Second);
    let usage = history.last()[0] as f32;
    let (used, all) = reading.memory;
    column.numbers(&[
        Stat {
            id: "memory use",
            label: "In use",
            value: &format!("{usage:.0}%"),
            ink: warn(usage >= style.memory_high, Ink::Second),
        },
        Stat {
            id: "memory used",
            label: "Used",
            value: &amount(used),
            ink: Ink::Text,
        },
    ]);
    let mut facts = vec![("Installed", amount(all))];
    if let Some((used, all)) = reading.swap.filter(|(_, all)| *all > 0) {
        facts.push(("Swap", format!("{} of {}", amount(used), amount(all))));
    }
    column.rows("memory", &facts, 0.3);
    let rows: Vec<_> = busiest(&reading.processes, true)
        .into_iter()
        .map(|one| (title(one), amount(one.memory)))
        .collect();
    if !rows.is_empty() {
        column.rows("memory top", &rows, 0.75);
    }
}

fn disks(column: &mut Column, style: Style, disks: &[Disk]) {
    const EACH: f32 = 2.6;
    column.heading("Disks");
    if disks.is_empty() {
        return column.nothing(Sign::Offline, "No disks");
    }
    let rem = column.rem;
    let tile = column.tile((EACH * disks.len() as f32 + 0.6) * rem, NEAR);
    column.put(lay::part("disks tile", tile, Look::Tile { lit: false }));
    let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
    let left = (0.4 * wide).round();
    for (at, disk) in disks.iter().enumerate() {
        let id = &disk.letter;
        let y = tile.y + (0.45 + EACH * at as f32) * rem;
        let name = format!("{} {}", disk.letter, disk.name)
            .trim_end()
            .to_owned();
        let said = match disk.space {
            Some((free, all)) => format!("{} free of {}", amount(free), amount(all)),
            None => "Not answering".into(),
        };
        let rect = Rect::new(x, y, left - 0.5 * rem, 1.6 * rem);
        let look = lay::text(&name, SMALL * rem, Ink::Text);
        column.put(lay::part(&format!("disk {id} name"), rect, look));
        let rect = Rect::new(x + left, y, wide - left, 1.6 * rem);
        let look = lay::aligned(lay::text(&said, SMALL * rem, Ink::Quiet), false, 1.0);
        column.put(Part {
            name: format!("{name}: {said}"),
            role: Role::Text,
            ..lay::part(&format!("disk {id} space"), rect, look)
        });
        if let Some((free, all)) = disk.space.filter(|(_, all)| *all > 0) {
            let share = (1.0 - free as f64 / all as f64).clamp(0.0, 1.0) as f32;
            let ink = warn(share * 100.0 >= style.disk_high, Ink::Accent);
            let rect = Rect::new(x, y + 1.75 * rem, wide, 0.45 * rem);
            column.put(lay::part(
                &format!("disk {id} meter"),
                rect,
                Look::Meter { share, ink },
            ));
        }
    }
}

fn battery(column: &mut Column, style: Style, battery: Option<&Battery>) {
    column.heading("Battery");
    // It can be taken out while the flyout is there.
    let Some(battery) = battery else {
        return column.nothing(Sign::Offline, "No battery");
    };
    let (label, value) = match (battery.plugged, battery.left, battery.full_in) {
        (false, Some(left), _) => ("Time left", duration(left)),
        (true, _, Some(full)) => ("Full in", duration(full)),
        (true, ..) => ("Power", "Plugged in".into()),
        (false, ..) => ("Power", "Battery".into()),
    };
    let low = !battery.plugged && f32::from(battery.charge) <= style.low_charge;
    column.numbers(&[
        Stat {
            id: "charge",
            label: "Charge",
            value: &format!("{}%", battery.charge),
            ink: warn(low, Ink::Accent),
        },
        Stat {
            id: "time",
            label,
            value: &value,
            ink: Ink::Text,
        },
    ]);
    let health = battery
        .health
        .map(|health| ("Health", format!("{health}%")));
    let cycles = battery.cycles.map(|cycles| ("Cycles", cycles.to_string()));
    let rows: Vec<_> = health.into_iter().chain(cycles).collect();
    if !rows.is_empty() {
        column.rows("battery", &rows, 0.3);
    }
}

fn pc(column: &mut Column, reading: &Reading) {
    column.heading("This PC");
    let mut rows = Vec::new();
    if !reading.name.is_empty() {
        rows.push(("Name", reading.name.clone()));
    }
    if !reading.system.is_empty() {
        rows.push(("System", reading.system.clone()));
    }
    rows.push(("Uptime", duration(reading.uptime)));
    column.rows("pc", &rows, 0.3);
}

/// What a click on this section shows. `history` has its percentages first.
pub fn sheet(
    of: Item,
    reading: &Reading,
    drives: &[Disk],
    history: &History,
    style: Style,
) -> Sheet {
    let mut column = Column::new(style.rem);
    match of {
        Item::Memory => memory(&mut column, style, reading, history),
        Item::Disk => disks(&mut column, style, drives),
        Item::Battery => battery(&mut column, style, reading.battery.as_ref()),
        _ => {
            processor(&mut column, style, reading, history);
            column.apart();
            pc(&mut column, reading);
        }
    }
    column.end()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn said(sheet: &Sheet, id: &str) -> String {
        match &sheet.find(id).unwrap_or_else(|| panic!("no {id}")).look {
            Look::Text { text, .. } => text.clone(),
            other => panic!("{id} is {other:?}"),
        }
    }

    #[test]
    fn amounts_and_times_are_short() {
        assert_eq!(amount(0), "0 B");
        assert_eq!(amount(19 * GIB + GIB / 2), "19.5 GiB");
        assert_eq!(amount(1863 * GIB), "1.82 TiB");
        assert_eq!(duration(59), "0 min");
        assert_eq!(duration(7_500), "2 h 5 min");
        assert_eq!(duration(3 * 86400 + 4 * 3600 + 59), "3 d 4 h");
    }

    #[test]
    fn processes_of_one_name_are_one() {
        let all = grouped([
            ("app.exe".into(), 1.0, 10),
            ("App.exe".into(), 2.0, 20),
            ("other".into(), 2.5, 100),
        ]);
        let first = busiest(&all, false)[0];
        assert_eq!(
            (title(first).as_str(), first.cpu, first.memory),
            ("app.exe ×2", 3.0, 30)
        );
        assert_eq!(busiest(&all, true)[0].name, "other");
        let many = grouped((0..20).map(|at| (format!("p{at}"), at as f32, 0)));
        assert_eq!(busiest(&many, false).len(), MOST);
        assert_eq!(busiest(&many, false)[0].name, "p19");
    }

    #[test]
    fn a_battery_says_what_its_counters_mean() {
        let mut one = Battery {
            plugged: true,
            ..Battery::default()
        };
        one.count(50_000, 45_000, Some(30_000), Some(30_000));
        assert_eq!((one.health, one.full_in), (Some(90), Some(1800)));
        let mut unknown = Battery::default();
        unknown.count(0, 0, None, None);
        assert_eq!(unknown, Battery::default());
    }

    #[test]
    fn each_section_shows_only_its_own() {
        let mut reading = Reading {
            speed: Some(3500),
            cores: 48,
            threads: 96,
            memory: (19 * GIB, 32 * GIB),
            swap: Some((GIB, 8 * GIB)),
            processes: grouped([("a".into(), 12.0, GIB), ("a".into(), 0.25, GIB)]),
            name: "A-PC".into(),
            system: "Windows".into(),
            uptime: 7_500,
            ..Reading::default()
        };
        let drives = [
            Disk {
                letter: "C:".into(),
                name: "System".into(),
                space: Some((50 * GIB, 1000 * GIB)),
            },
            Disk {
                letter: "E:".into(),
                ..Disk::default()
            },
        ];
        let mut used = History::default();
        used.push(1.0, [85.0, 0.0]);
        let style = Style::of(&Settings::default());
        let make = |reading: &Reading, of| sheet(of, reading, &drives, &used, style);
        let headings = |sheet: &Sheet| -> Vec<String> {
            let words = ["Processor", "Memory", "Disks", "Battery", "This PC"];
            let parts = sheet
                .parts
                .iter()
                .filter(|part| words.contains(&part.id.as_str()));
            parts.map(|part| part.id.clone()).collect()
        };
        let cpu = make(&reading, Item::Cpu);
        assert_eq!(headings(&cpu), ["Processor", "This PC"]);
        assert_eq!(said(&cpu, "cpu use"), "85%");
        assert!(matches!(
            cpu.find("cpu use").unwrap().look,
            Look::Text {
                ink: Ink::Alert,
                ..
            }
        ));
        assert_eq!(said(&cpu, "cpu speed"), "3.50 GHz");
        assert_eq!(said(&cpu, "cores 0 value"), "48 cores, 96 threads");
        assert_eq!(said(&cpu, "cpu top 0 label"), "a ×2");
        assert_eq!(said(&cpu, "cpu top 0 value"), "12%");
        assert_eq!(said(&cpu, "pc 2 value"), "2 h 5 min");

        let memory = make(&reading, Item::Memory);
        assert_eq!(headings(&memory), ["Memory"]);
        assert_eq!(said(&memory, "memory top 0 value"), "2.00 GiB");
        assert_eq!(said(&memory, "memory 1 value"), "1.00 GiB of 8.00 GiB");

        let disks = make(&reading, Item::Disk);
        assert_eq!(headings(&disks), ["Disks"]);
        assert_eq!(said(&disks, "disk C: name"), "C: System");
        assert_eq!(said(&disks, "disk C: space"), "50.0 GiB free of 1000 GiB");
        assert_eq!(said(&disks, "disk E: space"), "Not answering");
        assert!(disks.find("disk E: meter").is_none());
        assert_eq!(
            disks.find("disk C: meter").unwrap().look,
            Look::Meter {
                share: 0.95,
                ink: Ink::Alert
            }
        );

        let none = make(&reading, Item::Battery);
        assert_eq!(headings(&none), ["Battery"]);
        assert_eq!(said(&none, "nothing"), "No battery");
        reading.battery = Some(Battery {
            charge: 15,
            left: Some(1500),
            health: Some(91),
            cycles: Some(120),
            ..Battery::default()
        });
        let with = make(&reading, Item::Battery);
        assert_eq!(headings(&with), ["Battery"]);
        assert_eq!(
            (said(&with, "charge"), said(&with, "time")),
            ("15%".into(), "25 min".into())
        );
        assert_eq!(said(&with, "battery 1 value"), "120");

        let bare = |of| sheet(of, &Reading::default(), &[], &History::default(), style);
        let cpu = bare(Item::Cpu);
        assert!(cpu.find("cpu speed").is_none() && cpu.find("cpu top tile").is_none());
        assert_eq!(said(&bare(Item::Disk), "nothing"), "No disks");
    }
}
