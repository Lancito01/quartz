//! A question over the settings, before a change that takes more with it than its name says. Nothing under it can be used
//! until it's answered. Whatever isn't a yes leaves things as they are.

use super::*;
use crate::access::Node;
use quartz_core::{flyout::Role, tips, widget::Confirm};
use std::borrow::Cow;

/// What it's about.
#[derive(Clone, Copy, PartialEq)]
enum About {
    /// The widget with the sign that clicks go through, by its title.
    HideSign(&'static str),
    HideGear,
    /// A widget that asks before it's shown, with what it asks.
    Show(&'static Confirm),
}

impl About {
    fn title(self) -> Cow<'static, str> {
        match self {
            Self::HideSign(title) => format!("Hide {title}?").into(),
            Self::HideGear => "Hide the settings button?".into(),
            Self::Show(ask) => ask.title.into(),
        }
    }

    /// What's on the buttons, and what those are called.
    fn names(self) -> [&'static str; 2] {
        match self {
            Self::HideSign(_) | Self::HideGear => ["Hide", "Keep"],
            Self::Show(ask) => [ask.yes, ask.no],
        }
    }

    fn ids(self) -> [&'static str; 2] {
        match self {
            Self::HideSign(_) | Self::HideGear => ["question=hide", "question=keep"],
            Self::Show(_) => ["question=show", "question=keep"],
        }
    }
}

const DO: usize = 0;
const KEEP: usize = 1;

const CARD: f32 = 420.0;
const PAD: f32 = 22.0;
const LINE: f32 = 19.0;
const BUTTON: (f32, f32) = (92.0, 34.0);

pub(super) struct Question {
    about: About,
    /// What was asked for, which is done after a yes.
    ask: Ask,
    text: String,
    lines: Vec<String>,
    /// The button the keyboard is on.
    focus: usize,
    hover: Option<usize>,
    pressed: Option<usize>,
    drawn: Option<ContainerVisual>,
}

impl Question {
    fn card(&self, tall: f32) -> Rect {
        let height = 2.0 * PAD + 30.0 + self.lines.len() as f32 * LINE + 18.0 + BUTTON.1;
        let y = HEADER + ((tall - HEADER - height) / 2.0).max(8.0);
        Rect::new((WIDTH - CARD) / 2.0, y, CARD, height)
    }

    fn buttons(&self, tall: f32) -> [Rect; 2] {
        let card = self.card(tall);
        let (width, height) = BUTTON;
        let y = card.bottom() - PAD - height;
        let keep = card.end() - PAD - width;
        [keep - width - 10.0, keep].map(|x| Rect::new(x, y, width, height))
    }
}

/// Text in lines that fit.
pub(super) fn wrapped(
    text: &str,
    wide: impl Fn(&str) -> Result<f32>,
    room: f32,
) -> Result<Vec<String>> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("there's always one");
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || wide(&longer)? <= room {
            *line = longer;
        } else {
            lines.push(word.into());
        }
    }
    Ok(lines)
}

/// What there is to ask about this, if anything.
fn about(ask: &Ask, settings: &Settings) -> Option<About> {
    let one = |path: &str, value: &Value| match path {
        "sections.gear" if *value == false => {
            (!settings.is_hidden(Item::Gear)).then_some(About::HideGear)
        }
        _ => {
            let item = Item::named(path.strip_prefix("sections.")?)?;
            let (spec, hidden) = (item.widget()?, settings.is_hidden(item));
            if *value == false {
                return (spec.through && !hidden).then_some(About::HideSign(spec.title));
            }
            let ask = spec.confirm.as_ref()?;
            hidden.then_some(About::Show(ask))
        }
    };
    match ask {
        Ask::Set(path, value) => one(path, value),
        Ask::SetAll(all) => all.iter().find_map(|(path, value)| one(path, value)),
        _ => None,
    }
}

