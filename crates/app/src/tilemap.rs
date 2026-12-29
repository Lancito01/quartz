//! The map of a workspace's windows on the bar, and the pictures of layouts. A window keeps its visual, so it glides to
//! its new place, on springs that keep their speed when it changes again on the way.

use crate::view::{FADE, Kit, Leaving, place};
use quartz_core::{
    color::Rgb,
    layout::Span,
    tiling::map::{Area, Map, place as fit, size},
};
use quartz_gfx::{
    color,
    moves::{Mover, OPACITY, Sprung, X},
    outline::Shape,
    paint::{Canvas, Painter},
};
use windows::UI::Composition::{
    CompositionColorBrush, CompositionPropertySet, ContainerVisual, SpriteVisual,
};
use windows_core::{Interface, Result, h};
use windows_numerics::Vector2;

/// How much the windows without the focus stand out, and where tiling is off the one with it and the others.
const UNFOCUSED: f32 = 0.45;
const OFF: [f32; 2] = [0.6, 0.3];

/// Draws a picture of a layout at `at`: its first window stands out, as it's the master or the largest.
pub fn paint(
    canvas: &Canvas,
    areas: &[Area],
    (left, top): (f32, f32),
    (width, height): (f32, f32),
    gap: f32,
    radius: f32,
    rgb: Rgb,
) -> Result<()> {
    for (at, &[x, y, wide, tall]) in areas.iter().enumerate() {
        let (x, y) = (left + x * width, top + y * height);
        let w = (wide * width - 2.0 * gap).max(gap);
        let h = (tall * height - 2.0 * gap).max(gap);
        let mut points = Shape::rounded(radius.min(w / 2.0).min(h / 2.0)).points(w, h, 0.0);
        for point in &mut points {
            point.X += x + gap;
            point.Y += y + gap;
        }
        canvas.fill(&points, rgb, if at == 0 { 0.95 } else { UNFOCUSED })?;
    }
    Ok(())
}

/// How it looks, apart from where it is.
#[derive(Clone, PartialEq)]
pub struct MapLook {
    pub map: Map,
    /// Of the monitor.
    pub ratio: f32,
    pub rgb: Rgb,
}

struct Window {
    id: String,
    visual: SpriteVisual,
    brush: CompositionColorBrush,
    rgb: Rgb,
    alpha: f32,
    at: Area,
    /// Across, down, wide and tall.
    springs: [Sprung; 4],
}

pub struct Tiles {
    root: ContainerVisual,
    windows: Vec<Window>,
    /// Around a window that has the workspace to itself, which is the shape of the monitor.
    outline: Option<(SpriteVisual, (f32, f32), Rgb)>,
    look: Option<MapLook>,
}

/// The map in its place beside the workspaces.
pub struct PlacedMap {
    root: ContainerVisual,
    x: Sprung,
    tiles: Tiles,
}

impl PlacedMap {
    pub fn new(kit: &Kit, into: &ContainerVisual, x: f32) -> Result<Self> {
        let root = kit.mover.compositor.CreateContainerVisual()?;
        into.Children()?.InsertAtTop(&root)?;
        root.SetOpacity(0.0)?;
        kit.mover.ease(&root.cast()?, OPACITY, 1.0, FADE)?;
        Ok(Self {
            x: Sprung::new(root.cast()?, X, x, &kit.mover)?,
            tiles: Tiles::new(kit, &root)?,
            root,
        })
    }

    pub fn update(
        &mut self,
        kit: &Kit,
        look: MapLook,
        span: Span,
        leaving: &mut Leaving,
    ) -> Result<()> {
        self.x.go(span.x, &kit.mover)?;
        self.tiles.update(kit, look, span.width, leaving)
    }

    pub fn leave(self, from: &ContainerVisual, mover: &Mover, leaving: &mut Leaving) -> Result<()> {
        leaving.add(from, self.root.cast()?, mover)
    }

    /// As `Tiles::drawn`, from the start of the workspaces.
    pub fn drawn(&self) -> impl Iterator<Item = (&str, Area, f32)> {
        let x = self.x.target();
        let drawn = self.tiles.drawn();
        drawn.map(move |(id, [left, top, w, h], alpha)| (id, [x + left, top, w, h], alpha))
    }
}

