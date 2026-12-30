//! An island: a rounded shape with something behind, something in it, a rim and a shadow. Everything follows one number,
//! its width, so nothing can drift apart while it changes.

use crate::{
    color, effects,
    moves::{Mover, Sprung, X},
    outline::{Shape, path},
    paint::Painter,
};
use quartz_core::color::Rgb;
use windows::UI::Composition::{
    CompositionBackfaceVisibility, CompositionBrush, CompositionGeometricClip, CompositionObject,
    CompositionPropertySet, CompositionStretch, CompositionSurfaceBrush, Compositor,
    ContainerVisual, SpriteVisual, Visual,
};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

/// What an island is made of.
pub enum Material {
    Solid(Rgb),
    /// The windows behind, with this tint over them.
    Live {
        tint: Rgb,
        alpha: f32,
    },
    /// The wallpaper, painted once: its surface brush, how much bigger it has to be shown, and where it starts.
    Wallpaper {
        brush: CompositionSurfaceBrush,
        tint: Rgb,
        alpha: f32,
    },
}

pub struct Island {
    pub root: ContainerVisual,
    /// Holds what's in the island, cut to its shape.
    pub content: ContainerVisual,
    shape: CompositionPropertySet,
    /// The shadow and what's cut to the shape, from below.
    clothes: Vec<Visual>,
    curves: [bool; 2],
    height: f32,
    pub x: Sprung,
    pub width: Sprung,
}

/// How far the shadow reaches, in pixels at 100% scaling.
pub const SHADOW: f32 = 10.0;

impl Island {
    pub fn new(
        mover: &Mover,
        painter: &Painter,
        material: Material,
        (x, width): (f32, f32),
        (y, height): (f32, f32),
        outline: Shape,
    ) -> Result<Self> {
        let compositor = &mover.compositor;
        let root = compositor.CreateContainerVisual()?;
        root.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        root.SetSize(Vector2 { X: 0.0, Y: height })?;
        let shape = compositor.CreatePropertySet()?;
        shape.InsertScalar(h!("Width"), width)?;
        let content = compositor.CreateContainerVisual()?;
        content.SetSize(Vector2 { X: 0.0, Y: height })?;
        let mut island = Self {
            clothes: Vec::new(),
            curves: outline.curves,
            height,
            x: Sprung::new(root.cast()?, X, x, mover)?,
            width: Sprung::new(shape.cast()?, h!("Width"), width, mover)?,
            root,
            content,
            shape,
        };
        island.dress(mover, painter, material, outline)?;
        Ok(island)
    }

    /// Whether its left and right end are drawn with curves.
    pub fn curves(&self) -> [bool; 2] {
        self.curves
    }

