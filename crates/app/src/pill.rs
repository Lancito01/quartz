//! Beside the words of a widget while something of it runs or is near: what that is, how long still and how far.

use crate::view::{Kit, Leaving, arrive, place, symbol};
use quartz_core::{color::Rgb, flyout::over, line::Pill};
use quartz_gfx::{color, paint::Painter, shapes::Round};
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows_core::{Interface, Result};

/// Lengths by the font size: from the ends to what's inside, the icon, the room between, and the most a title takes.
const PAD: f32 = 0.6;
const ICON: f32 = 1.1;
const GAP: f32 = 0.45;
const TITLE: f32 = 9.0;
/// How high it is, and the line that says how far it is.
const TALL: f32 = 2.1;
const LINE: f32 = 0.17;

#[derive(Clone, Debug, PartialEq)]
pub struct PillLook {
    pub pill: Pill,
    /// Whether a cover is behind it.
    pub covered: bool,
    pub hovered: bool,
}

/// As much of a text as there's room for, in screen pixels.
fn cut(painter: &Painter, text: &str, (size, bold): (f32, bool), room: f32) -> Result<String> {
    let laid = painter.text(text, size, bold)?;
    if laid.width <= room {
        return Ok(text.into());
    }
    let room = room - painter.text("…", size, bold)?.width;
    let mut count = text.chars().count();
    let mut wide = laid.width;
    while wide > room && count > 0 {
        count = ((count as f32 * room / wide) as usize).min(count - 1);
        let some: String = text.chars().take(count).collect();
        wide = painter.text(&some, size, bold)?.width;
    }
    let some: String = text.chars().take(count).collect();
    Ok(format!("{}…", some.trim_end()))
}

/// What's written on one, and how wide each of the two is, in screen pixels. The time has the room of the longest it gets.
struct Words {
    title: String,
    wide: f32,
    room: f32,
}

fn words(painter: &Painter, size: f32, pill: &Pill) -> Result<Words> {
    let title = cut(
        painter,
        &pill.title,
        (size, pill.lit),
        painter.px(TITLE * size),
    )?;
    Ok(Words {
        wide: painter.text(&title, size, pill.lit)?.width,
        room: match pill.widest.as_str() {
            "" => 0.0,
            widest => painter.text(widest, size, true)?.width,
        },
        title,
    })
}

/// At 100% scaling, with `size` being the font's.
pub fn width(painter: &Painter, size: f32, pill: &Pill) -> Result<f32> {
    let words = words(painter, size, pill)?;
    let gaps = if words.room > 0.0 { 2.0 } else { 1.0 };
    Ok((2.0 * PAD + ICON + gaps * GAP) * size + (words.wide + words.room) / painter.scale)
}

/// One pill, for as long as only its time and how far it is are different.
struct Shown {
    look: PillLook,
    root: ContainerVisual,
    ground: Round,
    line: Option<Round>,
    time: SpriteVisual,
    /// Where the time ends, and how wide the line can get.
    end: f32,
    wide: f32,
    ink: Rgb,
}

pub struct Runs {
    into: ContainerVisual,
    shown: Option<Shown>,
}

impl Runs {
    pub fn new(into: &ContainerVisual) -> Self {
        Self {
            into: into.clone(),
            shown: None,
        }
    }

    /// What's drawn now, if it's a pill.
    pub fn drawn(&self) -> Option<&PillLook> {
        self.shown.as_ref().map(|shown| &shown.look)
    }

    fn layer(&self, kit: &Kit) -> Result<ContainerVisual> {
        let root = kit.mover.compositor.CreateContainerVisual()?;
        root.SetSize(windows_numerics::Vector2 {
            X: 0.0,
            Y: kit.height,
        })?;
        self.into.Children()?.InsertAtTop(&root)?;
        arrive(&root.cast()?, &kit.mover)?;
        Ok(root)
    }

    pub fn update(
        &mut self,
        kit: &Kit,
        look: Option<PillLook>,
        leaving: &mut Leaving,
    ) -> Result<()> {
        let mover = &kit.mover;
        let Some(look) = look else {
            if let Some(shown) = self.shown.take() {
                leaving.add(&self.into, shown.root.cast()?, mover)?;
            }
            return Ok(());
        };
        if self.shown.as_ref().is_some_and(|shown| shown.look == look) {
            return Ok(());
        }
        if let Some(shown) = self.shown.take_if(|shown| !shown.is_like(&look)) {
            leaving.add(&self.into, shown.root.cast()?, mover)?;
        }
        match &mut self.shown {
            Some(shown) => shown.go(kit, look),
            None => {
                let root = self.layer(kit)?;
                self.shown = Some(Shown::new(kit, root, look)?);
                Ok(())
            }
        }
    }
}

