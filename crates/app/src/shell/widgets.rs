//! Runs the widgets: hands them their settings and what's done to them, and puts what they show on the bar and the flyout.

use super::{App, Event, PRETENDING, SAID, SAID_FOR, TIP};
use crate::{files::Files, front, power::is_real};
use quartz_core::{
    form::{Action, pages},
    glaze::Workspace,
    remote::{Net, Policy},
    settings::{Animations, Item},
    tiling::{Place, Spot, layouts::Size, map},
    widget::{Choice, Face, Kind},
};
use quartz_platform::net::Direct;
use quartz_widget::private::desk::Bar;
use quartz_widget::{Done, Host, Input, News, Outside, Request, Widget};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

/// One of them has something else to show or do.
pub const NEXT: usize = 18;

pub type Widgets = Vec<(Item, Box<dyn Widget>)>;

/// What a built-in one reaches the rest of Quartz through.
struct Within {
    send: Mutex<Box<dyn Fn(Event) + Send>>,
    item: Item,
    files: Files,
    /// Whether what would be done is only written down.
    pretending: bool,
}

impl Within {
    fn send(&self, event: Event) {
        let send = self.send.lock().unwrap_or_else(PoisonError::into_inner);
        send(event);
    }

    fn kept_file(&self) -> std::path::PathBuf {
        self.files.kept(self.item)
    }
}

impl Outside for Within {
    fn post(&self, news: News) {
        self.send(Event::Widget(self.item, news));
    }

    fn ask(&self, request: Request) {
        self.send(Event::Asked(self.item, request));
    }

    fn pretend(&self, what: &str) -> bool {
        if self.pretending {
            self.send(Event::Pretended(what.into()));
        }
        self.pretending
    }

    fn log(&self, text: &str) {
        self.files.log(text);
    }

    fn kept(&self) -> Option<String> {
        std::fs::read_to_string(self.kept_file()).ok()
    }

    fn keep(&self, text: Option<&str>) -> Result<(), String> {
        let done = match text {
            Some(text) => std::fs::write(self.kept_file(), text),
            None => match std::fs::remove_file(self.kept_file()) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };
        done.map_err(|error| error.to_string())
    }

    fn net(&self) -> Arc<dyn Net> {
        Arc::new(Direct(Policy::ALL))
    }

    fn kept_at(&self) -> Option<std::path::PathBuf> {
        Some(self.kept_file())
    }

    fn folder(&self) -> Option<std::path::PathBuf> {
        Some(self.files.home.join(self.item.name()))
    }
}

impl App {
    /// Once, at the start.
    pub(super) fn make_widgets(&mut self) {
        for &item in Item::all() {
            let Some(spec) = item.widget().filter(|spec| spec.user.is_none()) else {
                continue;
            };
            let within = Within {
                send: Mutex::new((self.send)()),
                item,
                files: self.files.clone(),
                pretending: self.pretended.is_some(),
            };
            let host = Host::new(item, is_real(), Arc::new(within));
            if let Some(widget) = quartz_widgets::make(spec.name, host) {
                self.widgets.push((item, widget));
            }
        }
        // What has something to show from the start is on the bar as it's first built.
        for (item, widget) in &mut self.widgets {
            if let Some(options) = item
                .widget()
                .and_then(|spec| self.settings.options_of(spec))
            {
                widget.options(&options);
            }
        }
        self.tell_desk();
        self.count_widgets();
    }

    /// Has them know of the workspaces and windows there are now. Whether what they show is different.
    pub(super) fn tell_desk(&mut self) -> bool {
        for (_, widget) in &mut self.widgets {
            widget.desk(&self.desk);
        }
        self.pick_faces()
    }

