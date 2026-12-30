//! A film on a flyout: every moment of it is painted once and the compositor goes from one to the next, with a line
//! along the bottom that shows how far it is and can be dragged there. All of it follows one number, so that to stop it,
//! put it elsewhere and let it go on is nothing but that number.

use super::{Kit, color, place};
use quartz_core::{color::Rgb, flyout::Film, panel::Rect};
use quartz_gfx::moves::{OPACITY, X};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{
        AnimationDelayBehavior, AnimationIterationBehavior, CompositionDrawingSurface,
        CompositionObject, CompositionPropertySet, ContainerVisual, SpriteVisual,
    },
    core::{HSTRING, Interface, Result, h},
};
use windows_numerics::{Vector2, Vector3};

/// How long it stays where it was let go, and how long it takes to get going again after.
const HELD: f32 = 3.0;
const PICKS_UP: f32 = 1.2;
/// How long one animation goes on, so that nothing has to start it again.
const LONG: f32 = 3600.0;
/// About how much of the ground a picture of the rain covers, from 0 to 1.
const COVERS: f32 = 0.7;
/// The number all of it follows: how many times it has been through.
const AT: &HSTRING = h!("At");

/// What a finger on the line moves.
pub struct Scrub {
    set: CompositionPropertySet,
    /// Where the line starts and how long it is, in the sheet's measure from the left of the part.
    from: f32,
    wide: f32,
    frames: usize,
    seconds: f32,
}

impl Scrub {
    /// Puts it where the pointer is, this far from the left of the part, where it stays. With `let_go` it goes on from
    /// there after a while.
    pub(super) fn to(&self, kit: &Kit, x: f32, let_go: bool) -> Result<()> {
        let along = ((x - self.from) / self.wide).clamp(0.0, 1.0);
        let at = along * (self.frames - 1) as f32 / (self.frames + 1) as f32;
        self.set.StopAnimation(AT)?;
        self.set.InsertScalar(AT, at)?;
        if let_go {
            self.run(kit, at, HELD)?;
        }
        Ok(())
    }

    /// Goes round and round from there, after `wait` seconds.
    fn run(&self, kit: &Kit, from: f32, wait: f32) -> Result<()> {
        if !kit.mover.animate {
            return Ok(());
        }
        let time = |seconds: f32| TimeSpan::from(std::time::Duration::from_secs_f32(seconds));
        let compositor = &kit.mover.compositor;
        let animation = compositor.CreateScalarKeyFrameAnimation()?;
        let linear = compositor.CreateLinearEasingFunction()?;
        let speed = 1.0 / self.seconds.max(0.1);
        // Once it was held, evenly faster from nothing: exactly the parabola that ends at the speed it then keeps.
        let ramp = if wait > 0.0 { PICKS_UP } else { 0.0 };
        let up = from + speed * ramp / 2.0;
        animation.InsertKeyFrameWithEasingFunction(0.0, from, &linear)?;
        if ramp > 0.0 {
            let first = Vector2 {
                X: 1.0 / 3.0,
                Y: 0.0,
            };
            let second = Vector2 {
                X: 2.0 / 3.0,
                Y: 1.0 / 3.0,
            };
            let parabola = compositor.CreateCubicBezierEasingFunction(first, second)?;
            animation.InsertKeyFrameWithEasingFunction(ramp / LONG, up, &parabola)?;
        }
        animation.InsertKeyFrameWithEasingFunction(1.0, up + speed * (LONG - ramp), &linear)?;
        animation.SetDuration(time(LONG))?;
        animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        if wait > 0.0 {
            animation.SetDelayTime(time(wait))?;
            animation.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        }
        self.set.StartAnimation(AT, &animation)
    }
}

