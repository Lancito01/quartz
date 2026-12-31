//! What's explained the first time the Sections page shows: all of the window is dark but the picture of the bar.

use super::*;
use crate::access::{Node, Wish};
use quartz_core::flyout::Role;

const PAD: f32 = 16.0;
const LINE: f32 = 19.0;
const CARD: f32 = 360.0;
/// How far the light reaches around the map, and how round its corners are.
const AROUND: f32 = 6.0;
const CORNER: f32 = 22.0;
/// More than the window is wide or tall.
const BEYOND: f32 = 2000.0;
const BUTTON: (f32, f32) = (84.0, 30.0);
const TITLE: &str = "Pin to the center";
const TEXT_OF_IT: &str = "Middle-click a section in the middle of the bar to pin it. It then stays in the exact center of your \
     screen, with the others around it. Middle-click it again to unpin it. On the keyboard, pick it and press P.";

pub(super) struct Tutorial {
    root: ContainerVisual,
    card: Rect,
    button: Rect,
}

impl Panel {
    /// Whether it's explaining, or about to.
    pub(super) fn explains(&self) -> bool {
        self.shown.explain && pages()[self.index].id == "sections" && self.question.is_none()
    }

    /// Draws it over everything, in what are the colours now, or takes it away.
    pub(super) fn draw_tutorial(&mut self) -> Result<()> {
        let old = self.tutorial.take();
        let new = old.is_none();
        let children = self.everything.Children()?;
        if let Some(old) = old {
            children.Remove(&old.root)?;
        }
        if !self.explains() {
            return Ok(());
        }
        if new {
            self.scroll_to(0.0)?;
        }
        let Some(map) = self.place_of(Control::Map).map(|place| place.control) else {
            return Ok(());
        };
        let hole = Rect::new(
            map.x - AROUND,
            map.y + HEADER - self.scroll() - AROUND,
            map.width + 2.0 * AROUND,
            map.height + 2.0 * AROUND,
        );
        let painter = &self.painter;
        let wide = |line: &str| Ok(painter.text(line, SMALL + 0.5, false)?.width / painter.scale);
        let lines = question::wrapped(TEXT_OF_IT, wide, CARD - 2.0 * PAD)?;
        let tall = 2.0 * PAD + 30.0 + lines.len() as f32 * LINE + 12.0 + BUTTON.1;
        let card = Rect::new((WIDTH - CARD) / 2.0, hole.bottom() + 16.0, CARD, tall);
        let button = Rect::new(
            card.end() - PAD - BUTTON.0,
            card.bottom() - PAD - BUTTON.1,
            BUTTON.0,
            BUTTON.1,
        );

        let build = self.builder();
        let (theme, tone) = (build.theme, build.tone);
        let compositor = &self.mover.compositor;
        let root = compositor.CreateContainerVisual()?;
        // One very thick line around the hole darkens all the rest, with round corners inside.
        let shade = compositor.CreateShapeVisual()?;
        shade.SetSize(Vector2 {
            X: build.px(WIDTH),
            Y: build.px(self.tall),
        })?;
        let geometry = compositor.CreateRoundedRectangleGeometry()?;
        let half = BEYOND / 2.0;
        geometry.SetOffset(Vector2 {
            X: build.px(hole.x - half),
            Y: build.px(hole.y - half),
        })?;
        geometry.SetSize(Vector2 {
            X: build.px(hole.width + BEYOND),
            Y: build.px(hole.height + BEYOND),
        })?;
        let round = build.px(CORNER + half);
        geometry.SetCornerRadius(Vector2 { X: round, Y: round })?;
        let shape = compositor.CreateSpriteShapeWithGeometry(&geometry)?;
        let black = windows::UI::Color {
            A: 180,
            R: 0,
            G: 0,
            B: 0,
        };
        shape.SetStrokeBrush(&compositor.CreateColorBrushWithColor(black)?)?;
        shape.SetStrokeThickness(build.px(BEYOND))?;
        shade.Shapes()?.Append(&shape)?;
        root.Children()?.InsertAtTop(&shade)?;
        build.outline(&root, hole, 0.0, CORNER, tone)?;

        let words = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&words)?;
        let rim = Rect::new(
            card.x - 1.0,
            card.y - 1.0,
            card.width + 2.0,
            card.height + 2.0,
        );
        build.round(&words, rim, 17.0, theme.bg.mix(theme.text, 0.22), 1.0)?;
        build.round(&words, card, 16.0, theme.bg.mix(theme.text, 0.05), 1.0)?;
        let (x, top) = (card.x + PAD, card.y + PAD);
        build.icon(&words, Icon::Pin, (x, top + 1.0), 16.0, tone)?;
        let title = (TEXT + 1.5, true);
        build.text(&words, TITLE, title, theme.text, (x + 24.0, top + 9.0), 0.0)?;
        let quiet = theme.bg.mix(theme.text, 0.85);
        for (number, line) in lines.iter().enumerate() {
            let y = top + 30.0 + (number as f32 + 0.5) * LINE;
            build.text(&words, line, (SMALL + 0.5, false), quiet, (x, y), 0.0)?;
        }
        build.round(&words, button, 11.0, theme.text, 0.12)?;
        let middle = (
            button.x + button.width / 2.0,
            button.y + button.height / 2.0,
        );
        build.text(&words, "Got it", (TEXT, true), theme.text, middle, 0.5)?;

