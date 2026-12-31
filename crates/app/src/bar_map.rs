//! The small picture of the bar in the settings window, whose parts can be picked and dragged.

use crate::{
    pace,
    panel::{Builder, item_icon},
    view::{Leaving, arrive},
};
use quartz_core::{
    hidden::seen,
    panel::{Held, MapPlaces, PART, Rect, RowPlace, map},
    settings::{Arrangement, Item, Settings},
};
use quartz_gfx::{
    color,
    moves::{OPACITY, Sprung, X},
    paint::Icon,
    shapes::Round,
};
use windows::UI::Composition::{CompositionObject, ContainerVisual, SpriteVisual};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

struct Part {
    item: Item,
    root: ContainerVisual,
    x: Sprung,
    y: Sprung,
    /// Under it while it's held, as it can be anywhere then.
    plate: Round,
    /// Whether it's on the bar.
    seen: bool,
    /// In its usual colour, and in that of the page while it's picked, with how much of each is seen.
    icons: [(SpriteVisual, f32); 2],
    /// Over its icon while it stays in the center, with how far to the right that is.
    pin: SpriteVisual,
    pinned: Option<f32>,
}

/// How big the pin is, where it rests over a part, and how far above that it comes from and goes to.
const PIN: f32 = 11.0;
const PIN_Y: f32 = -2.0;
const PIN_UP: f32 = 7.0;

struct Group {
    round: Round,
    /// Shows that it can be dragged.
    line: Round,
    /// What's on it, by which it's known when others come and go beside it.
    items: Vec<Item>,
    /// Whether it's in the hand.
    held: bool,
}

/// What's in the hand.
struct Taken {
    /// None for a group.
    parts: Vec<Item>,
    /// Where its top left was when it was taken, in pixels. It stays there in the hand, which is what moves.
    from: (f32, f32),
    /// How far the hand is from there.
    by: (f32, f32),
}

/// What it shows.
pub struct Look<'a> {
    pub arrangement: &'a Arrangement,
    /// Parts that aren't on it.
    pub hidden: &'a [Item],
    /// Parts that have nothing to show now.
    pub idle: &'a [Item],
    pub picked: Item,
    /// Two that are one piece, in their order.
    pub joined: Option<[Item; 2]>,
    /// What stays in the center.
    pub pinned: Option<Item>,
    /// What's dragged, and where its top left is.
    pub held: Option<(Held, (f32, f32))>,
}

pub struct Map {
    pub root: ContainerVisual,
    wall: Rect,
    /// Holds the groups, under everything else.
    ground: ContainerVisual,
    groups: Vec<Group>,
    /// Over everything. What's held is in it, so that following the pointer is one thing to set, and no animation.
    hand: ContainerVisual,
    taken: Option<Taken>,
    /// Where the first group of each side would go, seen while there's none.
    empty: [Round; 3],
    /// Groups that are fading away.
    pub leaving: Leaving,
    /// Behind two that are one piece, seen while there are such, and whether it's in the hand.
    pill: Round,
    pill_held: bool,
    bead: Round,
    /// How far in the circles are from the places of the parts.
    inset: f32,
    /// Whether that's in the hand, with the group that the picked part is on.
    bead_held: bool,
    parts: Vec<Part>,
}