impl Panel {
    /// Asks first, if there's something to ask about this.
    pub(super) fn question_first(&mut self, ask: Option<Ask>) -> Result<Option<Ask>> {
        let settings = &self.shown.settings;
        let Some(ask) = ask else { return Ok(None) };
        let Some(about) = about(&ask, settings) else {
            return Ok(Some(ask));
        };
        let text = match about {
            About::HideSign(_) => tips::without_sign(&settings.keys, label),
            About::HideGear => tips::WITHOUT_GEAR.into(),
            About::Show(ask) => ask.text.into(),
        };
        let painter = &self.painter;
        let wide = |line: &str| Ok(painter.text(line, SMALL + 0.5, false)?.width / painter.scale);
        let lines = wrapped(&text, wide, CARD - 2.0 * PAD)?;
        self.question = Some(Question {
            about,
            ask,
            text,
            lines,
            focus: KEEP,
            hover: None,
            pressed: None,
            drawn: None,
        });
        // What was dragged goes back meanwhile.
        self.show_map()?;
        self.hover = None;
        self.mark()?;
        self.draw_question().map(|()| None)
    }

    /// Done with it, with nothing changed by that.
    pub(super) fn keep(&mut self) -> Result<Option<Ask>> {
        let Some(question) = self.question.take() else {
            return Ok(None);
        };
        if let Some(drawn) = question.drawn {
            self.leaving
                .add(&self.everything, drawn.cast()?, &self.mover)?;
        }
        self.hover = self.pointer.and_then(|(x, y)| self.hit(x, y));
        self.mark()?;
        Ok(Some(question.ask))
    }

    fn answer(&mut self, with: usize) -> Result<Option<Ask>> {
        let ask = self.keep()?;
        Ok(ask.filter(|_| with == DO))
    }

    /// What becomes of something while there's a question. None is for what goes on as always.
    pub(super) fn while_asked(&mut self, input: &Input) -> Result<Option<Option<Ask>>> {
        let (tall, scale) = (self.tall, self.painter.scale);
        let Some(question) = &mut self.question else {
            return Ok(None);
        };
        let at = |x: i32, y: i32| (x as f32 / scale, y as f32 / scale);
        let on = |question: &Question, (x, y): (f32, f32)| {
            let mut buttons = question.buttons(tall).into_iter();
            buttons.position(|button| button.contains(x, y))
        };
        let before = (question.focus, question.hover);
        match input {
            Input::Move(x, y) => {
                let point = at(*x, *y);
                question.hover = on(question, point);
                if point.1 < HEADER {
                    self.draw_question_if(before)?;
                    return Ok(None);
                }
                self.pointer = Some(point);
                if self.hover.take().is_some() {
                    self.mark()?;
                }
            }
            Input::Leave => {
                question.hover = None;
                self.draw_question_if(before)?;
                return Ok(None);
            }
            Input::Down(x, y) => {
                let point = at(*x, *y);
                question.pressed = on(question, point);
                if point.1 < HEADER {
                    // On to another page, or the window closes.
                    self.keep()?;
                    return Ok(None);
                }
                if !question.card(tall).contains(point.0, point.1) {
                    self.keep()?;
                    return Ok(Some(None));
                }
            }
            Input::Up(x, y) => {
                let hit = on(question, at(*x, *y));
                let pressed = question.pressed.take();
                if let Some(button) = hit.filter(|_| hit == pressed) {
                    return self.answer(button).map(Some);
                }
            }
            Input::Right(..) | Input::Middle(..) => {}
            Input::Lost => question.pressed = None,
            Input::Key(combo) => match VIRTUAL_KEY(combo.key) {
                VK_ESCAPE => return self.answer(KEEP).map(Some),
                VK_TAB if combo.ctrl => {
                    self.keep()?;
                    return Ok(None);
                }
                VK_TAB => question.focus = 1 - question.focus,
                VK_LEFT => question.focus = DO,
                VK_RIGHT => question.focus = KEEP,
                VK_SPACE | VK_RETURN => {
                    let focus = question.focus;
                    return self.answer(focus).map(Some);
                }
                _ => {}
            },
            Input::Wish(id, wish) => {
                let button = question.about.ids().iter().position(|one| one == id);
                match (button, wish) {
                    (Some(button), Wish::Press) => return self.answer(button).map(Some),
                    (Some(button), Wish::Focus) => question.focus = button,
                    _ => {}
                }
            }
            Input::Wheel(_) | Input::Letter(_) | Input::KeyUp(_) => {}
            Input::Blur | Input::Close | Input::Scale(..) => return Ok(None),
        }
        self.draw_question_if(before)?;
        Ok(Some(None))
    }

