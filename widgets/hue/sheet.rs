//! Philips Hue lights: what the bridge says about them, what it's asked to do, and what their flyout shows.

use quartz_widget::{
    Host, Rect,
    color::Rgb,
    disc,
    flyout::{Disc, Ink, Look, Part, Plate, Role, Sheet, Sign, Slide, Spot},
    json::{self, Map, Value, json},
    lay::{self, Column, NEAR, PAD, SMALL, TITLE},
};
use serde::{Deserialize, Serialize};

/// Which light, by the bridge's number for it, or all of them.
pub type Target = Option<String>;

pub type Gamut = [(f32, f32); 3];

/// Its ends in mirek, the warm one last.
const MIREK: (u16, u16) = (153, 500);

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Light {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub reachable: bool,
    /// From 0 to 100, if it can be dimmed.
    pub bright: Option<f32>,
    /// Hue in degrees and saturation from 0 to 1, if it has colours.
    pub color: Option<(f32, f32)>,
    /// The corners of the colours it can show on the CIE chart, if the bridge says.
    pub gamut: Option<Gamut>,
    /// In mirek, if its white can be warmer or colder.
    pub temp: Option<u16>,
    /// Whether it shows a white of `temp` and not `color`.
    pub white: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    On(bool),
    /// From 1 to 100.
    Bright(f32),
    Color(f32, f32),
    Temp(u16),
}

/// What a part of the flyout does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Do {
    Toggle(Target),
    /// Shows everything that can be set of it.
    Open(Target),
    Back,
    Swatch(Target, usize),
    Bright(Target),
    /// The colour wheel.
    Wheel(Target),
    /// The disc of whites, cold at the top and warm at the bottom.
    Whites(Target),
    /// Shows the whites, or the colours.
    Mode(bool),
}

/// What of a page is the flyout's own and not the lights'.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// The whites or the colours, as last chosen. Without that it's as the lights are.
    pub white: Option<bool>,
    /// How far to the side the knob of the whites was left, which says nothing to a light.
    pub x: f32,
}

impl Do {
    /// What a middle click there switches.
    pub fn target(&self) -> Option<&Target> {
        match self {
            Self::Back | Self::Mode(_) => None,
            Self::Toggle(of)
            | Self::Open(of)
            | Self::Swatch(of, _)
            | Self::Bright(of)
            | Self::Wheel(of)
            | Self::Whites(of) => Some(of),
        }
    }
}

/// The colours that can be picked at once.
pub const SWATCHES: [(&str, Change); 10] = [
    ("Red", Change::Color(0.0, 1.0)),
    ("Orange", Change::Color(28.0, 1.0)),
    ("Yellow", Change::Color(52.0, 0.9)),
    ("Green", Change::Color(120.0, 1.0)),
    ("Cyan", Change::Color(184.0, 1.0)),
    ("Blue", Change::Color(236.0, 1.0)),
    ("Purple", Change::Color(272.0, 1.0)),
    ("Pink", Change::Color(320.0, 0.8)),
    ("Warm white", Change::Temp(400)),
    ("Cool white", Change::Temp(200)),
];

/// The lights in the answer to `/api/<key>/lights`, by their names.
pub fn lights(text: &str) -> Result<Vec<Light>, String> {
    let value: Value = json::from_str(text).map_err(|_| "not an answer of a bridge")?;
    if let Some(error) = error(&value) {
        return Err(error);
    }
    let all = value.as_object().ok_or("not an answer of a bridge")?;
    let light = |(id, one): (&String, &Value)| {
        let state = &one["state"];
        let number = |name: &str| state[name].as_f64().map(|number| number as f32);
        let mut color = number("hue")
            .zip(number("sat"))
            .map(|(hue, sat)| (hue / 65535.0 * 360.0, (sat / 254.0).clamp(0.0, 1.0)));
        let pair = |value: &Value| {
            value[0]
                .as_f64()
                .zip(value[1].as_f64())
                .map(|(x, y)| (x as f32, y as f32))
        };
        let corners = &one["capabilities"]["control"]["colorgamut"];
        let gamut = (0..3)
            .map(|at| pair(&corners[at]))
            .collect::<Option<Vec<_>>>();
        let gamut: Option<Gamut> = gamut.and_then(|corners| corners.try_into().ok());
        // The point of the colour chart is what it shows. The bridge's hue and saturation are of a wheel of its own,
        // whose blue is not a screen's.
        if state["colormode"] != "ct"
            && color.is_some()
            && let Some(point) = pair(&state["xy"])
        {
            color = Some(of_point(within(point, gamut)));
        }
        Light {
            id: id.clone(),
            name: one["name"].as_str().unwrap_or("Light").to_owned(),
            on: state["on"] == true,
            reachable: state["reachable"] != false,
            bright: number("bri").map(|bri| (bri / 254.0 * 100.0).clamp(0.0, 100.0)),
            color,
            gamut,
            temp: number("ct").map(|ct| (ct as u16).clamp(MIREK.0, MIREK.1)),
            white: state["colormode"] == "ct" || color.is_none(),
        }
    };
    let mut lights: Vec<_> = all.iter().map(light).collect();
    lights.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    Ok(lights)
}

