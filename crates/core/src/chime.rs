//! The sounds for something that ended or begins, made here from a few notes, as a file of Windows' own kind.

use std::f32::consts::TAU;

const RATE: u32 = 44_100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chime {
    /// A timer or a round is over.
    Ended,
    /// Something in the calendars begins.
    Begins,
}

impl Chime {
    /// Notes in Hz, and when each starts, in seconds.
    fn notes(self) -> &'static [(f32, f32)] {
        match self {
            Self::Ended => &[
                (659.26, 0.0),
                (783.99, 0.14),
                (1046.5, 0.28),
                (659.26, 0.8),
                (783.99, 0.94),
                (1046.5, 1.08),
            ],
            Self::Begins => &[(587.33, 0.0), (880.0, 0.2)],
        }
    }

    /// Soft bells: every note rings on under the next ones.
    fn samples(self) -> Vec<i16> {
        const RING: f32 = 1.1;
        let notes = self.notes();
        let last = notes.iter().fold(0.0_f32, |last, (_, at)| last.max(*at));
        let count = ((last + RING) * RATE as f32) as usize;
        let sample = |index: usize| {
            let time = index as f32 / RATE as f32;
            let rung = notes.iter().map(|(hertz, at)| {
                let since = time - at;
                if !(0.0..RING).contains(&since) {
                    return 0.0;
                }
                // Not cut off at either end, which would click.
                let shape = (since / 0.006).min(1.0) * ((RING - since) / 0.05).min(1.0);
                let tone = |times: f32, fades: f32| {
                    (TAU * hertz * times * since).sin() * (-since * fades).exp()
                };
                shape * (tone(1.0, 5.0) + 0.3 * tone(2.0, 8.0) + 0.1 * tone(3.0, 12.0))
            });
            (rung.sum::<f32>() * 0.16 * f32::from(i16::MAX)) as i16
        };
        (0..count).map(sample).collect()
    }

    /// One channel of 16 bits.
    pub fn wav(self) -> Vec<u8> {
        Self::file(self.samples())
    }

    /// The same with a rest after it, to be played again and again.
    pub fn looped(self) -> Vec<u8> {
        let mut samples = self.samples();
        samples.resize(samples.len() + RATE as usize, 0);
        Self::file(samples)
    }

    fn file(samples: Vec<i16>) -> Vec<u8> {
        let size = samples.len() as u32 * 2;
        let mut file = Vec::with_capacity(size as usize + 44);
        file.extend(b"RIFF");
        file.extend((size + 36).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        for number in [1u16, 1] {
            file.extend(number.to_le_bytes());
        }
        file.extend(RATE.to_le_bytes());
        file.extend((RATE * 2).to_le_bytes());
        for number in [2u16, 16] {
            file.extend(number.to_le_bytes());
        }
        file.extend(b"data");
        file.extend(size.to_le_bytes());
        samples
            .iter()
            .for_each(|sample| file.extend(sample.to_le_bytes()));
        file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_short_soft_and_without_clicks() {
        for chime in [Chime::Ended, Chime::Begins] {
            let (samples, file) = (chime.samples(), chime.wav());
            assert_eq!(file.len(), 44 + samples.len() * 2);
            assert_eq!(file[4..8], (file.len() as u32 - 8).to_le_bytes());
            let seconds = samples.len() as f32 / RATE as f32;
            assert!((1.0..2.5).contains(&seconds), "{chime:?} {seconds}");
            let loudest = samples.iter().map(|sample| sample.unsigned_abs()).max();
            assert!((3_000..20_000).contains(&loudest.unwrap()), "{loudest:?}");
            let jump = |pair: &[i16]| pair[0].abs_diff(pair[1]);
            assert!(samples.windows(2).map(jump).max() < Some(4_000));
            assert!(samples[0] == 0 && samples[samples.len() - 1].abs() < 50);
        }
    }
}
