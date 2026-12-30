//! The charge, how long it lasts or takes, and what the battery says of its age.

use quartz_widget::{
    duration,
    flyout::{Ink, Sheet, Sign},
    lay::{Column, Stat},
    private::system::Battery,
};

fn battery(column: &mut Column, low_charge: f32, battery: Option<&Battery>) {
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
    let low = !battery.plugged && f32::from(battery.charge) <= low_charge;
    column.numbers(&[
        Stat {
            id: "charge",
            label: "Charge",
            value: &format!("{}%", battery.charge),
            ink: if low { Ink::Alert } else { Ink::Accent },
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

pub fn sheet(of: Option<&Battery>, rem: f32, low: f32) -> Sheet {
    let mut column = Column::new(rem);
    battery(&mut column, low, of);
    column.end()
}