    /// Asks those that show something else on each monitor what that is. Whether anything of it is different.
    pub(super) fn pick_faces(&mut self) -> bool {
        let (settings, mut changed) = (&self.settings, false);
        for strip in &mut self.strips {
            let (monitor, rect) = (&strip.screen.name, strip.screen.rect);
            let found = self.desk.on(monitor);
            let size = Size {
                width: f64::from(rect.right - rect.left),
                height: f64::from(rect.bottom - rect.top),
            };
            let on = Spot {
                number: found.map_or(0, |one| one.0),
                width: size.width,
                height: size.height,
            };
            let map = |space: &Workspace| {
                let place = Place::Workspace {
                    name: space.name.clone(),
                    on,
                };
                map::map(
                    space,
                    &settings.tiling.at(&place),
                    settings.auto_tiling,
                    size,
                )
            };
            let bar = Bar {
                monitor,
                through: self.state.through,
                map: &map,
            };
            let shown = self.widgets.iter().filter(|(item, _)| {
                let spec = item.widget().filter(|spec| spec.per_monitor);
                spec.is_some_and(|spec| settings.sections.on(spec))
            });
            let faces: Vec<_> = shown
                .filter_map(|(item, widget)| Some((*item, widget.face_on(&bar)?)))
                .collect();
            let focused = found
                .is_some_and(|(_, monitor)| monitor.workspaces.iter().any(|space| space.has_focus));
            if focused != strip.here.focused || faces != strip.here.faces {
                (strip.here.focused, strip.here.faces) = (focused, faces);
                changed = true;
            }
        }
        self.faces += u64::from(changed);
        changed
    }

    pub(super) fn widget(&self, item: Item) -> Option<&dyn Widget> {
        let found = self.widgets.iter().find(|one| one.0 == item)?;
        Some(&*found.1)
    }

    pub(super) fn widget_mut(&mut self, item: Item) -> Option<&mut Box<dyn Widget>> {
        let found = self.widgets.iter_mut().find(|one| one.0 == item)?;
        Some(&mut found.1)
    }

    /// Those to tick.
    pub(super) fn polling_widgets(&self) -> Vec<Item> {
        let polling = self.widgets.iter().filter(|(_, widget)| widget.polls());
        polling.map(|one| one.0).collect()
    }

    /// Has them read. Whether a face is different, or an open flyout of one may be.
    pub(super) fn tick_widgets(&mut self) -> bool {
        let (mut open, mut each) = (false, false);
        let flyout = self.open_flyout().map(|open| open.kind);
        for (item, widget) in &mut self.widgets {
            if widget.polls() {
                widget.input(Input::Tick);
                each |= item.widget().is_some_and(|spec| spec.per_monitor);
                open |= flyout == Some(quartz_core::flyout::Kind::Widget(*item));
            }
        }
        let picked = each && self.pick_faces();
        self.count_widgets() || picked || open
    }

    /// Tells each what's wanted of it, so that nothing runs for what nobody sees.
    pub(super) fn look_at_widgets(&mut self) {
        let open = self.open_flyout().map(|open| open.kind);
        let opening = self.opening.as_ref().map(|opening| opening.kind);
        self.size_dropped();
        let rem = self.settings.theme.font_size;
        let scale = self
            .strips
            .iter()
            .map(|strip| strip.screen.scale)
            .fold(1.0, f32::max);
        let cards = [self.cards(open), self.cards(opening)].concat();
        let animated = self.settings.performance.animations != Animations::None;
        for (item, widget) in &mut self.widgets {
            let Some(spec) = item.widget() else {
                continue;
            };
            if let Some(options) = self.settings.options_of(spec) {
                widget.options(&options);
            }
            widget.animated(animated);
            widget.shown_at(rem, scale);
            widget.switched(self.settings.sections.on(spec));
            let kind = Some(quartz_core::flyout::Kind::Widget(*item));
            // One that has given its place up for want of room isn't seen either.
            let on_bar = !self.hidden
                && self.settings.sections.on(spec)
                && (widget.face().is_none()
                    && !self
                        .strips
                        .iter()
                        .any(|strip| strip.here.faces.iter().any(|one| one.0 == *item))
                    || self
                        .strips
                        .iter()
                        .any(|strip| strip.bar.places().item(*item).is_some()));
            widget.wanted(
                on_bar,
                open == kind || opening == kind || cards.contains(item),
            );
        }
        self.count_widgets();
        self.pick_faces();
        self.watch_dropped();
    }

