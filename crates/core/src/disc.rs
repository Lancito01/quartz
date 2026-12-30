//! A round field that's pointed at in two directions: what's on it, where a point of it is, and how it's painted.
//! Places on it are from its middle, with the rim at 1, and `y` going down.

use crate::{color::Rgb, panel::Rect};
use std::f32::consts::TAU;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Disc {
    /// Every colour: the hue by the way round, clockwise from the top, and the saturation by how far out, white in the
    /// middle.
    Wheel,
    /// These colours from the top to the bottom.
    Ramp(Vec<Rgb>),
}

/// Where the knob of a disc is, if it has one to show.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Spot {
    pub at: Option<(f32, f32)>,
    /// How far an arrow key moves it.
    pub step: f32,
    /// The place in words.
    pub said: String,
}

/// The nearest place on the disc.
pub fn within((x, y): (f32, f32)) -> (f32, f32) {
    let far = x.hypot(y).max(1.0);
    (x / far, y / far)
}

/// Where on a disc that fills `rect` a point of the sheet is.
pub fn place(rect: Rect, (x, y): (f32, f32)) -> (f32, f32) {
    let radius = (rect.width.min(rect.height) / 2.0).max(1.0);
    let from = |at: f32, start: f32, length: f32| (at - start - length / 2.0) / radius;
    within((from(x, rect.x, rect.width), from(y, rect.y, rect.height)))
}

/// The hue in degrees and the saturation of a place on a wheel.
pub fn colour((x, y): (f32, f32)) -> (f32, f32) {
    let turn = x.atan2(-y).rem_euclid(TAU);
    (turn.to_degrees(), x.hypot(y).min(1.0))
}

/// The place on a wheel of a hue and saturation.
pub fn of_colour(hue: f32, sat: f32) -> (f32, f32) {
    let (sin, cos) = hue.to_radians().sin_cos();
    (sat * sin, -sat * cos)
}

impl Disc {
    fn at(&self, x: f32, y: f32) -> Rgb {
        match self {
            Self::Wheel => {
                let (hue, sat) = colour((x, y));
                let channel = |offset: f32| {
                    let at = (offset + hue / 60.0).rem_euclid(6.0);
                    let part = 1.0 - sat * at.min(4.0 - at).clamp(0.0, 1.0);
                    (part * 255.0).round() as u32
                };
                Rgb(channel(5.0) << 16 | channel(3.0) << 8 | channel(1.0))
            }
            Self::Ramp(stops) => {
                let last = stops.len().saturating_sub(1);
                let along = ((y + 1.0) / 2.0).clamp(0.0, 1.0) * last as f32;
                let from = (along as usize).min(last.saturating_sub(1));
                let get = |at: usize| stops.get(at.min(last)).copied().unwrap_or(Rgb(0));
                get(from).mix(get(from + 1), along - from as f32)
            }
        }
    }

    /// Premultiplied BGRA pixels, `side` by `side`, with a smooth rim.
    pub fn pixels(&self, side: u32) -> Vec<u8> {
        let radius = side as f32 / 2.0;
        let mut pixels = Vec::with_capacity((side * side * 4) as usize);
        for row in 0..side {
            for column in 0..side {
                let (dx, dy) = (column as f32 + 0.5 - radius, row as f32 + 0.5 - radius);
                let alpha = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
                let [r, g, b] = self.at(dx / radius, dy / radius).bytes();
                let under = |channel: u8| (f32::from(channel) * alpha).round() as u8;
                pixels.extend([under(b), under(g), under(r), (255.0 * alpha).round() as u8]);
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_is_white_in_the_middle_and_its_places_are_its_colours() {
        for (hue, sat) in [(0.0, 1.0), (90.0, 0.5), (240.0, 1.0)] {
            let (h, s) = colour(of_colour(hue, sat));
            assert!((h - hue).abs() < 0.01 && (s - sat).abs() < 0.001, "{h} {s}");
        }
        let pixels = Disc::Wheel.pixels(101);
        let at = |x: usize, y: usize| &pixels[(y * 101 + x) * 4..][..4];
        assert_eq!(at(50, 50), [255, 255, 255, 255]);
        // Red at the top, and nothing in the corners.
        assert!(at(50, 1)[2] == 255 && at(50, 1)[1] < 20);
        assert_eq!(at(0, 0)[3], 0);
        let rect = Rect::new(10.0, 10.0, 100.0, 100.0);
        assert_eq!(place(rect, (60.0, -500.0)), (0.0, -1.0));
    }

    #[test]
    fn a_ramp_goes_from_top_to_bottom() {
        let ramp = Disc::Ramp(vec![Rgb(0x0000ff), Rgb(0xff0000)]);
        let pixels = ramp.pixels(100);
        let at = |y: usize| &pixels[(y * 100 + 50) * 4..][..3];
        assert!(at(1)[0] > 240 && at(98)[2] > 240);
    }
}