    fn draw_question_if(&mut self, before: (usize, Option<usize>)) -> Result<()> {
        let now = self.question.as_ref().map(|now| (now.focus, now.hover));
        if now.is_some_and(|now| now != before) {
            return self.draw_question();
        }
        Ok(())
    }

    /// Draws it over everything, in what are the colours now.
    pub(super) fn draw_question(&mut self) -> Result<()> {
        let Some(question) = &self.question else {
            return Ok(());
        };
        let build = self.builder();
        let theme = build.theme;
        let root = self.mover.compositor.CreateContainerVisual()?;
        let under = Rect::new(0.0, HEADER, WIDTH, self.tall - HEADER);
        build.round(&root, under, 0.0, theme.bg, 0.72)?;
        let card = question.card(self.tall);
        let rim = Rect::new(
            card.x - 1.0,
            card.y - 1.0,
            card.width + 2.0,
            card.height + 2.0,
        );
        build.round(&root, rim, 17.0, theme.bg.mix(theme.text, 0.22), 1.0)?;
        build.round(&root, card, 16.0, theme.bg.mix(theme.text, 0.05), 1.0)?;
        let x = card.x + PAD;
        let top = card.y + PAD;
        let title = (TEXT + 1.5, true);
        build.text(
            &root,
            &question.about.title(),
            title,
            theme.text,
            (x, top + 9.0),
            0.0,
        )?;
        let quiet = theme.bg.mix(theme.text, 0.85);
        for (number, line) in question.lines.iter().enumerate() {
            let y = top + 30.0 + (number as f32 + 0.5) * LINE;
            build.text(&root, line, (SMALL + 0.5, false), quiet, (x, y), 0.0)?;
        }
        for (button, rect) in question.buttons(self.tall).into_iter().enumerate() {
            let lit = question.hover == Some(button);
            let alpha = if lit { 0.18 } else { 0.09 };
            build.round(&root, rect, 11.0, theme.text, alpha)?;
            if question.focus == button {
                build.outline(&root, rect, 2.0, 11.0, theme.text)?;
            }
            let middle = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            let name = question.about.names()[button];
            build.text(&root, name, (TEXT, true), theme.text, middle, 0.5)?;
        }
        let new = question.drawn.is_none();
        if new {
            root.SetOpacity(0.0)?;
            self.mover.ease(&root.cast()?, OPACITY, 1.0, 0.15)?;
        }
        let children = self.everything.Children()?;
        children.InsertAtTop(&root)?;
        let question = self.question.as_mut().expect("it was just drawn");
        if let Some(old) = question.drawn.replace(root) {
            children.Remove(&old)?;
        }
        Ok(())
    }

    /// The question and its buttons, instead of what's under it.
    pub(super) fn question_spoken(&self) -> Option<Vec<(Node, Target, Rect)>> {
        let question = self.question.as_ref()?;
        let (ids, names) = (question.about.ids(), question.about.names());
        let asked = format!("{} {}", question.about.title(), question.text);
        let node = |id: &str, name: String, role, rect| {
            let node = Node {
                id: id.into(),
                name,
                role,
                place: [0.0; 4],
                off: false,
            };
            (node, Target::Close, rect)
        };
        let [hide, keep] = question.buttons(self.tall);
        Some(vec![
            node(
                "question",
                asked.clone(),
                Role::Text,
                question.card(self.tall),
            ),
            node(ids[DO], names[DO].into(), Role::Button, hide),
            // Only what the keyboard is on is read by itself, and it starts here.
            node(
                ids[KEEP],
                format!("{asked} {}", names[KEEP]),
                Role::Button,
                keep,
            ),
        ])
    }

    /// The button the keyboard is on.
    pub(super) fn question_focus(&self) -> Option<String> {
        let question = self.question.as_ref()?;
        Some(question.about.ids()[question.focus].into())
    }

    pub(super) fn question_places(&self) -> Vec<(&'static str, Rect)> {
        let asked = self.question.iter();
        asked
            .flat_map(|now| now.about.ids().into_iter().zip(now.buttons(self.tall)))
            .collect()
    }

    pub(super) fn question_text(&self) -> Option<String> {
        let question = self.question.as_ref()?;
        Some(format!(
            "{}\n{}",
            question.about.title(),
            question.lines.join("\n")
        ))
    }
}