/// The point of the CIE chart of a hue and saturation on screen.
fn point(hue: f32, sat: f32) -> (f32, f32) {
    let Rgb(color) = rgb(hue, sat);
    let [r, g, b] = [16, 8, 0].map(|shift| {
        let channel = (color >> shift & 0xff) as f32 / 255.0;
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
    let sum = (x + y + z).max(0.0001);
    (x / sum, y / sum)
}

/// The nearest point a lamp can show.
fn within((x, y): (f32, f32), gamut: Option<Gamut>) -> (f32, f32) {
    let Some([a, b, c]) = gamut else {
        return (x, y);
    };
    let edges = [(a, b), (b, c), (c, a)];
    let sides =
        edges.map(|(from, to)| (to.0 - from.0) * (y - from.1) - (to.1 - from.1) * (x - from.0));
    if sides.iter().all(|side| *side >= 0.0) || sides.iter().all(|side| *side <= 0.0) {
        return (x, y);
    }
    let nearest = edges.map(|(from, to)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let along = (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy).max(1e-9))
            .clamp(0.0, 1.0);
        (from.0 + along * dx, from.1 + along * dy)
    });
    let far = |at: &(f32, f32)| (at.0 - x).powi(2) + (at.1 - y).powi(2);
    let best = nearest.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    best.unwrap_or((x, y))
}

/// What a lamp makes of a hue and saturation asked of it.
pub fn reached(hue: f32, sat: f32, gamut: Option<Gamut>) -> (f32, f32) {
    of_point(within(point(hue, sat), gamut))
}

/// The hue and saturation on screen of a point of the CIE chart.
fn of_point((x, y): (f32, f32)) -> (f32, f32) {
    let y = y.max(0.0001);
    let (big_x, big_z) = (x / y, (1.0 - x - y) / y);
    let linear = [
        3.2406 * big_x - 1.5372 - 0.4986 * big_z,
        -0.9689 * big_x + 1.8758 + 0.0415 * big_z,
        0.0557 * big_x - 0.204 + 1.057 * big_z,
    ];
    let linear = linear.map(|channel| channel.max(0.0));
    let most = linear.into_iter().fold(0.0001, f32::max);
    let [r, g, b] = linear.map(|channel| {
        let channel = channel / most;
        if channel <= 0.003_130_8 {
            12.92 * channel
        } else {
            1.055 * channel.powf(1.0 / 2.4) - 0.055
        }
    });
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let span = (high - low).max(0.0001);
    let sixth = if high == r {
        ((g - b) / span).rem_euclid(6.0)
    } else if high == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    (sixth * 60.0, (high - low) / high.max(0.0001))
}

/// How far a notch of the wheel turns the brightness.
const NOTCH: f32 = 5.0;

/// What scrolling does: each light that's on gets brighter or dimmer from where it is, and none is turned on by it.
pub fn scrolled(lights: &[Light], steps: i32) -> Vec<(Target, Change)> {
    let lit = lights.iter().filter(|light| light.on && light.reachable);
    lit.filter_map(|light| {
        let now = light.bright?.round();
        let next = (now + steps as f32 * NOTCH).clamp(1.0, 100.0);
        (next != now).then(|| (Some(light.id.clone()), Change::Bright(next)))
    })
    .collect()
}

