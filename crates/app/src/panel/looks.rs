//! Own colours, the font, and the lines of text on the settings window.

use super::*;
use quartz_core::{
    colors::{self, NAMES, Value as Written},
    form::Lines,
    panel::{FIELD as TALL, LINE},
};
use windows::UI::Composition::{
    CompositionLinearGradientBrush, CompositionRoundedRectangleGeometry,
};

/// As many letters as a line of text has room for.
const WIDE: usize = 84;
const MARK: f32 = 14.0;

/// Text in lines that fit, with the ones after the first indented.
fn wrapped(text: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("there's one");
        let room = WIDE.saturating_sub(line.chars().count() + 1);
        if line.trim().is_empty() {
            line.push_str(word);
        } else if word.chars().count() <= room {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(format!("    {word}"));
        }
    }
    lines
}

/// What the button that shows the fonts is, among them.
pub(super) const LIST: &str = "list";

impl Shown {
    pub(super) fn is_glass(&self) -> bool {
        let settings = &self.settings;
        settings.skin == Skin::Glass && settings.glass.backdrop == Backdrop::Live
    }

    /// What's over the glass: the tint of the bar, however little that is.
    pub(super) fn ground(&self) -> windows::UI::Color {
        let tint = self.settings.glass.tint;
        color(self.theme().bg, if self.is_glass() { tint } else { 1.0 })
    }

    /// The colours of the window: those of the main bar.
    pub(super) fn theme(&self) -> Theme {
        self.settings.theme_over(self.light)
    }

    /// The grey that what's behind the glass is held to for the window's texts to be read, and whether that's from above.
    /// The same at any tint.
    pub(super) fn cap(&self) -> Option<(u8, bool)> {
        let theme = self.theme();
        self.is_glass()
            .then(|| (quartz_core::color::cap(&theme), theme.is_dark()))
    }

    /// What's picked and unfolded stays as it was.
    pub(super) fn keep(&mut self, before: &Shown) {
        (self.color, self.hsl, self.unfolded) = (before.color, before.hsl, before.unfolded);
        self.sync();
    }

    /// The picked colour, as it's set or as the theme has it.
    fn picked_color(&self) -> Option<(Rgb, f32)> {
        let one = &NAMES[self.color?];
        let drawn = one.of(&self.theme());
        Some(match self.own_color(one.name).and_then(colors::parse) {
            Some(Written::Rgb(rgb, alpha)) => (rgb, alpha.unwrap_or(drawn.1)),
            _ => drawn,
        })
    }

    /// What was changed here is of the theme that's seen, which by what's behind may be the other side of the one picked.
    fn own_color(&self, name: &str) -> Option<&str> {
        let own = self.settings.theme.colors.get(self.theme().name)?;
        own.get(name).map(String::as_str)
    }

    /// Whether the picked colour was changed on that theme.
    pub(super) fn is_own(&self) -> bool {
        let name = self.color.map(|at| NAMES[at].name);
        name.is_some_and(|name| self.own_color(name).is_some())
    }

    /// Changes a colour of the theme that's seen, or with `Null` gives it the theme's own again.
    fn recolor(&self, one: &'static colors::Named, value: Value) -> Option<Ask> {
        let seen = self.theme().name;
        if value.is_null() && self.own_color(one.name).is_none() {
            return None;
        }
        if seen == self.settings.theme.preset {
            return Some(Ask::Set(one.path, value));
        }
        let mut all = self.settings.theme.colors.clone();
        let own = all.entry(seen.to_owned()).or_default();
        match value.as_str() {
            Some(text) => _ = own.insert(one.name.to_owned(), text.to_owned()),
            None => _ = own.remove(one.name),
        }
        all.retain(|_, own| !own.is_empty());
        Some(Ask::Set("theme.colors", json!(all)))
    }

    /// The field and the lightness follow the colour, but keep what a grey can't say.
    pub(super) fn sync(&mut self) {
        let Some((rgb, _)) = self.picked_color() else {
            return;
        };
        let [hue, saturation, lightness] = self.hsl;
        if colors::from_hsl(hue, saturation, lightness) != rgb {
            let (hue, saturation, lightness) = colors::to_hsl(rgb);
            self.hsl = [hue, saturation, lightness];
        }
    }

