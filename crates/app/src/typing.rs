//! Lines of text that are typed in, in the settings and on flyouts: how they look, and what Windows needs to know of them.

use quartz_core::{color::Rgb, field::is_from_right};
use quartz_gfx::paint::{Painter, Text};
use std::cell::Cell;
use windows::{
    UI::Composition::CompositionBrush,
    Win32::{
        Foundation::{HWND, POINT},
        UI::Input::Ime::*,
    },
};
use windows_core::{Interface, Result};

/// How strong the ground of what's selected is.
const MARKED: f32 = 0.35;

/// A line as it's written, in screen pixels.
pub struct Line {
    text: Text,
    said: String,
    /// From the left end of its room.
    pub caret: f32,
    marked: Vec<(f32, f32)>,
    /// How much of it is past that end, for the caret to be seen.
    pub scroll: f32,
}

impl Line {
    /// `at` is where the caret and the other end of what's selected are, in letters, if someone types there. `before` is how far
    /// it was scrolled.
    pub fn new(
        painter: &Painter,
        said: &str,
        (size, bold): (f32, bool),
        at: Option<(usize, usize)>,
        (room, before): (f32, f32),
    ) -> Result<Self> {
        let text = painter.text(said, size, bold)?;
        let along = text.caret(said, at.map_or(0, |at| at.0))?;
        // Room for the caret itself after the last letter.
        let over = text.width + painter.px(2.0) - room;
        let scroll = match (is_from_right(said), over > 0.0) {
            // It stands at the other end.
            (true, false) => over,
            (true, true) if at.is_none() => over,
            (false, false) => 0.0,
            _ => before
                .min(along)
                .max(along + painter.px(2.0) - room)
                // Spaces at the end of a text from the right hang out at its left.
                .clamp(along.min(0.0), over),
        };
        let marked = match at {
            Some((at, other)) => text.stretches(said, at.min(other), at.max(other))?,
            None => Vec::new(),
        };
        Ok(Self {
            text,
            said: said.into(),
            caret: along - scroll,
            marked,
            scroll,
        })
    }

    /// The letter a click this far from the left end puts the caret before.
    pub fn letter_at(&self, x: f32) -> Result<usize> {
        self.text.letter_at(&self.said, x + self.scroll)
    }

    /// As much of it as there's room for, in the middle from top to bottom.
    pub fn paint(
        &self,
        painter: &Painter,
        (width, height): (f32, f32),
        rgb: Rgb,
        mark: Rgb,
    ) -> Result<CompositionBrush> {
        let y = ((height - self.text.height) / 2.0).round();
        let surface = painter.surface(width, height, |canvas| {
            for (x, wide) in &self.marked {
                let (left, right) = (x - self.scroll, x + wide - self.scroll);
                let (top, bottom) = (y, y + self.text.height);
                let around = [(left, top), (right, top), (right, bottom), (left, bottom)];
                let around = around.map(|(x, y)| windows_numerics::Vector2 { X: x, Y: y });
                canvas.fill(&around, mark, MARKED)?;
            }
            canvas.text(&self.text, -self.scroll, y, rgb)
        })?;
        painter.brush(&surface)?.cast()
    }
}

/// The letter that came as a `WM_CHAR`. Those beyond the usual ones come in two halves, and keys like Enter send some that
/// nobody wants to see.
pub fn letter(unit: usize) -> Option<char> {
    thread_local!(static HALF: Cell<Option<u16>> = const { Cell::new(None) });
    let unit = unit as u16;
    if (0xd800..0xdc00).contains(&unit) {
        HALF.set(Some(unit));
        return None;
    }
    let units = HALF.take().into_iter().chain([unit]);
    let whole = char::decode_utf16(units).next()?.ok()?;
    (!whole.is_control()).then_some(whole)
}

/// Has what's written in several steps, as in Chinese or Japanese, show at the caret: here in the window, and so high.
pub fn compose_at(window: HWND, (x, y): (f32, f32), high: f32) {
    unsafe {
        let context = ImmGetContext(window);
        if context.is_invalid() {
            return;
        }
        let point = |y: f32| POINT {
            x: x as i32,
            y: y as i32,
        };
        let form = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: point(y),
            ..Default::default()
        };
        _ = ImmSetCompositionWindow(context, &form);
        let form = CANDIDATEFORM {
            dwStyle: CFS_CANDIDATEPOS,
            ptCurrentPos: point(y + high),
            ..Default::default()
        };
        _ = ImmSetCandidateWindow(context, &form);
        _ = ImmReleaseContext(window, context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;

    #[test]
    fn letters_come_in_halves() {
        let all = "a\u{1f600}é\r".encode_utf16();
        let read: String = all.filter_map(|unit| letter(unit.into())).collect();
        assert_eq!(read, "a\u{1f600}é");
        // Half of one alone is none, and takes nothing along but itself.
        assert_eq!([0xd83d, 0x41, 0x42].map(letter), [None, None, Some('B')]);
    }

    #[test]
    fn the_caret_is_always_seen() {
        with_kits(1, |kit, _, _| {
            carets(&kit.painter).unwrap();
        });
    }

    fn carets(painter: &Painter) -> Result<()> {
        for said in [
            "",
            "short",
            &"long ".repeat(50),
            &"שלום abc ".repeat(20),
            &"\u{1f469}\u{200d}\u{1f4bb}".repeat(60),
        ] {
            let count = said.chars().count();
            let (room, mut scroll) = (200.0, 0.0);
            for at in (0..=count).chain((0..count).rev()).step_by(3) {
                let line = Line::new(painter, said, (14.0, false), Some((at, 0)), (room, scroll))?;
                assert!(
                    (0.0..=room).contains(&line.caret),
                    "{said} {at}: {}",
                    line.caret
                );
                line.paint(painter, (room, 30.0), Rgb(0), Rgb(0xff))?;
                scroll = line.scroll;
            }
        }
        // A click finds the letter whose caret is there, whichever way it's read.
        for said in ["Hello there", "שלום לכם"] {
            for at in 0..=said.chars().count() {
                let line = Line::new(painter, said, (14.0, false), Some((at, at)), (900.0, 0.0))?;
                assert_eq!(line.letter_at(line.caret)?, at, "{said}");
            }
        }
        Ok(())
    }
}
