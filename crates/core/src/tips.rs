//! What the bar says about itself, when something about it changed.

use crate::{
    keys::{Combo, Shortcut},
    settings::Keys,
};

/// What goes with the sign that clicks go through when its section is hidden, said before it is.
pub fn without_sign(keys: &Keys, write: impl Fn(Combo) -> String) -> String {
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

/// What's said before the settings button is hidden.
pub const WITHOUT_GEAR: &str = "You can always open these settings by right-clicking anywhere on the bar. While clicks go \
     through the bar, start Quartz again instead.";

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
    fn what_goes_with_the_sign_names_the_key_if_there_is_one() {
        let none = Settings::default().keys;
        let set = Settings::read(r#"{"keys":{"clickThrough":"F9"}}"#).0.keys;
        let write = |combo: Combo| combo.to_string();
        assert!(without_sign(&none, write).contains("off, use the switch on the Layout"));
        assert!(without_sign(&set, write).contains("F9, or use the switch"));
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
