//! How the time is written.

use crate::settings::Show;

/// Windows' own pattern for the time, like `h:mm tt`, made to have 24 or 12 hours if that's asked for.
pub fn pattern(usual: &str, use24h: Show) -> String {
    let has24 = usual.contains('H');
    match use24h {
        Show::Always if !has24 => {
            let kept: String = usual
                .chars()
                .filter(|letter| *letter != 't')
                .map(|letter| if letter == 'h' { 'H' } else { letter })
                .collect();
            kept.trim().into()
        }
        Show::Never if has24 => {
            // A nine is `9:00 PM` with 12 hours, also where it's `09:00` with 24.
            let kept = usual.replace("HH", "h").replace('H', "h");
            if kept.contains('t') {
                kept
            } else {
                kept + " tt"
            }
        }
        _ => usual.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_can_be_forced_either_way() {
        for (usual, forced24, forced12) in [
            ("h:mm tt", "H:mm", "h:mm tt"),
            ("hh:mm:ss tt", "HH:mm:ss", "hh:mm:ss tt"),
            ("HH:mm", "HH:mm", "h:mm tt"),
            ("H.mm.ss", "H.mm.ss", "h.mm.ss tt"),
            ("tt h:mm", "H:mm", "tt h:mm"),
        ] {
            assert_eq!(pattern(usual, Show::Auto), usual);
            assert_eq!(pattern(usual, Show::Always), forced24);
            assert_eq!(pattern(usual, Show::Never), forced12);
        }
    }
}