/// Gives what drags it, if it has a line.
pub(super) fn paint(
    kit: &Kit,
    root: &ContainerVisual,
    whole: Rect,
    radius: f32,
    film: &Film,
) -> Result<Option<Scrub>> {
    let (width, height) = (kit.px(whole.width).round(), kit.px(whole.height).round());
    let stack = kit.mover.compositor.CreateContainerVisual()?;
    stack.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let line = match (film.line.first(), film.line.last()) {
        (Some(first), Some(last)) => Some(Timeline::new(kit, width, height, (first, last))?),
        _ => None,
    };
    let count = film.frames.len();
    // What doesn't move and can't be dragged is only its first moment.
    let shown = if kit.mover.animate || line.is_some() {
        count
    } else {
        1
    };
    let set = kit.mover.compositor.CreatePropertySet()?;
    set.InsertScalar(AT, 0.0)?;
    // One slot more than there are, for the last to be looked at. `u` counts the slots gone by.
    let u = format!("(Mod(s.At, 1.0) * {}.0)", shown + 1);
    // How far it is into that last slot, which is where everything goes back.
    let back = format!("Max({u} - {shown}.0, 0.0)");
    let tie_to = |object: &CompositionObject, property: &HSTRING, expression: &str| {
        kit.mover
            .bind(object, property, expression, &[(h!("s"), &set.cast()?)])
    };
    let tie = |visual: &SpriteVisual, property: &HSTRING, expression: String| {
        tie_to(&visual.cast()?, property, &expression)
    };
    let last = shown.saturating_sub(1);
    for (at, (label, values)) in film.frames.iter().take(shown).enumerate() {
        let pixels: Vec<u8> = values
            .iter()
            .flat_map(|value| pixel(&film.ramp, *value))
            .collect();
        let size = super::SMALL * kit.rem;
        let words = kit.painter.text(label, kit.px(size), true)?;
        let surface = kit.painter.surface(width, height, |canvas| {
            canvas.bitmap(film.columns, film.rows, &pixels, Some((width, height)))?;
            match &line {
                // Over the line it's a picture of its own.
                Some(_) => Ok(()),
                None => canvas.text(
                    &words,
                    kit.px(0.7 * kit.rem),
                    height - kit.px(2.0 * size),
                    Rgb(0xffffff),
                ),
            }
        })?;
        let visual = kit.mover.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&kit.painter.brush(&surface)?)?;
        place(&visual.cast()?, 0.0, 0.0, width, height)?;
        stack.Children()?.InsertAtTop(&visual)?;
        if shown > 1 {
            // Each fades into the next, which is over it. Two half seen would cover less than one in full, and the rain
            // would pulse: the one below lingers to make up for that. In the slot after the last has rested, it fades
            // away over the first.
            let past = format!("Clamp({u} - {at}.0, 0.0, 1.0)");
            let going = format!("(1.0 - {past}) / (1.0 - {COVERS} * {past})");
            let coming = format!("Clamp(1.0 + Min({u} - {at}.0, 0.0), 0.0, 1.0)");
            let seen = if at == 0 {
                format!("{going} + {back} / (1.0 - {COVERS} * (1.0 - {back}))")
            } else if at == last {
                format!("{coming} * (1.0 - {back})")
            } else {
                format!("{coming} * {going}")
            };
            tie(&visual, OPACITY, seen)?;
        }
    }
    let mut scrub = None;
    if let Some(line) = line {
        let (fill, knob) = line.put(kit, &stack, count)?;
        // What's said rides on the knob.
        let rider = kit.mover.compositor.CreateContainerVisual()?;
        rider.SetOffset(Vector3 {
            X: line.from,
            Y: 0.0,
            Z: 0.0,
        })?;
        stack.Children()?.InsertAtTop(&rider)?;
        let said = &film.line;
        let steps = said.len() - 1;
        // It's always at the hour that's seen. While the last picture fades into the first it fades away at the end and
        // back in at the start, and never goes back over hours that aren't shown.
        let along = match shown > 1 {
            true => format!(
                "(Min({u} / {last}.0, 1.0) * (1.0 - Clamp(({back} - 0.5) * 1000.0, 0.0, 1.0)))"
            ),
            false => "0.0".into(),
        };
        // Which of them is nearest, counted along all of them.
        let step = format!("({along} * {steps}.0)");
        let after = |from: f32| format!("Clamp(({step} - {from:.1}) * 1000.0, 0.0, 1.0)");
        for (at, words) in said.iter().enumerate() {
            // Without anything that moves it, only where it starts is ever seen.
            if at > 0 && shown <= 1 {
                break;
            }
            let visual = line.say(kit, &rider, words)?;
            if shown > 1 {
                // One takes over from the last at once: two times half seen would say neither.
                let (from, to) = (at as f32 - 0.5, at as f32 + 0.5);
                let seen = match at {
                    0 => format!("1.0 - {}", after(to)),
                    at if at == steps => after(from),
                    _ => format!("{} - {}", after(from), after(to)),
                };
                tie(&visual, OPACITY, seen)?;
            }
        }
        if shown > 1 {
            let there = format!("Abs(1.0 - 2.0 * {back})");
            tie(&fill, OPACITY, there.clone())?;
            tie(&knob, OPACITY, there.clone())?;
            tie_to(&rider.cast()?, OPACITY, &there)?;
            tie(&fill, h!("Scale.X"), along.clone())?;
            let start = line.from - line.side / 2.0;
            tie(&knob, X, format!("{start:.3} + {:.3} * {along}", line.wide))?;
            tie_to(
                &rider.cast()?,
                X,
                &format!("{:.3} + {:.3} * {along}", line.from, line.wide),
            )?;
            let scale = kit.px(1.0);
            let found = Scrub {
                set: set.clone(),
                from: line.from / scale,
                wide: line.wide / scale,
                frames: shown,
                seconds: film.seconds,
            };
            found.run(kit, 0.0, 0.0)?;
            scrub = Some(found);
        }
    } else if shown > 1 {
        let found = Scrub {
            set: set.clone(),
            from: 0.0,
            wide: 1.0,
            frames: shown,
            seconds: film.seconds,
        };
        found.run(kit, 0.0, 0.0)?;
    }
    kit.cut(&stack.cast()?, whole, radius)?;
    root.Children()?.InsertAtTop(&stack)?;
    Ok(scrub)
}