impl Shown {
    fn new(kit: &Kit, root: ContainerVisual, look: PillLook) -> Result<Self> {
        let (theme, rem, painter) = (kit.theme, kit.rem, &kit.painter);
        let size = rem / painter.scale;
        let pill = &look.pill;
        let words = words(painter, size, pill)?;
        let tall = (TALL * rem).round();
        let top = ((kit.height - tall) / 2.0).round();
        let gaps = if words.room > 0.0 { 2.0 } else { 1.0 };
        let whole = (2.0 * PAD + ICON + gaps * GAP) * rem + words.wide + words.room;
        let ground = Round::new(
            &kit.mover,
            &root,
            (0.0, top),
            (whole, tall),
            tall / 2.0,
            ground(kit, &look),
        )?;
        let ink = if pill.lit {
            over(&theme, &[theme.accent], true)
        } else {
            theme.text
        };
        let put = |visual: &SpriteVisual, x: f32, y: f32, width, height| -> Result<()> {
            place(&visual.cast()?, x.round(), y.round(), width, height)?;
            root.Children()?.InsertAtTop(visual)
        };
        // A little higher than the middle where the line is under it.
        let up = if words.room > 0.0 { 0.1 * rem } else { 0.0 };
        let middle = kit.height / 2.0 - up;
        let icon = kit.mover.compositor.CreateSpriteVisual()?;
        let side = (ICON * rem).round();
        let sign = symbol(pill.symbol);
        let rgb = if pill.lit || pill.paused {
            ink
        } else {
            theme.accent
        };
        let surface =
            painter.surface(side, side, |canvas| canvas.icon(sign, 0.0, 0.0, side, rgb))?;
        icon.SetBrush(&brush(kit, painter.brush(&surface)?.cast()?, &look)?)?;
        put(&icon, PAD * rem, middle - side / 2.0, side, side)?;
        let title = kit.mover.compositor.CreateSpriteVisual()?;
        let laid = painter.text(&words.title, size, pill.lit)?;
        title.SetBrush(&brush(kit, painter.text_brush(&laid, ink)?, &look)?)?;
        let x = (PAD + ICON + GAP) * rem;
        put(
            &title,
            x,
            middle - laid.height / 2.0,
            laid.width,
            laid.height,
        )?;
        let time = kit.mover.compositor.CreateSpriteVisual()?;
        root.Children()?.InsertAtTop(&time)?;
        let wide = whole - 2.0 * PAD * rem;
        let line = if words.room > 0.0 {
            let high = (LINE * rem).max(2.0);
            let y = top + tall - 0.22 * rem - high;
            let track = color(ink, 0.18);
            Round::new(&kit.mover, &root, (PAD * rem, y), (wide, high), high, track)?;
            let full = color(if pill.lit { ink } else { theme.accent }, 1.0);
            let start = (PAD * rem, y);
            Some(Round::new(
                &kit.mover,
                &root,
                start,
                (0.0, high),
                high,
                full,
            )?)
        } else {
            None
        };
        let mut shown = Self {
            root,
            ground,
            line,
            time,
            end: whole - PAD * rem,
            wide,
            ink,
            look,
        };
        shown.count(kit)?;
        Ok(shown)
    }

    /// Whether only what goes on by itself is different, and the pointer.
    fn is_like(&self, look: &PillLook) -> bool {
        let still = |look: &PillLook| {
            let pill = &look.pill;
            let there = pill.left.is_some();
            (
                pill.key.clone(),
                pill.symbol,
                pill.title.clone(),
                there,
                pill.widest.clone(),
                pill.paused,
                pill.lit,
            )
        };
        still(&self.look) == still(look) && self.look.covered == look.covered
    }

    fn go(&mut self, kit: &Kit, look: PillLook) -> Result<()> {
        let before = std::mem::replace(&mut self.look, look);
        self.ground.paint(ground(kit, &self.look), &kit.mover)?;
        if before.pill != self.look.pill {
            self.count(kit)?;
        }
        Ok(())
    }