    /// The value of a setting, or of something only the window has.
    pub(super) fn read(&self, path: &str) -> Value {
        let name = self.color.map(|at| NAMES[at].name);
        match path {
            "theme.colors" => json!(name.unwrap_or_default()),
            "colour.light" => json!((self.hsl[2] * 100.0).round()),
            "colour.field" => json!(self.hsl),
            "colour.hex" => match name.and_then(|name| self.own_color(name)) {
                Some(own) if matches!(colors::parse(own), Some(Written::Like(..))) => json!(own),
                _ => json!(
                    self.picked_color()
                        .map_or(String::new(), |(rgb, _)| colors::hex(rgb))
                ),
            },
            "colour.refs" => {
                let own = name.and_then(|name| self.own_color(name));
                match own.and_then(colors::parse) {
                    Some(Written::Like(other, _)) => json!(other),
                    _ => json!(""),
                }
            }
            _ => form::value(&self.settings, path),
        }
    }

    pub(super) fn lines(&self, kind: Lines) -> Vec<(String, bool)> {
        let lines: Vec<(String, bool)> = match kind {
            Lines::Mistakes => self
                .mistakes
                .iter()
                .map(|one| (one.clone(), true))
                .collect(),
            Lines::Import => self.import.clone(),
            Lines::Update => self.update.clone(),
        };
        let wrap =
            |(text, warn): (String, bool)| wrapped(&text).into_iter().map(move |line| (line, warn));
        lines.into_iter().flat_map(wrap).collect()
    }

