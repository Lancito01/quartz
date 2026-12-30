//! Draws what's on a flyout. Every part has visuals of its own, which go on as long as it's about the same thing, so only
//! what's different is painted again, and everything that moves is moved by the compositor.

mod film;

use crate::{
    typing,
    view::{FADE, Glass, Leaving, place},
};
use quartz_core::{
    color::{Rgb, held_back},
    field::is_from_right,
    flyout::{Disc, Ink, Line, Look, Part, Plate, Role, Sign, Spot, WELL, grounds, lit, over},
    graph::moved,
    lay::{CORNER, INNER, SMALL},
    panel::Rect,
    presets::{Theme, mark},
    turntable::{TURN, Turntable},
};
use quartz_gfx::{
    color, effects,
    moves::{self, Mover, OPACITY, Sprung, X, scroll},
    paint::{Icon, Painter},
    shapes::Round,
};
use quartz_platform::image::{self, Picture};
use std::time::Instant;
use std::{collections::HashMap, sync::Arc};
use windows::UI::{
    Color,
    Composition::{
        CompositionBrush, CompositionLinearGradientBrush, CompositionPropertySet,
        CompositionStretch, CompositionSurfaceBrush, ContainerVisual, SpriteVisual, Visual,
    },
};
use windows_core::{HSTRING, Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

pub const Y: &HSTRING = h!("Offset.Y");

/// The ones on a flyout, by the names its parts know them by.
pub type Pictures = HashMap<String, Arc<Picture>>;

/// How long a skeleton takes to fade and come back.
const BREATH: f32 = 1.4;

/// What drawing takes. Everything's in pixels at 100% scaling but what's given to the compositor.
pub struct Kit {
    pub mover: Mover,
    pub painter: Painter,
    pub theme: Theme,
    /// The font size.
    pub rem: f32,
    /// The tint of the glass behind, if it isn't a plain colour.
    pub glass: Option<f32>,
    pub pictures: Pictures,
    /// What plain texts and icons turn light or dark by, if they do.
    pub adapts: Option<Glass>,
    /// The cards with a cover on the flyout. What's on one stays as it is: the cover is held back for the theme's text.
    pub cards: Vec<Rect>,
}

/// How long the light of a click takes to spread, and to go out.
const SPREAD: f64 = 0.45;

/// What someone is doing to a part.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Touch {
    pub hover: bool,
    pub pressed: bool,
    /// By the keyboard, and shown.
    pub focus: bool,
}

impl Touch {
    fn any(self) -> bool {
        self.hover || self.pressed || self.focus
    }
}

pub struct View {
    pub part: Part,
    root: ContainerVisual,
    x: Sprung,
    y: Sprung,
    face: Face,
    touch: Touch,
}

enum Face {
    Still,
    /// A ground with its colours without the pointer and with it, which swells and gives way.
    Lit(Round, [Color; 2]),
    /// Lights up what's under it.
    Over(Round),
    Bar(Value, Round, Option<Chip>),
    Wave(Value),
    /// With the gradient under its knob.
    Track(Value, CompositionLinearGradientBrush),
    /// The knob of a disc, and where it is from the left and from the top.
    Disc(ContainerVisual, Sprung, Sprung),
    /// With how big its handle is, from 0 to 1, and what runs it if it's a wave.
    Line(Value, Sprung, Option<Run>),
    /// A line to type in, as it's written now.
    Field(Typed),
    /// A film with a line that can be dragged.
    Film(film::Scrub),
    /// How full it is, if anything is, and when that last changed.
    Meter(Option<Round>, Instant),
    /// What's written, and each letter's window with what rolls in it.
    Number(String, Vec<ContainerVisual>),
}

/// How far a wave has flowed, which gets going and stops as a cover does.
struct Run {
    set: CompositionPropertySet,
    table: Turntable,
}

impl Run {
    fn go(&mut self, kit: &Kit, moving: bool) -> Result<()> {
        let mover = &kit.mover;
        if !mover.animate || !self.table.turn(moving, mover.now()) {
            return Ok(());
        }
        moves::spin(&self.set.cast()?, h!("A"), &self.table, mover)
    }
}

/// Where a slider is, from 0 to 1, which everything on it follows.
struct Value {
    set: CompositionPropertySet,
    at: Sprung,
}

impl Value {
    fn new(kit: &Kit, part: &Part) -> Result<Self> {
        let set = kit.mover.compositor.CreatePropertySet()?;
        let start = part.slide().map_or(0.0, |slide| slide.part());
        set.InsertScalar(h!("V"), start)?;
        let at = Sprung::new(set.cast()?, h!("V"), start, &kit.mover)?;
        Ok(Self { set, at })
    }
}

/// The value of a bar, which shows on it where it ends, while someone's there.
struct Chip {
    root: ContainerVisual,
    words: ContainerVisual,
    said: String,
    /// At 100% scaling.
    size: (f32, f32),
}

/// How long a digit takes to roll to the next.
const ROLL: f64 = 0.35;

/// What has to stay the same for the digits to stay where they are.
fn shape_of(number: &str) -> String {
    let digit = |c: char| if c.is_ascii_digit() { '0' } else { c };
    number.chars().map(digit).collect()
}

/// A letter of a number, in a room as wide as `wide` pixels.
fn letter(
    kit: &Kit,
    letter: char,
    size: f32,
    rgb: Rgb,
    wide: f32,
    at: Rect,
) -> Result<ContainerVisual> {
    let strip = kit.mover.compositor.CreateContainerVisual()?;
    let room = Rect::new(0.0, 0.0, wide / kit.painter.scale, at.height);
    let drawn = kit.text(&strip, &letter.to_string(), (size, true), rgb, (room, 0.5))?;
    kit.turn(&drawn, rgb, at)?;
    Ok(strip)
}

/// Each letter in a window of its own, the digits all as wide as each other, so that none moves as they change.
fn number(
    kit: &Kit,
    root: &ContainerVisual,
    text: &str,
    size: f32,
    rgb: Rgb,
    at: Rect,
) -> Result<Vec<ContainerVisual>> {
    let digit = kit.painter.text("0", size, true)?.width;
    let mut x = 0.0;
    let mut cells = Vec::new();
    for one in text.chars() {
        let wide = match one.is_ascii_digit() {
            true => digit,
            false => kit.painter.text(&one.to_string(), size, true)?.width,
        }
        .ceil();
        let cell = kit.mover.compositor.CreateContainerVisual()?;
        place(&cell.cast()?, x, 0.0, wide, kit.px(at.height))?;
        cell.SetClip(&kit.mover.compositor.CreateInsetClip()?)?;
        cell.Children()?
            .InsertAtTop(&letter(kit, one, size, rgb, wide, at)?)?;
        root.Children()?.InsertAtTop(&cell)?;
        cells.push(cell);
        x += wide;
    }
    Ok(cells)
}

/// The width of a bead of the wave, and how tall it is far from the value and at it, by the font size.
const BEAD: (f32, f32, f32) = (0.28, 0.45, 2.85);
const BEADS: usize = 29;
/// How wide the wave is, as a part of the slider.
const SWELL: f32 = 0.16;
/// How thick the line is, and its handle when it's small and when someone's on it, by the font size.
const LINE: f32 = 0.3;
const KNOB: [f32; 2] = [0.75, 1.05];
/// The smaller one of the wave, and how many frames its second has.
const DOT: [f32; 2] = [0.45, 0.75];
const FRAMES: usize = 40;
/// How much of the ground is over a cover where it shows the most, for all of it and for a hint of its colours.
const SCRIM: f32 = 0.5;
const HINT: f32 = 0.72;
/// How much of the colour of the text is in what's soft, and with the pointer on it.
const SOFT: [f32; 2] = [0.09, 0.17];
/// The size of a sign on its plate.
const SIGN: f32 = 0.52;

/// How far the middle of what's dragged stays away from either end of a slider.
pub fn inset(part: &Part, rem: f32) -> f32 {
    match part.look {
        Look::Bar { .. } => part.rect.height / 2.0,
        Look::Wave { .. } => BEAD.0 / 2.0 * rem,
        Look::Line => KNOB[0] / 2.0 * rem,
        Look::Flow { .. } => DOT[0] / 2.0 * rem,
        Look::Track { .. } => part.rect.height / 2.0,
        _ => 0.0,
    }
}

fn icon_of(sign: Sign) -> Icon {
    match sign {
        Sign::Speaker(waves) => Icon::Volume(waves),
        Sign::SpeakerOff => Icon::Muted,
        Sign::Mic => Icon::Microphone,
        Sign::MicOff => Icon::MicrophoneOff,
        Sign::Speakers => Icon::Speakers,
        Sign::Headphones => Icon::Headphones,
        Sign::Screen => Icon::Screen,
        Sign::Plug => Icon::Plug,
        Sign::Note => Icon::Music,
        Sign::Previous => Icon::Previous,
        Sign::Play => Icon::Play,
        Sign::Pause => Icon::Pause,
        Sign::Next => Icon::Next,
        Sign::Earlier => Icon::Earlier,
        Sign::Later => Icon::Later,
        Sign::Offline => Icon::Offline,
        Sign::Lock => Icon::Lock,
        Sign::Moon => Icon::Moon,
        Sign::Leave => Icon::Leave,
        Sign::Restart => Icon::Restart,
        Sign::Power => Icon::Power,
        Sign::Gauge => Icon::Gauge,
        Sign::Own(item) => item
            .widget()
            .map_or(Icon::Window, |spec| Icon::Drawn(spec.icon)),
        Sign::Open => Icon::Open,
        Sign::Done => Icon::Done,
        Sign::Add => Icon::Add,
        Sign::Close => Icon::Close,
        Sign::Skip => Icon::Skip,
        Sign::Stop => Icon::Stop,
        Sign::Fold(less) => Icon::Chevron(less),
    }
}

impl Kit {
    fn px(&self, length: f32) -> f32 {
        self.painter.px(length)
    }

    /// The ground of a well, and of something on it.
    fn ground(&self) -> (Rgb, f32) {
        if self.glass.is_some() {
            (self.theme.text, WELL)
        } else {
            (self.theme.surface(), 1.0)
        }
    }

    /// The colour of a text.
    fn ink(&self, ink: Ink) -> Rgb {
        ink.on(&self.theme, &grounds(&self.theme, self.glass))
    }

    /// Turns what's drawn in a text's colour by what's behind it, if it's on the bare glass. `at` is the part it's in.
    fn turn(&self, visual: &SpriteVisual, rgb: Rgb, at: Rect) -> Result<()> {
        let Some(glass) = self.adapts else {
            return Ok(());
        };
        let quiet = rgb != self.theme.text && rgb == self.ink(Ink::Quiet);
        let (x, y) = (at.x + at.width / 2.0, at.y + at.height / 2.0);
        if (rgb != self.theme.text && !quiet) || self.cards.iter().any(|card| card.contains(x, y)) {
            return Ok(());
        }
        let on = (&self.mover.compositor, self.painter.scale);
        visual.SetBrush(&glass.adapted(on, &self.theme, &visual.Brush()?, false)?)?;
        // The two colours are those of loud texts.
        if quiet {
            visual.SetOpacity(0.72)?;
        }
        Ok(())
    }

    fn round(
        &self,
        into: &ContainerVisual,
        rect: Rect,
        radius: f32,
        fill: (Rgb, f32),
    ) -> Result<Round> {
        self.round_of(into, rect, radius, color(fill.0, fill.1))
    }

