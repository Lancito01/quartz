//! A graph of the memory in use, how much there is, and the programs that hold the most.

use quartz_widget::{
    flyout::{Ink, Sheet},
    graph::History,
    lay::{Column, Stat},
    private::system::{Reading, amount, busiest},
};

pub fn sheet(reading: &Reading, history: &History, rem: f32, high: f32) -> Sheet {
    let mut column = Column::new(rem);
    column.heading("Memory");
    column.percent("memory", history, Ink::Second, "memory use");
    let usage = history.last()[0] as f32;
    let (used, all) = reading.memory;
    column.numbers(&[
        Stat {
            id: "memory use",
            label: "In use",
            value: &format!("{usage:.0}%"),
            ink: if usage >= high { Ink::Alert } else { Ink::Second },
        },
        Stat { id: "memory used", label: "Used", value: &amount(used), ink: Ink::Text },
    ]);
    let mut facts = vec![("Installed", amount(all))];
    if let Some((used, all)) = reading.swap.filter(|(_, all)| *all > 0) {
        facts.push(("Swap", format!("{} of {}", amount(used), amount(all))));
    }
    column.rows("memory", &facts, 0.3);
    let rows: Vec<_> = busiest(&reading.processes, true)
        .into_iter()
        .map(|one| (one.title(), amount(one.memory)))
        .collect();
    if !rows.is_empty() {
        column.rows("memory top", &rows, 0.75);
    }
    column.end()
}
