//! `quartz.exe statusline`, which Claude Code runs once it's connected.

use quartz_widget::Ran;
use std::path::Path;

pub const NAME: &str = "statusline";
pub const HELP: &str = "quartz statusline           what Claude Code runs once it's connected in the settings";

/// `kept` is the widget's folder.
pub fn run(kept: &Path, _typed: &str) -> Ran {
    Ran::Ended(super::claude_code::run(kept))
}