/// What the bridge says went wrong, which it does with a list.
pub fn error(value: &Value) -> Option<String> {
    let first = value.as_array()?.iter().find_map(|one| one.get("error"))?;
    Some(
        first["description"]
            .as_str()
            .unwrap_or("refused")
            .to_owned(),
    )
}

/// The key the bridge gives once its button was pressed, or `None` while it waits for that.
pub fn paired(text: &str) -> Result<Option<String>, String> {
    let value: Value = json::from_str(text).map_err(|_| "not an answer of a bridge")?;
    if let Some(key) = value[0]["success"]["username"].as_str() {
        return Ok(Some(key.to_owned()));
    }
    if value[0]["error"]["type"] == 101 {
        return Ok(None);
    }
    Err(error(&value).unwrap_or_else(|| "not an answer of a bridge".to_owned()))
}

/// What's sent to make a change. Setting anything turns a light on, as the bridge takes nothing for one that's off.
pub fn body(change: Change) -> String {
    let mut body = Map::new();
    body.insert("on".into(), json!(change != Change::On(false)));
    match change {
        Change::On(_) => {}
        Change::Bright(percent) => {
            let bri = (percent / 100.0 * 254.0).round().clamp(1.0, 254.0);
            body.insert("bri".into(), json!(bri as u8));
        }
        Change::Color(hue, sat) => {
            let (x, y) = point(hue, sat.clamp(0.0, 1.0));
            let short = |number: f32| (f64::from(number) * 10_000.0).round() / 10_000.0;
            body.insert("xy".into(), json!([short(x), short(y)]));
        }
        Change::Temp(mirek) => {
            body.insert("ct".into(), json!(mirek.clamp(MIREK.0, MIREK.1)));
        }
    }
    Value::Object(body).to_string()
}

fn is<'a>(lights: &'a [Light], of: &'a Target) -> impl Iterator<Item = &'a Light> {
    lights
        .iter()
        .filter(move |light| of.as_ref().is_none_or(|id| *id == light.id))
}

/// Whether any of them is on. One that can't be reached says what it last was, which counts for nothing.
pub fn any_on(lights: &[Light], of: &Target) -> bool {
    is(lights, of).any(|light| light.on && light.reachable)
}

/// What switching them does: off if any is on, and else all on, each with the colour and brightness it had.
pub fn toggled(lights: &[Light], of: &Target) -> Change {
    Change::On(!any_on(lights, of))
}

/// Shows a change before the bridge has said it.
pub fn apply(lights: &mut [Light], of: &Target, change: Change) {
    for light in lights {
        if of.as_ref().is_some_and(|id| *id != light.id) {
            continue;
        }
        light.on = change != Change::On(false);
        match change {
            Change::On(_) => {}
            Change::Bright(percent) => light.bright = light.bright.map(|_| percent),
            Change::Color(hue, sat) => {
                if light.color.is_some() {
                    (light.color, light.white) = (Some(reached(hue, sat, light.gamut)), false);
                }
            }
            Change::Temp(mirek) => {
                if light.temp.is_some() {
                    (light.temp, light.white) = (Some(mirek), true);
                }
            }
        }
    }
}

/// Full brightness.
pub fn rgb(hue: f32, sat: f32) -> Rgb {
    let channel = |offset: f32| {
        let at = (offset + hue / 60.0).rem_euclid(6.0);
        let part = 1.0 - sat * at.min(4.0 - at).clamp(0.0, 1.0);
        (part * 255.0).round() as u32
    };
    Rgb(channel(5.0) << 16 | channel(3.0) << 8 | channel(1.0))
}

/// Whether an eye would take them for the same.
fn alike(Rgb(a): Rgb, Rgb(b): Rgb) -> bool {
    [16, 8, 0]
        .iter()
        .all(|shift| (a >> shift & 0xff).abs_diff(b >> shift & 0xff) <= 6)
}

/// A white of so many mirek, roughly.
pub fn white(mirek: u16) -> Rgb {
    let part = f32::from(mirek.clamp(MIREK.0, MIREK.1) - MIREK.0) / f32::from(MIREK.1 - MIREK.0);
    Rgb(0xd6e4ff).mix(Rgb(0xff9b3d), part)
}