    fn round_of(
        &self,
        into: &ContainerVisual,
        rect: Rect,
        radius: f32,
        fill: Color,
    ) -> Result<Round> {
        Round::new(
            &self.mover,
            into,
            (self.px(rect.x), self.px(rect.y)),
            (self.px(rect.width), self.px(rect.height)),
            self.px(radius),
            fill,
        )
    }

    /// As much of a text as there's room for, around the height `y`: from `x`, or ending there for an `align` of 1.
    fn text(
        &self,
        into: &ContainerVisual,
        text: &str,
        (size, bold): (f32, bool),
        rgb: Rgb,
        (rect, align): (Rect, f32),
    ) -> Result<SpriteVisual> {
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        let scale = self.painter.scale;
        let mut text = text.to_owned();
        let mut laid = self.painter.text(&text, size, bold)?;
        let (room, count) = (rect.width * scale, text.chars().count());
        if laid.width > 1.2 * room && count > 40 {
            // Most of what's far too long goes at once.
            let about = (count as f32 * room / laid.width * 1.1) as usize + 8;
            text = text.chars().take(about).chain(['…']).collect();
            laid = self.painter.text(&text, size, bold)?;
        }
        while laid.width > rect.width * scale + 1.0 && text.chars().count() > 5 {
            let cut = text.char_indices().rev().nth(3).map_or(0, |(at, _)| at);
            text.truncate(cut);
            text.truncate(text.trim_end().len());
            text.push('…');
            laid = self.painter.text(&text, size, bold)?;
        }
        visual.SetBrush(&self.painter.text_brush(&laid, rgb)?)?;
        let x = (rect.x * scale + (rect.width * scale - laid.width) * align).round();
        let y = ((rect.y + rect.height / 2.0) * scale - laid.height / 2.0).round();
        place(&visual.cast()?, x, y, laid.width, laid.height)?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    fn icon(
        &self,
        into: &ContainerVisual,
        icon: Icon,
        (x, y): (f32, f32),
        size: f32,
        rgb: Rgb,
    ) -> Result<SpriteVisual> {
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        let size = self.px(size);
        let surface = self
            .painter
            .surface(size, size, |canvas| canvas.icon(icon, 0.0, 0.0, size, rgb))?;
        visual.SetBrush(&self.painter.brush(&surface)?)?;
        place(&visual.cast()?, self.px(x), self.px(y), size, size)?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    fn picture(
        &self,
        picture: &Picture,
        stretch: CompositionStretch,
    ) -> Result<CompositionSurfaceBrush> {
        let (width, height) = (picture.width, picture.height);
        let surface = self.painter.picture(width, height, &picture.pixels)?;
        let brush = self.painter.brush(&surface)?;
        brush.SetStretch(stretch)?;
        Ok(brush)
    }

    /// Cuts something to round corners.
    fn cut(&self, visual: &Visual, rect: Rect, radius: f32) -> Result<()> {
        let corner = Vector2 {
            X: self.px(radius),
            Y: self.px(radius),
        };
        let (width, height) = (self.px(rect.width), self.px(rect.height));
        let clip = self
            .mover
            .compositor
            .CreateRectangleClipWithSidesAndRadius(
                0.0, 0.0, width, height, corner, corner, corner, corner,
            )?;
        visual.SetClip(&clip)
    }

    /// The cover of a card without its detail, as much of it as leaves a text readable, and less towards the end. With a `hint`
    /// only its colours are there, and quiet texts can be read too.
    fn backdrop(
        &self,
        into: &ContainerVisual,
        whole: Rect,
        picture: &Picture,
        hint: bool,
    ) -> Result<()> {
        let compositor = &self.mover.compositor;
        let root = compositor.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: self.px(whole.width),
            Y: self.px(whole.height),
        })?;
        self.cut(&root.cast()?, whole, CORNER * self.rem)?;
        let ground = self.theme.surface();
        let (text, scrim, soft, strong) = if hint {
            (self.ink(Ink::Quiet), [HINT, 0.82, 0.94], 26.0, 1.6)
        } else {
            (self.theme.text, [SCRIM, 0.7, 1.0], 4.0, 1.15)
        };
        let level = held_back(
            &Theme {
                bg: ground,
                text,
                ..self.theme
            },
            scrim[0],
        );
        let cover = compositor.CreateSpriteVisual()?;
        let soft = effects::blur(effects::input("cover")?, self.px(soft))?;
        let effect = effects::level(effects::saturate(soft, strong)?, level)?;
        let picture = self.picture(picture, CompositionStretch::UniformToFill)?;
        let brush = effects::brush(compositor, &effect, &[("cover", &picture.cast()?)])?;
        cover.SetBrush(&brush)?;
        let (width, height) = (self.px(whole.width), self.px(whole.height));
        place(&cover.cast()?, 0.0, 0.0, width, height)?;
        root.Children()?.InsertAtTop(&cover)?;
        let above = compositor.CreateSpriteVisual()?;
        let brush = compositor.CreateLinearGradientBrush()?;
        brush.SetEndPoint(Vector2 { X: 1.0, Y: 1.0 })?;
        for (at, alpha) in [0.0, 0.5, 0.95].into_iter().zip(scrim) {
            let stop =
                compositor.CreateColorGradientStopWithOffsetAndColor(at, color(ground, alpha))?;
            brush.ColorStops()?.Append(&stop)?;
        }
        above.SetBrush(&brush)?;
        place(&above.cast()?, 0.0, 0.0, width, height)?;
        root.Children()?.InsertAtTop(&above)?;
        into.Children()?.InsertAtTop(&root)
    }

    /// Goes back and forth if there isn't room for all of it.
    fn title(
        &self,
        into: &ContainerVisual,
        text: &str,
        size: f32,
        (whole, at): (Rect, Rect),
    ) -> Result<()> {
        let laid = self.painter.text(text, size, true)?;
        let over = laid.width - self.px(whole.width);
        let ink = self.ink(Ink::Text);
        if over <= 1.0 || !self.mover.animate {
            let words = self.text(into, text, (size, true), ink, (whole, 0.0))?;
            return self.turn(&words, ink, at);
        }
        let window = self.mover.compositor.CreateContainerVisual()?;
        window.SetSize(Vector2 {
            X: self.px(whole.width),
            Y: self.px(whole.height),
        })?;
        window.SetClip(&self.mover.compositor.CreateInsetClip()?)?;
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&self.painter.text_brush(&laid, ink)?)?;
        let y = ((self.px(whole.height) - laid.height) / 2.0).round();
        place(&visual.cast()?, 0.0, y, laid.width, laid.height)?;
        self.turn(&visual, ink, at)?;
        scroll(&visual.cast()?, X, over, &self.mover)?;
        window.Children()?.InsertAtTop(&visual)?;
        into.Children()?.InsertAtTop(&window)
    }

    /// The outline that says where the keyboard is.
    pub fn outline(&self, into: &ContainerVisual, rect: Rect, radius: f32) -> Result<SpriteVisual> {
        const OUT: f32 = 3.0;
        let (width, height) = (
            self.px(rect.width + 2.0 * OUT),
            self.px(rect.height + 2.0 * OUT),
        );
        let (radius, line) = (self.px(radius + OUT).min(height / 2.0), self.px(2.0));
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        let rgb = self.theme.accent;
        let surface = self.painter.surface(width, height, |canvas| {
            canvas.rim(width, height, radius, line, rgb, 1.0, 1.0)
        })?;
        visual.SetBrush(&self.painter.brush(&surface)?)?;
        let (x, y) = (self.px(rect.x - OUT), self.px(rect.y - OUT));
        place(&visual.cast()?, x, y, width, height)?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    fn radius(&self, part: &Part) -> f32 {
        match part.look {
            Look::Tile { .. } | Look::Backdrop { .. } => CORNER * self.rem,
            Look::Strip => part.rect.width / 2.0,
            Look::Press { radius, .. } => radius,
            Look::Button { .. }
            | Look::Dot { .. }
            | Look::Round { .. }
            | Look::Mark { .. }
            | Look::Bar { .. }
            | Look::Track { .. }
            | Look::Swatch { .. }
            | Look::Disc(_)
            | Look::Meter { .. }
            | Look::Wave { .. } => part.rect.height / 2.0,
            _ => INNER * self.rem,
        }
    }

    pub fn ring(&self, into: &ContainerVisual, part: &Part) -> Result<SpriteVisual> {
        self.outline(into, part.whole(), self.radius(part))
    }

    /// Paints a sign in the middle of a box of this size, over what was there.
    fn sign(
        &self,
        into: &ContainerVisual,
        sign: Sign,
        side: f32,
        rgb: Rgb,
    ) -> Result<SpriteVisual> {
        into.Children()?.RemoveAll()?;
        let size = SIGN * side;
        let at = (side - size) / 2.0;
        self.icon(into, icon_of(sign), (at, at), size, rgb)
    }
}

impl View {
    /// One that comes in `after` this many seconds from below, or is just there without.
    pub fn new(kit: &Kit, into: &ContainerVisual, part: Part, after: Option<f64>) -> Result<Self> {
        let mover = &kit.mover;
        let root = mover.compositor.CreateContainerVisual()?;
        let (x, y) = (kit.px(part.rect.x), kit.px(part.rect.y));
        root.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        root.SetSize(Vector2 {
            X: kit.px(part.rect.width),
            Y: kit.px(part.rect.height),
        })?;
        let face = paint(kit, &root, &part)?;
        into.Children()?.InsertAtTop(&root)?;
        let x = Sprung::new(root.cast()?, X, x, mover)?;
        let far = if after.is_some() && mover.animate {
            0.6 * kit.rem
        } else {
            0.0
        };
        let mut up = Sprung::new(root.cast()?, Y, y + kit.px(far), mover)?;
        if let Some(after) = after {
            root.SetOpacity(0.0)?;
            mover.ease_after(after, &root.cast()?, OPACITY, 1.0, FADE)?;
            up.go(y, mover)?;
        }
        Ok(Self {
            part,
            root,
            x,
            y: up,
            face,
            touch: Touch::default(),
        })
    }