    /// Gives it another outline or material, while what's in it stays and goes on moving.
    pub fn dress(
        &mut self,
        mover: &Mover,
        painter: &Painter,
        material: Material,
        outline: Shape,
    ) -> Result<()> {
        let mut shape_width = 0.0;
        self.shape.TryGetScalar(h!("Width"), &mut shape_width)?;
        let compositor = &mover.compositor;
        let (root, shape, height) = (&self.root, &self.shape, self.height);
        let mut clothes: Vec<Visual> = Vec::new();
        let radius = outline.radius.min(height / 2.0);
        let outline = Shape { radius, ..outline };
        let flare = outline.flare;
        let follow = |visual: &CompositionObject, extra: f32| {
            mover.bind(
                visual,
                h!("Size.X"),
                &format!("shape.Width + {extra:.1}"),
                &[(h!("shape"), &shape.cast()?)],
            )
        };

        let glass = !matches!(material, Material::Solid(_));
        let line = painter.scale.round().max(1.0);
        // What a painted outline needs at the least, with its curves at both ends.
        // Its ends keep their size, also without curves: stretched, the rim there would lie over all of the island.
        let end = radius.max(line + 1.0);
        // A pointed one is painted at its own width, as stretching would move the point.
        let (least, inset) = match outline.point {
            Some(_) => (shape_width, 0.0),
            None => (2.0 * end + 2.0, end),
        };
        let (above, below) = match outline.point {
            Some(point) if point.below => (0.0, point.tall.ceil()),
            Some(point) => (point.tall.ceil(), 0.0),
            None => (0.0, 0.0),
        };
        if glass {
            let spread = painter.px(SHADOW);
            let around = spread + flare;
            let tall = height + 2.0 * spread;
            let shadow = compositor.CreateSpriteVisual()?;
            shadow.SetOffset(Vector3 {
                X: -around,
                Y: -spread,
                Z: 0.0,
            })?;
            shadow.SetSize(Vector2 { X: 0.0, Y: tall })?;
            shadow.SetBrush(&nine(
                compositor,
                painter,
                least + 2.0 * around,
                tall,
                match inset {
                    0.0 => 0.0,
                    inset => inset + around,
                },
                |canvas| canvas.shadow(&outline, (around, spread), (least, height), spread, 0.22),
            )?)?;
            follow(&shadow.cast()?, 2.0 * around)?;
            clothes.push(shadow.cast()?);
        }

        let body = compositor.CreateContainerVisual()?;
        body.SetSize(Vector2 { X: 0.0, Y: height })?;
        body.SetBackfaceVisibility(CompositionBackfaceVisibility::Inherit)?;
        follow(&body.cast()?, 0.0)?;
        clothes.push(body.cast()?);
        let body = if outline.point.is_some() {
            let points = outline.points(shape_width, height, 0.0);
            let path = path(&painter.path(&points, true)?)?;
            let geometry = compositor.CreatePathGeometryWithPath(&path)?;
            body.SetClip(&compositor.CreateGeometricClipWithGeometry(&geometry)?)?;
            body
        } else if outline.is_plain() {
            let [left, right] = outline.curves.map(|curved| {
                let radius = if curved { radius } else { 0.0 };
                Vector2 {
                    X: radius,
                    Y: radius,
                }
            });
            let clip = compositor.CreateRectangleClipWithSidesAndRadius(
                0.0, 0.0, 0.0, height, left, right, right, left,
            )?;
            mover.bind(
                &clip.cast()?,
                h!("Right"),
                "shape.Width",
                &[(h!("shape"), &shape.cast()?)],
            )?;
            body.SetClip(&clip)?;
            body
        } else {
            // A path can't stretch, so the two ends are cut one after the other, and the right one moves with the width.
            let cut = |points: &[Vector2]| -> Result<CompositionGeometricClip> {
                let path = path(&painter.path(points, true)?)?;
                let geometry = compositor.CreatePathGeometryWithPath(&path)?;
                compositor.CreateGeometricClipWithGeometry(&geometry)
            };
            let [left, right] = outline.halves(height);
            body.SetClip(&cut(&left)?)?;
            let inner = compositor.CreateContainerVisual()?;
            let clip = cut(&right)?;
            mover.bind(
                &clip.cast()?,
                h!("Offset.X"),
                "shape.Width",
                &[(h!("shape"), &shape.cast()?)],
            )?;
            inner.SetClip(&clip)?;
            body.Children()?.InsertAtTop(&inner)?;
            inner
        };

        let layer = |brush: &CompositionBrush| -> Result<SpriteVisual> {
            let layer = compositor.CreateSpriteVisual()?;
            layer.SetOffset(Vector3 {
                X: -flare,
                Y: -above,
                Z: 0.0,
            })?;
            layer.SetSize(Vector2 {
                X: 0.0,
                Y: height + above + below,
            })?;
            layer.SetBrush(brush)?;
            follow(&layer.cast()?, 2.0 * flare)?;
            body.Children()?.InsertAtTop(&layer)?;
            Ok(layer)
        };
        let tinted = |tint, alpha| {
            layer(
                &compositor
                    .CreateColorBrushWithColor(color(tint, alpha))?
                    .cast()?,
            )
        };
        match material {
            Material::Solid(rgb) => drop(tinted(rgb, 1.0)?),
            Material::Live { tint, alpha } => {
                let behind = compositor.CreateHostBackdropBrush()?.cast()?;
                let effect = effects::live(effects::input("behind")?)?;
                layer(&effects::brush(compositor, &effect, &[("behind", &behind)])?.cast()?)?;
                tinted(tint, alpha)?;
            }
            Material::Wallpaper { brush, tint, alpha } => {
                layer(&brush.cast()?)?;
                // Stays with the screen while the island moves over it.
                mover.bind(
                    &brush.cast()?,
                    X,
                    &format!("{flare:.1} - root.Offset.X"),
                    &[(h!("root"), &root.cast()?)],
                )?;
                tinted(tint, alpha)?;
            }
        }

        if let Ok(before) = self.content.Parent() {
            before.Children()?.Remove(&self.content)?;
        }
        body.Children()?.InsertAtTop(&self.content)?;
        if glass {
            let side = least + 2.0 * flare;
            let side = if inset == 0.0 { least } else { side };
            let inset = if inset == 0.0 { 0.0 } else { inset + flare };
            let tall = height + above + below;
            let rim = nine(compositor, painter, side, tall, inset, |canvas| {
                let size = (least, height);
                let white = Rgb(0xffffff);
                canvas.shape_rim(&outline, (flare, above), size, line, white, (0.42, 0.12))
            })?;
            layer(&rim)?;
        }

        for visual in clothes.iter().rev() {
            root.Children()?.InsertAtBottom(visual)?;
        }
        for visual in std::mem::replace(&mut self.clothes, clothes) {
            self.root.Children()?.Remove(&visual)?;
        }
        self.curves = outline.curves;
        Ok(())
    }