impl Map {
    pub fn new(
        build: &Builder,
        place: &RowPlace,
        settings: &Settings,
        idle: &[Item],
        picked: Item,
    ) -> Result<Self> {
        let (compositor, theme) = (&build.mover.compositor, build.theme);
        let wall = place.control;
        let root = compositor.CreateContainerVisual()?;
        // Two colours of the theme, as on neosoft's map.
        let paper = compositor.CreateSpriteVisual()?;
        let size = Vector2 {
            X: build.px(wall.width),
            Y: build.px(wall.height),
        };
        paper.SetSize(size)?;
        paper.SetOffset(Vector3 {
            X: build.px(wall.x),
            Y: build.px(wall.y),
            Z: 0.0,
        })?;
        let brush = compositor.CreateLinearGradientBrush()?;
        brush.SetEndPoint(Vector2 { X: 1.0, Y: 0.2 })?;
        for (at, rgb) in [(0.0, theme.volume_start), (1.0, theme.volume_end)] {
            brush
                .ColorStops()?
                .Append(&compositor.CreateColorGradientStopWithOffsetAndColor(
                    at,
                    color(theme.bg.mix(rgb, 0.34), 1.0),
                )?)?;
        }
        paper.SetBrush(&brush)?;
        let corner = Vector2 {
            X: build.px(18.0),
            Y: build.px(18.0),
        };
        paper.SetClip(&compositor.CreateRectangleClipWithSidesAndRadius(
            0.0, 0.0, size.X, size.Y, corner, corner, corner, corner,
        )?)?;
        root.Children()?.InsertAtTop(&paper)?;
        build.text(
            &root,
            place.row.note,
            (12.5, false),
            theme.text,
            (wall.x + wall.width / 2.0, wall.y + 21.0),
            0.5,
        )?;

        let hidden = settings.hidden();
        let places = map(&settings.arrangement, &hidden, wall);
        let ground = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&ground)?;
        let [left, center, right] = places.empty.map(|rect| {
            build.round(
                &ground,
                rect.unwrap_or(places.groups[0]),
                13.0,
                theme.bg,
                0.0,
            )
        });
        let empty = [left?, center?, right?];
        let order = seen(&settings.arrangement, &hidden);
        let groups = places.groups.iter().zip(&order);
        let groups = groups
            .map(|(rect, items)| group(build, &ground, *rect, items))
            .collect::<Result<_>>()?;
        let places = places.parts;
        let inset = quartz_core::panel::inset(&places);
        let side = PART - 2.0 * inset;
        let order = order.concat();
        let at = order.iter().position(|item| *item == picked);
        let joined = settings.joined();
        let pill = pill_of(joined, &order, &places);
        let pill = build.round(
            &root,
            pill.unwrap_or(places[0]),
            99.0,
            pill_shade(build),
            if pill.is_some() { 1.0 } else { 0.0 },
        )?;
        // Some are always there.
        let first = places[at.unwrap_or(0)];
        let bead = build.round(
            &root,
            Rect::new(first.x + inset, first.y + inset, side, side),
            99.0,
            theme.bg.mix(build.tone, 0.3),
            if at.is_some() { 1.0 } else { 0.0 },
        )?;
        let mut parts = Vec::new();
        for item in order.iter().chain(&hidden).copied() {
            let at = order.iter().position(|other| *other == item);
            let place = places[at.unwrap_or(0)];
            let part = compositor.CreateContainerVisual()?;
            part.SetOffset(Vector3 {
                X: build.px(place.x),
                Y: build.px(place.y),
                Z: 0.0,
            })?;
            part.SetOpacity(if at.is_some() { 1.0 } else { 0.0 })?;
            let whole = Rect::new(inset, inset, side, side);
            let plate = build.round(&part, whole, 99.0, theme.bg.mix(theme.text, 0.14), 0.0)?;
            let middle = (PART - 17.0) / 2.0;
            let icon = |rgb| build.icon(&part, item_icon(item), (middle, middle), 17.0, rgb);
            let icons = [
                (icon(theme.bg.mix(theme.text, 0.66))?, 1.0),
                (icon(build.tone)?, 1.0),
            ];
            // Already there, as it isn't news when the map is made.
            let pinned = pin_on(settings.pinned(), joined, &order, &places)
                .filter(|(on, _)| *on == item)
                .map(|(_, across)| across);
            let at_x = (PART - PIN) / 2.0 + pinned.unwrap_or(0.0);
            let at_y = PIN_Y - if pinned.is_some() { 0.0 } else { PIN_UP };
            let pin = build.icon(&part, Icon::Pin, (at_x, at_y), PIN, theme.text)?;
            pin.SetOpacity(if pinned.is_some() { 1.0 } else { 0.0 })?;
            root.Children()?.InsertAtTop(&part)?;
            let x = Sprung::new(part.cast()?, X, build.px(place.x), build.mover)?;
            let y = h!("Offset.Y");
            let y = Sprung::new(part.cast()?, y, build.px(place.y), build.mover)?;
            parts.push(Part {
                item,
                root: part,
                x,
                y,
                plate,
                seen: at.is_some(),
                icons,
                pin,
                pinned,
            });
        }
        let hand = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&hand)?;
        let mut map = Self {
            root,
            wall,
            ground,
            groups,
            hand,
            taken: None,
            empty,
            leaving: Leaving::default(),
            pill,
            pill_held: false,
            bead,
            inset,
            bead_held: false,
            parts,
        };
        let look = Look {
            arrangement: &settings.arrangement,
            hidden: &hidden,
            idle,
            picked,
            joined,
            pinned: settings.pinned(),
            held: None,
        };
        map.show(build, &look)?;
        Ok(map)
    }

    /// The parts it shows, with where they are or are going, from the left.
    pub fn parts(&self) -> Vec<(Item, f32)> {
        let all = self.parts.iter().filter(|part| part.seen);
        let mut all: Vec<_> = all.map(|part| (part.item, part.x.target())).collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        all
    }

    /// The part the pin is drawn on.
    pub fn pinned(&self) -> Option<Item> {
        let mut parts = self.parts.iter();
        parts
            .find(|part| part.seen && part.pinned.is_some())
            .map(|part| part.item)
    }

    /// Where each group is, or is going.
    pub fn groups(&self) -> Vec<f32> {
        let by = self.taken.as_ref().map_or(0.0, |taken| taken.by.0);
        let groups = self.groups.iter();
        groups
            .map(|group| group.round.x() + if group.held { by } else { 0.0 })
            .collect()
    }

    /// Where the pill behind two that are joined is and how wide, or is going, while it's seen.
    pub fn pill(&self) -> Option<(f32, f32)> {
        let by = self.taken.as_ref().filter(|_| self.pill_held);
        let x = self.pill.x() + by.map_or(0.0, |taken| taken.by.0);
        self.pill.is_seen().then(|| (x, self.pill.wide()))
    }

    /// Where the part is that's in the hand, or the first of two.
    #[cfg(test)]
    pub fn part_held(&self) -> Option<(Item, (f32, f32))> {
        let Taken { parts, from, by } = self.taken.as_ref()?;
        Some((*parts.first()?, (from.0 + by.0, from.1 + by.1)))
    }

    /// Moves only what's held, whose top left goes here.
    pub fn carry(&mut self, build: &Builder, (x, y): (f32, f32)) -> Result<()> {
        let Some(taken) = &mut self.taken else {
            return Ok(());
        };
        let y = build.px(y) - taken.from.1;
        taken.by = (
            build.px(x) - taken.from.0,
            // Groups only go to and fro.
            if taken.parts.is_empty() { 0.0 } else { y },
        );
        pace::held(taken.from.0 + taken.by.0);
        self.hand.SetOffset(Vector3 {
            X: taken.by.0,
            Y: taken.by.1,
            Z: 0.0,
        })
    }

    pub fn show(&mut self, build: &Builder, look: &Look) -> Result<()> {
        let Look { picked, held, .. } = *look;
        let mover = build.mover;
        let places = map(look.arrangement, look.hidden, self.wall);
        let order = seen(look.arrangement, look.hidden);
        let moving = match held {
            Some((Held::Part(item), _)) => vec![item],
            Some((Held::Pair(pair), _)) => pair.to_vec(),
            _ => Vec::new(),
        };
        self.regroup(build, &order, &places.groups, &moving)?;
        match held {
            None => self.put_down(build)?,
            Some((held, at)) => {
                if self.taken.is_none() {
                    self.take(build, held, at, &places, look)?;
                }
                self.carry(build, at)?;
            }
        }

        // In the hand it stays where it was taken.
        if !self.pill_held {
            let rect = pill_of(look.joined, &order.concat(), &places.parts);
            if let Some(rect) = rect {
                let now = !self.pill.is_seen();
                self.pill.slide(build.px(rect.x), now, mover)?;
                self.pill.stretch(build.px(rect.width), mover)?;
            }
            let alpha = if rect.is_some() { 1.0 } else { 0.0 };
            self.pill.paint(color(pill_shade(build), alpha), mover)?;
        }
        let pin = pin_on(look.pinned, look.joined, &order.concat(), &places.parts);
        for part in &mut self.parts {
            let now = pin
                .filter(|(on, _)| *on == part.item)
                .map(|(_, across)| across);
            if now == part.pinned {
                continue;
            }
            let pin: CompositionObject = part.pin.cast()?;
            let x = build.px((PART - PIN) / 2.0 + now.unwrap_or(0.0)).round();
            match (part.pinned, now) {
                // It only moves over, as two came together or apart.
                (Some(_), Some(_)) => mover.ease(&pin, X, x, 0.2)?,
                _ => {
                    let on = now.is_some();
                    if on {
                        let offset = part.pin.Offset()?;
                        part.pin.SetOffset(Vector3 { X: x, ..offset })?;
                    }
                    let y = build.px(PIN_Y - if on { 0.0 } else { PIN_UP });
                    mover.ease(&pin, h!("Offset.Y"), y, 0.25)?;
                    mover.ease(&pin, OPACITY, if on { 1.0 } else { 0.0 }, 0.2)?;
                }
            }
            part.pinned = now;
        }
        let mut parts = places.parts.into_iter();
        // Where each part goes.
        let mut spots = Vec::new();
        for (group, (items, rect)) in self.groups.iter_mut().zip(order.iter().zip(places.groups)) {
            if !group.held {
                let line = line_of(rect);
                for (round, rect) in [(&mut group.round, rect), (&mut group.line, line)] {
                    round.slide(build.px(rect.x), false, mover)?;
                    round.stretch(build.px(rect.width), mover)?;
                }
            }
            let shade = color(build.theme.text, if group.held { 0.6 } else { 0.25 });
            group.line.paint(shade, mover)?;
            spots.extend(
                items
                    .iter()
                    .zip(&mut parts)
                    .map(|(item, place)| (*item, place, group.held)),
            );
        }
        for part in &mut self.parts {
            let taken = self.taken.as_ref();
            let taken = taken.is_some_and(|taken| taken.parts.contains(&part.item));
            let spot = spots.iter().find(|(item, ..)| *item == part.item);
            let on = part.item == picked;
            let shade = build.theme.bg.mix(build.theme.text, 0.14);
            // Two in the hand have the pill under them.
            let plate = color(shade, if taken && !self.pill_held { 1.0 } else { 0.0 });
            part.plate.paint(plate, mover)?;
            // One in the hand stays where it was taken, and everything else makes room.
            if let Some((_, place, false)) = spot
                && !taken
            {
                for (spring, to) in [(&mut part.x, place.x), (&mut part.y, place.y)] {
                    if part.seen {
                        spring.go(build.px(to), mover)?;
                    } else {
                        spring.jump(build.px(to), mover)?;
                    }
                }
            }
            if on {
                if let Some((_, place, false)) = spot {
                    let now = !self.bead.is_seen();
                    self.bead
                        .slide(build.px(place.x + self.inset), now, mover)?;
                }
                let there = spot.is_some() && !taken;
                let shade = build.theme.bg.mix(build.tone, 0.3);
                let shade = color(shade, if there { 1.0 } else { 0.0 });
                self.bead.paint(shade, mover)?;
            }
            let usual = match (on, look.idle.contains(&part.item)) {
                (true, _) => 0.0,
                (false, true) => 0.4,
                (false, false) => 1.0,
            };
            let picked = if on { 1.0 } else { 0.0 };
            for ((icon, now), to) in part.icons.iter_mut().zip([usual, picked]) {
                if *now != to {
                    *now = to;
                    mover.ease(&icon.cast()?, OPACITY, to, 0.15)?;
                }
            }
            let seen = taken || spot.is_some();
            if seen != part.seen {
                part.seen = seen;
                let to = if seen { 1.0 } else { 0.0 };
                mover.ease(&part.root.cast()?, OPACITY, to, 0.15)?;
            }
        }
        for (round, rect) in self.empty.iter_mut().zip(places.empty) {
            let was_there = round.is_seen();
            if let Some(rect) = rect {
                round.slide(build.px(rect.x), !was_there, mover)?;
                round.stretch(build.px(rect.width), mover)?;
            }
            let alpha = if rect.is_some() { 0.28 } else { 0.0 };
            round.paint(color(build.theme.bg, alpha), mover)?;
        }
        Ok(())
    }

    /// Has a group for each of these. One stays the same as long as something stays on it that isn't `moving`.
    fn regroup(
        &mut self,
        build: &Builder,
        order: &[Vec<Item>],
        rects: &[Rect],
        moving: &[Item],
    ) -> Result<()> {
        let mover = build.mover;
        let mut before: Vec<_> = self.groups.drain(..).map(Some).collect();
        let mut now: Vec<Option<Group>> = order.iter().map(|_| None).collect();
        for by_moving in [false, true] {
            for (group, items) in now.iter_mut().zip(order).filter(|(now, _)| now.is_none()) {
                let mut known = items.iter();
                let known = known.find_map(|item| {
                    let there = |group: &Option<Group>| {
                        let there = group.as_ref();
                        there.is_some_and(|group| group.items.contains(item))
                    };
                    let counts = moving.contains(item) == by_moving;
                    counts.then(|| before.iter().position(there))?
                });
                *group = known.and_then(|at| before[at].take());
            }
        }
        for gone in before.into_iter().flatten() {
            let from = if gone.held { &self.hand } else { &self.ground };
            for round in [gone.round, gone.line] {
                self.leaving.add(from, round.visual.cast()?, mover)?;
            }
        }
        for ((there, items), rect) in now.into_iter().zip(order).zip(rects) {
            let new = there.is_none();
            let mut there = match there {
                Some(there) => there,
                None => group(build, &self.ground, *rect, items)?,
            };
            if new {
                arrive(&there.round.visual.cast()?, mover)?;
                arrive(&there.line.visual.cast()?, mover)?;
            }
            there.items.clone_from(items);
            self.groups.push(there);
        }
        Ok(())
    }

    /// Takes something over everything else, with what's on it, so that its top left is here.
    fn take(
        &mut self,
        build: &Builder,
        held: Held,
        (x, y): (f32, f32),
        places: &MapPlaces,
        look: &Look,
    ) -> Result<()> {
        let mover = build.mover;
        let (all, hand) = (self.root.Children()?, self.hand.Children()?);
        let lift = |part: &mut Part, x: f32, y: f32| {
            part.x.jump(build.px(x), mover)?;
            part.y.jump(build.px(y), mover)?;
            all.Remove(&part.root)?;
            hand.InsertAtTop(&part.root)
        };
        let mut lift_pill = |x: f32| {
            self.pill_held = true;
            self.pill.slide(build.px(x), true, mover)?;
            all.Remove(&self.pill.visual)?;
            hand.InsertAtTop(&self.pill.visual)
        };
        let parts = match held {
            Held::Part(item) => {
                if let Some(part) = self.parts.iter_mut().find(|part| part.item == item) {
                    lift(part, x, y)?;
                }
                vec![item]
            }
            Held::Pair(pair) => {
                let items = seen(look.arrangement, look.hidden).concat();
                let first = items.iter().position(|item| *item == pair[0]);
                let first = first.unwrap_or_default();
                let apart = places.parts[first + 1].x - places.parts[first].x;
                lift_pill(x)?;
                for (item, x) in pair.into_iter().zip([x, x + apart]) {
                    if let Some(part) = self.parts.iter_mut().find(|part| part.item == item) {
                        lift(part, x, y)?;
                    }
                }
                pair.to_vec()
            }
            Held::Group(number) => {
                let (group, rect) = (&mut self.groups[number], places.groups[number]);
                let by = x - rect.x;
                let line = line_of(rect);
                group.held = true;
                for (round, x) in [(&mut group.round, rect.x), (&mut group.line, line.x)] {
                    round.slide(build.px(x + by), true, mover)?;
                    self.ground.Children()?.Remove(&round.visual)?;
                    hand.InsertAtTop(&round.visual)?;
                }
                let items = seen(look.arrangement, look.hidden).concat();
                let joined = look.joined.filter(|pair| group.items.contains(&pair[0]));
                if let Some(rect) = pill_of(joined, &items, &places.parts) {
                    lift_pill(rect.x + by)?;
                }
                let at = |item: Item| {
                    let at = items.iter().position(|other| *other == item);
                    at.map(|at| places.parts[at])
                };
                for part in &mut self.parts {
                    let place = at(part.item).filter(|_| group.items.contains(&part.item));
                    let Some(place) = place else { continue };
                    lift(part, place.x + by, place.y)?;
                    if part.item == look.picked {
                        self.bead_held = true;
                        self.bead
                            .slide(build.px(place.x + by + self.inset), true, mover)?;
                    }
                }
                if self.bead_held {
                    all.Remove(&self.bead.visual)?;
                    let under = if self.pill_held {
                        &self.pill.visual
                    } else {
                        &self.groups[number].line.visual
                    };
                    hand.InsertAbove(&self.bead.visual, under)?;
                }
                Vec::new()
            }
        };
        self.taken = Some(Taken {
            parts,
            from: (build.px(x), build.px(y)),
            by: (0.0, 0.0),
        });
        Ok(())
    }

    /// Lets go of what's held, right where it is.
    fn put_down(&mut self, build: &Builder) -> Result<()> {
        let mover = build.mover;
        let Some(taken) = self.taken.take() else {
            return Ok(());
        };
        let (all, hand) = (self.root.Children()?, self.hand.Children()?);
        let (x, y) = taken.by;
        let held = self.groups.iter_mut().filter(|group| group.held);
        let mut items = taken.parts;
        for group in held {
            group.held = false;
            items.extend(&group.items);
            for round in [&mut group.round, &mut group.line] {
                round.slide(round.x() + x, true, mover)?;
                hand.Remove(&round.visual)?;
                self.ground.Children()?.InsertAtTop(&round.visual)?;
            }
        }
        if std::mem::take(&mut self.pill_held) {
            self.pill.slide(self.pill.x() + x, true, mover)?;
            hand.Remove(&self.pill.visual)?;
            all.InsertAbove(&self.pill.visual, &self.ground)?;
        }
        if std::mem::take(&mut self.bead_held) {
            self.bead.slide(self.bead.x() + x, true, mover)?;
            hand.Remove(&self.bead.visual)?;
            all.InsertAbove(&self.bead.visual, &self.pill.visual)?;
        }
        for part in self
            .parts
            .iter_mut()
            .filter(|part| items.contains(&part.item))
        {
            part.x.jump(part.x.target() + x, mover)?;
            part.y.jump(part.y.target() + y, mover)?;
            hand.Remove(&part.root)?;
            all.InsertBelow(&part.root, &self.hand)?;
        }
        Ok(())
    }
}

