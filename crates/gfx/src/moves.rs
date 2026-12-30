//! Movements that the compositor carries out by itself.

use quartz_core::{
    spring::{SOFT, Track},
    turntable::{TURN, Turntable},
};
use std::{cell::Cell, time::Instant};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{
        AnimationIterationBehavior, CompositionAnimation, CompositionObject, Compositor,
    },
};
use windows_core::{HSTRING, Param, Result, h};
use windows_numerics::Vector2;

pub fn time(seconds: f64) -> TimeSpan {
    TimeSpan {
        Duration: (seconds * 1e7) as i64,
    }
}

thread_local! {
    static STARTED: Cell<u64> = const { Cell::new(0) };
}

/// How many animations this thread has started, as each one costs the compositor something too.
pub fn started() -> u64 {
    STARTED.get()
}

pub fn start<A: Param<CompositionAnimation>>(
    object: &CompositionObject,
    property: &HSTRING,
    animation: A,
) -> Result<()> {
    STARTED.set(STARTED.get() + 1);
    object.StartAnimation(property, animation)
}

/// What every movement needs.
#[derive(Clone)]
pub struct Mover {
    pub compositor: Compositor,
    started: Instant,
    /// Off, everything jumps to where it's going.
    pub animate: bool,
    /// For now, fades are at their end from their first moment on. What goes on by itself isn't stopped by that.
    pub at_once: bool,
}

impl Mover {
    pub fn new(compositor: Compositor) -> Self {
        Self {
            compositor,
            started: Instant::now(),
            animate: true,
            at_once: false,
        }
    }

    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// Fades or slides a value from wherever it is.
    pub fn ease(
        &self,
        object: &CompositionObject,
        property: &HSTRING,
        to: f32,
        seconds: f64,
    ) -> Result<()> {
        self.ease_after(0.0, object, property, to, seconds)
    }

    /// The same, a moment later.
    pub fn ease_after(
        &self,
        wait: f64,
        object: &CompositionObject,
        property: &HSTRING,
        to: f32,
        seconds: f64,
    ) -> Result<()> {
        let animation = self.compositor.CreateScalarKeyFrameAnimation()?;
        let curve = self.compositor.CreateCubicBezierEasingFunction(
            Vector2 { X: 0.33, Y: 1.0 },
            Vector2 { X: 0.68, Y: 1.0 },
        )?;
        animation.InsertKeyFrameWithEasingFunction(1.0, to, &curve)?;
        if self.at_once {
            animation.InsertKeyFrame(0.0, to)?;
        }
        let slow = self.animate && !self.at_once;
        animation.SetDuration(time(if slow { seconds } else { 0.001 }))?;
        if wait > 0.0 && slow {
            animation.SetDelayTime(time(wait))?;
        }
        start(object, property, &animation)
    }

    /// Ties a property to others for good.
    pub fn bind(
        &self,
        object: &CompositionObject,
        property: &HSTRING,
        expression: &str,
        to: &[(&HSTRING, &CompositionObject)],
    ) -> Result<()> {
        let animation = self
            .compositor
            .CreateExpressionAnimationWithExpression(&expression.into())?;
        for (name, target) in to {
            animation.SetReferenceParameter(name, *target)?;
        }
        start(object, property, &animation)
    }
}

/// A scalar property on a spring, which keeps its speed when it's sent somewhere else on the way.
pub struct Sprung {
    object: CompositionObject,
    property: HSTRING,
    track: Track,
}

impl Sprung {
    pub fn new(
        object: CompositionObject,
        property: &HSTRING,
        value: f32,
        mover: &Mover,
    ) -> Result<Self> {
        let sprung = Self {
            object,
            property: property.clone(),
            track: Track::resting(SOFT, value),
        };
        sprung.put(value, mover)?;
        Ok(sprung)
    }

    /// An animation too short to see. Setting the value itself is refused while one runs. It has the value from its first
    /// moment on: one that's put somewhere else with each frame would never be seen to move else.
    fn put(&self, value: f32, mover: &Mover) -> Result<()> {
        let animation = mover.compositor.CreateScalarKeyFrameAnimation()?;
        animation.InsertKeyFrame(0.0, value)?;
        animation.InsertKeyFrame(1.0, value)?;
        animation.SetDuration(time(0.001))?;
        start(&self.object, &self.property, &animation)
    }

    pub fn target(&self) -> f32 {
        self.track.target()
    }

    pub fn jump(&mut self, value: f32, mover: &Mover) -> Result<()> {
        if value != self.track.target() {
            self.track.jump(value);
            self.put(value, mover)?;
        }
        Ok(())
    }

    /// To another value at an even pace, over so many seconds.
    pub fn glide(&mut self, value: f32, seconds: f64, mover: &Mover) -> Result<()> {
        if !mover.animate {
            return self.jump(value, mover);
        }
        self.track.jump(value);
        let animation = mover.compositor.CreateScalarKeyFrameAnimation()?;
        let linear = mover.compositor.CreateLinearEasingFunction()?;
        animation.InsertKeyFrameWithEasingFunction(1.0, value, &linear)?;
        animation.SetDuration(time(seconds))?;
        start(&self.object, &self.property, &animation)
    }

