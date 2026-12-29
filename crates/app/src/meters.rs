//! Dials with a number under them, and the network's rates.

use crate::view::{FADE, Kit, place};
use quartz_core::{
    color::Rgb,
    flyout::{Ink, grounds},
    layout::limit_x,
    limits::{self, Maker},
    load,
    presets::Theme,
    settings::{Item, NetworkUnits, Settings},
};
use quartz_gfx::{
    color,
    moves::{OPACITY, X},
    paint::Icon,
    shapes::Ring,
};
use quartz_platform::{
    load::{Load, Network},
    volume::Level,
};
use windows::UI::Composition::{CompositionBrush, ContainerVisual, SpriteVisual, Visual};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

/// A reading that moves less than this jumps there, as nobody would see the difference and easing costs frames.
const EASE_FROM: u8 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct DialLook {
    pub icon: Icon,
    pub color: Rgb,
    /// How much of the ring there is, and the number that's said of it.
    pub percent: u8,
    pub number: u8,
    /// Whether its number shows.
    pub hovered: bool,
    pub pressed: bool,
    /// The volume has none, and the power button only while something is coming.
    pub ring: bool,
    /// Its colour says that something is up, which it keeps where the rest is in the ink of the texts.
    pub alert: bool,
}

impl DialLook {
    /// How an item with a dial looks now. None for the others, and for what isn't there.
    pub fn of(
        item: Item,
        theme: &Theme,
        settings: &Settings,
        load: &Load,
        volume: Option<Level>,
        (hovered, pressed): (bool, bool),
    ) -> Option<Self> {
        let usage = |icon, percent: u8, high: f32, usual, warning| {
            let over = f32::from(percent) >= high;
            (icon, percent, if over { warning } else { usual }, over)
        };
        let (icon, percent, color, alert) = match item {
            Item::Cpu => usage(
                Icon::Processor,
                load.processor,
                settings.cpu.high_usage,
                theme.cpu,
                theme.cpu_high_usage,
            ),
            Item::Memory => usage(
                Icon::Memory,
                load.memory,
                settings.memory.high_usage,
                theme.memory,
                theme.memory_high_usage,
            ),
            Item::Disk => usage(
                Icon::Disk,
                load.disk,
                settings.disk.high_usage,
                theme.disk,
                theme.disk_high_usage,
            ),
            Item::Battery => {
                let (charge, charging) = load.battery?;
                let (color, alert) = match f32::from(charge) {
                    _ if charging => (theme.battery_good, false),
                    charge if charge <= settings.battery.low_charge => (theme.battery_low, true),
                    charge if charge <= settings.battery.mid_charge => (theme.battery_mid, true),
                    _ => (theme.battery_good, false),
                };
                (
                    if charging {
                        Icon::Charging
                    } else {
                        Icon::Battery
                    },
                    charge,
                    color,
                    alert,
                )
            }
            Item::Volume => {
                let Level { percent, muted } = volume?;
                let icon = match percent {
                    _ if muted => Icon::Muted,
                    0 => Icon::Muted,
                    1..=33 => Icon::Volume(0),
                    34..=66 => Icon::Volume(1),
                    _ => Icon::Volume(2),
                };
                // As plain as the text, so that it doesn't read as a warning. Muted is worth one.
                let color = if muted {
                    Ink::Start.on(theme, &grounds(theme, None))
                } else {
                    theme.text
                };
                (icon, percent, color, muted)
            }
            _ => return None,
        };
        Some(Self {
            icon,
            color,
            percent,
            number: percent,
            // Muted, it stays the crossed speaker, or nobody would see what their click did.
            hovered: hovered && !(item == Item::Volume && volume.is_some_and(|level| level.muted)),
            pressed: pressed && item == Item::Volume,
            ring: item != Item::Volume,
            alert,
        })
    }