/// The line under a film, in pixels of the screen.
struct Timeline {
    /// What stays as it is: a shade for what's written over the film, the two ends and the empty line.
    still: CompositionDrawingSurface,
    size: (f32, f32),
    from: f32,
    wide: f32,
    /// The middle of the line.
    y: f32,
    /// How big the knob is.
    side: f32,
}

impl Timeline {
    /// What's written on the way, over the knob it rides on.
    fn say(&self, kit: &Kit, rider: &ContainerVisual, said: &str) -> Result<SpriteVisual> {
        let words = kit
            .painter
            .text(said, kit.px(super::SMALL * kit.rem), true)?;
        let (width, height) = (words.width.ceil(), words.height.ceil());
        let surface = kit.painter.surface(width, height, |canvas| {
            canvas.text(&words, 0.0, 0.0, Rgb(0xffffff))
        })?;
        let visual = kit.mover.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&kit.painter.brush(&surface)?)?;
        let y = (self.y - height - kit.px(0.35 * kit.rem)).round();
        place(&visual.cast()?, (-width / 2.0).round(), y, width, height)?;
        rider.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    fn new(kit: &Kit, width: f32, height: f32, (first, last): (&str, &str)) -> Result<Self> {
        let rem = kit.rem;
        let size = kit.px(0.75 * rem);
        let first = kit.painter.text(first, size, true)?;
        let last = kit.painter.text(last, size, true)?;
        let (margin, gap) = (kit.px(0.6 * rem), kit.px(0.6 * rem));
        let y = (height - kit.px(0.95 * rem)).round();
        let from = (margin + first.width + gap).round();
        let wide = (width - margin - last.width - gap - from).round().max(1.0);
        let thick = kit.px(0.22 * rem).round().max(2.0);
        let still = kit.painter.surface(width, height, |canvas| {
            // Darker at the top, for what a film's sheet writes there, and at the bottom.
            let shade = [(0.0, 0.4), (0.16, 0.0), (0.62, 0.0), (1.0, 0.65)];
            canvas.gradient(width, height, true, Rgb(0), &shade)?;
            let bar = |x: f32, y: f32, wide: f32, high: f32, seen: f32| {
                let points = [(x, y), (x + wide, y), (x + wide, y + high), (x, y + high)];
                canvas.fill(
                    &points.map(|(x, y)| Vector2 { X: x, Y: y }),
                    Rgb(0xffffff),
                    seen,
                )
            };
            bar(from, y - thick / 2.0, wide, thick, 0.35)?;
            canvas.text(&first, margin, y - first.height / 2.0, Rgb(0xffffff))?;
            canvas.text(
                &last,
                width - margin - last.width,
                y - last.height / 2.0,
                Rgb(0xffffff),
            )
        })?;
        Ok(Self {
            still,
            size: (width, height),
            from,
            wide,
            y,
            side: kit.px(0.7 * rem).round(),
        })
    }