impl Light {
    pub fn rgb(&self) -> Rgb {
        match (self.white, self.color, self.temp) {
            (false, Some((hue, sat)), _) => rgb(hue, sat),
            (_, _, Some(mirek)) => white(mirek),
            _ => white(370),
        }
    }
}

/// What the bar shows of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glance {
    /// The average brightness of those that are on, or 0.
    pub percent: u8,
    pub color: Option<Rgb>,
}

pub fn glance(lights: &[Light]) -> Glance {
    let on: Vec<_> = lights
        .iter()
        .filter(|light| light.on && light.reachable)
        .collect();
    let sum: f32 = on.iter().map(|light| light.bright.unwrap_or(100.0)).sum();
    Glance {
        percent: (sum / on.len().max(1) as f32).round() as u8,
        color: on.first().map(|light| light.rgb()),
    }
}

/// What a slider for several of them starts from: the first that's on and has it, or the first that has it.
fn first<T>(lights: &[Light], of: &Target, has: impl Fn(&Light) -> Option<T>) -> Option<T> {
    let on = is(lights, of).filter(|light| light.on).find_map(&has);
    on.or_else(|| is(lights, of).find_map(&has))
}

/// The change a slider at `value` asks for.
pub fn slid(does: &Do, value: f32) -> Option<(Target, Change)> {
    match does {
        Do::Bright(of) => Some((of.clone(), Change::Bright(value.max(1.0)))),
        _ => None,
    }
}

/// The change pointing at a disc asks for.
pub fn pointed(does: &Do, x: f32, y: f32) -> Option<(Target, Change)> {
    match does {
        Do::Wheel(of) => {
            let (hue, sat) = disc::colour((x, y));
            Some((of.clone(), Change::Color(hue, sat)))
        }
        Do::Whites(of) => Some((of.clone(), Change::Temp(mirek_at(y)))),
        _ => None,
    }
}

/// The white of a height on the disc, from -1 at the top to 1 at the bottom.
fn mirek_at(y: f32) -> u16 {
    let part = ((y + 1.0) / 2.0).clamp(0.0, 1.0);
    MIREK.0 + (part * f32::from(MIREK.1 - MIREK.0)).round() as u16
}

fn named(mut part: Part, name: String, role: Role, does: Do) -> Part {
    let does = json::to_string(&does).expect("it's plain data");
    (part.name, part.role, part.act) = (name, role, Some(Host::act(does)));
    part
}

fn round(
    column: &mut Column,
    id: &str,
    rect: Rect,
    sign: Sign,
    plate: Plate,
    name: &str,
    does: Do,
) {
    let role = match does {
        Do::Toggle(_) => Role::Toggle(plate == Plate::Accent),
        _ => Role::Button,
    };
    let part = lay::part(id, rect, Look::Round { sign, plate });
    column.put(named(part, name.to_owned(), role, does));
}

fn words(column: &mut Column, id: &str, rect: Rect, look: Look, said: &str) {
    column.put(Part {
        name: said.to_owned(),
        role: Role::Text,
        ..lay::part(id, rect, look)
    });
}

/// The top of a tile: a switch, what it is, how it is, and what more there is to see.
fn head(
    column: &mut Column,
    id: &str,
    tile: Rect,
    title: &str,
    said: &str,
    on: bool,
    of: &Target,
    sign: Sign,
) {
    let rem = column.rem;
    let side = 2.4 * rem;
    let at = Rect::new(tile.x + PAD * rem, tile.y + PAD * rem, side, side);
    let plate = if on { Plate::Accent } else { Plate::Soft };
    let name = format!("{title}, on or off");
    let toggle = Do::Toggle(of.clone());
    round(
        column,
        &format!("{id} power"),
        at,
        sign,
        plate,
        &name,
        toggle,
    );
    let x = at.end() + 0.7 * rem;
    let width = tile.end() - x - (PAD + 2.0) * rem;
    let line = Rect::new(x, at.y, width, 1.35 * rem);
    words(
        column,
        &format!("{id} name"),
        line,
        lay::bold(title, TITLE * rem, Ink::Text),
        title,
    );
    let under = Rect::new(x, line.bottom(), width, side - line.height);
    words(
        column,
        &format!("{id} state"),
        under,
        lay::text(said, SMALL * rem, Ink::Quiet),
        said,
    );
}