    /// What's left of the plan of an account, which is quiet until that's little.
    pub fn limit(theme: &Theme, ring: &limits::Ring, used: bool, hovered: bool) -> Self {
        Self {
            icon: match ring.maker {
                Maker::Claude => Icon::Spark,
                Maker::Codex => Icon::Prompt,
                Maker::Own => Icon::Gauge,
            },
            color: if ring.low {
                theme.cpu_high_usage
            } else {
                theme.text.mix(theme.bg, 0.2)
            },
            percent: ring.left,
            number: if used { 100 - ring.left } else { ring.left },
            hovered,
            pressed: false,
            ring: true,
            alert: ring.low,
        }
    }

    /// The power button, with a ring that gets empty until what's `coming` is there.
    pub fn gear(theme: &Theme, pressed: bool) -> Self {
        Self {
            icon: Icon::Gear,
            ..Self::power(theme, None, pressed)
        }
    }

    pub fn power(theme: &Theme, coming: Option<u8>, pressed: bool) -> Self {
        Self {
            icon: Icon::Power,
            color: if coming.is_some() {
                theme.accent
            } else {
                theme.memory
            },
            percent: coming.unwrap_or_default(),
            number: 0,
            hovered: false,
            pressed,
            ring: coming.is_some(),
            alert: coming.is_some(),
        }
    }
}

/// One for each account.
pub struct Dials {
    root: ContainerVisual,
    all: Vec<(ContainerVisual, Dial)>,
}

impl Dials {
    pub fn new(into: &ContainerVisual) -> Result<Self> {
        let root = into.Compositor()?.CreateContainerVisual()?;
        into.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            all: Vec::new(),
        })
    }

    pub fn update(&mut self, kit: &Kit, looks: Vec<DialLook>) -> Result<()> {
        while self.all.len() > looks.len()
            && let Some((gone, _)) = self.all.pop()
        {
            self.root.Children()?.Remove(&gone)?;
        }
        for (at, look) in looks.into_iter().enumerate() {
            if let Some((_, dial)) = self.all.get_mut(at) {
                dial.update(kit, look)?;
                continue;
            }
            let place = kit.mover.compositor.CreateContainerVisual()?;
            place.SetOffset(Vector3 {
                X: limit_x(kit.rem, at).round(),
                Y: 0.0,
                Z: 0.0,
            })?;
            place.SetOpacity(0.0)?;
            kit.mover.ease(&place.cast()?, OPACITY, 1.0, FADE)?;
            self.root.Children()?.InsertAtTop(&place)?;
            let dial = Dial::new(kit, &place, look)?;
            self.all.push((place, dial));
        }
        Ok(())
    }
}

pub struct Dial {
    look: DialLook,
    size: f32,
    /// All of it, which gives way under a press.
    middle: ContainerVisual,
    face: ContainerVisual,
    ring: Option<Ring>,
    /// What the ring is seen in, which is another visual than its own where it's in the ink of the texts.
    ringed: Option<Visual>,
    icon: SpriteVisual,
    number: SpriteVisual,
}

impl Dial {
    pub fn new(kit: &Kit, into: &ContainerVisual, look: DialLook) -> Result<Self> {
        let compositor = &kit.mover.compositor;
        let size = (2.0 * kit.rem).round();
        let top = ((kit.height - size) / 2.0).round();
        let middle = compositor.CreateContainerVisual()?;
        place(&middle.cast()?, 0.0, top, size, size)?;
        middle.SetCenterPoint(Vector3 {
            X: size / 2.0,
            Y: size / 2.0,
            Z: 0.0,
        })?;
        into.Children()?.InsertAtTop(&middle)?;
        let face = compositor.CreateContainerVisual()?;
        face.SetSize(Vector2 { X: size, Y: size })?;
        middle.Children()?.InsertAtTop(&face)?;
        let icon = compositor.CreateSpriteVisual()?;
        face.Children()?.InsertAtTop(&icon)?;
        let number = compositor.CreateSpriteVisual()?;
        middle.Children()?.InsertAtTop(&number)?;
        let mut dial = Self {
            look,
            size,
            middle,
            face,
            ring: None,
            ringed: None,
            icon,
            number,
        };
        dial.set_ring(kit)?;
        dial.draw_icon(kit)?;
        dial.draw_number(kit)?;
        dial.swap(kit, false)?;
        Ok(dial)
    }