    /// Puts it on top, with a tick for each frame, and gives the fill and the knob, which are to go along the film.
    fn put(
        &self,
        kit: &Kit,
        into: &ContainerVisual,
        frames: usize,
    ) -> Result<(SpriteVisual, SpriteVisual)> {
        let (width, height) = self.size;
        let rem = kit.rem;
        let visual = kit.mover.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&kit.painter.brush(&self.still)?)?;
        place(&visual.cast()?, 0.0, 0.0, width, height)?;
        into.Children()?.InsertAtTop(&visual)?;
        let white = color(Rgb(0xffffff), 1.0);
        let solid = |x: f32, y: f32, wide: f32, high: f32| -> Result<SpriteVisual> {
            let visual = kit.mover.compositor.CreateSpriteVisual()?;
            visual.SetBrush(&kit.mover.compositor.CreateColorBrushWithColor(white)?)?;
            place(&visual.cast()?, x, y, wide, high)?;
            Ok(visual)
        };
        let thick = kit.px(0.22 * rem).round().max(2.0);
        for at in 1..frames.saturating_sub(1) {
            let x = (self.from + self.wide * at as f32 / (frames - 1) as f32).round();
            let tick = solid(x, self.y - thick, 1.0, 2.0 * thick)?;
            tick.SetOpacity(0.55)?;
            into.Children()?.InsertAtTop(&tick)?;
        }
        let fill = solid(self.from, self.y - thick / 2.0, self.wide, thick)?;
        fill.SetScale(Vector3 {
            X: 0.0,
            Y: 1.0,
            Z: 1.0,
        })?;
        into.Children()?.InsertAtTop(&fill)?;
        let side = self.side;
        let knob = solid(self.from - side / 2.0, self.y - side / 2.0, side, side)?;
        let round = Vector2 {
            X: side / 2.0,
            Y: side / 2.0,
        };
        let clip = kit.mover.compositor.CreateRectangleClipWithSidesAndRadius(
            0.0, 0.0, side, side, round, round, round, round,
        )?;
        knob.SetClip(&clip)?;
        into.Children()?.InsertAtTop(&knob)?;
        Ok((fill, knob))
    }
}

/// The colour of a value of a film, premultiplied BGRA.
fn pixel(ramp: &[(u8, Rgb, u8)], value: u8) -> [u8; 4] {
    let after = ramp
        .iter()
        .position(|stop| stop.0 >= value)
        .unwrap_or(ramp.len().saturating_sub(1));
    let Some(&(to, rgb, seen)) = ramp.get(after) else {
        return [0; 4];
    };
    let (rgb, seen) = match after.checked_sub(1).and_then(|at| ramp.get(at)) {
        Some(&(from, first, faint)) if to > from => {
            let part = f32::from(value.saturating_sub(from)) / f32::from(to - from);
            let part = part.clamp(0.0, 1.0);
            let seen = f32::from(faint) + (f32::from(seen) - f32::from(faint)) * part;
            (first.mix(rgb, part), seen.round() as u8)
        }
        _ => (rgb, seen),
    };
    let part = |shift: u32| (((rgb.0 >> shift) & 0xff) * u32::from(seen) / 255) as u8;
    [part(0), part(8), part(16), seen]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;

    /// The compositor reads what moves a film only when it's made, so this is made, dragged and let go off screen.
    #[test]
    fn a_film_is_made_and_its_line_dragged() {
        with_kits(1, |kit, root, _| {
            let kit = Kit {
                mover: kit.mover.clone(),
                painter: kit.painter.at(1.25),
                theme: kit.theme,
                rem: 14.0,
                glass: None,
                pictures: Default::default(),
                adapts: None,
                cards: Vec::new(),
            };
            let whole = Rect::new(0.0, 0.0, 340.0, 200.0);
            for (frames, line) in [(9, 49), (9, 0), (2, 7), (1, 2)] {
                let film = Film {
                    columns: 3,
                    rows: 2,
                    frames: (0..frames)
                        .map(|at| (format!("{at} PM"), vec![at * 20; 6]))
                        .collect(),
                    ramp: vec![(0, Rgb(0), 0), (255, Rgb(0xff), 200)],
                    seconds: 8.0,
                    line: (0..line).map(|at| format!("{at}:00")).collect(),
                };
                let scrub = paint(&kit, root, whole, 8.0, &film).unwrap();
                assert_eq!(scrub.is_some(), line > 0 && frames > 1);
                if let Some(scrub) = scrub {
                    for (x, let_go) in [(-10.0, false), (170.0, false), (900.0, true)] {
                        scrub.to(&kit, x, let_go).unwrap();
                    }
                }
            }
        });
    }
}