/// Which part the pin goes on, and how far right of its middle: between two that are joined, as they're pinned as one.
fn pin_on(
    pinned: Option<Item>,
    joined: Option<[Item; 2]>,
    order: &[Item],
    places: &[Rect],
) -> Option<(Item, f32)> {
    let pinned = pinned?;
    let at = |item: Item| order.iter().position(|other| *other == item);
    if let Some([first, second]) = joined.filter(|pair| pair.contains(&pinned))
        && let (Some(one), Some(other)) = (at(first), at(second))
    {
        return Some((first, (places[other].x - places[one].x) / 2.0));
    }
    at(pinned).map(|_| (pinned, 0.0))
}

/// Where the pill goes behind two that are joined, from the first to the end of the second.
fn pill_of(joined: Option<[Item; 2]>, order: &[Item], places: &[Rect]) -> Option<Rect> {
    let [first, second] = joined?.map(|item| order.iter().position(|other| *other == item));
    let (first, second) = (places[first?], places[second?]);
    Some(Rect::new(
        first.x,
        first.y,
        second.end() - first.x,
        first.height,
    ))
}

fn pill_shade(build: &Builder) -> quartz_core::color::Rgb {
    build.theme.bg.mix(build.theme.text, 0.14)
}

/// The line at the end of a group.
fn line_of(group: Rect) -> Rect {
    let width = (group.width - 12.0).clamp(6.0, 22.0);
    let x = group.x + (group.width - width) / 2.0;
    Rect::new(x, group.bottom() - 8.0, width, 3.0)
}

fn group(build: &Builder, ground: &ContainerVisual, rect: Rect, items: &[Item]) -> Result<Group> {
    Ok(Group {
        round: build.round(ground, rect, 13.0, build.theme.bg, 1.0)?,
        line: build.round(ground, line_of(rect), 99.0, build.theme.text, 0.25)?,
        items: items.to_vec(),
        held: false,
    })
}
