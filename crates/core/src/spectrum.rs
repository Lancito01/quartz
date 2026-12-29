//! How loud five bands of a sound are, from bass to treble.

use crate::equalizer::BARS;
use std::f32::consts::PI;

pub const SAMPLE_RATE: u32 = 24_000;
/// 43 ms, long enough to tell a 40 Hz bass from the band above it.
pub const SIZE: usize = 1024;
const LOW: f32 = 40.0;
const HIGH: f32 = 11_000.0;

pub struct Spectrum {
    window: Vec<f32>,
    /// `cos` and `-sin` for each step round half the circle.
    twiddles: Vec<(f32, f32)>,
    /// The last `SIZE` samples, oldest at `next`.
    ring: Vec<f32>,
    next: usize,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Default for Spectrum {
    fn default() -> Self {
        let turn = |i: usize| 2.0 * PI * i as f32 / SIZE as f32;
        Self {
            window: (0..SIZE).map(|i| 0.5 - 0.5 * turn(i).cos()).collect(),
            twiddles: (0..SIZE / 2)
                .map(|i| (turn(i).cos(), -turn(i).sin()))
                .collect(),
            ring: vec![0.0; SIZE],
            next: 0,
            re: vec![0.0; SIZE],
            im: vec![0.0; SIZE],
        }
    }
}

impl Spectrum {
    pub fn push(&mut self, samples: &[f32]) {
        for &sample in &samples[samples.len().saturating_sub(SIZE)..] {
            self.ring[self.next] = if sample.is_finite() { sample } else { 0.0 };
            self.next = (self.next + 1) % SIZE;
        }
    }

    /// The amplitude of each band, where a full-scale tone is about 1.
    pub fn bands(&mut self) -> [f32; BARS] {
        if self.ring.iter().all(|s| *s == 0.0) {
            return [0.0; BARS];
        }
        for i in 0..SIZE {
            let to = i.reverse_bits() >> (usize::BITS - SIZE.trailing_zeros());
            self.re[to] = self.ring[(self.next + i) % SIZE] * self.window[i];
            self.im[to] = 0.0;
        }
        self.transform();

        let step = (HIGH / LOW).powf(1.0 / BARS as f32);
        std::array::from_fn(|band| {
            let edge = |i: usize| {
                (LOW * step.powi(i as i32) * SIZE as f32 / SAMPLE_RATE as f32).round() as usize
            };
            let from = edge(band).max(1);
            let to = edge(band + 1).max(from + 1);
            let energy: f32 = (from..to)
                .map(|i| self.re[i] * self.re[i] + self.im[i] * self.im[i])
                .sum();
            // A Hann window spreads a tone over bins whose energies add up to 3/2 of its peak's, which is SIZE / 4.
            (energy / 1.5).sqrt() * 4.0 / SIZE as f32
        })
    }

    fn transform(&mut self) {
        let mut half = 1;
        while half < SIZE {
            let stride = SIZE / 2 / half;
            for start in (0..SIZE).step_by(half * 2) {
                for k in 0..half {
                    let (cos, sin) = self.twiddles[k * stride];
                    let (a, b) = (start + k, start + k + half);
                    let re = self.re[b] * cos - self.im[b] * sin;
                    let im = self.re[b] * sin + self.im[b] * cos;
                    (self.re[b], self.im[b]) = (self.re[a] - re, self.im[a] - im);
                    self.re[a] += re;
                    self.im[a] += im;
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hertz: f32, amplitude: f32) -> [f32; BARS] {
        let mut spectrum = Spectrum::default();
        let samples: Vec<f32> = (0..SIZE * 2)
            .map(|i| amplitude * (2.0 * PI * hertz * i as f32 / SAMPLE_RATE as f32).sin())
            .collect();
        spectrum.push(&samples);
        spectrum.bands()
    }

    #[test]
    fn each_tone_lands_in_its_own_band() {
        for (band, hertz) in [70.0, 200.0, 600.0, 1900.0, 6000.0].into_iter().enumerate() {
            let bands = tone(hertz, 0.5);
            let loudest = (0..BARS)
                .max_by(|a, b| bands[*a].total_cmp(&bands[*b]))
                .unwrap();
            assert_eq!(loudest, band, "{hertz} Hz gave {bands:?}");
            assert!(
                (bands[band] - 0.5).abs() < 0.05,
                "{hertz} Hz gave {bands:?}"
            );
        }
    }

    #[test]
    fn silence_is_zero() {
        assert_eq!(Spectrum::default().bands(), [0.0; BARS]);
    }

    #[test]
    fn small_pieces_add_up_to_the_same() {
        let samples: Vec<f32> = (0..3000).map(|i| (i as f32 * 0.3).sin()).collect();
        let (mut whole, mut pieces) = (Spectrum::default(), Spectrum::default());
        whole.push(&samples);
        samples.chunks(77).for_each(|piece| pieces.push(piece));
        for (a, b) in whole.bands().iter().zip(pieces.bands()) {
            assert!((a - b).abs() < 1e-4);
        }
    }
}