    /// Goes on as this one, which has to be like it. While it's dragged it's there at once.
    pub fn go(&mut self, kit: &Kit, part: Part, now: bool) -> Result<()> {
        let mover = &kit.mover;
        self.x.go(kit.px(part.rect.x), mover)?;
        self.y.go(kit.px(part.rect.y), mover)?;
        if let (
            Look::Text {
                text,
                size,
                bold,
                ink,
                align,
            },
            Look::Text { text: old, .. },
        ) = (&part.look, &self.part.look)
            && text != old
        {
            let whole = Rect::new(0.0, 0.0, part.rect.width, part.rect.height);
            self.root.Children()?.RemoveAll()?;
            let rgb = kit.ink(*ink);
            let words = kit.text(&self.root, text, (*size, *bold), rgb, (whole, *align))?;
            kit.turn(&words, rgb, part.rect)?;
        }
        self.repaint_icon(kit, &part)?;
        if let (Look::Number { text, size, ink }, Face::Number(said, cells)) =
            (&part.look, &mut self.face)
            && text != said
        {
            let rgb = kit.ink(*ink);
            // Another shape of number is written anew.
            if shape_of(text) != shape_of(said) {
                self.root.Children()?.RemoveAll()?;
                *cells = number(kit, &self.root, text, *size, rgb, part.rect)?;
            } else {
                let high = kit.px(part.rect.height);
                for ((cell, new), old) in cells.iter().zip(text.chars()).zip(said.chars()) {
                    if new != old {
                        let strips = cell.Children()?;
                        // Only the one that's there goes on: what rolled out before is gone.
                        let before: ContainerVisual =
                            cell.Children()?.First()?.Current()?.cast()?;
                        strips.RemoveAll()?;
                        strips.InsertAtTop(&before)?;
                        let wide = cell.Size()?.X;
                        let after = letter(kit, new, *size, rgb, wide, part.rect)?;
                        after.SetOffset(Vector3 {
                            X: 0.0,
                            Y: -high,
                            Z: 0.0,
                        })?;
                        strips.InsertAtTop(&after)?;
                        mover.ease(&after.cast()?, h!("Offset.Y"), 0.0, ROLL)?;
                        mover.ease(&before.cast()?, h!("Offset.Y"), high, ROLL)?;
                    }
                }
            }
            said.clone_from(text);
        }
        if let (Look::Flow { moving }, Face::Line(.., Some(run))) = (&part.look, &mut self.face) {
            run.go(kit, *moving)?;
        }
        if part.look != self.part.look {
            let whole = Rect::new(0.0, 0.0, part.rect.width, part.rect.height);
            match (&part.look, &self.part.look) {
                (Look::Graph { lines, mirrored }, Look::Graph { lines: old, .. }) => {
                    let by = match (&old[..], &lines[..]) {
                        ([old, ..], [new, ..]) => moved(&old.points, &new.points),
                        _ => 0.0,
                    };
                    self.root.Children()?.RemoveAll()?;
                    graph(kit, &self.root, whole, lines, *mirrored, by)?;
                }
                (Look::Meter { share, ink }, Look::Meter { share: old, .. }) => {
                    if let Face::Meter(Some(full), at) = &mut self.face
                        && *share > 0.0
                    {
                        let wide = kit.px((share * whole.width).clamp(whole.height, whole.width));
                        // One that's counting goes on at an even pace until the next one is due.
                        if share > old && (0.5..1.6).contains(&at.elapsed().as_secs_f64()) {
                            full.glide(wide, 1.0, mover)?;
                        } else {
                            full.stretch(wide, mover)?;
                        }
                        full.paint(color(ink.of(&kit.theme), 1.0), mover)?;
                        *at = Instant::now();
                    } else {
                        self.root.Children()?.RemoveAll()?;
                        self.face = paint(kit, &self.root, &part)?;
                    }
                }
                _ => {}
            }
        }
        if let (Look::Track { stops }, Face::Track(_, brush)) = (&part.look, &self.face)
            && part.look != self.part.look
        {
            colour_stops(kit, brush, stops)?;
        }
        if let (Role::Disc(spot), Face::Disc(knob, x, y)) = (&part.role, &mut self.face) {
            let (left, top) = knob_at(kit, part.rect, spot);
            if spot.at.is_some() {
                // One that wasn't there doesn't come from anywhere.
                if now || matches!(&self.part.role, Role::Disc(Spot { at: None, .. })) {
                    x.jump(left, mover)?;
                    y.jump(top, mover)?;
                } else {
                    x.go(left, mover)?;
                    y.go(top, mover)?;
                }
            }
            knob.SetOpacity(if spot.at.is_some() { 1.0 } else { 0.0 })?;
        }
        if let Some(slide) = part.slide() {
            if let Face::Wave(value)
            | Face::Track(value, _)
            | Face::Bar(value, ..)
            | Face::Line(value, ..) = &mut self.face
            {
                if now {
                    value.at.jump(slide.part(), mover)?;
                } else {
                    value.at.go(slide.part(), mover)?;
                }
            }
            if let Face::Bar(.., Some(chip)) = &mut self.face {
                chip.say(kit, slide.value)?;
            }
        }
        self.part = part;
        Ok(())
    }

    /// The picture of an icon can change as long as it's there, and so can what's written on a row.
    fn repaint_icon(&mut self, kit: &Kit, part: &Part) -> Result<()> {
        let changes = matches!(
            part.look,
            Look::Icon { .. } | Look::Row { .. } | Look::Field { .. }
        );
        if changes && part.look != self.part.look {
            let scroll = match &self.face {
                Face::Field(typed) => typed.line.scroll,
                _ => 0.0,
            };
            self.root.Children()?.RemoveAll()?;
            self.face = match part.look {
                Look::Field { .. } => field(kit, &self.root, part, scroll)?,
                _ => paint(kit, &self.root, part)?,
            };
            let touch = std::mem::take(&mut self.touch);
            self.touch(kit, touch)?;
        }
        Ok(())
    }

    /// Goes on as this one in the hand, which says where it is.
    pub fn stay(&mut self, kit: &Kit, part: Part) -> Result<()> {
        self.repaint_icon(kit, &part)?;
        self.part = part;
        Ok(())
    }

    /// Drags the line of a film to here, this far from the left.
    pub fn scrub(&self, kit: &Kit, x: f32, let_go: bool) -> Result<()> {
        match &self.face {
            Face::Film(scrub) => scrub.to(kit, x, let_go),
            _ => Ok(()),
        }
    }

    /// The letter a click this far from the left puts the caret before, if it's a line to type in.
    pub fn letter_at(&self, kit: &Kit, x: f32) -> Option<usize> {
        match &self.face {
            Face::Field(typed) => typed.line.letter_at(kit.px(x - FIELD * kit.rem)).ok(),
            _ => None,
        }
    }

    /// Where the caret is on it, if there is one.
    pub fn caret(&self, kit: &Kit) -> Option<f32> {
        match &self.face {
            Face::Field(typed) if typed.on => {
                Some(FIELD * kit.rem + typed.line.caret / kit.painter.scale)
            }
            _ => None,
        }
    }

    /// Over everything else.
    pub fn raise(&self, page: &ContainerVisual) -> Result<()> {
        let all = page.Children()?;
        all.Remove(&self.root)?;
        all.InsertAtTop(&self.root)
    }

    pub fn hand_over(&self, page: &ContainerVisual, hand: &ContainerVisual) -> Result<()> {
        page.Children()?.Remove(&self.root)?;
        hand.Children()?.InsertAtTop(&self.root)
    }

    /// Back on the page, right where the hand left it, and from there to its place.
    pub fn put_down(
        &mut self,
        kit: &Kit,
        (hand, page): (&ContainerVisual, &ContainerVisual),
        by: (f32, f32),
    ) -> Result<()> {
        let mover = &kit.mover;
        self.x.jump(self.x.target() + kit.px(by.0), mover)?;
        self.y.jump(self.y.target() + kit.px(by.1), mover)?;
        self.hand_over(hand, page)?;
        self.x.go(kit.px(self.part.rect.x), mover)?;
        self.y.go(kit.px(self.part.rect.y), mover)
    }

