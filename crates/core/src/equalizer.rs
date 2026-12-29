//! Turns the loudness of each band into bar heights that look as lively at any volume, the way neosoft does.

pub const BARS: usize = 5;

/// How many decibels below the reference the bars still show.
const RANGE: f32 = 30.0;
/// Added to each band over the one before, as music has less energy the higher it goes.
const TILT: f32 = 4.0;
/// How many seconds the reference takes to fall the whole range once the sound gets quieter.
const RELEASE: f32 = 3.0;
/// How much of its height a bar can lose in a second.
const FALL: f32 = 2.4;

#[derive(Debug)]
pub struct Equalizer {
    /// The loudest band lately, in decibels.
    reference: f32,
    heights: [f32; BARS],
}

impl Default for Equalizer {
    fn default() -> Self {
        Self {
            reference: f32::NEG_INFINITY,
            heights: [0.0; BARS],
        }
    }
}

impl Equalizer {
    /// Heights from 0 to 1 for these amplitudes, `elapsed` seconds after the last ones.
    pub fn update(&mut self, bands: [f32; BARS], elapsed: f32) -> [f32; BARS] {
        let elapsed = elapsed.clamp(0.0, 1.0);
        let mut index = 0.0;
        let decibels = bands.map(|amplitude| {
            let tilt = index * TILT;
            index += 1.0;
            // Below this is dither, not sound.
            if amplitude > 1e-6 {
                20.0 * amplitude.log10() + tilt
            } else {
                f32::NEG_INFINITY
            }
        });
        let loudest = decibels.into_iter().fold(f32::NEG_INFINITY, f32::max);
        // Silence keeps the reference, so the next track starts at the same scale.
        if loudest.is_finite() {
            self.reference = loudest.max(self.reference - RANGE / RELEASE * elapsed);
        }
        for (height, value) in self.heights.iter_mut().zip(decibels) {
            let level = if value.is_finite() {
                ((value - self.reference) / RANGE + 1.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            *height = level.max(*height - FALL * elapsed).max(0.0);
        }
        self.heights
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MUSIC: [f32; BARS] = [0.4, 0.2, 0.08, 0.04, 0.01];

    #[test]
    fn looks_the_same_at_any_volume() {
        let loud = Equalizer::default().update(MUSIC, 0.05);
        let quiet = Equalizer::default().update(MUSIC.map(|a| a * 0.05), 0.05);
        for (a, b) in loud.iter().zip(quiet) {
            assert!((a - b).abs() < 1e-4);
        }
    }

    #[test]
    fn adjusts_after_the_volume_drops() {
        let mut equalizer = Equalizer::default();
        equalizer.update(MUSIC, 0.05);
        let quiet = MUSIC.map(|a| a * 0.05);
        let mut heights = [0.0; BARS];
        for _ in 0..100 {
            heights = equalizer.update(quiet, 0.05);
        }
        assert!(heights.iter().any(|h| *h > 0.99));
    }

    #[test]
    fn silence_empties_the_bars_gradually() {
        let mut equalizer = Equalizer::default();
        let first = equalizer.update(MUSIC, 0.05);
        let next = equalizer.update([0.0; BARS], 0.05);
        assert!(next[0] < first[0] && next[0] > 0.5);
        for _ in 0..20 {
            equalizer.update([0.0; BARS], 0.05);
        }
        assert_eq!(equalizer.update([0.0; BARS], 0.05), [0.0; BARS]);
    }

    #[test]
    fn stays_in_range_whatever_comes() {
        let mut equalizer = Equalizer::default();
        for bands in [
            [f32::NAN; BARS],
            [f32::INFINITY; BARS],
            [1e9; BARS],
            [0.0; BARS],
            MUSIC,
        ] {
            for height in equalizer.update(bands, 0.05) {
                assert!((0.0..=1.0).contains(&height), "{height}");
            }
        }
    }
}