        if new {
            // The dark closes in on the map, and then it's said why.
            shade.SetCenterPoint(Vector3 {
                X: build.px(hole.x + hole.width / 2.0),
                Y: build.px(hole.y + hole.height / 2.0),
                Z: 0.0,
            })?;
            let scale = Vector3 {
                X: 1.8,
                Y: 1.8,
                Z: 1.0,
            };
            shade.SetScale(scale)?;
            let mover = &self.mover;
            mover.ease(&shade.cast()?, h!("Scale.X"), 1.0, 0.55)?;
            mover.ease(&shade.cast()?, h!("Scale.Y"), 1.0, 0.55)?;
            root.SetOpacity(0.0)?;
            mover.ease(&root.cast()?, OPACITY, 1.0, 0.3)?;
            words.SetOpacity(0.0)?;
            words.SetOffset(Vector3 {
                X: 0.0,
                Y: build.px(10.0),
                Z: 0.0,
            })?;
            mover.ease_after(0.25, &words.cast()?, OPACITY, 1.0, 0.25)?;
            mover.ease_after(0.25, &words.cast()?, h!("Offset.Y"), 0.0, 0.3)?;
        }
        children.InsertAtTop(&root)?;
        self.tutorial = Some(Tutorial { root, card, button });
        self.hint();
        Ok(())
    }

    /// Done with it, for good.
    fn explained(&mut self) -> Result<Option<Ask>> {
        if let Some(tutorial) = self.tutorial.take() {
            self.leaving
                .add(&self.everything, tutorial.root.cast()?, &self.mover)?;
        }
        self.shown.explain = false;
        self.hover = self.pointer.and_then(|(x, y)| self.hit(x, y));
        self.mark()?;
        Ok(Some(Ask::Explained))
    }

    /// What becomes of something while it's explaining. None is for what goes on as always.
    pub(super) fn while_explaining(&mut self, input: &Input) -> Result<Option<Option<Ask>>> {
        if self.tutorial.is_none() {
            return Ok(None);
        }
        match input {
            // Any click is enough of an answer.
            Input::Down(..) | Input::Right(..) | Input::Middle(..) => {
                return self.explained().map(Some);
            }
            Input::Key(combo)
                if matches!(VIRTUAL_KEY(combo.key), VK_ESCAPE | VK_SPACE | VK_RETURN) =>
            {
                return self.explained().map(Some);
            }
            Input::Wish(id, Wish::Press) if id == "tutorial=done" => {
                return self.explained().map(Some);
            }
            Input::Move(x, y) => {
                let scale = self.painter.scale;
                self.pointer = Some((*x as f32 / scale, *y as f32 / scale));
            }
            Input::Close | Input::Scale(..) | Input::Blur | Input::Leave | Input::Lost => {
                return Ok(None);
            }
            _ => {}
        }
        Ok(Some(None))
    }

    /// The explanation and its button, instead of what's under it.
    pub(super) fn tutorial_spoken(&self) -> Option<Vec<(Node, Target, Rect)>> {
        let tutorial = self.tutorial.as_ref()?;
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
        let said = format!("{TITLE}. {TEXT_OF_IT}");
        Some(vec![
            node("tutorial", said, Role::Text, tutorial.card),
            node(
                "tutorial=done",
                "Got it".into(),
                Role::Button,
                tutorial.button,
            ),
        ])
    }
}
