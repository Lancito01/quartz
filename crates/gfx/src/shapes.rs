//! A flat rounded shape that can slide and stretch along a line.

use crate::moves::{Mover, Sprung, X, start, time};
use windows::UI::{
    Color,
    Composition::{
        CompositionColorBrush, CompositionEllipseGeometry, CompositionPath,
        CompositionPathGeometry, CompositionPropertySet, CompositionStrokeCap, ContainerVisual,
        ShapeVisual, SpriteVisual,
    },
};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

pub struct Round {
    pub visual: SpriteVisual,
    brush: CompositionColorBrush,
    color: Color,
    x: Sprung,
    width: Sprung,
}

impl Round {
    pub fn new(
        mover: &Mover,
        into: &ContainerVisual,
        (x, y): (f32, f32),
        (width, height): (f32, f32),
        radius: f32,
        color: Color,
    ) -> Result<Self> {
        let compositor = &mover.compositor;
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        let brush = compositor.CreateColorBrushWithColor(color)?;
        visual.SetBrush(&brush)?;
        let radius = radius.min(height / 2.0);
        let corner = Vector2 {
            X: radius,
            Y: radius,
        };
        let clip = compositor.CreateRectangleClipWithSidesAndRadius(
            0.0, 0.0, width, height, corner, corner, corner, corner,
        )?;
        visual.SetClip(&clip)?;
        let shape: CompositionPropertySet = compositor.CreatePropertySet()?;
        shape.InsertScalar(h!("W"), width)?;
        let to = [(h!("s"), &shape.cast()?)];
        mover.bind(&visual.cast()?, h!("Size.X"), "s.W", &to)?;
        mover.bind(&clip.cast()?, h!("Right"), "s.W", &to)?;
        into.Children()?.InsertAtTop(&visual)?;
        let x = Sprung::new(visual.cast()?, X, x, mover)?;
        let width = Sprung::new(shape.cast()?, h!("W"), width, mover)?;
        Ok(Self {
            visual,
            brush,
            color,
            x,
            width,
        })
    }

    pub fn go(&mut self, x: f32, width: f32, mover: &Mover) -> Result<()> {
        self.x.go(x, mover)?;
        self.width.go(width, mover)
    }

    /// Where it is, or is going.
    pub fn x(&self) -> f32 {
        self.x.target()
    }

    /// How wide it is, or is going to be.
    pub fn wide(&self) -> f32 {
        self.width.target()
    }

    pub fn is_seen(&self) -> bool {
        self.color.A > 0
    }

    /// At the same place, but wider or narrower.
    pub fn stretch(&mut self, width: f32, mover: &Mover) -> Result<()> {
        self.width.go(width, mover)
    }

    /// Wider or narrower at an even pace, over so many seconds.
    pub fn glide(&mut self, width: f32, seconds: f64, mover: &Mover) -> Result<()> {
        self.width.glide(width, seconds, mover)
    }

    /// To another place at the same width, at once for something that's held.
    pub fn slide(&mut self, x: f32, now: bool, mover: &Mover) -> Result<()> {
        if now {
            self.x.jump(x, mover)
        } else {
            self.x.go(x, mover)
        }
    }

    /// Makes it bigger for a while, around its middle.
    pub fn swell(&self, size: f32, height: f32, mover: &Mover) -> Result<()> {
        self.visual.SetCenterPoint(Vector3 {
            X: self.width.target() / 2.0,
            Y: height / 2.0,
            Z: 0.0,
        })?;
        mover.ease(&self.visual.cast()?, h!("Scale.X"), size, 0.18)?;
        mover.ease(&self.visual.cast()?, h!("Scale.Y"), size, 0.18)
    }

    pub fn paint(&mut self, color: Color, mover: &Mover) -> Result<()> {
        if color == self.color {
            return Ok(());
        }
        self.color = color;
        let animation = mover.compositor.CreateColorKeyFrameAnimation()?;
        animation.InsertKeyFrame(1.0, color)?;
        animation.SetDuration(time(if mover.animate { 0.15 } else { 0.001 }))?;
        start(&self.brush.cast()?, h!("Color"), &animation)
    }
}

/// A line around something that goes away from the start and the end of its path, until both reach its `middle`.
pub struct Drained {
    pub visual: ShapeVisual,
    geometry: CompositionPathGeometry,
}

