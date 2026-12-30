//! What's beside the tabs of a widget: signs, the modes that are on, and the icons of the open windows.

use crate::view::{FADE, Kit, Leaving, place};
use quartz_core::{color::Rgb, layout::Span};
use quartz_gfx::{
    moves::{OPACITY, Sprung, X},
    paint::Icon,
};
use quartz_platform::image::Picture;
use std::sync::Arc;
use windows::UI::Composition::{
    CompositionBrush, CompositionStretch, ContainerVisual, SpriteVisual,
};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    /// It isn't known yet.
    Nothing,
    Sign(Icon, Rgb),
    Picture(Arc<Picture>),
    /// And its size.
    Text(String, Rgb, f32),
}

/// One thing in a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub key: String,
    pub span: Span,
    pub face: Face,
    pub opacity: f32,
}

struct Shown {
    look: Piece,
    visual: SpriteVisual,
    /// From the start of its place to the drawing in it.
    inset: f32,
    x: Sprung,
}

/// Things that come, go and move beside each other.
pub struct Row {
    root: ContainerVisual,
    shown: Vec<Shown>,
}

impl Row {
    pub fn new(kit: &Kit, into: &ContainerVisual) -> Result<Self> {
        let root = kit.mover.compositor.CreateContainerVisual()?;
        into.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            shown: Vec::new(),
        })
    }

    /// What's drawn, from the start of the section.
    pub fn drawn(&self) -> impl Iterator<Item = &Piece> {
        self.shown.iter().map(|shown| &shown.look)
    }

    pub fn update(&mut self, kit: &Kit, pieces: Vec<Piece>, leaving: &mut Leaving) -> Result<()> {
        let mover = &kit.mover;
        let mut before = std::mem::take(&mut self.shown);
        for look in pieces {
            let known = before.iter().position(|shown| shown.look.key == look.key);
            let shown = match known.map(|index| before.swap_remove(index)) {
                Some(mut shown) => {
                    let last = std::mem::replace(&mut shown.look, look);
                    if last.face != shown.look.face {
                        shown.inset = draw(kit, &shown.visual, &shown.look)?;
                    }
                    let look = &shown.look;
                    shown.x.go((look.span.x + shown.inset).round(), mover)?;
                    let visual = shown.visual.cast()?;
                    if last.opacity != look.opacity {
                        mover.ease(&visual, OPACITY, look.opacity, FADE)?;
                    }
                    shown
                }
                None => {
                    let visual = mover.compositor.CreateSpriteVisual()?;
                    self.root.Children()?.InsertAtTop(&visual)?;
                    let inset = draw(kit, &visual, &look)?;
                    visual.SetOpacity(0.0)?;
                    mover.ease(&visual.cast()?, OPACITY, look.opacity, FADE)?;
                    let x = (look.span.x + inset).round();
                    Shown {
                        x: Sprung::new(visual.cast()?, X, x, mover)?,
                        look,
                        visual,
                        inset,
                    }
                }
            };
            self.shown.push(shown);
        }
        for gone in before {
            leaving.add(&self.root, gone.visual.cast()?, mover)?;
        }
        Ok(())
    }
}