    /// Puts the ring there, or takes it away.
    fn set_ring(&mut self, kit: &Kit) -> Result<()> {
        self.ring = None;
        if let Some(seen) = self.ringed.take() {
            self.face.Children()?.Remove(&seen)?;
        }
        if self.look.ring {
            let (into, mirror) = if self.look.alert {
                (self.face.clone(), None)
            } else {
                kit.mirror(&self.face, self.size, self.size, false)?
            };
            let mut ring = Ring::new(
                &kit.mover,
                &into,
                (0.0, 0.0),
                self.size,
                0.09 * self.size,
                color(kit.theme.text, 0.17),
                color(self.look.color, 1.0),
            )?;
            ring.fill(f32::from(self.look.percent) / 100.0, true, &kit.mover)?;
            self.ringed = Some(match &mirror {
                Some(mirror) => mirror.visual().cast()?,
                None => ring.visual.cast()?,
            });
            self.ring = Some(ring);
        }
        Ok(())
    }

    pub fn update(&mut self, kit: &Kit, look: DialLook) -> Result<()> {
        if look == self.look {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.look, look);
        let ringed = (self.look.ring, self.look.alert) != (before.ring, before.alert);
        if ringed {
            self.set_ring(kit)?;
        }
        let look = &self.look;
        if let Some(ring) = &mut self.ring {
            ring.fill(
                f32::from(look.percent) / 100.0,
                kit.ambient && look.percent.abs_diff(before.percent) >= EASE_FROM,
                &kit.mover,
            )?;
            if look.color != before.color {
                ring.paint(color(look.color, 1.0))?;
            }
        }
        let (redrawn, renumbered, swapped) = (
            ringed || (look.icon, look.color) != (before.icon, before.color),
            look.number != before.number,
            look.hovered != before.hovered,
        );
        if self.look.pressed != before.pressed {
            let size = if self.look.pressed { 0.84 } else { 1.0 };
            for side in [h!("Scale.X"), h!("Scale.Y")] {
                kit.mover.ease(&self.middle.cast()?, side, size, 0.12)?;
            }
        }
        if redrawn {
            self.draw_icon(kit)?;
        }
        // Nobody sees it until it's hovered.
        if (renumbered && self.look.hovered) || swapped {
            self.draw_number(kit)?;
        }
        if swapped {
            self.swap(kit, true)
        } else {
            Ok(())
        }
    }

    /// In the ink of the texts, unless its own colour says something.
    fn inked(&self, kit: &Kit, shape: CompositionBrush) -> Result<CompositionBrush> {
        if self.look.alert {
            Ok(shape)
        } else {
            kit.readable(&shape, false)
        }
    }

    fn draw_icon(&self, kit: &Kit) -> Result<()> {
        let size = (if self.ring.is_some() { 1.0 } else { 1.3 } * kit.rem).round();
        let at = ((self.size - size) / 2.0).round();
        let surface = kit.painter.surface(size, size, |canvas| {
            canvas.icon(self.look.icon, 0.0, 0.0, size, self.look.color)
        })?;
        self.icon
            .SetBrush(&self.inked(kit, kit.painter.brush(&surface)?.cast()?)?)?;
        place(&self.icon.cast()?, at, at, size, size)
    }

    fn draw_number(&self, kit: &Kit) -> Result<()> {
        let rem = kit.rem / kit.painter.scale;
        // Three digits are smaller, so that a full one still fits.
        let number = kit.painter.text(
            &self.look.number.to_string(),
            if self.look.number >= 100 { 0.85 } else { 1.0 } * rem,
            false,
        )?;
        let sign = kit.painter.text("%", 0.7 * rem, false)?;
        let (width, height) = (number.width + sign.width, number.height);
        let surface = kit.painter.surface(width, height, |canvas| {
            canvas.text(&number, 0.0, 0.0, self.look.color)?;
            // On the same line, as most of a text's height is above it.
            canvas.text(
                &sign,
                number.width,
                (height - sign.height) * 0.78,
                self.look.color,
            )
        })?;
        self.number
            .SetBrush(&self.inked(kit, kit.painter.brush(&surface)?.cast()?)?)?;
        self.number.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        kit.mover.ease(
            &self.number.cast()?,
            X,
            ((self.size - width) / 2.0).round(),
            0.001,
        )
    }

