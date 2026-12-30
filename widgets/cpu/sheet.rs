//! A graph of the processor's use, how much and how fast, the busiest programs, and the PC.

use quartz_widget::{
    duration,
    flyout::{Ink, Sheet},
    graph::History,
    lay::{Column, Stat},
    private::system::{Reading, busiest},
};

fn processor(column: &mut Column, high: f32, reading: &Reading, history: &History) {
    column.heading("Processor");
    column.percent("cpu", history, Ink::Accent, "processor use");
    let usage = history.last()[0] as f32;
    let speed = reading.speed.map(|mhz| format!("{:.2} GHz", f64::from(mhz) / 1000.0));
    let said = format!("{usage:.0}%");
    let mut stats = vec![Stat {
        id: "cpu use",
        label: "Usage",
        value: &said,
        ink: if usage >= high { Ink::Alert } else { Ink::Accent },
    }];
    if let Some(speed) = &speed {
        stats.push(Stat { id: "cpu speed", label: "Base speed", value: speed, ink: Ink::Text });
    }
    column.numbers(&stats);
    let (cores, threads) = (reading.cores, reading.threads);
    column.rows("cores", &[("Cores", format!("{cores} cores, {threads} threads"))], 0.3);
    let rows: Vec<_> = busiest(&reading.processes, false)
        .into_iter()
        .map(|one| {
            let share = if one.cpu >= 9.95 {
                format!("{:.0}%", one.cpu)
            } else {
                format!("{:.1}%", one.cpu)
            };
            (one.title(), share)
        })
        .collect();
    if !rows.is_empty() {
        column.rows("cpu top", &rows, 0.75);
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

pub fn sheet(reading: &Reading, history: &History, rem: f32, high: f32) -> Sheet {
    let mut column = Column::new(rem);
    processor(&mut column, high, reading, history);
    column.apart();
    pc(&mut column, reading);
    column.end()
}