/// Paints a piece in the middle of its place, and gives how far from the start of that it begins.
fn draw(kit: &Kit, visual: &SpriteVisual, look: &Piece) -> Result<f32> {
    let painter = &kit.painter;
    let room = look.span.width;
    let (brush, width, height) = match &look.face {
        Face::Nothing => {
            visual.SetBrush(None)?;
            return Ok(0.0);
        }
        Face::Sign(icon, rgb) => {
            let size = room.min(1.2 * kit.rem).round();
            let surface = painter.surface(size, size, |canvas| {
                canvas.icon(*icon, 0.0, 0.0, size, *rgb)
            })?;
            let brush: CompositionBrush = painter.brush(&surface)?.cast()?;
            // What's under the pointer keeps the accent, which says so.
            let lit = *rgb == kit.theme.accent;
            let brush = if lit {
                brush
            } else {
                kit.readable(&brush, false)?
            };
            (brush, size, size)
        }
        Face::Picture(picture) => {
            let brush = painter.brush(&painter.picture(
                picture.width,
                picture.height,
                &picture.pixels,
            )?)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            // As it is, unless it was made for a monitor with another scaling.
            let own = picture.width as f32;
            let size = if (own - room).abs() < 1.5 {
                own
            } else {
                room.round()
            };
            (brush.cast()?, size, size)
        }
        Face::Text(text, rgb, size) => {
            let text = painter.text(text, size / painter.scale, false)?;
            let brush = painter.text_brush(&text, *rgb)?;
            let brush = kit.readable(&brush, false)?;
            (brush, text.width, text.height)
        }
    };
    visual.SetBrush(&brush)?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    visual.SetCenterPoint(Vector3 {
        X: width / 2.0,
        Y: height / 2.0,
        Z: 0.0,
    })?;
    let y = ((kit.height - height) / 2.0).round();
    kit.mover.ease(&visual.cast()?, h!("Offset.Y"), y, 0.001)?;
    Ok((room - width) / 2.0)
}

/// `covered` is whether it's over a cover, where it has the colour that's seen.
pub fn paint_dot(kit: &Kit, visual: &SpriteVisual, size: f32, covered: bool) -> Result<()> {
    let brush = kit
        .painter
        .bar(&kit.mover.compositor, size.round(), kit.theme.text)?;
    visual.SetBrush(&kit.readable(&brush, covered)?)
}

/// A filled dot in the middle of the height.
pub fn dot(kit: &Kit, into: &ContainerVisual, size: f32) -> Result<SpriteVisual> {
    let visual = kit.mover.compositor.CreateSpriteVisual()?;
    let size = size.round();
    paint_dot(kit, &visual, size, false)?;
    place(
        &visual.cast()?,
        0.0,
        ((kit.height - size) / 2.0).round(),
        size,
        size,
    )?;
    into.Children()?.InsertAtTop(&visual)?;
    Ok(visual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;

    #[test]
    fn things_beside_the_workspaces_come_change_and_go() {
        with_kits(2, |kit, root, leaving| {
            let mut row = Row::new(kit, root).unwrap();
            let picture = |side: u32| {
                Face::Picture(Arc::new(Picture {
                    width: side,
                    height: side,
                    original: (side, side),
                    pixels: vec![200; (side * side * 4) as usize],
                }))
            };
            let piece = |key: &str, x: f32, face: Face| Piece {
                key: key.into(),
                span: Span { x, width: 22.0 },
                face,
                opacity: 1.0,
            };
            let sign = Face::Sign(Icon::Pause, kit.theme.text);
            let first = vec![
                piece("paused", 0.0, sign.clone()),
                piece("a", 30.0, Face::Nothing),
                piece("b", 60.0, picture(22)),
            ];
            row.update(kit, first, leaving).unwrap();
            let inset = |row: &Row, at: usize| row.shown[at].inset;
            assert_eq!((row.shown.len(), inset(&row, 2)), (3, 0.0));
            // One that's known by now, one from a monitor with another scaling, and a name in the place of the first.
            let next = vec![
                piece("paused", 0.0, sign),
                piece("b", 30.0, picture(40)),
                Piece {
                    opacity: 0.5,
                    ..piece("a", 60.0, Face::Sign(Icon::Window, kit.theme.process))
                },
                piece("more", 90.0, Face::Text("+3".into(), kit.theme.text, 15.0)),
            ];
            row.update(kit, next, leaving).unwrap();
            let keys: Vec<_> = row.shown.iter().map(|shown| &*shown.look.key).collect();
            assert_eq!(keys, ["paused", "b", "a", "more"]);
            assert_eq!(row.shown[1].visual.Size().unwrap().X, 22.0);
            row.update(kit, Vec::new(), leaving).unwrap();
            assert!(row.shown.is_empty());
        });
    }
}
