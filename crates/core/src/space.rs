//! How much of the screen the bar takes for itself, so that other windows end where it begins.

use crate::settings::Settings;

/// From the edge of the screen to the end of the bar, by the font's scale.
pub fn depth(settings: &Settings, scale: f32) -> i32 {
    let bar = &settings.bar;
    let margin = if bar.attached { 0.0 } else { bar.margin };
    ((margin + bar.height) * scale).ceil() as i32
}

/// Of that, what to ask Windows for when `taken` is what's gone from this edge already and `ours` the part of it that we
/// have. The bar lies over a taskbar on its edge, so that one's space counts for both.
pub fn share(depth: i32, taken: i32, ours: i32) -> i32 {
    (depth - (taken - ours).max(0)).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_end_where_the_bar_begins() {
        let mut settings = Settings::default();
        (settings.bar.height, settings.bar.margin) = (40.0, 8.0);
        assert_eq!(depth(&settings, 1.0), 48);
        assert_eq!(depth(&settings, 1.25), 60);
        settings.bar.attached = true;
        assert_eq!(depth(&settings, 1.0), 40);
    }

    #[test]
    fn a_taskbar_on_the_same_edge_counts() {
        assert_eq!(share(48, 0, 0), 48);
        // Asked again, nothing changes, and a higher bar only adds to it.
        assert_eq!(share(48, 48, 48), 48);
        assert_eq!(share(60, 48, 48), 60);
        // With a taskbar that's lower than the bar, and one that's higher.
        assert_eq!(share(60, 48, 0), 12);
        assert_eq!(share(60, 60, 12), 12);
        assert_eq!(share(40, 48, 0), 0);
        // The taskbar went away.
        assert_eq!(share(60, 12, 12), 60);
        // Windows hasn't caught up with what we asked for yet.
        assert_eq!(share(48, 0, 48), 48);
    }
}
