//! A few figures side by side, each with a sign, a number and its unit. All have room for the widest, so that nothing
//! moves as they change.

use crate::view::{FADE, Kit, place, symbol};
use quartz_core::{color::Rgb, widget::Figure};
use quartz_gfx::moves::OPACITY;
use windows::UI::Composition::{CompositionBrush, ContainerVisual, SpriteVisual};
use windows_core::{Interface, Result};

struct FigureView {
    root: ContainerVisual,
    sign: SpriteVisual,
    number: SpriteVisual,
    unit: SpriteVisual,
}

pub struct Figures {
    into: ContainerVisual,
    /// The widest number and unit there's room for.
    room: (String, String),
    look: Vec<Figure>,
    color: Rgb,
    views: Vec<FigureView>,
    widths: Widths,
}

/// In screen pixels.
#[derive(Clone, Copy, Default)]
struct Widths {
    sign: f32,
    number: f32,
    unit: f32,
    gap: f32,
}

impl Widths {
    fn new(kit: &Kit, (number, unit): &(String, String)) -> Result<Self> {
        let rem = kit.rem / kit.painter.scale;
        Ok(Self {
            sign: (0.95 * kit.rem).round(),
            number: kit.painter.text(number, rem, false)?.width.ceil(),
            unit: kit.painter.text(unit, 0.8 * rem, false)?.width.ceil(),
            gap: (0.2 * kit.rem).round(),
        })
    }

    fn one(self) -> f32 {
        self.sign + self.number + self.unit + 2.0 * self.gap
    }

    /// Where one starts.
    fn start(self, index: usize, kit: &Kit) -> f32 {
        index as f32 * (self.one() + (0.5 * kit.rem).round())
    }
}

impl Figures {
    pub fn width(kit: &Kit, room: &(String, String), count: usize) -> Result<f32> {
        let widths = Widths::new(kit, room)?;
        Ok(match count {
            0 => 0.0,
            count => widths.start(count - 1, kit) + widths.one(),
        })
    }

    pub fn new(into: &ContainerVisual) -> Self {
        Self {
            into: into.clone(),
            room: Default::default(),
            look: Vec::new(),
            color: Rgb(0),
            views: Vec::new(),
            widths: Widths::default(),
        }
    }

    fn build(
        &mut self,
        kit: &Kit,
        room: &(String, String),
        look: &[Figure],
        color: Rgb,
    ) -> Result<()> {
        let children = self.into.Children()?;
        for view in self.views.drain(..) {
            children.Remove(&view.root)?;
        }
        self.look.clear();
        self.widths = Widths::new(kit, room)?;
        room.clone_into(&mut self.room);
        self.color = color;
        let compositor = &kit.mover.compositor;
        for (index, figure) in look.iter().enumerate() {
            let root = compositor.CreateContainerVisual()?;
            place(
                &root.cast()?,
                self.widths.start(index, kit),
                0.0,
                self.widths.one(),
                kit.height,
            )?;
            children.InsertAtTop(&root)?;
            let sprite = || -> Result<SpriteVisual> {
                let visual = compositor.CreateSpriteVisual()?;
                root.Children()?.InsertAtTop(&visual)?;
                Ok(visual)
            };
            let view = FigureView {
                sign: sprite()?,
                number: sprite()?,
                unit: sprite()?,
                root: root.clone(),
            };
            let size = self.widths.sign;
            let surface = kit.painter.surface(size, size, |canvas| {
                canvas.icon(symbol(figure.symbol), 0.0, 0.0, size, color)
            })?;
            let brush: CompositionBrush = kit.painter.brush(&surface)?.cast()?;
            view.sign.SetBrush(&kit.readable(&brush, false)?)?;
            place(
                &view.sign.cast()?,
                0.0,
                ((kit.height - size) / 2.0).round(),
                size,
                size,
            )?;
            self.views.push(view);
        }
        Ok(())
    }

    pub fn update(
        &mut self,
        kit: &Kit,
        room: &(String, String),
        look: &[Figure],
        color: Rgb,
    ) -> Result<()> {
        let signs = |all: &[Figure]| all.iter().map(|one| one.symbol).collect::<Vec<_>>();
        if self.room != *room || self.color != color || signs(&self.look) != signs(look) {
            self.build(kit, room, look, color)?;
        }
        let before = std::mem::replace(&mut self.look, look.to_vec());
        let write =
            |visual: &SpriteVisual, text: &str, size: f32, x: f32, down: f32| -> Result<()> {
                let laid = kit
                    .painter
                    .text(text, size * kit.rem / kit.painter.scale, false)?;
                let brush: CompositionBrush = kit.painter.text_brush(&laid, kit.theme.text)?;
                visual.SetBrush(&kit.readable(&brush, false)?)?;
                let y = ((kit.height - laid.height) / 2.0 + down).round();
                let x = if size == 1.0 { x - laid.width } else { x };
                place(&visual.cast()?, x.round(), y, laid.width, laid.height)
            };
        let end = self.widths.sign + self.widths.gap + self.widths.number;
        for (index, (view, figure)) in self.views.iter().zip(look).enumerate() {
            let before = before.get(index);
            if before.map(|before| &before.number) != Some(&figure.number) {
                write(&view.number, &figure.number, 1.0, end, 0.0)?;
            }
            if before.map(|before| &before.unit) != Some(&figure.unit) {
                write(
                    &view.unit,
                    &figure.unit,
                    0.8,
                    end + self.widths.gap,
                    0.08 * kit.rem,
                )?;
            }
            if before.map(|before| before.dim) != Some(figure.dim) {
                kit.mover.ease(
                    &view.root.cast()?,
                    OPACITY,
                    if figure.dim { 0.5 } else { 1.0 },
                    FADE,
                )?;
            }
        }
        Ok(())
    }
}