    /// Puts on the bar what they show. Whether that's different.
    pub(super) fn count_widgets(&mut self) -> bool {
        let faces: Vec<(Item, Face)> = self
            .widgets
            .iter()
            .filter(|(item, _)| {
                let spec = item.widget();
                spec.is_some_and(|spec| self.settings.sections.on(spec))
            })
            .filter_map(|(item, widget)| Some((*item, widget.face()?)))
            .collect();
        let changed = faces != self.state.widgets;
        self.faces += u64::from(changed);
        let icons = |all: &[(Item, Face)]| -> Vec<(Item, Face)> {
            all.iter()
                .filter(|one| matches!(one.1, Face::Icons { .. }))
                .cloned()
                .collect()
        };
        let other = changed && icons(&faces) != icons(&self.state.widgets);
        self.state.widgets = faces;
        // Nothing else looks after these, as their widget isn't told of anything when a setting of its own changes.
        let pictures = self.count_pictures();
        // Pictures that aren't pinned only show on an open flyout.
        self.recounted |= other || pictures && self.open_flyout().is_some();
        changed || pictures
    }

    /// Wakes up again when the first of them has something else to show or do, and not at all while none has.
    pub(super) fn wait_for_widgets(&mut self) {
        let next = self.widgets.iter().filter_map(|one| one.1.due()).min();
        let at = next.map(|wait| Instant::now() + Duration::from_millis(wait.into()));
        let same = match (at, self.due) {
            // One that's over comes as soon as nothing else does.
            (Some(at), Some(due)) => {
                next == Some(0) && due <= at || at.max(due) - at.min(due) < Duration::from_millis(2)
            }
            (at, due) => at == due,
        };
        if same {
            return;
        }
        self.due = at;
        unsafe {
            match next {
                Some(wait) => _ = SetTimer(Some(self.window), NEXT, wait, None),
                None => _ = KillTimer(Some(self.window), NEXT),
            }
        }
    }

    /// `NEXT` came. Whether more than the numbers of what runs is different.
    pub(super) fn widgets_due(&mut self) -> windows_core::Result<bool> {
        unsafe { _ = KillTimer(Some(self.window), NEXT) };
        self.due = None;
        let due = self.widgets.iter().filter(|one| one.1.due() == Some(0));
        let due: Vec<Item> = due.map(|one| one.0).collect();
        for item in &due {
            self.tell_icon(*item, Input::Due);
        }
        let before = self.faces;
        let only_counts = due.iter().all(|item| {
            let before = self
                .state
                .widgets
                .iter()
                .find(|one| one.0 == *item)
                .map(|one| &one.1);
            match (before, self.widget(*item).and_then(|widget| widget.face())) {
                (Some(Face::Line(before)), Some(Face::Line(now))) => before.only_counts(&now),
                _ => false,
            }
        });
        if !self.count_widgets() || !only_counts {
            return Ok(before != self.faces);
        }
        for strip in &mut self.strips {
            for item in &due {
                strip.bar.advance(*item, &self.state, &strip.here)?;
            }
        }
        Ok(false)
    }

    /// Says beside a bar what one of them has to, unless a game or a video fills the monitor. Then it's said once it's gone.
    pub(super) fn say_owed(&mut self) {
        let owed = self
            .widgets
            .iter()
            .find_map(|(item, widget)| Some((*item, widget.owed()?)));
        let Some((item, text)) = owed.filter(|_| !self.hidden) else {
            return;
        };
        let near = self.near_pointer();
        let free = |at: &usize| {
            let (_, front) = front::look(self.strips[*at].screen.rect, false);
            // For tests, whatever whoever uses the PC has in front doesn't matter.
            PRETENDING.get() || !front.exclusive && (front.shell_or_ours || !front.fills_monitor)
        };
        let Some(at) = near.into_iter().chain(0..self.strips.len()).find(free) else {
            return;
        };
        self.said = Some(text.clone());
        self.tell_icon(item, Input::Said);
        self.try_flyout(|app| app.say(item, at, text));
    }

