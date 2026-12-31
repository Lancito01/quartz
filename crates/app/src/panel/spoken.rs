//! The settings window for screen readers: every part with a name, what it is, and a way to use it.

use super::*;
use crate::access::{Node, Page as Read, Wish};
use quartz_core::flyout::{Role, Slide};
use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetWindowRect};

fn slider(value: f64, min: f64, max: f64, step: f64, said: String) -> Role {
    Role::Slider(Slide {
        value: (value - min) as f32,
        end: (max - min) as f32,
        step: step as f32,
        page: (step * 10.0) as f32,
        said,
        still: false,
    })
}

impl Panel {
    /// Each part with what it's for, in the order it's read. Places are from the start of the page.
    pub(super) fn spoken(&self) -> Vec<(Node, Target, Rect)> {
        if let Some(tutorial) = self.tutorial_spoken() {
            return tutorial;
        }
        if let Some(question) = self.question_spoken() {
            return question;
        }
        let mut all: Vec<(Node, Target, Rect)> = Vec::new();
        let mut add = |id: String, name: String, role: Role, target: Target, rect: Rect| {
            let place = [0.0; 4];
            all.push((
                Node {
                    id,
                    name,
                    role,
                    place,
                    off: false,
                },
                target,
                rect,
            ));
        };
        let layout = &self.page.layout;
        for (number, (tab, page)) in layout.tabs.iter().zip(pages()).enumerate() {
            let role = Role::Choice(number == self.index);
            add(
                format!("page {}", page.id),
                page.label.into(),
                role,
                Target::Page(number),
                *tab,
            );
        }
        add(
            "close".into(),
            "Close".into(),
            Role::Button,
            Target::Close,
            layout.close,
        );
        for (index, place) in layout.rows.iter().enumerate() {
            let row = place.row;
            let id = if row.path.is_empty() {
                row.label
            } else {
                row.path
            };
            let value = self.shown.value(row);
            let named = |what: &str| format!("{}: {what}", row.label);
            let whole = Target::Row(index);
            let offered = offers(&row.control, &self.shown);
            match row.control {
                control if control.is_switch() => {
                    let role = Role::Toggle(control.is_on(&value));
                    add(id.into(), row.label.into(), role, whole, place.control);
                }
                Control::Button(action, text) => {
                    let text = button_text(action, text, &self.shown);
                    add(id.into(), named(text), Role::Button, whole, place.control);
                }
                Control::Number { min, max, step, .. } => {
                    let now = value.as_f64().unwrap_or_default();
                    let role = slider(now, min, max, step, row.control.shown_value(now));
                    add(id.into(), row.label.into(), role, whole, place.control);
                }
                Control::Field => {
                    let [hue, saturation, _] = self.shown.hsl.map(f64::from);
                    let saturation = (saturation * 100.0).round();
                    let said = format!("{:.0} degrees", hue);
                    let role = slider(hue.round(), 0.0, 359.0, 5.0, said);
                    add(
                        format!("{id}=hue"),
                        "Hue".into(),
                        role,
                        whole,
                        place.control,
                    );
                    let role = slider(saturation, 0.0, 100.0, 5.0, format!("{saturation}%"));
                    add(
                        format!("{id}=saturation"),
                        "Saturation".into(),
                        role,
                        whole,
                        place.control,
                    );
                }
                Control::Lines(kind) => {
                    for (line, (text, _)) in self.shown.lines(kind).into_iter().enumerate() {
                        let top = place.control.y + line as f32 * quartz_core::panel::LINE;
                        let rect = Rect {
                            y: top,
                            height: quartz_core::panel::LINE,
                            ..place.control
                        };
                        add(
                            format!("{id}={line}"),
                            text.trim().into(),
                            Role::Text,
                            whole,
                            rect,
                        );
                    }
                }
                Control::Key | Control::Text(_) => {
                    let said = match self.page.widgets.get(index) {
                        Some(Widget::Key { look, .. }) => match &look.line {
                            Some((line, _)) => format!("{}, {line}", look.text),
                            None => look.text.clone(),
                        },
                        _ => String::new(),
                    };
                    for (option, rect) in place.options.iter().enumerate() {
                        let name = if option == 0 {
                            named(&said)
                        } else {
                            named(if row.path == "colour.hex" {
                                "Reset to default"
                            } else {
                                "Clear"
                            })
                        };
                        let value = &offered[option].0;
                        let target = Target::Option(index, option);
                        add(format!("{id}={value}"), name, Role::Button, target, *rect);
                    }
                }
                _ => {
                    if row.control == Control::Map {
                        let how = format!(
                            "{}. The arrow keys pick a part. With Ctrl they move it, past the end of a group into one of \
                             its own, and with Ctrl and Shift they move its group. A middle click or P pins one in the center there, \
                             and lets it go",
                            row.note
                        );
                        let id = format!("{id} help");
                        add(id, how, Role::Text, whole, place.control);
                    }
                    let now = chosen(&row.control, &value, &self.shown);
                    for (option, ((value, name), rect)) in
                        offered.iter().zip(&place.options).enumerate()
                    {
                        // The picture of the bar has parts to open, not one of them to choose.
                        let role = match row.control {
                            Control::Map | Control::Hidden => Role::Button,
                            Control::Fonts if option == 0 => Role::Button,
                            _ => Role::Choice(now == Some(option)),
                        };
                        let name = match row.control {
                            Control::Hidden => named(&format!("{name}, show it")),
                            Control::Map => {
                                match self.on_the_map(Some(Target::Option(index, option))) {
                                    Some((Held::Part(item), _)) => {
                                        let settings = &self.shown.settings;
                                        let mut place = settings.place_said(item);
                                        if settings.is_pinned(item) {
                                            place += ", pinned to the center";
                                        }
                                        named(&format!("{name}, {place}"))
                                    }
                                    _ => named(name),
                                }
                            }
                            _ => named(name),
                        };
                        let target = Target::Option(index, option);
                        add(format!("{id}={value}"), name, role, target, *rect);
                    }
                }
            }
        }
        let problem = self.shown.problem.as_ref().or(self.shown.trouble.as_ref());
        if let Some(problem) = problem {
            let rect = Rect::new(12.0, self.tall - 48.0, WIDTH - 24.0, 36.0);
            add(
                "problem".into(),
                problem.clone(),
                Role::Text,
                Target::Close,
                rect,
            );
        }
        for (node, target, _) in &mut all {
            let (Target::Row(row) | Target::Option(row, _)) = target else {
                continue;
            };
            let path = self.page.layout.rows[*row].row.path;
            if let Some(why) = self.shown.why_not(path) {
                node.off = true;
                node.name += &format!(", unavailable: {}", why.replace('\n', " "));
            }
        }
        for (item, why) in &self.shown.idle {
            let id = format!("arrangement={}", text_of(&json!(item)));
            if let Some((node, ..)) = all.iter_mut().find(|(node, ..)| node.id == id) {
                node.name += &format!(", {why}");
            }
        }
        all
    }