fn state(light: &Light) -> String {
    match (light.reachable, light.on, light.bright) {
        (false, ..) => "Can't be reached".to_owned(),
        (_, false, _) => "Off".to_owned(),
        (_, true, Some(percent)) => format!("On · {}%", percent.round()),
        (_, true, None) => "On".to_owned(),
    }
}

fn counted(lights: &[Light]) -> String {
    let on = lights.iter().filter(|light| light.on && light.reachable);
    format!("{} of {} on", on.count(), lights.len())
}

/// How far in from the edge of a tile its sliders are, and what they're apart by.
const LABEL: f32 = 1.25;

fn slider(column: &mut Column, id: &str, label: &str, look: Look, slide: Slide, does: Do) {
    let rem = column.rem;
    let tile = column.sheet.width - 2.0 * (lay::AROUND + PAD) * rem;
    let x = (lay::AROUND + PAD) * rem;
    let over = Rect::new(x, column.y, tile, LABEL * rem);
    column.put(lay::part(
        &format!("{id} label"),
        over,
        lay::text(label, SMALL * rem, Ink::Quiet),
    ));
    let rect = Rect::new(x, over.bottom() + 0.15 * rem, tile, 1.3 * rem);
    let name = format!("{label}, {}", slide.said);
    let part = lay::part(id, rect, look);
    column.put(named(part, name, Role::Slider(slide), does));
    column.y = rect.bottom() + 0.5 * rem;
}

fn bright(column: &mut Column, lights: &[Light], of: &Target) {
    let Some(percent) = first(lights, of, |light| light.bright) else {
        return;
    };
    let look = Look::Bar {
        off: !any_on(lights, of),
        numbered: true,
    };
    let slide = Slide {
        value: percent,
        end: 100.0,
        step: 2.0,
        page: 10.0,
        said: format!("{}%", percent.round()),
        still: false,
    };
    slider(
        column,
        "hue bright",
        "Brightness",
        look,
        slide,
        Do::Bright(of.clone()),
    );
}

fn swatches(column: &mut Column, lights: &[Light], of: &Target) {
    let color = is(lights, of).any(|light| light.color.is_some());
    let temp = is(lights, of).any(|light| light.temp.is_some());
    let rem = column.rem;
    let fits = |change: &Change| match change {
        Change::Temp(_) => temp,
        _ => color,
    };
    let all: Vec<_> = SWATCHES
        .iter()
        .enumerate()
        .filter(|(_, (_, change))| fits(change))
        .collect();
    if all.is_empty() {
        return;
    }
    let x = (lay::AROUND + PAD) * rem;
    let width = column.sheet.width - 2.0 * x;
    let side = 1.75 * rem;
    // As far apart as all ten would be, so that a few don't spread out.
    let step = (width - side) / (SWATCHES.len() - 1) as f32;
    for (place, (at, (name, change))) in all.into_iter().enumerate() {
        let rect = Rect::new(x + place as f32 * step, column.y, side, side);
        // All of them show it.
        let chosen = is(lights, of).all(|light| match *change {
            Change::Temp(mirek) => light.white && light.temp == Some(mirek),
            Change::Color(hue, sat) => {
                let (hue, sat) = reached(hue, sat, light.gamut);
                !light.white
                    && light
                        .color
                        .is_some_and(|(h, s)| alike(rgb(h, s), rgb(hue, sat)))
            }
            _ => false,
        });
        let rgb = match *change {
            Change::Temp(mirek) => white(mirek),
            Change::Color(hue, sat) => rgb(hue, sat),
            _ => continue,
        };
        let part = lay::part(
            &format!("hue swatch {at}"),
            rect,
            Look::Swatch { rgb, chosen },
        );
        let does = Do::Swatch(of.clone(), at);
        column.put(named(part, (*name).to_owned(), Role::Choice(chosen), does));
    }
    column.y += side + 0.5 * rem;
}