    /// The time that's left, at the right end of its room, and the line.
    fn count(&mut self, kit: &Kit) -> Result<()> {
        let pill = &self.look.pill;
        if let Some(left) = &pill.left {
            let laid = kit.painter.text(left, kit.rem / kit.painter.scale, true)?;
            let text = kit.painter.text_brush(&laid, self.ink)?;
            self.time.SetBrush(&brush(kit, text, &self.look)?)?;
            place(
                &self.time.cast()?,
                (self.end - laid.width).round(),
                (kit.height / 2.0 - 0.1 * kit.rem - laid.height / 2.0).round(),
                laid.width,
                laid.height,
            )?;
        }
        if let Some(line) = &mut self.line {
            line.stretch(pill.share * self.wide, &kit.mover)?;
        }
        Ok(())
    }
}

fn ground(kit: &Kit, look: &PillLook) -> windows::UI::Color {
    let theme = kit.theme;
    match (look.pill.lit, look.hovered) {
        (true, false) => color(theme.accent, 1.0),
        (true, true) => color(theme.accent.mix(theme.text, 0.12), 1.0),
        (false, hovered) => color(theme.text, if hovered { 0.18 } else { 0.1 }),
    }
}

/// Over glass a text has whatever colour can be read there, but not on a ground of its own.
fn brush(
    kit: &Kit,
    text: windows::UI::Composition::CompositionBrush,
    look: &PillLook,
) -> Result<windows::UI::Composition::CompositionBrush> {
    if look.pill.lit {
        Ok(text)
    } else {
        kit.readable(&text, look.covered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;
    use quartz_core::{presets::PRESETS, widget::Symbol};

    #[test]
    fn it_goes_through_all_it_can_be() {
        with_kits(PRESETS.len(), |kit, root, leaving| {
            let mut view = Runs::new(root);
            view.update(kit, None, leaving).unwrap();
            assert!(view.drawn().is_none());
            // Ten minutes, of which so many seconds are over.
            let runs = |second: u32| Pill {
                key: "timer".into(),
                symbol: Symbol::Timer,
                title: "A name that is much too long ".repeat(3),
                left: Some(format!(
                    "{}:{:02}",
                    (600 - second) / 60,
                    (600 - second) % 60
                )),
                widest: "00:00".into(),
                share: second as f32 / 600.0,
                paused: false,
                lit: false,
            };
            let look = |pill, hovered| {
                Some(PillLook {
                    pill,
                    covered: false,
                    hovered,
                })
            };
            let size = kit.rem / kit.painter.scale;
            let wide = |second| width(&kit.painter, size, &runs(second)).unwrap();
            let first = wide(0);
            assert!(first < 18.0 * size, "{first}");
            for second in [0, 1, 200, 550, 599] {
                view.update(kit, look(runs(second), second == 1), leaving)
                    .unwrap();
                // It doesn't jump with the digits.
                assert_eq!(wide(second), first);
            }
            let same = view.shown.as_ref().unwrap().root.clone();
            view.update(kit, look(runs(598), false), leaving).unwrap();
            assert_eq!(view.shown.as_ref().unwrap().root, same);
            let paused = Pill {
                paused: true,
                symbol: Symbol::Pause,
                ..runs(598)
            };
            view.update(kit, look(paused, false), leaving).unwrap();
            assert!(view.shown.as_ref().unwrap().root != same);
            for symbol in [Symbol::Clock, Symbol::Cup, Symbol::Target] {
                view.update(kit, look(Pill { symbol, ..runs(1) }, false), leaving)
                    .unwrap();
            }
            let over = Pill {
                left: None,
                widest: String::new(),
                share: 1.0,
                lit: true,
                ..runs(600)
            };
            view.update(kit, look(over, true), leaving).unwrap();
            assert!(view.drawn().unwrap().pill.lit);
            view.update(kit, None, leaving).unwrap();
            assert!(view.drawn().is_none());
        });
    }

    #[test]
    fn long_names_are_cut_to_their_room() {
        with_kits(1, |kit, _, _| {
            for name in ["W".repeat(60), "שלום ".repeat(12), "\u{1f600}".repeat(60)] {
                let short = cut(&kit.painter, &name, (14.0, false), 150.0).unwrap();
                let laid = kit.painter.text(&short, 14.0, false).unwrap();
                assert!(
                    short.ends_with('…') && laid.width <= 151.0 && laid.width > 90.0,
                    "{short}"
                );
            }
            assert_eq!(
                cut(&kit.painter, "Tea", (14.0, false), 150.0).unwrap(),
                "Tea"
            );
        });
    }
}