    /// Another size at once, in another material made for it, while what's in it stays.
    pub fn resize(
        &mut self,
        mover: &Mover,
        painter: &Painter,
        material: Material,
        (width, height): (f32, f32),
        outline: Shape,
    ) -> Result<()> {
        self.height = height;
        self.root.SetSize(Vector2 { X: 0.0, Y: height })?;
        self.content.SetSize(Vector2 { X: 0.0, Y: height })?;
        self.width.jump(width, mover)?;
        self.dress(mover, painter, material, outline)
    }

    /// Sends it there on springs.
    pub fn go(&mut self, x: f32, width: f32, mover: &Mover) -> Result<()> {
        self.x.go(x, mover)?;
        self.width.go(width, mover)
    }

    /// Its `Width`, for what's inside to follow.
    pub fn shape(&self) -> &CompositionPropertySet {
        &self.shape
    }
}

/// The shadow of a rounded box of any size, for something this much bigger than the box on every side.
pub fn shadow(
    painter: &Painter,
    mover: &Mover,
    radius: f32,
    spread: f32,
    alpha: f32,
) -> Result<CompositionBrush> {
    let least = 2.0 * radius + 2.0;
    let side = least + 2.0 * spread;
    let surface = painter.surface(side, side, |canvas| {
        canvas.shadow(
            &Shape::rounded(radius),
            (spread, spread),
            (least, least),
            spread,
            alpha,
        )
    })?;
    let brush = painter.brush(&surface)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    let nine = mover.compositor.CreateNineGridBrush()?;
    nine.SetSource(&brush)?;
    nine.SetInsets(spread + radius)?;
    nine.SetIsCenterHollow(true)?;
    nine.cast()
}

/// A painted picture whose left and right `inset` keep their size while the middle stretches.
fn nine(
    compositor: &Compositor,
    painter: &Painter,
    width: f32,
    height: f32,
    inset: f32,
    draw: impl FnOnce(&crate::paint::Canvas) -> Result<()>,
) -> Result<CompositionBrush> {
    let brush = painter.brush(&painter.surface(width, height, draw)?)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    let nine = compositor.CreateNineGridBrush()?;
    nine.SetSource(&brush)?;
    nine.SetLeftInset(inset)?;
    nine.SetRightInset(inset)?;
    nine.cast()
}