/// A tile around whatever `fill` puts on it.
fn around(column: &mut Column, id: &str, fill: impl FnOnce(&mut Column, Rect)) {
    let rem = column.rem;
    let x = lay::AROUND * rem;
    let top = column.y;
    let at = column.sheet.parts.len();
    let tile = Rect::new(x, top, column.sheet.width - 2.0 * x, 0.0);
    fill(column, tile);
    let height = column.y - top + (PAD - 0.5) * rem;
    let ground = Rect::new(tile.x, tile.y, tile.width, height);
    let ground = lay::part(&format!("{id} tile"), ground, Look::Tile { lit: false });
    column.sheet.parts.insert(at, ground);
    column.y = top;
    column.tile(height, NEAR);
}

fn list(column: &mut Column, lights: &[Light], sign: Sign) {
    let rem = column.rem;
    around(column, "hue all", |column, tile| {
        let said = counted(lights);
        head(
            column,
            "hue all",
            tile,
            "All lights",
            &said,
            any_on(lights, &None),
            &None,
            sign,
        );
        let side = 2.0 * rem;
        let at = Rect::new(
            tile.end() - PAD * rem - side,
            tile.y + (PAD + 0.2) * rem,
            side,
            side,
        );
        round(
            column,
            "hue all more",
            at,
            Sign::Later,
            Plate::Bare,
            "All colors",
            Do::Open(None),
        );
        column.y = tile.y + (PAD + 2.4 + 0.5) * rem;
        bright(column, lights, &None);
        swatches(column, lights, &None);
    });
    column.apart();
    column.heading("Lights");
    for light in lights {
        let id = format!("hue light {}", light.id);
        let of = Some(light.id.clone());
        let tile = column.tile((2.4 + 2.0 * PAD) * rem, NEAR);
        column.put(lay::part(
            &format!("{id} tile"),
            tile,
            Look::Tile { lit: false },
        ));
        let pressed = Rect::new(
            tile.x + 4.0 * rem,
            tile.y,
            tile.width - 4.0 * rem,
            tile.height,
        );
        let name = format!("{}, colors", light.name);
        let open = Host::act(json::to_string(&Do::Open(of.clone())).expect("it's plain data"));
        column.put(lay::press(
            &format!("{id} open"),
            pressed,
            tile,
            rem,
            name,
            Role::Button,
            open,
        ));
        let on = light.on && light.reachable;
        head(column, &id, tile, &light.name, &state(light), on, &of, sign);
        let side = 1.1 * rem;
        let at = Rect::new(
            tile.end() - PAD * rem - side,
            tile.y + (tile.height - side) / 2.0,
            side,
            side,
        );
        let rgb = light.rgb();
        column.put(lay::part(
            &format!("{id} color"),
            at,
            Look::Swatch { rgb, chosen: false },
        ));
    }
}

/// How wide the disc is, by the font size, and the room above and below it, which its knob reaches into.
const DISC: (f32, f32) = (11.0, 0.8);

/// Which of the colours and the whites to show, with a switch between them if there are both.
fn mode(column: &mut Column, lights: &[Light], of: &Target, chosen: Option<bool>) -> Option<bool> {
    let color = is(lights, of).any(|light| light.color.is_some());
    let temp = is(lights, of).any(|light| light.temp.is_some());
    if !(color && temp) {
        return (color || temp).then_some(temp);
    }
    let shown =
        |light: &Light| (light.color.is_some() || light.temp.is_some()).then_some(light.white);
    let white = chosen
        .or_else(|| first(lights, of, shown))
        .unwrap_or_default();
    let rem = column.rem;
    let x = (lay::AROUND + PAD) * rem;
    let width = (column.sheet.width - 2.0 * x - NEAR * rem) / 2.0;
    for (at, (id, label, whites)) in [("color", "Color", false), ("white", "White", true)]
        .into_iter()
        .enumerate()
    {
        let rect = Rect::new(
            x + at as f32 * (width + NEAR * rem),
            column.y,
            width,
            1.9 * rem,
        );
        let lit = (white == whites).then_some(Ink::Accent);
        let look = Look::Button {
            sign: None,
            label: label.into(),
            lit,
        };
        let part = lay::part(&format!("hue mode {id}"), rect, look);
        column.put(named(
            part,
            label.into(),
            Role::Choice(white == whites),
            Do::Mode(whites),
        ));
    }
    column.y += 1.9 * rem;
    Some(white)
}