    /// What the controls here offer.
    pub(super) fn looks_offered(&self, control: &Control) -> Vec<(String, String)> {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        match control {
            Control::Colors => NAMES.iter().map(|one| pair(one.name, one.label)).collect(),
            Control::Field if self.color.is_some() => vec![pair("field", "Hue and saturation")],
            Control::Refs => {
                let picked = self.color;
                let others = NAMES.iter().enumerate();
                let others = others.filter(|(at, _)| Some(*at) != picked);
                others.map(|(_, one)| pair(one.name, one.label)).collect()
            }
            Control::Fonts => {
                let current = &self.settings.theme.font_family;
                let name = if current.is_empty() {
                    "Figtree"
                } else {
                    current
                };
                let button = pair(LIST, name);
                if !self.unfolded {
                    return vec![button];
                }
                let installed = self.fonts.iter().map(|name| pair(name, name));
                [button, pair("", "Figtree")]
                    .into_iter()
                    .chain(installed.filter(|(name, _)| name != "Figtree"))
                    .collect()
            }
            Control::Lines(kind) => {
                let lines = self.lines(*kind).into_iter().enumerate();
                lines
                    .map(|(at, (text, _))| (at.to_string(), text))
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

impl Panel {
    /// Something about the window itself changed, so it's shown again, and what belongs to it scrolled into view.
    fn show_looks(&mut self, change: impl FnOnce(&mut Shown)) -> Result<()> {
        let mut next = self.shown.clone();
        change(&mut next);
        next.sync();
        if next == self.shown {
            return Ok(());
        }
        self.follow_shown(next)
    }

    fn reveal_row(&mut self, path: &str) -> Result<()> {
        let rows = self.page.layout.rows.iter();
        let Some(rect) = rows
            .clone()
            .find(|row| row.row.path == path)
            .map(|row| row.control)
        else {
            return Ok(());
        };
        self.scroll_to(self.page.layout.reveal(rect, self.scroll(), self.tall))
    }

    /// Turns what was asked of the controls here into settings. `Err` is for what's none of theirs.
    pub(super) fn look_asked(&mut self, ask: Ask) -> Result<std::result::Result<Option<Ask>, Ask>> {
        let set = |path, value| Ok(Ok(Some(Ask::Set(path, value))));
        let done = Ok(Ok(None));
        let recolor = |shown: &Shown, one, value| Ok(Ok(shown.recolor(one, value)));
        let picked = self.shown.color.map(|at| &NAMES[at]);
        match ask {
            Ask::Do(Action::ResetTheme) => {
                let mut all = self.shown.settings.theme.colors.clone();
                match all.remove(self.shown.theme().name) {
                    Some(_) => set("theme.colors", json!(all)),
                    None => done,
                }
            }
            Ask::Set("theme.colors", value) => {
                let at = NAMES.iter().position(|one| value == one.name);
                let open = at.filter(|at| self.shown.color != Some(*at));
                self.show_looks(|shown| shown.color = open)?;
                if open.is_some() {
                    self.reveal_row("colour.hex")?;
                }
                done
            }
            Ask::Set("theme.fontFamily", value) => {
                let name = text_of(&value);
                if name == LIST {
                    self.show_looks(|shown| shown.unfolded = !shown.unfolded)?;
                    return done;
                }
                self.show_looks(|shown| shown.unfolded = false)?;
                if name == self.shown.settings.theme.font_family {
                    return done;
                }
                set("theme.fontFamily", json!(name))
            }
            Ask::Set(path, value) if path.starts_with("colour.") => {
                let Some(one) = picked else { return done };
                let alpha = self.shown.picked_color().map_or(1.0, |(_, alpha)| alpha);
                let written = |rgb: Rgb| {
                    let mut hex = colors::hex(rgb);
                    if alpha < 1.0 {
                        hex += &format!("{:02x}", (alpha * 255.0).round() as u8);
                    }
                    json!(hex)
                };
                let mut hsl = self.shown.hsl;
                match path {
                    "colour.light" => hsl[2] = value.as_f64().unwrap_or_default() as f32 / 100.0,
                    "colour.field" => {
                        let part = |at: usize| value[at].as_f64().unwrap_or_default() as f32;
                        (hsl[0], hsl[1]) = (part(0), part(1));
                    }
                    _ => {
                        let text = text_of(&value).trim().to_owned();
                        return match colors::parse(&text) {
                            _ if text.is_empty() => recolor(&self.shown, one, Value::Null),
                            Some(Written::Like(name, None)) if colors::named(&name).is_some() => {
                                recolor(&self.shown, one, json!(format!("var(--{name})")))
                            }
                            _ => recolor(&self.shown, one, json!(text)),
                        };
                    }
                }
                let rgb = colors::from_hsl(hsl[0], hsl[1], hsl[2]);
                self.shown.hsl = hsl;
                self.follow_all()?;
                if self.shown.picked_color().is_some_and(|(now, _)| now == rgb) {
                    return done;
                }
                recolor(&self.shown, one, written(rgb))
            }
            other => Ok(Err(other)),
        }
    }

    /// The field with the pointer at this place in the window.
    pub(super) fn ask_field(&self, x: f32, y: f32) -> Option<Ask> {
        let rows = self.page.layout.rows.iter();
        let place = rows.clone().find(|row| row.row.control == Control::Field)?;
        let rect = place.control;
        let hue = ((x - rect.x) / rect.width).clamp(0.0, 1.0) * 359.0;
        let saturation =
            1.0 - ((y - HEADER + self.scroll() - rect.y) / rect.height).clamp(0.0, 1.0);
        Some(Ask::Set("colour.field", json!([hue, saturation])))
    }

    /// Whether this is something the pointer drags a colour on.
    pub(super) fn picks_colour(&self, target: Option<Target>) -> bool {
        let (Some(Target::Row(row)) | Some(Target::Option(row, _))) = target else {
            return false;
        };
        let row = self.page.layout.rows.get(row);
        row.is_some_and(|place| ["colour.field", "colour.light"].contains(&place.row.path))
    }

    /// The arrow keys on the field.
    pub(super) fn field_key(&self, (right, up): (i32, i32)) -> Option<Ask> {
        let [hue, saturation, _] = self.shown.hsl;
        let hue = (hue + 5.0 * right as f32).rem_euclid(360.0);
        let saturation = (saturation + 0.05 * up as f32).clamp(0.0, 1.0);
        Some(Ask::Set("colour.field", json!([hue, saturation])))
    }

    pub(super) fn on_field(&self) -> bool {
        matches!(self.focus, Some(Target::Row(row)) if self.page.layout.rows[row].row.control == Control::Field)
    }
}

fn mark_at(rect: Rect, [hue, saturation, _]: [f32; 3]) -> (f32, f32) {
    (
        rect.x + hue / 359.0 * rect.width - MARK / 2.0,
        rect.y + (1.0 - saturation) * rect.height - MARK / 2.0,
    )
}

impl Builder<'_> {
    pub(super) fn swatches(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        shown: &Shown,
    ) -> Result<Widget> {
        let theme = &self.theme;
        for (at, (tile, one)) in place.options.iter().zip(&NAMES).enumerate() {
            self.round(body, *tile, 10.0, theme.text, 0.06)?;
            let (rgb, alpha) = one.of(theme);
            let dot = Rect::new(tile.x + 8.0, tile.y + 8.0, 16.0, 16.0);
            // A line around it, or a colour like the card's wouldn't be seen.
            self.round(
                body,
                Rect::new(dot.x - 1.0, dot.y - 1.0, 18.0, 18.0),
                9.0,
                theme.text,
                0.4,
            )?;
            self.round(body, dot, 8.0, theme.bg, 1.0)?;
            self.round(body, dot, 8.0, rgb, alpha)?;
            let own = shown.own_color(one.name).is_some();
            let room = tile.width - 32.0 - if own { 14.0 } else { 6.0 };
            let label = self.fit(one.label, (SMALL, own), room)?;
            let middle = tile.y + tile.height / 2.0;
            self.text(
                body,
                &label,
                (SMALL, own),
                theme.text,
                (tile.x + 31.0, middle),
                0.0,
            )?;
            if own {
                let changed = Rect::new(tile.end() - 11.0, middle - 3.0, 6.0, 6.0);
                self.round(body, changed, 3.0, self.tone, 1.0)?;
            }
            if shown.color == Some(at) {
                self.outline(body, *tile, 1.0, 10.0, self.tone)?;
            }
        }
        Ok(Widget::Button)
    }

    pub(super) fn refs(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        shown: &Shown,
    ) -> Result<Widget> {
        let theme = &self.theme;
        let chosen = shown.read(place.row.path);
        for (tile, (name, _)) in place
            .options
            .iter()
            .zip(shown.looks_offered(&Control::Refs))
        {
            let Some(one) = colors::named(&name) else {
                continue;
            };
            self.round(body, *tile, 8.0, theme.text, 0.06)?;
            let (rgb, alpha) = one.of(theme);
            let dot = Rect::new(tile.x + tile.width / 2.0 - 8.0, tile.y + 5.0, 16.0, 16.0);
            self.round(
                body,
                Rect::new(dot.x - 1.0, dot.y - 1.0, 18.0, 18.0),
                9.0,
                theme.text,
                0.4,
            )?;
            self.round(body, dot, 8.0, theme.bg, 1.0)?;
            self.round(body, dot, 8.0, rgb, alpha)?;
            if chosen == name {
                self.outline(body, *tile, 1.0, 8.0, self.tone)?;
            }
        }
        Ok(Widget::Button)
    }

    pub(super) fn fonts(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        shown: &Shown,
    ) -> Result<Widget> {
        let theme = &self.theme;
        let current = &shown.settings.theme.font_family;
        let offered = shown.looks_offered(&Control::Fonts).into_iter();
        for (index, (tile, (value, name))) in place.options.iter().zip(offered).enumerate() {
            let is_button = index == 0;
            let value = if is_button { current.clone() } else { value };
            let on = value == *current && !is_button;
            let (rgb, alpha) = if on {
                (self.tone, 1.0)
            } else {
                (theme.text, 0.08)
            };
            let radius = if is_button { 12.0 } else { 10.0 };
            self.round(body, *tile, radius, rgb, alpha)?;
            let mut at = (tile.x + tile.width / 2.0, tile.y + tile.height / 2.0);
            let rgb = if on { theme.bg } else { theme.text };
            let mut room = tile.width - 16.0;
            if is_button {
                let place = (tile.end() - 25.0, at.1 - 7.0);
                self.icon(body, Icon::Chevron(shown.unfolded), place, 14.0, rgb)?;
                room -= 22.0;
                at.0 -= 11.0;
            }
            // In itself, if that can be read. Our own has no name there.
            if !value.is_empty() && self.painter.has_letters(&value) {
                let size = SMALL + 2.0;
                let write = |size| self.painter.text_in(Some(&value), &name, size, false);
                let wide = write(size)?.width / self.painter.scale;
                let laid = write(size * (room / wide).min(1.0))?;
                let visual = self.mover.compositor.CreateSpriteVisual()?;
                visual.SetBrush(&self.painter.text_brush(&laid, rgb)?)?;
                let (x, y) = (self.px(at.0), self.px(at.1));
                visual.SetOffset(Vector3 {
                    X: (x - laid.width / 2.0).round(),
                    Y: (y - laid.height / 2.0).round(),
                    Z: 0.0,
                })?;
                visual.SetSize(Vector2 {
                    X: laid.width,
                    Y: laid.height,
                })?;
                body.Children()?.InsertAtTop(&visual)?;
                continue;
            }
            let label = self.fit(&name, (SMALL + 1.0, true), room)?;
            self.text(body, &label, (SMALL + 1.0, true), rgb, at, 0.5)?;
        }
        Ok(Widget::Button)
    }

    pub(super) fn lines(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        kind: Lines,
        shown: &Shown,
    ) -> Result<Widget> {
        let rect = place.control;
        for (at, (text, warn)) in shown.lines(kind).into_iter().enumerate() {
            let rgb = if warn {
                self.theme.cpu_high_usage.mix(self.theme.text, 0.35)
            } else {
                self.theme.text
            };
            let text = self.fit(&text, (SMALL, false), rect.width)?;
            // Spaces at the start aren't drawn by themselves.
            let indent = if text.starts_with(' ') { 14.0 } else { 0.0 };
            let at = (rect.x + indent, rect.y + (at as f32 + 0.5) * LINE);
            self.text(body, text.trim(), (SMALL, false), rgb, at, 0.0)?;
        }
        Ok(Widget::Button)
    }

    /// Every hue from left to right, going grey towards the bottom, at the lightness picked.
    pub(super) fn field(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        shown: &Shown,
    ) -> Result<Widget> {
        let compositor = &self.mover.compositor;
        let rect = place.control;
        let lightness = shown.hsl[2];
        let size = Vector2 {
            X: self.px(rect.width),
            Y: self.px(rect.height.min(TALL)),
        };
        let area = compositor.CreateContainerVisual()?;
        area.SetSize(size)?;
        area.SetOffset(Vector3 {
            X: self.px(rect.x),
            Y: self.px(rect.y),
            Z: 0.0,
        })?;
        let round: CompositionRoundedRectangleGeometry =
            compositor.CreateRoundedRectangleGeometry()?;
        round.SetSize(size)?;
        let radius = self.px(10.0);
        round.SetCornerRadius(Vector2 {
            X: radius,
            Y: radius,
        })?;
        area.SetClip(&compositor.CreateGeometricClipWithGeometry(&round)?)?;
        let layer = |end: Vector2, stops: &[(f32, windows::UI::Color)]| -> Result<()> {
            let brush: CompositionLinearGradientBrush = compositor.CreateLinearGradientBrush()?;
            brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
            brush.SetEndPoint(end)?;
            for (at, color) in stops {
                let stop = compositor.CreateColorGradientStopWithOffsetAndColor(*at, *color)?;
                brush.ColorStops()?.Append(&stop)?;
            }
            let visual = compositor.CreateSpriteVisual()?;
            visual.SetSize(size)?;
            visual.SetBrush(&brush)?;
            area.Children()?.InsertAtTop(&visual)
        };
        let hues: Vec<_> = (0..=6)
            .map(|at| {
                let rgb = colors::from_hsl((at * 60) as f32 % 360.0, 1.0, lightness);
                (at as f32 / 6.0, color(rgb, 1.0))
            })
            .collect();
        layer(Vector2 { X: 1.0, Y: 0.0 }, &hues)?;
        let grey = colors::from_hsl(0.0, 0.0, lightness);
        layer(
            Vector2 { X: 0.0, Y: 1.0 },
            &[(0.0, color(grey, 0.0)), (1.0, color(grey, 1.0))],
        )?;
        body.Children()?.InsertAtTop(&area)?;
        let (x, y) = mark_at(rect, shown.hsl);
        let ink = if lightness > 0.55 {
            Rgb(0)
        } else {
            Rgb(0xffffff)
        };
        let mark = self.outline(body, Rect::new(x, y, MARK, MARK), 0.0, MARK / 2.0, ink)?;
        Ok(Widget::Field { mark })
    }

    pub(super) fn move_mark(
        &self,
        mark: &SpriteVisual,
        place: &RowPlace,
        shown: &Shown,
    ) -> Result<()> {
        let (x, y) = mark_at(place.control, shown.hsl);
        mark.SetOffset(Vector3 {
            X: self.px(x),
            Y: self.px(y),
            Z: 0.0,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_lines_go_on_indented() {
        let long = "word ".repeat(40);
        let lines = super::wrapped(&long);
        assert!(lines.len() > 1 && lines.iter().all(|line| line.len() <= super::WIDE + 4));
        assert!(lines[1].starts_with("    word"));
        assert_eq!(super::wrapped("short"), ["short"]);
    }
}