    /// One of its threads has something to say. Whether the screen has to be looked at again.
    pub(super) fn take_news(&mut self, item: Item, news: News) -> bool {
        let Some(widget) = self.widget_mut(item) else {
            return false;
        };
        widget.told(news);
        let before = self.faces;
        self.look_at_widgets();
        let shown = self.panel.is_some() || self.open_flyout().is_some() || self.opening.is_some();
        shown || before != self.faces
    }

    pub(super) fn widget_asked(&mut self, item: Item, request: Request) {
        match request {
            Request::CloseFlyout => {
                self.try_flyout(|app| app.close_flyout(true));
                self.look_at_widgets();
            }
            Request::OpenFlyout => {
                let on = self
                    .open_flyout()
                    .map(|open| open.anchor.screen.name.clone());
                let at = self
                    .strips
                    .iter()
                    .position(|strip| Some(&strip.screen.name) == on.as_ref());
                if let Some(at) = at {
                    let kind = quartz_core::flyout::Kind::Widget(item);
                    self.try_flyout(|app| app.toggle_flyout(kind, at, false));
                }
            }
            // These go right to the bar.
            Request::Heights(_) => {}
            Request::Quit => self.act(Action::Quit),
            Request::Manage(command) => self.glaze.send(&command),
            Request::Say(text) => {
                let kind = Some(quartz_core::flyout::Kind::Widget(item));
                if self.open_flyout().map(|open| open.kind) != kind
                    && !self.hidden
                    && let Some(at) = self.near_pointer()
                {
                    self.try_flyout(|app| app.say(item, at, text));
                }
            }
        }
    }

    /// Something about this section, beside the bar with this number.
    pub(super) fn say(&mut self, about: Item, at: usize, text: String) -> windows_core::Result<()> {
        crate::access::say(self.window, &text);
        let Some(strip) = self.strips.get(at) else {
            return Ok(());
        };
        let places = strip.bar.places();
        let at = places.item(about).and_then(|placed| {
            let island = places.islands[placed.island]?;
            Some(island.x + placed.span.x + placed.span.width / 2.0)
        });
        let first = || places.islands.iter().flatten().next();
        let at = at.or_else(|| first().map(|island| island.x + island.width / 2.0));
        let tip = strip.bar.tip(TIP, text, at.unwrap_or_default())?;
        self.tip = Some((strip.screen.name.clone(), tip));
        self.announcing = true;
        unsafe { SetTimer(Some(self.window), SAID, SAID_FOR, None) };
        Ok(())
    }

    pub(super) fn widget_input(&mut self, item: Item, input: Input) {
        if matches!(input, Input::Button(_)) {
            self.refused = None;
        }
        let Some(widget) = self.widget_mut(item) else {
            return;
        };
        let done = widget.input(input);
        if let Done::SetAll(changes) = &done {
            self.set_of_lists(item, changes.clone());
        }
        if let Done::Trouble(why) = &done {
            self.refused = Some(why.clone());
        }
        if let Done::Set(key, value) = &done {
            self.set_of_widget(item, key, value.clone());
        }
        if let Done::GoTo(id) = &done {
            self.try_flyout(|app| app.go_to(id));
        }
        if done == Done::ToTop
            && let Some(open) = self.flyouts.last_mut()
            && let Err(error) = open.to_top()
        {
            self.files.log(&format!("{}: {error}", item.name()));
        }
        self.look_at_widgets();
    }

    /// Changes a setting of its own, if it has such a row and that can be its value.
    pub(super) fn set_of_widget(&mut self, item: Item, key: &str, value: Value) {
        let Some(spec) = item.widget() else {
            return;
        };
        let its = |one: &&Choice| one.kind.setting().is_some_and(|(name, _)| name == key);
        if !spec
            .options
            .iter()
            .find(its)
            .is_some_and(|one| one.kind.takes(&value))
        {
            return;
        }
        let path = spec.path(key);
        let rows = pages()
            .iter()
            .flat_map(|page| page.groups)
            .flat_map(|group| group.rows);
        if let Some(row) = rows.into_iter().find(|row| row.path == path) {
            self.set(row.path, value);
        }
    }