    /// The face goes down as the number comes from above.
    fn swap(&self, kit: &Kit, slowly: bool) -> Result<()> {
        let (hovered, seconds) = (self.look.hovered, if slowly { FADE } else { 0.001 });
        let far = 0.6 * self.size;
        let middle = ((self.size - self.number.Size()?.Y) / 2.0).round();
        let ease = |object, property, to, seconds| kit.mover.ease(object, property, to, seconds);
        let (face, number) = (self.face.cast()?, self.number.cast()?);
        ease(&face, OPACITY, if hovered { 0.0 } else { 1.0 }, seconds)?;
        ease(
            &face,
            h!("Offset.Y"),
            if hovered { far } else { 0.0 },
            seconds,
        )?;
        ease(&number, OPACITY, if hovered { 1.0 } else { 0.0 }, seconds)?;
        ease(
            &number,
            h!("Offset.Y"),
            if hovered { middle } else { middle - far },
            seconds,
        )
    }
}

/// How one of the two rates looks: the number, its unit, and whether hardly anything goes on.
type Rate = (String, &'static str, bool);

#[derive(Clone, Debug, PartialEq)]
pub struct RatesLook {
    pub rates: [Rate; 2],
}

impl RatesLook {
    pub fn of(settings: &Settings, network: &Network) -> Self {
        let rates = [network.down, network.up].map(|bytes| {
            let (number, unit) = load::rate(bytes, settings.network.units);
            (
                number,
                unit,
                bytes < f64::from(settings.network.dim_below) * 1024.0,
            )
        });
        Self { rates }
    }
}

struct RateView {
    root: ContainerVisual,
    number: SpriteVisual,
    unit: SpriteVisual,
}

pub struct Rates {
    look: Option<RatesLook>,
    views: [RateView; 2],
    widths: Widths,
}

/// In screen pixels. Both rates always have room for the widest, so that nothing moves as they change.
#[derive(Clone, Copy)]
struct Widths {
    arrow: f32,
    number: f32,
    unit: f32,
    gap: f32,
}

impl Widths {
    fn new(kit: &Kit, units: NetworkUnits) -> Result<Self> {
        let rem = kit.rem / kit.painter.scale;
        let widest = match units {
            NetworkUnits::Bytes => "MiB/s",
            NetworkUnits::Bits => "Mb/s",
        };
        Ok(Self {
            arrow: (0.95 * kit.rem).round(),
            number: kit.painter.text("8.88", rem, false)?.width.ceil(),
            unit: kit.painter.text(widest, 0.8 * rem, false)?.width.ceil(),
            gap: (0.2 * kit.rem).round(),
        })
    }

    fn rate(self) -> f32 {
        self.arrow + self.number + self.unit + 2.0 * self.gap
    }

    /// Where a rate starts.
    fn start(self, index: usize, kit: &Kit) -> f32 {
        index as f32 * (self.rate() + (0.5 * kit.rem).round())
    }
}

impl Rates {
    pub fn width(kit: &Kit, units: NetworkUnits) -> Result<f32> {
        let widths = Widths::new(kit, units)?;
        Ok(widths.start(1, kit) + widths.rate())
    }

    pub fn new(kit: &Kit, into: &ContainerVisual, units: NetworkUnits) -> Result<Self> {
        let compositor = &kit.mover.compositor;
        let widths = Widths::new(kit, units)?;
        let sprite = |into: &ContainerVisual| -> Result<SpriteVisual> {
            let visual = compositor.CreateSpriteVisual()?;
            into.Children()?.InsertAtTop(&visual)?;
            Ok(visual)
        };
        let view = |index: usize, arrow: Icon| -> Result<RateView> {
            let root = compositor.CreateContainerVisual()?;
            place(
                &root.cast()?,
                widths.start(index, kit),
                0.0,
                widths.rate(),
                kit.height,
            )?;
            into.Children()?.InsertAtTop(&root)?;
            let visual = sprite(&root)?;
            Self::draw(kit, &visual, arrow, widths.arrow, kit.theme.network)?;
            Ok(RateView {
                number: sprite(&root)?,
                unit: sprite(&root)?,
                root,
            })
        };
        let views = [view(0, Icon::Down)?, view(1, Icon::Up)?];
        Ok(Self {
            look: None,
            views,
            widths,
        })
    }

    fn draw(kit: &Kit, visual: &SpriteVisual, icon: Icon, size: f32, rgb: Rgb) -> Result<()> {
        let surface = kit
            .painter
            .surface(size, size, |canvas| canvas.icon(icon, 0.0, 0.0, size, rgb))?;
        let brush: CompositionBrush = kit.painter.brush(&surface)?.cast()?;
        visual.SetBrush(&kit.readable(&brush, false)?)?;
        place(
            &visual.cast()?,
            0.0,
            ((kit.height - size) / 2.0).round(),
            size,
            size,
        )
    }

    pub fn update(&mut self, kit: &Kit, look: RatesLook) -> Result<()> {
        let before = self.look.replace(look);
        let Some(look) = &self.look else {
            return Ok(());
        };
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
        let end = self.widths.arrow + self.widths.gap + self.widths.number;
        for (index, (view, rate)) in self.views.iter().zip(&look.rates).enumerate() {
            let before = before.as_ref().map(|before| &before.rates[index]);
            if before.map(|before| &before.0) != Some(&rate.0) {
                write(&view.number, &rate.0, 1.0, end, 0.0)?;
            }
            if before.map(|before| before.1) != Some(rate.1) {
                write(
                    &view.unit,
                    rate.1,
                    0.8,
                    end + self.widths.gap,
                    0.08 * kit.rem,
                )?;
            }
            if before.map(|before| before.2) != Some(rate.2) {
                kit.mover.ease(
                    &view.root.cast()?,
                    OPACITY,
                    if rate.2 { 0.5 } else { 1.0 },
                    FADE,
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_is_plain_until_muted() {
        let (settings, load) = (Settings::default(), Load::default());
        for theme in &quartz_core::presets::PRESETS {
            let color = |percent, muted| {
                let level = Some(Level { percent, muted });
                let off = (false, false);
                let look = DialLook::of(Item::Volume, theme, &settings, &load, level, off);
                look.unwrap().color
            };
            assert_eq!(
                [color(40, false), color(0, false)],
                [theme.text; 2],
                "{}",
                theme.name
            );
            let muted = color(40, true);
            assert!(muted.contrast(theme.bg) >= 4.5, "{}: {muted:?}", theme.name);
        }
        let tau = quartz_core::color::theme("tau").unwrap();
        let level = Some(Level {
            percent: 40,
            muted: true,
        });
        let off = (false, false);
        let look = DialLook::of(Item::Volume, tau, &settings, &load, level, off).unwrap();
        assert_ne!(look.color, tau.text);
    }

    #[test]
    fn muting_shows_under_the_pointer() {
        let look = |muted, hovered| {
            let level = Some(Level { percent: 40, muted });
            let settings = Settings::default();
            let load = Load::default();
            let theme = settings.theme();
            DialLook::of(
                Item::Volume,
                &theme,
                &settings,
                &load,
                level,
                (hovered, true),
            )
            .unwrap()
        };
        assert!(look(false, true).hovered && !look(false, false).hovered);
        // The number would hide it.
        assert!(!look(true, true).hovered && look(true, true).icon == Icon::Muted);
        assert!(look(true, true).pressed);
        // A click does nothing there, so it doesn't look like it.
        let settings = Settings::default();
        let (theme, load) = (settings.theme(), Load::default());
        let cpu = DialLook::of(Item::Cpu, &theme, &settings, &load, None, (true, true));
        assert!(!cpu.unwrap().pressed);
    }
}
