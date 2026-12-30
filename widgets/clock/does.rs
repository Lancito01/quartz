//! What using a part of the panel does.

use super::home::{Do, sheet::{row_of, todo_of}};
use quartz_widget::{
    Host,
    flyout::{Act, Part, Role, Sheet},
    json,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Does {
    /// So many months on in the calendar, or back, and back to today's.
    Month(i32),
    Today,
    /// Shows what's on that day, by its number.
    Day(i64),
    Home(Do),
    /// Leaves the sign on the bar out for the program with this file, or has it there again.
    Quiet(String),
}

impl Does {
    pub fn act(&self) -> Act {
        Host::act(json::to_string(self).unwrap_or_default())
    }

    pub fn read(act: &str) -> Option<Self> {
        json::from_str(act).ok()
    }

    pub fn of(part: &Part) -> Option<Self> {
        match part.act.as_ref()? {
            Act::Widget(act) => Self::read(act),
            _ => None,
        }
    }

    /// What a button that only shows a sign does.
    fn tip<'a>(&self, part: &'a Part) -> Option<&'a str> {
        Some(match (self, &part.role) {
            (Self::Month(..=-1), _) => "Previous month",
            (Self::Month(_), _) => "Next month",
            (Self::Today, _) => "Back to today",
            (Self::Home(does), _) => return does.tip(part),
            (Self::Quiet(_), Role::Toggle(true)) => "Leave off the bar",
            (Self::Quiet(_), _) => "Show on the bar",
            (Self::Day(_), _) => return None,
        })
    }
}

/// Says of each part what its tip is, which row of the list it goes with, and whether it comes in with another month.
pub fn finish(sheet: &mut Sheet) {
    for part in &mut sheet.parts {
        part.tip = Does::of(part).and_then(|does| does.tip(part).map(super::home::sheet::wrap));
        part.of = todo_of(&part.id).map(row_of);
        part.slides = part.id.starts_with("day ") || part.id.starts_with("week ");
    }
}
