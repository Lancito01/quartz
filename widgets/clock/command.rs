//! `quartz.exe timer`, which has the running copy start one.

use super::home::time;
use quartz_widget::Ran;
use std::path::Path;

pub const NAME: &str = "timer";
pub const HELP: &str = "quartz timer <time> [name]    like: quartz timer 5m Tea, or 1:30, or 90s";

pub fn run(_kept: &Path, typed: &str) -> Ran {
    match time::read(typed) {
        Some((length, _)) => Ran::Told(format!("{} started", time::words(length))),
        None => Ran::Wrong("That isn't a time. Like: quartz timer 5m Tea, or 1:30, or 90s".into()),
    }
}