/// The colour wheel, or the disc of whites.
fn field(column: &mut Column, lights: &[Light], of: &Target, white: bool, x: f32) {
    let (id, label, face, spot, does) = if white {
        let now = first(lights, of, |light| light.temp.filter(|_| light.white));
        let at = now.map(|mirek| {
            let y = f32::from(mirek - MIREK.0) / f32::from(MIREK.1 - MIREK.0) * 2.0 - 1.0;
            let most = (1.0 - y * y).max(0.0).sqrt();
            (x.clamp(-most, most), y)
        });
        let said = now.map_or_else(
            || "Not set".into(),
            |mirek| format!("{} K", 1_000_000 / u32::from(mirek) / 100 * 100),
        );
        let stops = [MIREK.0, (MIREK.0 + MIREK.1) / 2, MIREK.1];
        let face = Disc::Ramp(stops.map(self::white).to_vec());
        (
            "hue whites",
            "White",
            face,
            (at, said),
            Do::Whites(of.clone()),
        )
    } else {
        let now = first(lights, of, |light| light.color.filter(|_| !light.white));
        let at = now.map(|(hue, sat)| disc::of_colour(hue, sat));
        let said = now.map_or_else(
            || "Not set".into(),
            |(hue, sat)| {
                format!(
                    "hue {}°, saturation {}%",
                    hue.round(),
                    (sat * 100.0).round()
                )
            },
        );
        (
            "hue wheel",
            "Color",
            Disc::Wheel,
            (at, said),
            Do::Wheel(of.clone()),
        )
    };
    let rem = column.rem;
    let side = DISC.0 * rem;
    column.y += DISC.1 * rem;
    let rect = Rect::new((column.sheet.width - side) / 2.0, column.y, side, side);
    let (at, said) = spot;
    let name = format!("{label}, {said}");
    let spot = Spot {
        at,
        step: 0.08,
        said,
    };
    column.put(named(
        lay::part(id, rect, Look::Disc(face)),
        name,
        Role::Disc(spot),
        does,
    ));
    column.y = rect.bottom() + DISC.1 * rem;
}

fn detail(column: &mut Column, lights: &[Light], of: &Target, sign: Sign, shown: Shown) {
    let rem = column.rem;
    let light = of.as_ref().and_then(|_| is(lights, of).next());
    let title = light.map_or("All lights", |light| &light.name).to_owned();
    let said = light.map_or_else(|| counted(lights), state);
    let top = column.y;
    let side = 2.0 * rem;
    let back = Rect::new(lay::AROUND * rem, top, side, side);
    round(
        column,
        "hue back",
        back,
        Sign::Earlier,
        Plate::Soft,
        "Back to all lights",
        Do::Back,
    );
    let line = Rect::new(
        back.end() + 0.6 * rem,
        top,
        column.sheet.width - back.end() - 2.0 * rem,
        side,
    );
    words(
        column,
        "hue title",
        line,
        lay::bold("Lights", TITLE * rem, Ink::Text),
        "Lights",
    );
    column.y = top + side + 0.6 * rem;
    around(column, "hue one", |column, tile| {
        head(
            column,
            "hue one",
            tile,
            &title,
            &said,
            any_on(lights, of),
            of,
            sign,
        );
        column.y = tile.y + (PAD + 2.4 + 0.5) * rem;
        if let Some(white) = mode(column, lights, of, shown.white) {
            field(column, lights, of, white, shown.x);
        }
        bright(column, lights, of);
        swatches(column, lights, of);
    });
}

/// `page` is what's shown in full, if that's not the list. `trouble` is why the bridge doesn't answer.
pub fn sheet(
    lights: &[Light],
    page: Option<&Target>,
    trouble: Option<&str>,
    sign: Sign,
    rem: f32,
    shown: Shown,
) -> Sheet {
    let mut column = Column::new(rem);
    // One that has gone leaves the list.
    let page = page.filter(|of| is(lights, of).next().is_some());
    if let Some(trouble) = trouble {
        column.nothing(sign, trouble);
    } else if lights.is_empty() {
        column.nothing(sign, "The bridge has no lights");
    } else if let Some(of) = page {
        detail(&mut column, lights, of, sign, shown);
    } else {
        list(&mut column, lights, sign);
    }
    column.end()
}