    pub fn go(&mut self, value: f32, mover: &Mover) -> Result<()> {
        if !mover.animate {
            return self.jump(value, mover);
        }
        let Some((from, speed)) = self.track.aim(value, mover.now()) else {
            return Ok(());
        };
        let animation = mover.compositor.CreateSpringScalarAnimation()?;
        animation.SetDampingRatio(SOFT.damping)?;
        // What Windows calls the period is the inverse of the angular frequency.
        animation.SetPeriod(time(1.0 / f64::from(SOFT.omega)))?;
        animation.SetInitialValue(Some(
            &windows::Foundation::PropertyValue::CreateSingle(from)?.cast_reference()?,
        ))?;
        animation.SetInitialVelocity(speed)?;
        animation.SetFinalValue(Some(
            &windows::Foundation::PropertyValue::CreateSingle(value)?.cast_reference()?,
        ))?;
        start(&self.object, &self.property, &animation)
    }
}

trait Reference {
    fn cast_reference(&self) -> Result<windows::Foundation::IReference<f32>>;
}

impl Reference for windows_core::IInspectable {
    fn cast_reference(&self) -> Result<windows::Foundation::IReference<f32>> {
        windows_core::Interface::cast(self)
    }
}

/// How long a turning cover goes before it has to be told again. Angles stay exact for that long.
pub const SPIN_FOR: f64 = 3600.0;

/// Takes `property` through these values, each at its place from 0 to 1, again and again. The compositor does it, which
/// costs this program nothing.
pub fn cycle(
    object: &CompositionObject,
    property: &HSTRING,
    keys: &[(f32, f32)],
    seconds: f32,
    mover: &Mover,
) -> Result<()> {
    let animation = mover.compositor.CreateScalarKeyFrameAnimation()?;
    let linear = mover.compositor.CreateLinearEasingFunction()?;
    for &(at, value) in keys {
        animation.InsertKeyFrameWithEasingFunction(at, value, &linear)?;
    }
    animation.SetDuration(std::time::Duration::from_secs_f32(seconds.max(0.1)).into())?;
    animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    object.StartAnimation(property, &animation)
}

/// Turns `property`, an angle in radians, the way `table` says: a ramp, and then at full speed or standing still. Turning
/// takes one animation for an hour, which costs this program nothing.
pub fn spin(
    object: &CompositionObject,
    property: &HSTRING,
    table: &Turntable,
    mover: &Mover,
) -> Result<()> {
    let animation = mover.compositor.CreateScalarKeyFrameAnimation()?;
    let (ramp, from, after) = (table.ramp(), table.start_angle(), table.after_ramp());
    let linear = mover.compositor.CreateLinearEasingFunction()?;
    animation.InsertKeyFrame(0.0, from as f32)?;
    let whole = if table.turning() {
        SPIN_FOR
    } else {
        ramp.max(0.001)
    };
    if ramp > 0.0 {
        // Even acceleration is a parabola, and this is exactly the piece of it that starts and ends at the right speeds.
        let (start, end) = (table.start_speed(), if table.turning() { 1.0 } else { 0.0 });
        // From standing still to standing still it eases both ways.
        let part = |speed: f64| {
            if start + end > 0.0 {
                speed / (start + end)
            } else {
                0.0
            }
        };
        let first = 2.0 / 3.0 * part(start);
        let curve = mover.compositor.CreateCubicBezierEasingFunction(
            Vector2 {
                X: 1.0 / 3.0,
                Y: first as f32,
            },
            Vector2 {
                X: 2.0 / 3.0,
                Y: (1.0 - 2.0 / 3.0 * part(end)) as f32,
            },
        )?;
        animation.InsertKeyFrameWithEasingFunction((ramp / whole) as f32, after as f32, &curve)?;
    }
    if table.turning() {
        let turns = (SPIN_FOR - ramp) / TURN * std::f64::consts::TAU;
        animation.InsertKeyFrameWithEasingFunction(1.0, (after + turns) as f32, &linear)?;
    }
    animation.SetDuration(time(whole))?;
    animation.SetIterationBehavior(AnimationIterationBehavior::Count)?;
    animation.SetIterationCount(1)?;
    start(object, property, &animation)
}

/// Shows a text that's too long bit by bit: from its start to its end and back, resting at both.
pub fn scroll(
    object: &CompositionObject,
    property: &HSTRING,
    overflow: f32,
    mover: &Mover,
) -> Result<()> {
    const SPEED: f64 = 30.0;
    const REST: f64 = 1.5;
    let travel = f64::from(overflow) / SPEED;
    let whole = 2.0 * (travel + REST);
    let animation = mover.compositor.CreateScalarKeyFrameAnimation()?;
    let linear = mover.compositor.CreateLinearEasingFunction()?;
    let mut at = 0.0;
    for (seconds, value) in [
        (0.0, 0.0),
        (REST / 2.0, 0.0),
        (travel, -overflow),
        (REST, -overflow),
        (travel, 0.0),
        (REST / 2.0, 0.0),
    ] {
        at += seconds;
        animation.InsertKeyFrameWithEasingFunction(
            ((at / whole) as f32).min(1.0),
            value,
            &linear,
        )?;
    }
    animation.SetDuration(time(whole))?;
    animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    start(object, property, &animation)
}

pub const X: &HSTRING = h!("Offset.X");
pub const OPACITY: &HSTRING = h!("Opacity");
