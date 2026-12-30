//! What flyouts have in common in how they're laid out: a column of tiles, with a small heading over those that belong
//! together. Whatever is on a tile is up to the flyout.

use crate::{
    flyout::{Act, Ink, Line, Look, Part, Plate, Role, Sheet, Sign},
    graph::History,
    panel::Rect,
};

/// Lengths by the font size.
const WIDTH: f32 = 26.0;
/// Between the tiles and the edge.
pub const AROUND: f32 = 0.9;
/// Between a tile and the edge of what's on it.
pub const PAD: f32 = 0.8;
const HEADING: f32 = 1.6;
/// Between tiles of the same kind, and before the next heading.
pub const NEAR: f32 = 0.3;
pub const APART: f32 = 0.75;
/// Letters: of what stands out, of the second line, and of numbers that are looked at first.
pub const TITLE: f32 = 1.1;
pub const SMALL: f32 = 0.86;
pub const BIG: f32 = 1.65;

/// A part that's only there to be seen.
pub fn part(id: &str, rect: Rect, look: Look) -> Part {
    Part {
        id: id.into(),
        rect,
        look,
        name: String::new(),
        role: Role::None,
        act: None,
        tip: None,
        of: None,
        slides: false,
    }
}

pub fn text(text: &str, size: f32, ink: Ink) -> Look {
    Look::Text {
        text: text.into(),
        size,
        bold: false,
        ink,
        align: 0.0,
    }
}

pub fn bold(text: &str, size: f32, ink: Ink) -> Look {
    aligned(self::text(text, size, ink), true, 0.0)
}

pub fn aligned(mut look: Look, strong: bool, to: f32) -> Look {
    if let Look::Text { bold, align, .. } = &mut look {
        (*bold, *align) = (strong, to);
    }
    look
}

/// A number that's looked at first, with what it is over it.
pub struct Stat<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub value: &'a str,
    pub ink: Ink,
}

/// Fills a sheet from top to bottom.
pub struct Column {
    pub sheet: Sheet,
    pub rem: f32,
    /// Where the next one goes.
    pub y: f32,
    /// What's left free at the end.
    after: f32,
}

impl Column {
    /// A graph of the last 2 minutes of percentages, the first of `history`.
    pub fn percent(&mut self, id: &str, history: &History, ink: Ink, what: &str) {
        let line = Line {
            points: history.levels(0, 100.0),
            ink,
        };
        self.graph(
            id,
            4.0,
            [("Last 2 minutes", "span"), ("100%", "scale")],
            vec![line],
            false,
            &format!("Graph of {what}"),
        );
    }

    pub fn new(rem: f32) -> Self {
        Self::wide(rem, WIDTH)
    }

    /// With another width, by the font size.
    pub fn wide(rem: f32, width: f32) -> Self {
        Self {
            sheet: Sheet {
                width: (width * rem).round(),
                height: 0.0,
                parts: Vec::new(),
                turned: 0,
                pages: None,
            },
            rem,
            y: AROUND * rem,
            after: 0.0,
        }
    }

    pub fn put(&mut self, part: Part) {
        self.sheet.parts.push(part);
    }

    /// Over tiles that belong together.
    pub fn heading(&mut self, title: &str) {
        let (rem, x) = (self.rem, (AROUND + 0.25) * self.rem);
        let rect = Rect::new(x, self.y, self.sheet.width - 2.0 * x, (HEADING - 0.4) * rem);
        self.put(Part {
            name: title.into(),
            role: Role::Text,
            ..part(title, rect, bold(title, SMALL * rem, Ink::Quiet))
        });
        self.y += HEADING * rem;
    }

    /// The place of a tile of this height, which the next one keeps `gap` away from.
    pub fn tile(&mut self, height: f32, gap: f32) -> Rect {
        let x = AROUND * self.rem;
        let rect = Rect::new(x, self.y, self.sheet.width - 2.0 * x, height);
        (self.y, self.after) = (rect.bottom() + gap * self.rem, gap * self.rem);
        rect
    }

    /// More than that to the next one.
    pub fn apart(&mut self) {
        let more = APART * self.rem - self.after;
        (self.y, self.after) = (self.y + more, APART * self.rem);
    }

    /// Tiles side by side with a big number on each.
    pub fn numbers(&mut self, stats: &[Stat]) {
        let rem = self.rem;
        let whole = self.tile(4.4 * rem, NEAR);
        let between = NEAR * rem;
        let wide = (whole.width - between * (stats.len() as f32 - 1.0)) / stats.len() as f32;
        for (at, stat) in stats.iter().enumerate() {
            let x = whole.x + at as f32 * (wide + between);
            let tile = Rect::new(x, whole.y, wide, whole.height);
            let id = format!("{} tile", stat.id);
            self.put(part(&id, tile, Look::Tile { lit: false }));
            let (x, inside) = (tile.x + PAD * rem, wide - 2.0 * PAD * rem);
            let over = Rect::new(x, tile.y + 0.5 * rem, inside, 1.3 * rem);
            let label = text(stat.label, SMALL * rem, Ink::Quiet);
            self.put(part(&format!("{} label", stat.id), over, label));
            let under = Rect::new(x, over.bottom(), inside, 2.2 * rem);
            self.put(Part {
                name: format!("{}: {}", stat.label, stat.value),
                role: Role::Text,
                ..part(stat.id, under, bold(stat.value, BIG * rem, stat.ink))
            });
        }
    }