impl Drained {
    pub fn new(
        mover: &Mover,
        path: &CompositionPath,
        (x, width, height): (f32, f32, f32),
        line: f32,
        color: Color,
    ) -> Result<Self> {
        let compositor = &mover.compositor;
        let visual = compositor.CreateShapeVisual()?;
        visual.SetOffset(Vector3 {
            X: x,
            Y: 0.0,
            Z: 0.0,
        })?;
        visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        let geometry = compositor.CreatePathGeometryWithPath(path)?;
        let shape = compositor.CreateSpriteShapeWithGeometry(&geometry)?;
        shape.SetOffset(Vector2 { X: -x, Y: 0.0 })?;
        shape.SetStrokeBrush(&compositor.CreateColorBrushWithColor(color)?)?;
        shape.SetStrokeThickness(line)?;
        shape.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        shape.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        visual.Shapes()?.Append(&shape)?;
        Ok(Self { visual, geometry })
    }

    /// Has `gone` of it gone, from 0 to 1, and the rest go over `seconds`, in so many steps: one for each pixel is as
    /// smooth as it looks, and nothing is drawn between two.
    pub fn run(
        &self,
        mover: &Mover,
        gone: f32,
        seconds: Option<f64>,
        (steps, middle): (f32, f32),
    ) -> Result<()> {
        let ends = [(h!("TrimStart"), 0.0), (h!("TrimEnd"), 1.0)];
        for (property, whole) in ends {
            let from = whole + (middle - whole) * gone;
            let animation = mover.compositor.CreateScalarKeyFrameAnimation()?;
            animation.InsertKeyFrame(0.0, from)?;
            match seconds.filter(|seconds| *seconds > 0.001) {
                Some(seconds) => {
                    let count = (steps * (1.0 - gone)).ceil().max(1.0) as i32;
                    let step = mover
                        .compositor
                        .CreateStepEasingFunctionWithStepCount(count)?;
                    animation.InsertKeyFrameWithEasingFunction(1.0, middle, &step)?;
                    animation.SetDuration(time(seconds))?;
                }
                None => {
                    animation.InsertKeyFrame(1.0, from)?;
                    animation.SetDuration(time(0.001))?;
                }
            }
            start(&self.geometry.cast()?, property, &animation)?;
        }
        Ok(())
    }
}

/// A ring that fills up clockwise from the top.
pub struct Ring {
    pub visual: ShapeVisual,
    geometry: CompositionEllipseGeometry,
    brush: CompositionColorBrush,
    part: f32,
}

impl Ring {
    pub fn new(
        mover: &Mover,
        into: &ContainerVisual,
        (x, y): (f32, f32),
        size: f32,
        line: f32,
        groove: Color,
        color: Color,
    ) -> Result<Self> {
        let compositor = &mover.compositor;
        let visual = compositor.CreateShapeVisual()?;
        visual.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        visual.SetSize(Vector2 { X: size, Y: size })?;
        let circle = |color| -> Result<_> {
            let geometry = compositor.CreateEllipseGeometry()?;
            let radius = (size - line) / 2.0;
            geometry.SetCenter(Vector2 {
                X: size / 2.0,
                Y: size / 2.0,
            })?;
            geometry.SetRadius(Vector2 {
                X: radius,
                Y: radius,
            })?;
            let shape = compositor.CreateSpriteShapeWithGeometry(&geometry)?;
            let brush = compositor.CreateColorBrushWithColor(color)?;
            shape.SetStrokeBrush(&brush)?;
            shape.SetStrokeThickness(line)?;
            shape.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            shape.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            visual.Shapes()?.Append(&shape)?;
            Ok((geometry, brush))
        };
        circle(groove)?;
        let (geometry, brush) = circle(color)?;
        geometry.SetTrimEnd(0.0)?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(Self {
            visual,
            geometry,
            brush,
            part: 0.0,
        })
    }

    pub fn part(&self) -> f32 {
        self.part
    }

    /// Has it that full already, so that one that takes another's place doesn't fill up anew.
    pub fn start_at(&mut self, part: f32) -> Result<()> {
        self.part = part;
        self.geometry.SetTrimEnd(part.clamp(0.0, 1.0))
    }

    /// Where it was last set without moving there.
    pub fn set_at(&self) -> Result<f32> {
        self.geometry.TrimEnd()
    }

    /// Fills it to `part`, from 0 to 1, over a moment or at once.
    pub fn fill(&mut self, part: f32, slowly: bool, mover: &Mover) -> Result<()> {
        if part != self.part {
            self.part = part;
            mover.ease(
                &self.geometry.cast()?,
                h!("TrimEnd"),
                part.clamp(0.0, 1.0),
                if slowly { 0.5 } else { 0.001 },
            )?;
        }
        Ok(())
    }

    pub fn paint(&self, color: Color) -> Result<()> {
        self.brush.SetColor(color)
    }
}