    /// Puts what's there now where screen readers look.
    pub fn tell(&self) {
        let mut window = RECT::default();
        unsafe { _ = GetWindowRect(self.window, &mut window) };
        let (scale, scroll) = (f64::from(self.painter.scale), self.scroll());
        let on_screen = |rect: Rect, target: Target, id: &str| {
            let fixed = matches!(target, Target::Page(_) | Target::Close) || id == "problem";
            let y = if fixed {
                rect.y
            } else {
                rect.y + HEADER - scroll
            };
            [
                f64::from(window.left) + f64::from(rect.x) * scale,
                f64::from(window.top) + f64::from(y) * scale,
                f64::from(rect.width) * scale,
                f64::from(rect.height) * scale,
            ]
        };
        let focus = self.focus;
        let mut focused = self.question_focus();
        let nodes = self.spoken().into_iter().map(|(mut node, target, rect)| {
            node.place = on_screen(rect, target, &node.id);
            if focused.is_none() && node.role != Role::Text && focus == Some(target) {
                focused = Some(node.id.clone());
            }
            node
        });
        let nodes = nodes.collect();
        self.access.show(Read {
            title: "Quartz settings".into(),
            place: [
                f64::from(window.left),
                f64::from(window.top),
                f64::from(window.right - window.left),
                f64::from(window.bottom - window.top),
            ],
            nodes,
            focus: focused,
        });
    }

    /// Does what a program asked for, the way the pointer or the keys would.
    pub(super) fn wish(&mut self, id: &str, wish: Wish) -> Result<Option<Ask>> {
        let found = self.spoken().into_iter().find(|(node, ..)| node.id == id);
        let Some((_, target, _)) = found else {
            return Ok(None);
        };
        let row = match target {
            Target::Row(row) | Target::Option(row, _) => Some(row),
            _ => None,
        };
        let control = row.map(|row| self.page.layout.rows[row].row.control);
        if self.is_greyed(target) && wish != Wish::Focus {
            return Ok(None);
        }
        match wish {
            Wish::Focus => {
                self.focus = Some(target);
                if let (Some(_), Some(rect)) = (row, self.page.layout.rect(target)) {
                    self.scroll_to(self.page.layout.reveal(rect, self.scroll(), self.tall))?;
                }
                self.mark()?;
            }
            // Nothing here says it can be.
            Wish::Write(_) => {}
            Wish::Set(to) => {
                let to = f64::from(to);
                return Ok(match (row, control) {
                    (_, Some(Control::Field)) => {
                        let [hue, saturation, _] = self.shown.hsl.map(f64::from);
                        let value = if id.ends_with("hue") {
                            json!([to, saturation])
                        } else {
                            json!([hue, to / 100.0])
                        };
                        Some(Ask::Set("colour.field", value))
                    }
                    (Some(row), Some(Control::Number { min, .. })) => {
                        self.ask_number(row, min + to)
                    }
                    _ => None,
                });
            }
            Wish::Press => match (target, control) {
                (Target::Page(index), _) => self.show_page(index)?,
                (Target::Option(row, 0), Some(Control::Text(_))) => self.start_typing(row, None)?,
                (Target::Option(row, 0), Some(Control::Key)) => self.listen(Some(row))?,
                (_, Some(Control::Map)) => {
                    if let Some((Held::Part(item), _)) = self.on_the_map(Some(target)) {
                        self.pick(item)?;
                    }
                }
                (_, Some(Control::Hidden)) => {
                    if let Some((Held::Part(item), _)) = self.on_the_map(Some(target)) {
                        return Ok(self.unhide(item));
                    }
                }
                (_, Some(Control::Lines(_) | Control::Field | Control::Number { .. })) => {}
                _ => return Ok(self.ask(target, None)),
            },
        }
        Ok(None)
    }
}
