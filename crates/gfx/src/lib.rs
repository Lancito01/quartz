//! Drawing with the Windows compositor. Text and icons are painted once, on the processor, and everything that moves or
//! blurs is moved and blurred by the compositor, without this program.

pub mod effects;
pub mod glass;
pub mod moves;
pub mod outline;
pub mod paint;
pub mod shapes;

use quartz_core::color::Rgb;
use windows::UI::Color;

pub fn color(rgb: Rgb, alpha: f32) -> Color {
    let [r, g, b] = rgb.bytes();
    Color {
        A: (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
        R: r,
        G: g,
        B: b,
    }
}