impl Tiles {
    pub fn new(kit: &Kit, into: &ContainerVisual) -> Result<Self> {
        let root = kit.mover.compositor.CreateContainerVisual()?;
        into.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            windows: Vec::new(),
            outline: None,
            look: None,
        })
    }

    /// Where each window is going, from the top left of the section, and how much it stands out.
    pub fn drawn(&self) -> impl Iterator<Item = (&str, Area, f32)> {
        self.windows
            .iter()
            .map(|one| (one.id.as_str(), one.at, one.alpha))
    }

    /// `width` is the section's.
    pub fn update(
        &mut self,
        kit: &Kit,
        look: MapLook,
        width: f32,
        leaving: &mut Leaving,
    ) -> Result<()> {
        if self.look.as_ref() == Some(&look) {
            return Ok(());
        }
        let mover = &kit.mover;
        let (wide, tall) = size(kit.rem, look.ratio);
        let (wide, tall) = (wide.round(), tall.round());
        let (left, top) = (
            ((width - wide) / 2.0).round(),
            ((kit.height - tall) / 2.0).round(),
        );
        let gap = (kit.rem / 14.0).round().max(1.0);
        let radius = (kit.rem * 0.18).max(1.0);
        // It leaves room for the outline, which windows take up once there's more than one.
        let single = !look.map.empty && look.map.windows.len() == 1;
        let inside = if single { 2.0 * gap } else { 0.0 };
        self.outline(kit, single, (left, top), (wide, tall), radius + inside)?;
        let areas: Vec<_> = look.map.windows.iter().map(|one| one.1).collect();
        let places = fit(&areas, (wide - 2.0 * inside, tall - 2.0 * inside), gap);
        let mut before = std::mem::take(&mut self.windows);
        // With none of them left, these are another workspace's.
        let same = look
            .map
            .windows
            .iter()
            .any(|(id, _)| before.iter().any(|one| one.id == *id));
        let was: Vec<Area> = before.iter().map(|one| one.at).collect();
        for ((id, _), [x, y, w, h]) in look.map.windows.iter().zip(places) {
            let at = [left + inside + x, top + inside + y, w, h];
            let focused = look.map.focused.as_ref() == Some(id);
            let alpha = match (look.map.off, focused) {
                (true, true) => OFF[0],
                (true, false) => OFF[1],
                (false, true) => 1.0,
                (false, false) => UNFOCUSED,
            };
            let known = before.iter().position(|one| one.id == *id);
            let window = match known.map(|index| before.swap_remove(index)) {
                Some(mut window) => {
                    for (spring, to) in window.springs.iter_mut().zip(at) {
                        spring.go(to, mover)?;
                    }
                    if window.alpha != alpha {
                        mover.ease(&window.visual.cast()?, OPACITY, alpha, FADE)?;
                    }
                    if window.rgb != look.rgb {
                        window.brush.SetColor(color(look.rgb, 1.0))?;
                    }
                    (window.rgb, window.alpha, window.at) = (look.rgb, alpha, at);
                    window
                }
                None => {
                    // A new one comes out of the one it was split from.
                    let middle = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
                    let from = was.iter().copied().find(|[x, y, w, h]| {
                        same && (*x..x + w).contains(&middle.0) && (*y..y + h).contains(&middle.1)
                    });
                    let mut window =
                        self.window(mover, id, from.unwrap_or(at), radius, look.rgb)?;
                    for (spring, to) in window.springs.iter_mut().zip(at) {
                        spring.go(to, mover)?;
                    }
                    window.visual.SetOpacity(0.0)?;
                    mover.ease(&window.visual.cast()?, OPACITY, alpha, FADE)?;
                    (window.alpha, window.at) = (alpha, at);
                    window
                }
            };
            self.windows.push(window);
        }
        for gone in before {
            leaving.add(&self.root, gone.visual.cast()?, mover)?;
        }
        self.look = Some(look);
        Ok(())
    }

    fn window(
        &self,
        mover: &Mover,
        id: &str,
        at @ [x, y, width, height]: Area,
        radius: f32,
        rgb: Rgb,
    ) -> Result<Window> {
        let compositor = &mover.compositor;
        let visual = compositor.CreateSpriteVisual()?;
        let brush = compositor.CreateColorBrushWithColor(color(rgb, 1.0))?;
        visual.SetBrush(&brush)?;
        place(&visual.cast()?, x, y, width, height)?;
        let corner = Vector2 {
            X: radius,
            Y: radius,
        };
        let clip = compositor.CreateRectangleClipWithSidesAndRadius(
            0.0, 0.0, width, height, corner, corner, corner, corner,
        )?;
        visual.SetClip(&clip)?;
        // The size is in one place, which the visual and what it's cut to both follow.
        let shape: CompositionPropertySet = compositor.CreatePropertySet()?;
        shape.InsertScalar(h!("W"), width)?;
        shape.InsertScalar(h!("H"), height)?;
        let to = [(h!("s"), &shape.cast()?)];
        mover.bind(&visual.cast()?, h!("Size.X"), "s.W", &to)?;
        mover.bind(&visual.cast()?, h!("Size.Y"), "s.H", &to)?;
        mover.bind(&clip.cast()?, h!("Right"), "s.W", &to)?;
        mover.bind(&clip.cast()?, h!("Bottom"), "s.H", &to)?;
        self.root.Children()?.InsertAtTop(&visual)?;
        let springs = [
            Sprung::new(visual.cast()?, X, x, mover)?,
            Sprung::new(visual.cast()?, h!("Offset.Y"), y, mover)?,
            Sprung::new(shape.cast()?, h!("W"), width, mover)?,
            Sprung::new(shape.cast()?, h!("H"), height, mover)?,
        ];
        Ok(Window {
            id: id.into(),
            visual,
            brush,
            rgb,
            alpha: 0.0,
            at,
            springs,
        })
    }

    fn outline(
        &mut self,
        kit: &Kit,
        on: bool,
        (x, y): (f32, f32),
        size: (f32, f32),
        radius: f32,
    ) -> Result<()> {
        let rgb = kit.theme.tiling_direction;
        let there = self
            .outline
            .as_ref()
            .is_some_and(|(_, old, was)| *old == size && *was == rgb);
        if !there {
            if let Some((visual, ..)) = self.outline.take() {
                self.root.Children()?.Remove(&visual)?;
            }
            let painter: &Painter = &kit.painter;
            let (width, height) = size;
            let surface = painter.surface(width, height, |canvas| {
                canvas.rim(
                    width,
                    height,
                    radius,
                    (kit.rem / 9.0).max(1.0),
                    rgb,
                    1.0,
                    1.0,
                )
            })?;
            let visual = kit.mover.compositor.CreateSpriteVisual()?;
            visual.SetBrush(&painter.brush(&surface)?)?;
            place(&visual.cast()?, x, y, width, height)?;
            visual.SetOpacity(0.0)?;
            self.root.Children()?.InsertAtBottom(&visual)?;
            self.outline = Some((visual, size, rgb));
        }
        if let Some((visual, ..)) = &self.outline {
            let to = if on { UNFOCUSED } else { 0.0 };
            kit.mover.ease(&visual.cast()?, OPACITY, to, FADE)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;

    #[test]
    fn windows_keep_their_visual_and_however_many_are_drawn() {
        with_kits(2, |kit, root, leaving| {
            let mut tiles = Tiles::new(kit, root).unwrap();
            let look = |ids: &[&str], focused: &str| {
                let share = 1.0 / ids.len().max(1) as f32;
                let windows = ids.iter().enumerate();
                let windows = windows
                    .map(|(at, id)| ((*id).to_owned(), [at as f32 * share, 0.0, share, 1.0]));
                MapLook {
                    map: Map {
                        windows: windows.collect(),
                        focused: Some(focused.into()),
                        empty: false,
                        off: false,
                    },
                    ratio: 16.0 / 9.0,
                    rgb: kit.theme.text,
                }
            };
            let alphas = |tiles: &Tiles| tiles.drawn().map(|one| one.2).collect::<Vec<_>>();
            tiles.update(kit, look(&["a"], "a"), 60.0, leaving).unwrap();
            assert_eq!(alphas(&tiles), [1.0]);
            let alone = tiles.drawn().next().unwrap().1;
            tiles
                .update(kit, look(&["a", "b"], "b"), 60.0, leaving)
                .unwrap();
            assert_eq!(alphas(&tiles), [UNFOCUSED, 1.0]);
            assert!(tiles.drawn().next().unwrap().1[3] > alone[3]);
            let many: Vec<String> = (0..30).map(|i| i.to_string()).collect();
            let many: Vec<&str> = many.iter().map(String::as_str).collect();
            tiles.update(kit, look(&many, "3"), 60.0, leaving).unwrap();
            assert_eq!(tiles.drawn().count(), 30);
            assert!(tiles.drawn().all(|(_, at, _)| at[2] >= 1.0 && at[3] >= 1.0));
            tiles.update(kit, look(&[], ""), 60.0, leaving).unwrap();
            assert_eq!(tiles.drawn().count(), 0);
        });
    }
}
