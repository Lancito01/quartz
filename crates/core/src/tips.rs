//! What the bar says about itself, when something about it changed.

use crate::{
    keys::{Combo, Shortcut},
    settings::Keys,
};

/// Said once clicks go through, as the bar can't be clicked to turn that off again.
pub fn way_out(keys: &Keys, write: impl Fn(Combo) -> String) -> String {
    match keys.of(Shortcut::ClickThrough) {
        Some(combo) => format!("Clicks go through now. {} turns it off", write(combo)),
        None => "Clicks go through now. To turn it off, start Quartz again".into(),
    }
}

/// What goes with the workspaces when they're hidden, said before they are.
pub fn without_workspaces(keys: &Keys, write: impl Fn(Combo) -> String) -> String {
    let how = match keys.of(Shortcut::ClickThrough) {
        Some(combo) => format!(
            "press {}, or use the switch on the Layout page.",
            write(combo)
        ),
        None => {
            "use the switch on the Layout page. Starting Quartz again opens these settings.".into()
        }
    };
    format!(
        "The click-through icon goes with it, so nothing on the bar will show that clicks go through. To turn click-through \
         off, {how}"
    )
}

/// What's said before the tray is shown.
pub const WITH_TRAY: &str = "This takes over a part of Windows: Quartz stands in for its tray and passes everything on, so the \
     tray on the taskbar goes on as it was. Every program is asked once to say again which icons it has. Turning this off, or \
     quitting Quartz, ends it.";

/// Whether what's in front should lose the focus while the pointer is on the bar. A game that has it reads the mouse itself,
/// and sees clicks that were for the bar. Only a borderless one can lose it without going away.
#[derive(Clone, Copy, Debug, Default)]
pub struct Front {
    pub fills_monitor: bool,
    /// The desktop, the taskbar, or a window of ours.
    pub shell_or_ours: bool,
    /// It has the screen for itself, and would be minimized.
    pub exclusive: bool,
    /// It keeps the pointer to itself, so the pointer isn't on the bar on purpose.
    pub holds_pointer: bool,
}

impl Front {
    pub fn can_wait(self) -> bool {
        self.fills_monitor && !self.shell_or_ours && !self.exclusive && !self.holds_pointer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn the_way_out_names_the_key_if_there_is_one() {
        let none = Settings::default().keys;
        let set = Settings::read(r#"{"keys":{"clickThrough":"F9"}}"#).0.keys;
        let write = |combo: Combo| combo.to_string();
        assert!(way_out(&none, write).contains("start Quartz again"));
        assert!(way_out(&set, write).contains("F9 turns it off"));
        assert!(without_workspaces(&none, write).contains("off, use the switch on the Layout"));
        assert!(without_workspaces(&set, write).contains("F9, or use the switch"));
    }

    #[test]
    fn only_a_borderless_game_has_to_wait() {
        let game = Front {
            fills_monitor: true,
            ..Front::default()
        };
        assert!(game.can_wait());
        for front in [
            Front::default(),
            Front {
                exclusive: true,
                ..game
            },
            Front {
                shell_or_ours: true,
                ..game
            },
            Front {
                holds_pointer: true,
                ..game
            },
        ] {
            assert!(!front.can_wait(), "{front:?}");
        }
    }
}
