use crate::presets::{PRESETS, Theme};

/// An opaque sRGB colour, as `0xrrggbb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u32);

impl Rgb {
    pub fn channels(self) -> [f32; 3] {
        [16, 8, 0].map(|shift| ((self.0 >> shift) & 0xff) as f32 / 255.0)
    }

    pub fn bytes(self) -> [u8; 3] {
        [16, 8, 0].map(|shift| (self.0 >> shift) as u8)
    }

    /// This colour with `part` (0 to 1) of `other` mixed in, like CSS `color-mix(in srgb, …)`.
    pub fn mix(self, other: Rgb, part: f32) -> Rgb {
        let (a, b) = (self.channels(), other.channels());
        let channel = |i: usize| ((a[i] + (b[i] - a[i]) * part) * 255.0).round() as u32;
        Rgb(channel(0) << 16 | channel(1) << 8 | channel(2))
    }

    /// WCAG relative luminance, from 0 to 1.
    pub fn luminance(self) -> f32 {
        let [r, g, b] = self.channels().map(|c| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG contrast, from 1 to 21.
    pub fn contrast(self, other: Rgb) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

pub fn theme(name: &str) -> Option<&'static Theme> {
    PRESETS.iter().find(|theme| theme.name == name)
}

/// How much of the warning colour is in the card of a notice, and of the text in what's less important on it.
pub const NOTICE: f32 = 0.24;
pub const NOTICE_QUIET: f32 = 0.94;

impl Theme {
    pub fn is_dark(&self) -> bool {
        self.bg.luminance() < self.text.luminance()
    }

    /// A tone a step away from the background, for grooves and wells.
    pub fn surface(&self) -> Rgb {
        self.bg.mix(self.text, 0.11)
    }

    /// The theme's own yellow or light orange, or a usual one if it has none.
    pub fn warning(&self) -> Rgb {
        const HUE: f32 = 40.0;
        let own = [
            self.battery_mid,
            self.battery_good,
            self.battery_low,
            self.accent,
            self.memory,
            self.cpu,
            self.disk,
            self.icon,
            self.weather,
            self.click_through,
            self.paused,
            self.volume_start,
            self.volume_end,
        ];
        let off = |rgb: Rgb| {
            let [r, g, b] = rgb.channels();
            let (most, least) = (r.max(g).max(b), r.min(g).min(b));
            // Only reds up to yellows, and no greys.
            let warm = r == most && g >= b && most - least > 0.25;
            warm.then(|| (60.0 * (g - b) / (most - least) - HUE).abs())
        };
        own.into_iter()
            .chain(self.ws)
            .filter_map(|rgb| Some((off(rgb)?, rgb)))
            .filter(|(off, _)| *off < 16.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(Rgb(0xf0a830), |(_, rgb)| rgb)
    }

    /// Which colour a workspace has. A number in its name decides it, so it stays the same when others come and go.
    pub fn workspace(&self, name: &str, position: usize) -> Rgb {
        let digits: String = name
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        let index = digits
            .parse::<usize>()
            .map_or(position, |n| n.wrapping_add(4));
        self.ws[index % 5]
    }
}

/// From this much of a tint on, texts on glass can be read over anything.
pub const READABLE: f32 = 0.3;

/// How much of what's behind glass can come through, as `held_back` says. Glass without a tint is clear, as that's what was
/// asked for, and in between it goes over from one to the other.
pub fn through_glass(theme: &Theme, tint: f32) -> (f32, f32) {
    let (part, more) = held_back(theme, tint);
    let by = (tint / READABLE).min(1.0);
    (1.0 - (1.0 - part) * by, more * by)
}

/// How much of what's behind a tint can come through for a text over it to be read: each channel times the first number,
/// plus the second. Without this, something white behind dark glass gives a grey in the middle, over which none can.
pub fn held_back(theme: &Theme, tint: f32) -> (f32, f32) {
    /// What's asked of text by the WCAG.
    const ENOUGH: f32 = 4.5;
    let dark = theme.is_dark();
    // The worst that can be behind it, once it's held back.
    let worst = |part: f32| {
        let level = ((if dark { part } else { 1.0 - part }) * 255.0).round() as u32;
        theme.bg.mix(Rgb(level * 0x010101), 1.0 - tint)
    };
    let part = (1..=50)
        .rev()
        .map(|part| part as f32 / 50.0)
        .find(|part| theme.text.contrast(worst(*part)) >= ENOUGH)
        .unwrap_or(0.0);
    (part, if dark { 0.0 } else { 1.0 - part })
}

/// The lightness, as shown, at which light and dark text read equally well.
pub const MIDDLE: f32 = 0.47;

/// Whether the same one of a dark and a light text reads over this glass whatever is behind it, or as good as.
pub fn is_steady(theme: &Theme, tint: f32) -> bool {
    let (part, more) = through_glass(theme, tint);
    let over = |level: f32| {
        let level = (level.clamp(0.0, 1.0) * 255.0).round() as u32;
        let [r, g, b] = theme.bg.mix(Rgb(level * 0x010101), 1.0 - tint).channels();
        0.299 * r + 0.587 * g + 0.114 * b
    };
    if theme.is_dark() {
        over(part + more) < MIDDLE + 0.03
    } else {
        over(more) > MIDDLE - 0.03
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_like_css() {
        assert_eq!(Rgb(0x000000).mix(Rgb(0xffffff), 0.5), Rgb(0x808080));
        assert_eq!(Rgb(0x123456).mix(Rgb(0xffffff), 0.0), Rgb(0x123456));
        assert_eq!(Rgb(0x123456).mix(Rgb(0xabcdef), 1.0), Rgb(0xabcdef));
    }

    #[test]
    fn a_text_needs_no_look_behind_enough_of_a_tint() {
        for theme in &crate::presets::PRESETS {
            let steady = [0.0, 0.1, 0.25, 0.3, 0.9].map(|tint| is_steady(theme, tint));
            assert_eq!(steady, [false, false, true, true, true], "{}", theme.name);
        }
    }

    #[test]
    fn a_notice_can_be_read_in_every_theme() {
        for theme in &PRESETS {
            let card = theme.bg.mix(theme.warning(), NOTICE);
            let quiet = card.mix(theme.text, NOTICE_QUIET);
            assert!(theme.text.contrast(card) >= 4.5, "{}", theme.name);
            assert!(quiet.contrast(card) >= 4.5, "{}", theme.name);
        }
    }

    #[test]
    fn contrast_has_the_wcag_range() {
        assert!((Rgb(0).contrast(Rgb(0xffffff)) - 21.0).abs() < 0.01);
        assert!((Rgb(0x777777).contrast(Rgb(0x777777)) - 1.0).abs() < 0.001);
    }

    #[test]
    fn workspace_colour_follows_the_number_in_the_name() {
        let tau = theme("tau").unwrap();
        assert_eq!(tau.workspace("1", 9), tau.ws[0]);
        assert_eq!(tau.workspace("web 5", 0), tau.ws[4]);
        assert_eq!(tau.workspace("6", 0), tau.ws[0]);
        assert_eq!(tau.workspace("0", 0), tau.ws[4]);
        assert_eq!(tau.workspace("chat", 2), tau.ws[2]);
    }

    #[test]
    fn text_on_glass_can_be_read_over_anything() {
        for theme in &PRESETS {
            for tint in [READABLE, 0.55, 0.8, 1.0] {
                let (part, more) = through_glass(theme, tint);
                for level in [0.0, 0.5, 1.0] {
                    let grey = ((level * part + more) * 255.0_f32).round() as u32;
                    let behind = theme.bg.mix(Rgb(grey * 0x010101), 1.0 - tint);
                    let contrast = theme.text.contrast(behind);
                    assert!(contrast > 4.2, "{} {tint} {level}: {contrast}", theme.name);
                }
                assert!(tint == 1.0 || part > 0.1, "{} {tint}: {part}", theme.name);
            }
        }
        // Without a tint it's clear, in every theme.
        assert!(
            PRESETS
                .iter()
                .all(|theme| through_glass(theme, 0.0) == (1.0, 0.0))
        );
        // Enough tint needs nothing held back.
        assert_eq!(through_glass(&PRESETS[0], 1.0), (1.0, 0.0));
    }

    #[test]
    fn every_preset_can_be_read() {
        for theme in &PRESETS {
            let contrast = theme.text.contrast(theme.bg);
            assert!(contrast > 4.5, "{} has {contrast}", theme.name);
        }
        assert_eq!(PRESETS.iter().filter(|t| !t.is_dark()).count(), 2);
    }
}