    pub fn touch(&mut self, kit: &Kit, touch: Touch) -> Result<()> {
        if touch == self.touch {
            return Ok(());
        }
        self.touch = touch;
        let on = touch.hover || touch.pressed;
        match &mut self.face {
            Face::Lit(ground, colors) => {
                ground.paint(colors[usize::from(on)], &kit.mover)?;
                let round = matches!(self.part.look, Look::Round { .. } | Look::Swatch { .. });
                let size = match (touch.pressed, touch.hover && round) {
                    (true, _) => 0.92,
                    (false, true) => 1.08,
                    (false, false) => 1.0,
                };
                let (width, height) = (self.part.rect.width, self.part.rect.height);
                self.root.SetCenterPoint(Vector3 {
                    X: kit.px(width) / 2.0,
                    Y: kit.px(height) / 2.0,
                    Z: 0.0,
                })?;
                for axis in [h!("Scale.X"), h!("Scale.Y")] {
                    kit.mover.ease(&self.root.cast()?, axis, size, 0.12)?;
                }
            }
            Face::Over(ground) => {
                let part = [0.0, 0.07][usize::from(on)];
                ground.paint(color(kit.theme.text, part), &kit.mover)?;
            }
            Face::Bar(_, track, chip) => {
                let part = [TRACK, 1.6 * TRACK][usize::from(touch.any())];
                track.paint(color(kit.theme.text, part), &kit.mover)?;
                if let Some(chip) = chip {
                    let shown = if touch.any() { 1.0 } else { 0.0 };
                    kit.mover.ease(&chip.root.cast()?, OPACITY, shown, 0.12)?;
                }
            }
            Face::Field(typed) => {
                let part = SOFT[usize::from(on && !typed.on)];
                typed
                    .ground
                    .paint(color(kit.theme.text, part), &kit.mover)?;
            }
            Face::Line(_, swell, _) => {
                swell.go(if touch.any() { 1.0 } else { 0.0 }, &kit.mover)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Light that spreads from a place on the sheet over the part, and goes out.
    ///
    /// It's over everything, as using a part may put another in its place.
    pub fn flash(
        &self,
        kit: &Kit,
        page: &ContainerVisual,
        (x, y): (f32, f32),
        leaving: &mut Leaving,
    ) -> Result<()> {
        let (part, mover) = (&self.part, &kit.mover);
        let whole = part.whole();
        let rgb = match part.look {
            Look::Press { .. } | Look::Button { .. } => kit.theme.text,
            Look::Round { plate, .. } => kit.plate(plate).1,
            _ => return Ok(()),
        };
        if !mover.animate {
            return Ok(());
        }
        let compositor = &mover.compositor;
        let window = compositor.CreateContainerVisual()?;
        place(
            &window.cast()?,
            kit.px(whole.x),
            kit.px(whole.y),
            kit.px(whole.width),
            kit.px(whole.height),
        )?;
        kit.cut(
            &window.cast()?,
            whole,
            kit.radius(part).min(whole.height / 2.0),
        )?;
        let (x, y) = (x - whole.x, y - whole.y);
        let far = x.max(whole.width - x).hypot(y.max(whole.height - y));
        let light = compositor.CreateSpriteVisual()?;
        let brush = compositor.CreateRadialGradientBrush()?;
        for (at, alpha) in [(0.0, 0.2), (0.6, 0.14), (1.0, 0.0)] {
            let stop =
                compositor.CreateColorGradientStopWithOffsetAndColor(at, color(rgb, alpha))?;
            brush.ColorStops()?.Append(&stop)?;
        }
        light.SetBrush(&brush)?;
        // It reaches everything before it's gone.
        let reach = 1.5 * far;
        let side = kit.px(2.0 * reach);
        place(
            &light.cast()?,
            kit.px(x - reach),
            kit.px(y - reach),
            side,
            side,
        )?;
        light.SetCenterPoint(Vector3 {
            X: side / 2.0,
            Y: side / 2.0,
            Z: 0.0,
        })?;
        let object = light.cast()?;
        for axis in [h!("Scale.X"), h!("Scale.Y")] {
            mover.ease(&object, axis, 0.1, 0.001)?;
            mover.ease(&object, axis, 1.0, SPREAD)?;
        }
        mover.ease_after(0.4 * SPREAD, &object, OPACITY, 0.0, 0.6 * SPREAD)?;
        window.Children()?.InsertAtTop(&light)?;
        page.Children()?.InsertAtTop(&window)?;
        leaving.stay(SPREAD, page, window.cast()?, mover)
    }

    /// Right over the one it takes the place of, and under whatever is on that.
    pub fn follow(&self, old: &Self, page: &ContainerVisual) -> Result<()> {
        let all = page.Children()?;
        all.Remove(&self.root)?;
        all.InsertAbove(&self.root, &old.root)
    }

    /// Comes in from a side, `from` being 1 for the right and -1 for the left.
    pub fn slide(&mut self, kit: &Kit, from: f32) -> Result<()> {
        let mover = &kit.mover;
        if !mover.animate {
            return Ok(());
        }
        let x = self.part.rect.x;
        self.x.jump(kit.px(x + from * 1.3 * kit.rem), mover)?;
        self.x.go(kit.px(x), mover)?;
        self.root.SetOpacity(0.0)?;
        mover.ease(&self.root.cast()?, OPACITY, 1.0, FADE)
    }

    pub fn leave(self, from: &ContainerVisual, leaving: &mut Leaving, mover: &Mover) -> Result<()> {
        leaving.add(from, self.root.cast()?, mover)
    }

    pub fn remove(self, from: &ContainerVisual) -> Result<()> {
        from.Children()?.Remove(&self.root)
    }
}

impl Chip {
    fn say(&mut self, kit: &Kit, value: f32) -> Result<()> {
        let said = value.round().to_string();
        if said != self.said {
            self.words.Children()?.RemoveAll()?;
            let whole = Rect::new(0.0, 0.0, self.size.0, self.size.1);
            let ink = over(&kit.theme, &[kit.theme.text], true);
            kit.text(
                &self.words,
                &said,
                (0.82 * kit.rem, true),
                ink,
                (whole, 0.5),
            )?;
            self.said = said;
        }
        Ok(())
    }
}

/// A line to type in.
struct Typed {
    ground: Round,
    line: typing::Line,
    /// Whether someone types there.
    on: bool,
}

/// How far a text is from the ends of a line to type in, by the font size.
const FIELD: f32 = 0.6;

/// `scroll` is how far it was, for the text to stay where it is while someone types.
fn field(kit: &Kit, root: &ContainerVisual, part: &Part, scroll: f32) -> Result<Face> {
    let Look::Field {
        text,
        hint,
        size,
        caret,
        wrong,
    } = &part.look
    else {
        return Ok(Face::Still);
    };
    let whole = Rect::new(0.0, 0.0, part.rect.width, part.rect.height);
    let radius = kit.radius(part);
    let ground = kit.round(root, whole, radius, (kit.theme.text, SOFT[0]))?;
    if *wrong || caret.is_some() {
        let (width, height) = (kit.px(whole.width), kit.px(whole.height));
        let ink = if *wrong { Ink::Alert } else { Ink::Accent };
        let (rgb, line) = (ink.of(&kit.theme), kit.px(1.5));
        let surface = kit.painter.surface(width, height, |canvas| {
            canvas.rim(width, height, kit.px(radius), line, rgb, 1.0, 1.0)
        })?;
        let rim = kit.mover.compositor.CreateSpriteVisual()?;
        rim.SetBrush(&kit.painter.brush(&surface)?)?;
        place(&rim.cast()?, 0.0, 0.0, width, height)?;
        root.Children()?.InsertAtTop(&rim)?;
    }
    let around = FIELD * kit.rem;
    let room = whole.width - 2.0 * around;
    if text.is_empty() {
        let rect = Rect::new(around, 0.0, room, whole.height);
        let rgb = kit.ink(Ink::Quiet);
        let words = kit.text(root, hint, (*size, false), rgb, (rect, 0.0))?;
        kit.turn(&words, rgb, part.rect)?;
    }
    let (wide, tall) = (kit.px(room), kit.px(whole.height));
    let line = typing::Line::new(&kit.painter, text, (*size, false), *caret, (wide, scroll))?;
    let words = kit.mover.compositor.CreateSpriteVisual()?;
    let ink = kit.ink(Ink::Text);
    words.SetBrush(&line.paint(&kit.painter, (wide, tall), ink, kit.theme.accent)?)?;
    // While someone types there, the caret and what's selected have to stay in step with it.
    if caret.is_none() {
        kit.turn(&words, ink, part.rect)?;
    }
    place(&words.cast()?, kit.px(around), 0.0, wide, tall)?;
    root.Children()?.InsertAtTop(&words)?;
    if caret.is_some() {
        let caret = kit.mover.compositor.CreateSpriteVisual()?;
        let brush = kit
            .mover
            .compositor
            .CreateColorBrushWithColor(color(ink, 1.0))?;
        caret.SetBrush(&brush)?;
        let high = kit.px(1.3 * size);
        let x = (kit.px(around) + line.caret).round();
        let thick = kit.px(1.5).round().max(1.0);
        place(
            &caret.cast()?,
            x,
            ((tall - high) / 2.0).round(),
            thick,
            high,
        )?;
        root.Children()?.InsertAtTop(&caret)?;
    }
    Ok(Face::Field(Typed {
        ground,
        line,
        on: caret.is_some(),
    }))
}

/// How much of the colour of the text is in what isn't filled.
const TRACK: f32 = 0.12;

impl Kit {
    /// The colours of a plate without the pointer and with it, and what's on it.
    fn plate(&self, plate: Plate) -> ([Color; 2], Rgb) {
        let theme = self.theme;
        let full = |rgb: Rgb, other: Rgb| [rgb, rgb.mix(other, 0.18)].map(|rgb| color(rgb, 1.0));
        match plate {
            Plate::Bare => (
                [0.0, SOFT[0]].map(|part| color(theme.text, part)),
                theme.text,
            ),
            Plate::Soft => (SOFT.map(|part| color(theme.text, part)), theme.text),
            Plate::Accent => (
                full(theme.accent, theme.text),
                over(&theme, &[theme.accent], false),
            ),
            Plate::Solid => (
                full(theme.text, theme.accent),
                over(&theme, &[theme.text], false),
            ),
            Plate::Alert => {
                let rgb = Ink::Alert.of(&theme);
                (full(rgb, theme.text), over(&theme, &[rgb], false))
            }
        }
    }
}

fn paint(kit: &Kit, root: &ContainerVisual, part: &Part) -> Result<Face> {
    let theme = kit.theme;
    let whole = Rect::new(0.0, 0.0, part.rect.width, part.rect.height);
    let radius = kit.radius(part);
    Ok(match &part.look {
        Look::Tile { lit: on } => {
            kit.round(root, whole, radius, kit.ground())?;
            if *on {
                let share = lit(&theme, &grounds(&theme, kit.glass));
                kit.round(root, whole, radius, (theme.accent, share))?;
            }
            Face::Still
        }
        Look::Icon { key } => {
            let light = kit.round(root, whole, radius, (theme.text, 0.0))?;
            let size = quartz_core::flyout::PICTURE * kit.rem;
            let at = ((whole.width - size) / 2.0, (whole.height - size) / 2.0);
            match key.as_ref().and_then(|key| kit.pictures.get(key)) {
                Some(picture) => {
                    let visual = kit.mover.compositor.CreateSpriteVisual()?;
                    visual.SetBrush(&kit.picture(picture, CompositionStretch::Fill)?)?;
                    // As it is, unless it was made for a monitor with another scaling.
                    let own = picture.width as f32;
                    let room = kit.px(size);
                    let side = if (own - room).abs() < 1.5 {
                        own
                    } else {
                        room.round()
                    };
                    let (x, y) = (kit.px(at.0).round(), kit.px(at.1).round());
                    place(&visual.cast()?, x, y, side, side)?;
                    root.Children()?.InsertAtTop(&visual)?;
                }
                None => {
                    kit.icon(root, Icon::Window, at, size, theme.process)?;
                }
            }
            Face::Over(light)
        }
        Look::Backdrop { key, hint } => {
            kit.round(root, whole, radius, (theme.surface(), 1.0))?;
            if let Some(picture) = kit.pictures.get(key) {
                kit.backdrop(root, whole, picture, *hint)?;
            }
            Face::Still
        }
        Look::Picture { key } => {
            kit.round(root, whole, radius, (theme.text, SOFT[0]))?;
            if let Some(picture) = kit.pictures.get(key) {
                let visual = kit.mover.compositor.CreateSpriteVisual()?;
                visual.SetBrush(&kit.picture(picture, CompositionStretch::UniformToFill)?)?;
                let (width, height) = (kit.px(whole.width), kit.px(whole.height));
                place(&visual.cast()?, 0.0, 0.0, width, height)?;
                kit.cut(&visual.cast()?, whole, radius)?;
                root.Children()?.InsertAtTop(&visual)?;
            }
            Face::Still
        }
        Look::Badge { icon, small } => {
            let size = if *small {
                whole.width
            } else {
                kit.round(root, whole, radius, (theme.text, SOFT[0]))?;
                0.56 * whole.width
            };
            let at = (whole.width - size) / 2.0;
            match icon.as_ref().and_then(|key| kit.pictures.get(key)) {
                Some(picture) => {
                    let visual = kit.mover.compositor.CreateSpriteVisual()?;
                    visual.SetBrush(&kit.picture(picture, CompositionStretch::Uniform)?)?;
                    let (at, size) = (kit.px(at).round(), kit.px(size).round());
                    place(&visual.cast()?, at, at, size, size)?;
                    root.Children()?.InsertAtTop(&visual)?;
                }
                None => {
                    kit.icon(root, Icon::Music, (at, at), size, theme.accent)?;
                }
            }
            Face::Still
        }
        Look::Round { sign, plate } => {
            let (colors, ink) = kit.plate(*plate);
            let ground = kit.round_of(root, whole, radius, colors[0])?;
            let on = kit.mover.compositor.CreateContainerVisual()?;
            root.Children()?.InsertAtTop(&on)?;
            let drawn = kit.sign(&on, *sign, whole.width, ink)?;
            if matches!(plate, Plate::Bare | Plate::Soft) {
                kit.turn(&drawn, ink, part.rect)?;
            }
            Face::Lit(ground, colors)
        }
        Look::Row { text, size, ink } => {
            let light = kit.round(root, whole, radius, (theme.text, 0.0))?;
            let around = 0.4 * kit.rem;
            let rect = Rect::new(around, 0.0, whole.width - 2.0 * around, whole.height);
            let align = if is_from_right(text) { 1.0 } else { 0.0 };
            let rgb = kit.ink(*ink);
            let words = kit.text(root, text, (*size, false), rgb, (rect, align))?;
            kit.turn(&words, rgb, part.rect)?;
            Face::Over(light)
        }
        Look::Field { .. } => field(kit, root, part, 0.0)?,
        Look::Strip => {
            kit.round(root, whole, radius, (theme.accent, 1.0))?;
            Face::Still
        }
        Look::Dot { color, chosen } => {
            let rgb = mark(&theme, *color);
            if *chosen {
                // A ring, with the ground between it and the disc.
                kit.round(root, whole, radius, (theme.text, 1.0))?;
                for (inset, rgb) in [(0.12, theme.surface()), (0.24, rgb)] {
                    let by = inset * whole.width;
                    let side = whole.width - 2.0 * by;
                    let inner = Rect::new(by, by, side, side);
                    kit.round(root, inner, side / 2.0, (rgb, 1.0))?;
                }
            } else {
                kit.round(root, whole, radius, (rgb, 1.0))?;
            }
            Face::Still
        }
        Look::Mark { text, size } => {
            kit.round(root, whole, radius, (theme.accent, 1.0))?;
            let ink = over(&theme, &[theme.accent], true);
            kit.text(root, text, (*size, true), ink, (whole, 0.5))?;
            Face::Still
        }
        Look::Press { lights, .. } => {
            Face::Over(kit.round(root, *lights, radius, (theme.text, 0.0))?)
        }
        Look::Title { text, size } => {
            kit.title(root, text, *size, (whole, part.rect))?;
            Face::Still
        }
        Look::Text {
            text,
            size,
            bold,
            ink,
            align,
        } => {
            let rgb = kit.ink(*ink);
            let words = kit.text(root, text, (*size, *bold), rgb, (whole, *align))?;
            kit.turn(&words, rgb, part.rect)?;
            Face::Still
        }
        Look::Button { sign, label, lit } => {
            let rgb = lit.map_or(theme.text, |ink| ink.of(&theme));
            let parts = if lit.is_some() { [0.26, 0.38] } else { SOFT };
            let ink = theme.text;
            let ground = kit.round(root, whole, radius, (rgb, parts[0]))?;
            let small = SMALL * kit.rem;
            let words = match label.as_str() {
                "" => 0.0,
                label => kit.painter.text(label, small, true)?.width / kit.painter.scale,
            };
            let size = if sign.is_some() { 1.15 * kit.rem } else { 0.0 };
            let gap = if sign.is_some() && !label.is_empty() {
                0.4 * kit.rem
            } else {
                0.0
            };
            let x = (whole.width - size - gap - words) / 2.0;
            if let Some(sign) = sign {
                let y = (whole.height - size) / 2.0;
                let drawn = kit.icon(root, icon_of(*sign), (x, y), size, ink)?;
                kit.turn(&drawn, ink, part.rect)?;
            }
            let rect = Rect::new(x + size + gap, 0.0, words + 2.0, whole.height);
            if !label.is_empty() {
                let words = kit.text(root, label, (small, true), ink, (rect, 0.0))?;
                kit.turn(&words, ink, part.rect)?;
            }
            Face::Lit(ground, parts.map(|part| color(rgb, part)))
        }
        Look::Preview { areas, ink } => {
            let (width, height) = (kit.px(whole.width), kit.px(whole.height));
            let (gap, corner) = (kit.px(1.0), kit.px(3.0));
            let rgb = ink.of(&theme);
            let surface = kit.painter.surface(width, height, |canvas| {
                crate::tilemap::paint(canvas, areas, (0.0, 0.0), (width, height), gap, corner, rgb)
            })?;
            let visual = kit.mover.compositor.CreateSpriteVisual()?;
            visual.SetBrush(&kit.painter.brush(&surface)?)?;
            place(&visual.cast()?, 0.0, 0.0, width, height)?;
            root.Children()?.InsertAtTop(&visual)?;
            Face::Still
        }
        Look::Bar { off, numbered } => {
            let value = Value::new(kit, part)?;
            let track = kit.round(root, whole, radius, (theme.text, TRACK))?;
            let mut chip = bar(kit, root, whole, (*off, *numbered), &value)?;
            if let (Some(chip), Some(slide)) = (&mut chip, part.slide()) {
                chip.say(kit, slide.value)?;
            }
            Face::Bar(value, track, chip)
        }
        Look::Wave { off } => {
            let value = Value::new(kit, part)?;
            wave(kit, root, whole, *off, &value)?;
            Face::Wave(value)
        }
        Look::Track { stops } => {
            let value = Value::new(kit, part)?;
            let brush = track(kit, root, whole, stops, &value)?;
            Face::Track(value, brush)
        }
        Look::Disc(disc) => self::disc(kit, root, part, disc)?,
        Look::Swatch { rgb, chosen } => {
            let mut disc = whole;
            if *chosen {
                // A ring, with the ground between it and the disc.
                kit.round(root, whole, radius, (theme.text, 1.0))?;
                for (inset, rgb) in [(0.1, theme.surface()), (0.2, *rgb)] {
                    let by = inset * whole.width;
                    let side = whole.width - 2.0 * by;
                    disc = Rect::new(by, by, side, side);
                    kit.round(root, disc, side / 2.0, (rgb, 1.0))?;
                }
            }
            let colors = [*rgb, rgb.mix(Rgb(0xffffff), 0.2)].map(|rgb| color(rgb, 1.0));
            let ground = kit.round_of(root, disc, disc.width / 2.0, colors[0])?;
            Face::Lit(ground, colors)
        }
        Look::Line => {
            let value = Value::new(kit, part)?;
            let swell = line(kit, root, whole, &value)?;
            Face::Line(value, swell, None)
        }
        Look::Flow { moving } => {
            let value = Value::new(kit, part)?;
            let (swell, run) = flow(kit, root, whole, *moving, &value)?;
            Face::Line(value, swell, Some(run))
        }
        Look::Meter { share, ink } => {
            kit.round(root, whole, radius, (theme.text, TRACK))?;
            let full = (*share > 0.0).then(|| {
                let wide = (share * whole.width).clamp(whole.height, whole.width);
                let full = Rect::new(0.0, 0.0, wide, whole.height);
                kit.round(root, full, radius, (ink.of(&theme), 1.0))
            });
            Face::Meter(full.transpose()?, Instant::now())
        }
        Look::Number { text, size, ink } => {
            let rgb = kit.ink(*ink);
            let cells = number(kit, root, text, *size, rgb, part.rect)?;
            Face::Number(text.clone(), cells)
        }
        Look::Graph { lines, mirrored } => {
            graph(kit, root, whole, lines, *mirrored, 0.0)?;
            Face::Still
        }
        Look::Symbol { symbol, ink } => {
            let size = whole.width.min(whole.height);
            let at = ((whole.width - size) / 2.0, (whole.height - size) / 2.0);
            let rgb = ink.of(&theme);
            let drawn = kit.icon(root, crate::view::symbol(*symbol), at, size, rgb)?;
            kit.turn(&drawn, rgb, part.rect)?;
            Face::Still
        }
        Look::Range {
            from,
            to,
            stops,
            dot,
        } => {
            // On whole pixels of the screen: something this small looks lopsided between them.
            let one = kit.px(1.0);
            let snap = |from: f32, at: f32| (((from + at) * one).round() - kit.px(from)) / one;
            let high = kit.px(whole.height).round() / one;
            let y = snap(part.rect.y, (whole.height - high) / 2.0);
            let rail = Rect::new(0.0, y, whole.width, high);
            kit.round(root, rail, high / 2.0, (theme.text, TRACK))?;
            range(kit, root, rail, (*from, *to), stops)?;
            if let Some(at) = dot {
                // A ring of two pixels' room around a middle a little wider than the rail, both about its middle line.
                let ring = (2.0 * one).round().max(2.0) / one;
                let side = high + 3.0 * ring;
                let x = (at * whole.width - side / 2.0).clamp(0.0, whole.width - side);
                let x = snap(part.rect.x, x);
                let top = y + (high - side) / 2.0;
                let around = Rect::new(x, top, side, side);
                kit.round(root, around, side / 2.0, (theme.bg, 1.0))?;
                let inner = Rect::new(x + ring, top + ring, side - 2.0 * ring, side - 2.0 * ring);
                kit.round(root, inner, inner.width / 2.0, (theme.text, 1.0))?;
            }
            Face::Still
        }
        Look::Tiles { images, dim } => {
            kit.round(root, whole, radius, (theme.text, SOFT[0]))?;
            let squares = kit.mover.compositor.CreateContainerVisual()?;
            squares.SetSize(Vector2 {
                X: kit.px(whole.width),
                Y: kit.px(whole.height),
            })?;
            for tile in images {
                let (width, height) = (kit.px(tile.at.width).ceil(), kit.px(tile.at.height).ceil());
                // One that can't be read leaves a hole.
                let Ok(picture) = image::from_bytes(&tile.png, width as u32, height as u32) else {
                    continue;
                };
                let picture = if *dim { picture.dimmed() } else { picture };
                let visual = kit.mover.compositor.CreateSpriteVisual()?;
                visual.SetBrush(&kit.picture(&picture, CompositionStretch::Fill)?)?;
                let (x, y) = (kit.px(tile.at.x).floor(), kit.px(tile.at.y).floor());
                place(&visual.cast()?, x, y, width, height)?;
                squares.Children()?.InsertAtTop(&visual)?;
            }
            kit.cut(&squares.cast()?, whole, radius)?;
            root.Children()?.InsertAtTop(&squares)?;
            Face::Still
        }
        Look::Skeleton => {
            // On a visual of its own: the part's fades in as it comes.
            let breathes = kit.mover.compositor.CreateContainerVisual()?;
            kit.round(&breathes, whole, radius, (theme.text, 0.14))?;
            root.Children()?.InsertAtTop(&breathes)?;
            if kit.mover.animate {
                let keys = [(0.0, 1.0), (0.5, 0.35), (1.0, 1.0)];
                moves::cycle(&breathes.cast()?, OPACITY, &keys, BREATH, &kit.mover)?;
            }
            Face::Still
        }
        Look::Film(film) => {
            film::paint(kit, root, whole, radius, film)?.map_or(Face::Still, Face::Film)
        }
    })
}

/// The stretch of a `Look::Range`, painted through its colours.
fn range(
    kit: &Kit,
    root: &ContainerVisual,
    whole: Rect,
    (from, to): (f32, f32),
    stops: &[Rgb],
) -> Result<()> {
    let [first, .., last] = *stops else {
        return Ok(());
    };
    let (height, all) = (whole.height, whole.width);
    let x = (from.clamp(0.0, 1.0) * all).min(all - height);
    let wide = ((to - from).clamp(0.0, 1.0) * all).max(height);
    let (width, tall) = (
        kit.px(wide).round().max(1.0),
        kit.px(height).round().max(1.0),
    );
    let surface = kit.painter.surface(width, tall, |canvas| {
        for column in 0..width as u32 {
            let along = column as f32 / (width - 1.0).max(1.0) * (stops.len() - 1) as f32;
            let at = (along as usize).min(stops.len() - 2);
            let rgb = stops.get(at).map_or(first, |from| {
                from.mix(
                    stops.get(at + 1).copied().unwrap_or(last),
                    along - at as f32,
                )
            });
            let left = column as f32;
            let points = [
                (left, 0.0),
                (left + 1.0, 0.0),
                (left + 1.0, tall),
                (left, tall),
            ];
            canvas.fill(&points.map(|(x, y)| Vector2 { X: x, Y: y }), rgb, 1.0)?;
        }
        Ok(())
    })?;
    let visual = kit.mover.compositor.CreateSpriteVisual()?;
    visual.SetBrush(&kit.painter.brush(&surface)?)?;
    place(&visual.cast()?, kit.px(x), kit.px(whole.y), width, tall)?;
    kit.cut(
        &visual.cast()?,
        Rect::new(0.0, 0.0, wide, height),
        height / 2.0,
    )?;
    root.Children()?.InsertAtTop(&visual)
}

/// How much of a line's colour is in what's under it.
const UNDER: f32 = 0.24;

/// How long a graph takes to glide on to a new reading.
const GLIDE: f64 = 0.6;

/// Painted as a whole, which is once for each reading. It comes from as far to the right as it has `moved`, by its width.
fn graph(
    kit: &Kit,
    root: &ContainerVisual,
    whole: Rect,
    lines: &[Line],
    mirrored: bool,
    moved: f32,
) -> Result<()> {
    let (width, height) = (kit.px(whole.width), kit.px(whole.height));
    // What has only just left is still in sight at first.
    let more = if kit.mover.animate {
        (moved * width).ceil()
    } else {
        0.0
    };
    let line = (1.5 * kit.painter.scale).max(1.0);
    let flat = kit.painter.scale.round().max(1.0);
    // Where nothing is, and how far all is.
    let (base, far) = if mirrored {
        ((height / 2.0).round(), (height / 2.0).round() - line)
    } else {
        (height - line, height - 2.0 * line)
    };
    let surface = kit.painter.surface(more + width, height, |canvas| {
        let across = |y: f32, alpha| {
            let end = more + width;
            let rule = [(0.0, y), (end, y), (end, y + flat), (0.0, y + flat)];
            let rule = rule.map(|(x, y)| Vector2 { X: x, Y: y });
            canvas.fill(&rule, kit.theme.text, alpha)
        };
        across(base - flat / 2.0, 0.18)?;
        for (which, one) in lines.iter().enumerate() {
            let down = mirrored && which == 1;
            let way = if down { 1.0 } else { -1.0 };
            // Off the line in the middle, so that the two don't run into one when nothing goes on.
            let from = base + way * line / 2.0;
            let mut points: Vec<_> = one
                .points
                .iter()
                .map(|&(x, y)| Vector2 {
                    X: more + x * width,
                    Y: from + way * y * far,
                })
                .collect();
            let [first, .., last] = points[..] else {
                continue;
            };
            let rgb = one.ink.of(&kit.theme);
            let mut under = points.clone();
            under.push(Vector2 { X: last.X, Y: from });
            under.push(Vector2 {
                X: first.X,
                Y: from,
            });
            canvas.fill(&under, rgb, UNDER)?;
            // Out past the end, which would cut half of it off.
            points.push(Vector2 {
                X: last.X + line,
                Y: last.Y,
            });
            canvas.stroke(&points, rgb, line)?;
        }
        Ok(())
    })?;
    let visual = kit.mover.compositor.CreateSpriteVisual()?;
    visual.SetBrush(&kit.painter.brush(&surface)?)?;
    // Right where it was, as the surface only has whole pixels.
    let from = if more > 0.0 {
        moved * width - more
    } else {
        0.0
    };
    place(&visual.cast()?, from, 0.0, more + width, height)?;
    if more == 0.0 {
        return root.Children()?.InsertAtTop(&visual);
    }
    let window = kit.mover.compositor.CreateContainerVisual()?;
    window.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    window.SetClip(&kit.mover.compositor.CreateInsetClip()?)?;
    kit.mover.ease(&visual.cast()?, X, -more, GLIDE)?;
    window.Children()?.InsertAtTop(&visual)?;
    root.Children()?.InsertAtTop(&window)
}

/// A gradient with a knob where the value is.
fn track(
    kit: &Kit,
    root: &ContainerVisual,
    whole: Rect,
    stops: &[Rgb],
    value: &Value,
) -> Result<CompositionLinearGradientBrush> {
    let compositor = &kit.mover.compositor;
    let high = 0.6 * whole.height;
    let strip = compositor.CreateSpriteVisual()?;
    let brush = compositor.CreateLinearGradientBrush()?;
    brush.SetEndPoint(Vector2 { X: 1.0, Y: 0.0 })?;
    colour_stops(kit, &brush, stops)?;
    strip.SetBrush(&brush)?;
    let y = kit.px((whole.height - high) / 2.0);
    place(&strip.cast()?, 0.0, y, kit.px(whole.width), kit.px(high))?;
    kit.cut(
        &strip.cast()?,
        Rect::new(0.0, 0.0, whole.width, high),
        high / 2.0,
    )?;
    root.Children()?.InsertAtTop(&strip)?;
    let side = whole.height;
    let knob = rings(kit, side)?;
    // There from its first frame on, before the compositor has worked the expression out.
    let start = value.at.target() * kit.px(whole.width - side);
    knob.SetOffset(Vector3 {
        X: start,
        Y: 0.0,
        Z: 0.0,
    })?;
    let along = format!("v.V * {:.1}", kit.px(whole.width - side));
    let to_value = [(h!("v"), &value.set.cast()?)];
    kit.mover
        .bind(&knob.cast()?, h!("Offset.X"), &along, &to_value)?;
    root.Children()?.InsertAtTop(&knob)?;
    Ok(brush)
}

fn colour_stops(kit: &Kit, brush: &CompositionLinearGradientBrush, stops: &[Rgb]) -> Result<()> {
    let all = brush.ColorStops()?;
    all.Clear()?;
    for (at, rgb) in stops.iter().enumerate() {
        let offset = at as f32 / (stops.len().max(2) - 1) as f32;
        let compositor = &kit.mover.compositor;
        let stop =
            compositor.CreateColorGradientStopWithOffsetAndColor(offset, color(*rgb, 1.0))?;
        all.Append(&stop)?;
    }
    Ok(())
}

/// The rings that mark a place.
fn rings(kit: &Kit, side: f32) -> Result<ContainerVisual> {
    let knob = kit.mover.compositor.CreateContainerVisual()?;
    place(&knob.cast()?, 0.0, 0.0, kit.px(side), kit.px(side))?;
    for (inset, rgb) in [
        (0.0, kit.theme.text),
        (0.14, kit.theme.bg),
        (0.26, kit.theme.text),
    ] {
        let by = inset * side;
        let disc = Rect::new(by, by, side - 2.0 * by, side - 2.0 * by);
        kit.round(&knob, disc, disc.width / 2.0, (rgb, 1.0))?;
    }
    Ok(knob)
}

/// How wide the knob of a disc is, by the font size.
const SPOT: f32 = 1.3;

/// Where the knob's corner goes on a disc in `rect`, in pixels of the screen.
fn knob_at(kit: &Kit, rect: Rect, spot: &Spot) -> (f32, f32) {
    let (x, y) = spot.at.unwrap_or_default();
    let radius = rect.width.min(rect.height) / 2.0;
    let from = |at: f32, length: f32| kit.px(length / 2.0 + at * radius - SPOT * kit.rem / 2.0);
    (from(x, rect.width), from(y, rect.height))
}

/// Painted once, for as long as it's there: only the knob moves. It reaches past the rim, where all of the colour is.
fn disc(kit: &Kit, root: &ContainerVisual, part: &Part, disc: &Disc) -> Result<Face> {
    let side = kit
        .px(part.rect.width.min(part.rect.height))
        .round()
        .max(1.0);
    let surface = kit
        .painter
        .picture(side as u32, side as u32, &disc.pixels(side as u32))?;
    let visual = kit.mover.compositor.CreateSpriteVisual()?;
    visual.SetBrush(&kit.painter.brush(&surface)?)?;
    let middle = |length: f32| ((kit.px(length) - side) / 2.0).round();
    place(
        &visual.cast()?,
        middle(part.rect.width),
        middle(part.rect.height),
        side,
        side,
    )?;
    root.Children()?.InsertAtTop(&visual)?;
    let Role::Disc(spot) = &part.role else {
        return Ok(Face::Still);
    };
    let knob = rings(kit, SPOT * kit.rem)?;
    let (left, top) = knob_at(kit, part.rect, spot);
    knob.SetOffset(Vector3 {
        X: left,
        Y: top,
        Z: 0.0,
    })?;
    knob.SetOpacity(if spot.at.is_some() { 1.0 } else { 0.0 })?;
    let x = Sprung::new(knob.cast()?, X, left, &kit.mover)?;
    let y = Sprung::new(knob.cast()?, Y, top, &kit.mover)?;
    root.Children()?.InsertAtTop(&knob)?;
    Ok(Face::Disc(knob, x, y))
}

/// The colours a slider goes through, or the one it has while it's off.
fn colors(kit: &Kit, off: bool) -> (Rgb, Rgb) {
    let theme = kit.theme;
    let grey = theme.bg.mix(theme.text, 0.42);
    if off {
        (grey, grey)
    } else {
        (theme.volume_start, theme.volume_end)
    }
}

fn wave(kit: &Kit, root: &ContainerVisual, whole: Rect, off: bool, value: &Value) -> Result<()> {
    let (mover, compositor) = (&kit.mover, &kit.mover.compositor);
    let (from, to) = colors(kit, off);
    let unlit = kit.theme.bg.mix(kit.theme.text, 0.2);
    let width = kit.px(BEAD.0 * kit.rem).max(2.0);
    let (low, high) = (kit.px(BEAD.1 * kit.rem), kit.px(whole.height));
    let room = kit.px(whole.width) - width;
    // One shape for all of them, which keeps its round ends at any height.
    let shape: CompositionBrush = kit.painter.bar(compositor, width, Rgb(0xffffff))?;
    let literal = |rgb: Rgb| {
        let [r, g, b] = rgb.bytes();
        format!("ColorRgb(255, {r}, {g}, {b})")
    };
    let to_value = [(h!("v"), &value.set.cast()?)];
    for bead in 0..BEADS {
        let at = bead as f32 / (BEADS - 1) as f32;
        let visual = compositor.CreateSpriteVisual()?;
        let fill = compositor.CreateColorBrush()?;
        let lit = format!(
            "ColorLerp({}, {}, Clamp((v.V - {at:.4}) * {} + v.V, 0, 1))",
            literal(unlit),
            literal(from.mix(to, at)),
            BEADS - 1
        );
        mover.bind(&fill.cast()?, h!("Color"), &lit, &to_value)?;
        let brush = compositor.CreateMaskBrush()?;
        brush.SetSource(&fill)?;
        brush.SetMask(&shape)?;
        visual.SetBrush(&brush)?;
        place(&visual.cast()?, (at * room).round(), 0.0, width, low)?;
        let tall = format!(
            "{low:.1} + {:.1} * Pow(2.71828, -Square((v.V - {at:.4}) / {SWELL}))",
            high - low
        );
        mover.bind(&visual.cast()?, h!("Size.Y"), &tall, &to_value)?;
        let middle = format!("({high:.1} - this.Target.Size.Y) / 2");
        mover.bind(&visual.cast()?, Y, &middle, &[])?;
        root.Children()?.InsertAtTop(&visual)?;
    }
    Ok(())
}

/// What's filled of a round shape, from `ends`, expressions for the left and the right end, with a gradient that stays where it
/// is.
fn fill(
    kit: &Kit,
    into: &ContainerVisual,
    rect: Rect,
    (from, to): (Rgb, Rgb),
    ends: [&str; 2],
    value: &Value,
) -> Result<()> {
    let compositor = &kit.mover.compositor;
    let (width, height) = (kit.px(rect.width), kit.px(rect.height));
    let fill = compositor.CreateSpriteVisual()?;
    let brush = compositor.CreateLinearGradientBrush()?;
    brush.SetEndPoint(Vector2 { X: 1.0, Y: 0.0 })?;
    for (at, rgb) in [(0.0, from), (1.0, to)] {
        let stop = compositor.CreateColorGradientStopWithOffsetAndColor(at, color(rgb, 1.0))?;
        brush.ColorStops()?.Append(&stop)?;
    }
    fill.SetBrush(&brush)?;
    place(&fill.cast()?, kit.px(rect.x), kit.px(rect.y), width, height)?;
    let corner = Vector2 {
        X: height / 2.0,
        Y: height / 2.0,
    };
    let clip = compositor.CreateRectangleClipWithSidesAndRadius(
        0.0, 0.0, 0.0, height, corner, corner, corner, corner,
    )?;
    for (side, end) in [h!("Left"), h!("Right")].into_iter().zip(ends) {
        kit.mover
            .bind(&clip.cast()?, side, end, &[(h!("v"), &value.set.cast()?)])?;
    }
    fill.SetClip(&clip)?;
    into.Children()?.InsertAtTop(&fill)
}

/// Fills it, and gives what shows the value on it if that's `numbered`.
fn bar(
    kit: &Kit,
    root: &ContainerVisual,
    whole: Rect,
    (off, numbered): (bool, bool),
    value: &Value,
) -> Result<Option<Chip>> {
    let (mover, compositor) = (&kit.mover, &kit.mover.compositor);
    let (width, height) = (kit.px(whole.width), kit.px(whole.height));
    let inside = compositor.CreateContainerVisual()?;
    place(&inside.cast()?, 0.0, 0.0, width, height)?;
    kit.cut(&inside.cast()?, whole, whole.height / 2.0)?;
    root.Children()?.InsertAtTop(&inside)?;
    // The least is a circle, for both ends to be round, and that comes in from the side.
    let there = format!("Clamp(v.V * 50, 0, 1) * {height:.1}");
    let right = format!("{there} + Clamp(v.V, 0, 1) * {:.1}", width - height);
    let left = format!("{there} - {height:.1}");
    fill(
        kit,
        &inside,
        whole,
        colors(kit, off),
        [&left, &right],
        value,
    )?;
    if !numbered {
        return Ok(None);
    }
    let around = 0.2 * kit.rem;
    let size = (2.05 * kit.rem, whole.height - 2.0 * around);
    let chip = compositor.CreateContainerVisual()?;
    place(
        &chip.cast()?,
        0.0,
        kit.px(around),
        kit.px(size.0),
        kit.px(size.1),
    )?;
    let (around, wide) = (kit.px(around), kit.px(size.0));
    let x = format!(
        "Round(Clamp({right} - {:.1}, {around:.1}, {:.1}))",
        wide + around,
        width - wide - around
    );
    mover.bind(&chip.cast()?, X, &x, &[(h!("v"), &value.set.cast()?)])?;
    chip.SetOpacity(0.0)?;
    kit.round(
        &chip,
        Rect::new(0.0, 0.0, size.0, size.1),
        size.1 / 2.0,
        (kit.theme.text, 1.0),
    )?;
    let words = compositor.CreateContainerVisual()?;
    chip.Children()?.InsertAtTop(&words)?;
    root.Children()?.InsertAtTop(&chip)?;
    Ok(Some(Chip {
        root: chip,
        words,
        said: String::new(),
        size,
    }))
}

/// Gives how far its handle has swollen, for that to be changed.
fn line(kit: &Kit, root: &ContainerVisual, whole: Rect, value: &Value) -> Result<Sprung> {
    let accent = kit.theme.accent;
    let tall = LINE * kit.rem;
    let groove = Rect::new(0.0, (whole.height - tall) / 2.0, whole.width, tall);
    kit.round(root, groove, tall / 2.0, (kit.theme.text, 1.3 * TRACK))?;
    let inset = kit.px(KNOB[0] * kit.rem) / 2.0;
    let middle = format!(
        "({inset:.1} + v.V * {:.1})",
        kit.px(whole.width) - 2.0 * inset
    );
    fill(kit, root, groove, (accent, accent), ["0", &middle], value)?;
    knob(kit, root, whole, KNOB, &middle, value)
}

/// The round handle of a line, `sizes` wide without and with the pointer, at `middle`.
fn knob(
    kit: &Kit,
    root: &ContainerVisual,
    whole: Rect,
    sizes: [f32; 2],
    middle: &str,
    value: &Value,
) -> Result<Sprung> {
    let (mover, compositor, accent) = (&kit.mover, &kit.mover.compositor, kit.theme.accent);
    let swell = compositor.CreatePropertySet()?;
    swell.InsertScalar(h!("S"), 0.0)?;
    let knob = compositor.CreateSpriteVisual()?;
    knob.SetBrush(&compositor.CreateColorBrushWithColor(color(accent, 1.0))?)?;
    let big = kit.px(sizes[1] * kit.rem);
    let corner = Vector2 {
        X: big / 2.0,
        Y: big / 2.0,
    };
    let clip = compositor.CreateRectangleClipWithSidesAndRadius(
        0.0, 0.0, big, big, corner, corner, corner, corner,
    )?;
    knob.SetClip(&clip)?;
    place(
        &knob.cast()?,
        0.0,
        (kit.px(whole.height) - big) / 2.0,
        big,
        big,
    )?;
    knob.SetCenterPoint(Vector3 {
        X: big / 2.0,
        Y: big / 2.0,
        Z: 0.0,
    })?;
    let refs = [(h!("v"), &value.set.cast()?), (h!("s"), &swell.cast()?)];
    mover.bind(
        &knob.cast()?,
        X,
        &format!("{middle} - {:.1}", big / 2.0),
        &refs[..1],
    )?;
    let size = format!("Lerp({:.3}, 1, s.S)", sizes[0] / sizes[1]);
    for axis in [h!("Scale.X"), h!("Scale.Y")] {
        mover.bind(&knob.cast()?, axis, &size, &refs[1..])?;
    }
    root.Children()?.InsertAtTop(&knob)?;
    Sprung::new(swell.cast()?, h!("S"), 0.0, mover)
}

/// A wave behind the value and a plain line ahead of it: neosoft's, `y = (1 - e^(-x/4)) sin(4x + n)` with x counted back
/// from the value, so it starts flat there. While it moves, n goes from π to -π each second and the wave flows away.
///
/// All the frames of that second are painted once, one under the other, and the compositor picks the one for how far the
/// wave has flowed, which costs this program nothing.
fn flow(
    kit: &Kit,
    root: &ContainerVisual,
    whole: Rect,
    moving: bool,
    value: &Value,
) -> Result<(Sprung, Run)> {
    let (mover, compositor, accent) = (&kit.mover, &kit.mover.compositor, kit.theme.accent);
    let (width, height) = (kit.px(whole.width).ceil(), kit.px(whole.height).ceil());
    // Its sizes are those at a font of 14.
    let own = kit.px(kit.rem / 14.0);
    let (unit, reach, thick) = (20.0 * own, 4.0 * own, (2.0 * own).max(1.0));
    let inset = kit.px(DOT[0] * kit.rem) / 2.0;
    let middle = format!("({inset:.1} + v.V * {:.1})", width - 2.0 * inset);

    let tall = kit.px(thick / kit.painter.scale);
    let groove = Rect::new(
        0.0,
        (whole.height - tall / kit.painter.scale) / 2.0,
        whole.width,
        tall / kit.painter.scale,
    );
    let ahead = kit.theme.bg.mix(kit.theme.text, 0.2);
    let end = format!("{width:.1}");
    fill(kit, root, groove, (ahead, ahead), [&middle, &end], value)?;

    let surface = kit
        .painter
        .surface(width, height * FRAMES as f32, |canvas| {
            for frame in 0..FRAMES {
                let n = std::f32::consts::PI * (1.0 - 2.0 * frame as f32 / FRAMES as f32);
                // At rest it's the frame in the middle of the way, as neosoft stands still.
                let top = frame as f32 * height;
                let points: Vec<_> = (0..=width as usize)
                    .map(|px| {
                        let x = (width - px as f32) / unit;
                        let grown = 1.0 - (-0.25 * x).exp();
                        Vector2 {
                            X: px as f32,
                            Y: top + height / 2.0 - reach * grown * (4.0 * x + n).sin(),
                        }
                    })
                    .collect();
                canvas.stroke(&points, accent, thick)?;
            }
            Ok(())
        })?;
    let brush = compositor.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetHorizontalAlignmentRatio(0.0)?;
    brush.SetVerticalAlignmentRatio(0.0)?;
    let set = compositor.CreatePropertySet()?;
    set.InsertScalar(h!("A"), 0.0)?;
    // A second of it for each turn a cover would make, from the frame in the middle of the way, where neosoft rests.
    let frame = format!(
        "-Floor(Mod(p.A * {:.6} + 0.5, 1) * {FRAMES}) * {height:.1}",
        TURN / std::f64::consts::TAU
    );
    mover.bind(
        &brush.cast()?,
        h!("Offset.Y"),
        &frame,
        &[(h!("p"), &set.cast()?)],
    )?;
    let mut run = Run {
        set,
        table: Turntable::default(),
    };
    run.go(kit, moving)?;
    // It ends at the value, and what's before the start of the line is cut off.
    let window = compositor.CreateContainerVisual()?;
    place(&window.cast()?, 0.0, 0.0, width, height)?;
    window.SetClip(&compositor.CreateInsetClip()?)?;
    let wave = compositor.CreateSpriteVisual()?;
    wave.SetBrush(&brush)?;
    place(&wave.cast()?, 0.0, 0.0, width, height)?;
    let x = format!("{middle} - {width:.1}");
    mover.bind(&wave.cast()?, X, &x, &[(h!("v"), &value.set.cast()?)])?;
    window.Children()?.InsertAtTop(&wave)?;
    root.Children()?.InsertAtTop(&window)?;
    Ok((knob(kit, root, whole, DOT, &middle, value)?, run))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;
    use quartz_core::flyout::{Act, Look, Part, Role, Sheet};
    use quartz_core::lay::part;
    use quartz_core::tiling::{self, layouts::Size, map};
    use quartz_core::{
        calendar::Day, capture, graph::History, lay, network, players::Timeline, presets::PRESETS,
        settings::NetworkUnits, system,
    };
    use quartz_widget::private::sound::{Device, Form};
    use quartz_widgets::widgets::clock::code::{
        calendar::{self, Calendar, FirstDay},
        does::finish,
        events, home,
    };
    use quartz_widgets::widgets::limits::code::account as limits;
    use quartz_widgets::widgets::media::code::sheet::{AlbumArt, Player, Players, Progress, Style};
    use quartz_widgets::widgets::network::code::sheet::sheet as on_network;
    use quartz_widgets::widgets::power::code::state::{
        Action::{Lock, Restart},
        Power,
    };
    use quartz_widgets::widgets::volume::code::sheet::Sound;
    use quartz_widgets::widgets::{
        battery::code::sheet::sheet as on_battery, cpu::code::sheet::sheet as on_cpu,
        disk::code::sheet::sheet as on_disk, memory::code::sheet::sheet as on_memory,
    };

    struct Words;

    impl quartz_core::calendar::Words for Words {
        fn month(&self, _: Day) -> String {
            "September 2026".into()
        }
        fn date(&self, _: Day) -> String {
            "Wednesday, September 30, 2026".into()
        }
        fn time(&self, _: u16) -> String {
            "9:30 AM".into()
        }
        fn weekday(&self, _: u8) -> [String; 2] {
            ["We".into(), "Wednesday".into()]
        }
        fn first_day(&self) -> u8 {
            0
        }
        fn region(&self) -> &str {
            "en-US"
        }
    }

    /// Everything on the flyouts is made, moved and touched here in every theme, so that the screen isn't needed for it.
    #[test]
    fn every_part_is_drawn_and_goes_on() {
        let picture = Picture {
            width: 2,
            height: 2,
            pixels: vec![200; 16],
            original: (2, 2),
        };
        let turns = std::cell::Cell::new(0);
        with_kits(PRESETS.len(), |kit, root, leaving| {
            let kit = Kit {
                mover: kit.mover.clone(),
                painter: kit.painter.at(1.25),
                theme: kit.theme,
                rem: 14.0,
                glass: kit.glass.map(|_| 0.9),
                // Turned by what's behind wherever it's glass, so that all of that is made here too.
                adapts: kit.glass.map(|tint| Glass {
                    tint: Some(tint),
                    live: true,
                    inks: None,
                }),
                cards: Vec::new(),
                // Of the other player, neither can be found.
                pictures: ["cover a", "icon a"]
                    .map(|key| (key.into(), Arc::new(picture.clone())))
                    .into(),
            };
            let device = |id: &str, input, muted| Device {
                id: id.into(),
                name: "Speakers with a name that goes on for longer than there is room".into(),
                about: "A card".into(),
                form: Form::Headphones,
                input,
                percent: 30.0,
                muted,
                default: muted,
            };
            let player = |id: &str| Player {
                id: id.into(),
                app: id.into(),
                title: "A song with a name that's longer than what there is room for on a card"
                    .into(),
                artist: "Someone".into(),
                playing: true,
                previous: true,
                seek: true,
                line: Timeline::of(500, 0, 5_000_000_000, 0, 0),
                cover: Some(format!("cover {id}")),
                icon: Some(format!("icon {id}")),
                ..Player::default()
            };
            let mut sound = Sound::default();
            let all = [("a", false, false), ("b", false, true), ("c", true, false)];
            let all = all.map(|(id, input, muted)| device(id, input, muted));
            sound.take(all.to_vec(), 0.0);
            let before = sound.sheet(14.0, false);
            sound.set("a", 80.0, 0.0);
            sound.set("c", 100.0, 0.0);
            let mut sheets = vec![(before, sound.sheet(14.0, false))];
            sheets.push((sound.sheet(14.0, true), sound.sheet(14.0, true)));
            // One look in each theme, so that all of them are drawn in dark and light and on both skins.
            let turn = turns.get();
            turns.set(turn + 1);
            for art in AlbumArt::ALL
                .iter()
                .copied()
                .skip(turn % AlbumArt::ALL.len())
                .take(1)
            {
                let mut players = Players::default();
                players.take(vec![player("a"), player("b")], None);
                players.list[1].cover = None;
                let style = |progress| Style {
                    rem: 14.0,
                    art,
                    progress,
                };
                let progress = Progress::ALL[turn % Progress::ALL.len()];
                let before = players.sheet(style(progress), Some("a"), 0);
                players.list[0].title = "Another".into();
                players.list[0].playing = false;
                players.send("a", 150.0, true, 0.0);
                sheets.push((before, players.sheet(style(progress), Some("b"), 0)));
            }
            // Another month, on which today is one of the days around it.
            let mut dates = Calendar::default();
            let today = Day::new(2026, 9, 30);
            let style = calendar::Style {
                rem: 14.0,
                first_day: FirstDay::Auto,
                week_numbers: true,
            };
            let entry = events::Entry {
                start: today.number() * 86_400,
                end: today.number() * 86_400 + 60,
                whole_day: false,
                title: "Dentist".into(),
                color: 0,
                own: 0,
            };
            let agenda = calendar::Agenda {
                entries: &[entry],
                known: true,
                trouble: Some("a.example: it can't be reached"),
                own: None,
            };
            let before = dates.sheet(style, today, &Words, None);
            dates.turn(1, today);
            sheets.push((before, dates.sheet(style, today, &Words, None)));
            let events = || dates.sheet(style, today, &Words, Some(agenda));
            sheets.push((events(), events()));
            // Icons that change places.
            let tray = |order: [&str; 2], picture: &str| {
                let icon = |(at, key): (usize, &&str)| {
                    let shown = if *key == "a" { picture } else { "none" };
                    let rect = Rect::new(35.0 * at as f32, 0.0, 35.0, 35.0);
                    Part {
                        name: (*key).into(),
                        role: Role::Button,
                        act: Some(Act::Widget((*key).into())),
                        ..part(
                            &format!("icon {key}"),
                            rect,
                            Look::Icon {
                                key: Some(shown.into()),
                            },
                        )
                    }
                };
                Sheet {
                    width: 200.0,
                    height: 35.0,
                    parts: order.iter().enumerate().map(icon).collect(),
                    ..Sheet::default()
                }
            };
            sheets.push((tray(["a", "b"], "cover a"), tray(["b", "a"], "icon a")));
            let network = |history: &History| {
                let adapter = |main| network::Adapter {
                    name: "An adapter with a name that goes on for longer than there is room"
                        .into(),
                    main,
                    ipv4: vec!["192.0.2.10".into()],
                    ..network::Adapter::default()
                };
                let reading = network::Reading {
                    adapters: vec![adapter(true), adapter(false)],
                    ..network::Reading::default()
                };
                on_network(&reading, history, 14.0, NetworkUnits::Bytes)
            };
            let mut history = History::default();
            history.push(0.0, [1e9, 1e3]);
            let before = network(&history);
            history.push(2.0, [2e9, 0.0]);
            sheets.push((before, network(&history)));
            let gone = on_network(
                &network::Reading::default(),
                &History::default(),
                14.0,
                NetworkUnits::Bits,
            );
            sheets.push((gone.clone(), gone));
            let meters = |share: u64, at: f64| {
                let reading = system::Reading {
                    processes: system::grouped([("a long name ".repeat(9), 9.0, 1 << 30)]),
                    memory: (1, 2),
                    ..system::Reading::default()
                };
                let drive = system::Disk {
                    letter: "C:".into(),
                    space: Some((share, 100)),
                    ..system::Disk::default()
                };
                let mut history = History::default();
                history.push(at, [50.0, 0.0]);
                [
                    on_cpu(&reading, &history, 14.0, 80.0),
                    on_memory(&reading, &history, 14.0, 80.0),
                    on_disk(&[drive], 14.0, 90.0),
                    on_battery(Some(&system::Battery::default()), 14.0, 20.0),
                ]
            };
            // A full disk is in another colour, and an empty one has no fill.
            sheets.extend(meters(100, 0.0).into_iter().zip(meters(2, 2.0)));
            // Everything on the panel, and then with something typed in each kind of line, one of them right to left.
            let mut state = home::State::default();
            let mut desk = home::Desk::default();
            let now = home::Now::default();
            let long = "Something to do that goes on for longer than there is room, \u{1f469}\u{200d}\u{1f4bb} too ".repeat(5);
            for text in ["שלום לכם", &long, "Done"] {
                state.add(text, 5);
            }
            let ids: Vec<_> = state.todos.iter().map(|todo| todo.id).collect();
            state.tick(ids[0]);
            state.start(60_000, "Tea", 5);
            state.start(1000, "", -9000);
            state.focus(now, &home::Home::default());
            state.look(now, &home::Home::default());
            let mut players = Players::default();
            players.take(vec![player("a")], None);
            let cards = [players.small(14.0, "a").unwrap()];
            let users = [
                (true, "Discord"),
                (
                    false,
                    "A name that goes on for longer than there is room for it",
                ),
            ];
            let users = users.map(|(microphone, name)| capture::User {
                file: name.to_lowercase(),
                name: name.into(),
                microphone,
                camera: true,
            });
            let panel = |state: &home::State, desk: &home::Desk, at: i64| {
                let shown = home::sheet::Shown {
                    state,
                    desk,
                    like: &home::Home::default(),
                    now: home::Now { at, ..now },
                    rem: 14.0,
                    cards: &cards,
                    capture: &users,
                };
                let mut sheet = lay::together(
                    shown.sheet().unwrap(),
                    shown.list_sheet().unwrap(),
                    14.0,
                    0.0,
                );
                finish(&mut sheet);
                sheet
            };
            desk.unfolded = true;
            let before = panel(&state, &desk, 0);
            let which = [
                home::Which::Todo(ids[2]),
                home::Which::Todo(ids[1]),
                home::Which::Time,
            ][turn % 3];
            desk.begin(which, &mut state);
            let mut after = panel(&state, &desk, 5000);
            sheets.push((before, after.clone()));
            desk.insert("abc \u{1f600}");
            desk.wrong = true;
            let typed = panel(&state, &desk, 5000);
            sheets.push((std::mem::take(&mut after), typed));
            let limits = |used, left: bool| {
                let limit = |label: &str| limits::Limit {
                    label: label.repeat(9),
                    used,
                    resets: Some(18_000),
                    minutes: Some(300),
                    at: 9_000,
                };
                let account = limits::Account {
                    id: "a".into(),
                    name: "An account with a name ".repeat(4),
                    maker: limits::Maker::Own,
                    limits: vec![limit("a limit "), limit("another ")],
                };
                let style = limits::Style {
                    rem: 14.0,
                    now: 9_000,
                    used: !left,
                    low: 20.0,
                    when: &|at| format!("Sat. at {at}"),
                };
                limits::sheet(&[account], style)
            };
            sheets.push((limits(60.0, true), limits(99.0, false)));
            let mut power = Power::default();
            for (action, at) in [(Restart, 0.0), (Restart, 1.0), (Lock, 1.0)] {
                assert_eq!(power.choose(action, at, 60.0), None);
            }
            power.problem = Some("Couldn't".into());
            let before = power.sheet(1.0, 14.0);
            (power.problem, _) = (None, power.go_on(20.0, false));
            sheets.push((before, power.sheet(20.0, 14.0)));
            let layouts = |layout, width, on| {
                let tiling = tiling::Tiling {
                    layout,
                    ..tiling::Tiling::default()
                };
                map::sheet(&map::Now {
                    rem: 14.0,
                    label: "A workspace with a name that goes on for longer than there is room",
                    tiling: &tiling,
                    on,
                    size: Size {
                        width,
                        height: 1080.0,
                    },
                    paused: false,
                    by_hand: true,
                    own: true,
                    dragged: None,
                })
            };
            // A master has a slider, and an upright monitor narrow pictures.
            let master = tiling::Layout::Master;
            sheets.push((layouts(master, 1920.0, true), layouts(master, 1920.0, true)));
            let grid = tiling::Layout::Grid;
            sheets.push((layouts(grid, 600.0, true), layouts(grid, 600.0, true)));
            sheets.push((layouts(grid, 600.0, false), layouts(grid, 600.0, false)));
            sheets.push((map::unreachable(14.0), map::unreachable(14.0)));
            let lamp = |on, hue| quartz_widgets::widgets::hue::code::sheet::Light {
                id: "1".into(),
                name: "A light with a long name that goes on".into(),
                on,
                reachable: true,
                bright: Some(40.0),
                gamut: None,
                color: Some((hue, 1.0)),
                temp: Some(300),
                white: false,
            };
            let lit = [lamp(true, 0.0)];
            let dark = [lamp(false, 200.0)];
            let all = || Some(None);
            for (page, white) in [
                (None, false),
                (all(), false),
                (all(), true),
                (Some(Some("1".into())), false),
            ] {
                let sheet = |lights| {
                    use quartz_widgets::widgets::hue::code::sheet::{Shown, sheet};
                    let shown = Shown {
                        white: Some(white),
                        x: 0.0,
                    };
                    sheet(lights, page.as_ref(), None, Sign::Lock, 14.0, shown)
                };
                sheets.push((sheet(&lit), sheet(&dark)));
            }
            for (before, after) in sheets {
                let mut views = Vec::new();
                for part in &before.parts {
                    views.push(View::new(&kit, root, part.clone(), Some(0.1)).unwrap());
                }
                for part in after.parts {
                    let view = views.iter_mut().find(|view| view.part.id == part.id);
                    let view = view.unwrap_or_else(|| panic!("no {}", part.id));
                    for touch in [
                        (true, false, false),
                        (true, true, false),
                        (false, false, true),
                    ] {
                        let (hover, pressed, focus) = touch;
                        let touch = Touch {
                            hover,
                            pressed,
                            focus,
                        };
                        view.touch(&kit, touch).unwrap();
                        view.flash(&kit, root, (5.0, 5.0), leaving).unwrap();
                    }
                    kit.ring(root, &part).unwrap();
                    view.slide(&kit, 1.0).unwrap();
                    if view.part.is_like(&part) {
                        view.go(&kit, part, false).unwrap();
                    } else {
                        let new = View::new(&kit, root, part, None).unwrap();
                        new.follow(view, root).unwrap();
                        views.push(new);
                    }
                }
                // Thousands of them would take seconds to drop.
                for view in views {
                    view.leave(root, leaving, &kit.mover).unwrap();
                }
                leaving.clean(f64::MAX);
                root.Children().unwrap().RemoveAll().unwrap();
            }
        });
    }
}
