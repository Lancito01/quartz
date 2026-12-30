//! What's read of the PC for flyouts, and how sizes and times are said.

use crate::{load, settings::NetworkUnits};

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

pub fn busiest(all: &[Process], by_memory: bool) -> Vec<&Process> {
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

impl Process {
    /// Its name, and how many there are of it.
    pub fn title(&self) -> String {
        match self.count {
            0 | 1 => self.name.clone(),
            count => format!("{} ×{count}", self.name),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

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
            (first.title().as_str(), first.cpu, first.memory),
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
}