    /// A key of Quartz's that's for a built-in one.
    pub(super) fn key_of(&mut self, name: &str, does: &str) {
        if let Some(item) = Item::named(name) {
            self.widget_input(item, Input::Key(does));
        }
    }

    /// What's done to one of its icons: nothing else about it can have changed.
    pub(super) fn tell_icon(&mut self, item: Item, input: Input) -> Done {
        self.widget_mut(item)
            .map_or(Done::Nothing, |widget| widget.input(input))
    }

    /// Changes its lists, all at once, by their keys.
    pub(super) fn set_of_lists(&mut self, item: Item, changes: Vec<(String, Value)>) {
        let Some(spec) = item.widget() else {
            return;
        };
        let path_of = |key: &str| {
            spec.options.iter().find_map(|one| match one.kind {
                Kind::List { key: of, path, .. } if of == key => Some(path),
                _ => None,
            })
        };
        let all: Vec<_> = changes
            .into_iter()
            .filter_map(|(key, value)| Some((path_of(&key)?, value)))
            .collect();
        if !all.is_empty() {
            self.set_all(all);
        }
    }

    /// The PC is awake again.
    pub(super) fn wake_widgets(&mut self) {
        self.tell_widgets(|| Input::Woke);
    }

    /// Something that's of every one of them, which none answers to.
    pub(super) fn tell_widgets(&mut self, input: fn() -> Input<'static>) {
        let all: Vec<Item> = self.widgets.iter().map(|one| one.0).collect();
        all.into_iter()
            .for_each(|item| self.widget_input(item, input()));
    }

    /// What to say under their settings.
    pub(super) fn about_widgets(&self) -> Vec<(&'static str, (String, bool))> {
        let rows = || {
            pages()
                .iter()
                .flat_map(|page| page.groups)
                .flat_map(|group| group.rows)
        };
        let mut all = Vec::new();
        for (item, widget) in &self.widgets {
            for (key, said, wrong) in widget.notes() {
                let Some(spec) = item.widget() else {
                    continue;
                };
                let path = spec.path(key);
                if let Some(row) = rows().find(|row| row.path == path) {
                    all.push((row.path, (said, wrong)));
                }
            }
        }
        all
    }

    /// What's on their buttons in the settings.
    pub(super) fn widget_buttons(&self) -> Vec<(Action, &'static str)> {
        let rows = pages()
            .iter()
            .flat_map(|page| page.groups)
            .flat_map(|group| group.rows);
        rows.filter_map(|row| {
            let quartz_core::form::Control::Button(action @ Action::Widget(item, id), _) =
                row.control
            else {
                return None;
            };
            Some((action, self.widget(item)?.button(id)?))
        })
        .collect()
    }

    pub(super) fn report_widgets(&self, status: &mut Value) {
        for (item, widget) in &self.widgets {
            let mut said = widget.status();
            let kind = quartz_core::flyout::Kind::Widget(*item);
            said["shown"] = json!(match self.strips.first() {
                Some(strip) => strip.here.face(&self.state, *item).is_some(),
                None => self.state.widgets.iter().any(|one| one.0 == *item),
            });
            said["open"] = json!(self.open_flyout().is_some_and(|open| open.kind == kind));
            said["onBar"] = json!(self.on_a_bar(*item));
            if let Some(Face::Line(line)) = self
                .state
                .widgets
                .iter()
                .find(|one| one.0 == *item)
                .map(|one| &one.1)
                && item.widget().is_some_and(|spec| spec.user.is_none())
            {
                let place = self
                    .strips
                    .first()
                    .and_then(|strip| strip.bar.places().line_of(*item));
                said["text"] = json!(line.text(place.is_some_and(|place| place.long)));
            }
            // Under its own name is what's drawn of its icons.
            match item.widget().is_some_and(|spec| spec.icons) {
                true => status[format!("{}Icons", item.name())] = said,
                false => status[item.name()] = said,
            }
        }
    }
}