    /// One tile of lines, with what it is at the left, over `share` of it, and what it says at the right. Their parts
    /// are `{id} {line} label` and `value`.
    pub fn rows<S: AsRef<str>>(&mut self, id: &str, rows: &[(S, String)], share: f32) {
        const ROW: f32 = 1.6;
        let rem = self.rem;
        let tile = self.tile((ROW * rows.len() as f32 + 1.0) * rem, NEAR);
        self.put(part(&format!("{id} tile"), tile, Look::Tile { lit: false }));
        let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
        let left = (share * wide).round();
        for (at, (label, value)) in rows.iter().enumerate() {
            let label = label.as_ref();
            let y = tile.y + (0.5 + ROW * at as f32) * rem;
            let rect = Rect::new(x, y, left - 0.5 * rem, ROW * rem);
            let look = text(label, SMALL * rem, Ink::Quiet);
            self.put(part(&format!("{id} {at} label"), rect, look));
            let rect = Rect::new(x + left, y, wide - left, ROW * rem);
            let look = aligned(text(value, SMALL * rem, Ink::Text), false, 1.0);
            self.put(Part {
                name: format!("{label}: {value}"),
                role: Role::Text,
                ..part(&format!("{id} {at} value"), rect, look)
            });
        }
    }

    /// A tile with a graph, `high` by the font size, and over it what it spans and what its top is. Their parts are
    /// `{id} {name}` for those two, and `{id} graph`, under `{id} tile`.
    pub fn graph(
        &mut self,
        id: &str,
        high: f32,
        ends: [(&str, &str); 2],
        lines: Vec<Line>,
        mirrored: bool,
        name: &str,
    ) {
        const OVER: f32 = 1.3;
        let rem = self.rem;
        let tile = self.tile((PAD + OVER + high + 0.5) * rem, NEAR);
        self.put(part(&format!("{id} tile"), tile, Look::Tile { lit: false }));
        let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
        let line = Rect::new(x, tile.y + 0.5 * rem, wide, OVER * rem);
        for ((words, of), to) in ends.into_iter().zip([0.0, 1.0]) {
            let look = aligned(text(words, SMALL * rem, Ink::Quiet), false, to);
            self.put(Part {
                name: words.into(),
                role: Role::Text,
                ..part(&format!("{id} {of}"), line, look)
            });
        }
        let rect = Rect::new(x, line.bottom() + 0.3 * rem, wide, high * rem);
        let look = Look::Graph { lines, mirrored };
        self.put(Part {
            name: name.into(),
            role: Role::Text,
            ..part(&format!("{id} graph"), rect, look)
        });
    }

    /// The only thing on it, when there's nothing to show. Words that don't fit in one line come with where the next starts.
    pub fn nothing(&mut self, sign: Sign, words: &str) {
        let rem = self.rem;
        let tile = self.tile(3.6 * rem, NEAR);
        self.put(part("nothing tile", tile, Look::Tile { lit: false }));
        let size = 2.0 * rem;
        let at = Rect::new(tile.x + PAD * rem, tile.y + PAD * rem, size, size);
        let look = Look::Round {
            sign,
            plate: Plate::Soft,
        };
        self.put(part("nothing sign", at, look));
        let x = at.end() + 0.7 * rem;
        let lines: Vec<_> = words.lines().collect();
        let line = 1.35 * rem;
        let top = tile.y + (tile.height - line * lines.len() as f32) / 2.0;
        for (at, words) in lines.into_iter().enumerate() {
            let id = if at == 0 {
                "nothing".into()
            } else {
                format!("nothing {}", at + 1)
            };
            let rect = Rect::new(x, top + at as f32 * line, tile.end() - x, line);
            self.put(Part {
                name: words.into(),
                role: Role::Text,
                ..part(&id, rect, text(words, rem, Ink::Quiet))
            });
        }
    }

    /// All of another sheet under it, as one that belongs together.
    pub fn take(&mut self, sheet: Sheet) {
        let down = self.y - AROUND * self.rem;
        let mut bottom = self.y;
        for mut part in sheet.parts {
            part.rect.y += down;
            bottom = bottom.max(part.whole().bottom());
            self.put(part);
        }
        (self.y, self.after) = (bottom + APART * self.rem, APART * self.rem);
    }

    pub fn end(mut self) -> Sheet {
        self.sheet.height = (self.y - self.after + AROUND * self.rem).ceil();
        self.sheet
    }
}

/// Two sheets side by side, or one under the other if that's wider than `most`. No part may be on both.
pub fn together(mut one: Sheet, two: Sheet, rem: f32, most: f32) -> Sheet {
    // Both have room around them, of which there's too much between them.
    let between = (2.0 * AROUND - 0.6) * rem;
    let wide = one.width - between + two.width;
    let (x, y) = if wide <= most {
        (one.width - between, 0.0)
    } else {
        (0.0, one.height - between)
    };
    (one.width, one.height) = (two.width + x, (two.height + y).max(one.height));
    one.parts.extend(two.parts.into_iter().map(|mut part| {
        (part.rect.x, part.rect.y) = (part.rect.x + x, part.rect.y + y);
        part
    }));
    one
}

/// Lights a tile up while the pointer is on `rect`, a part of it, and does this there.
pub fn press(
    id: &str,
    rect: Rect,
    tile: Rect,
    rem: f32,
    name: String,
    role: Role,
    act: Act,
) -> Part {
    let lights = Rect::new(tile.x - rect.x, tile.y - rect.y, tile.width, tile.height);
    let look = Look::Press {
        lights,
        radius: CORNER * rem,
    };
    Part {
        name,
        role,
        act: Some(act),
        ..part(id, rect, look)
    }
}

/// How round tiles are, and what stands on them.
pub const CORNER: f32 = 1.05;
pub const INNER: f32 = 0.7;
