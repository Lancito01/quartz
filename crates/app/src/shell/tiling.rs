//! What the bar does about tiling: hands the settings to who talks to GlazeWM, changes the layout of a workspace, and puts
//! things on the flyout that picks it. What's done on a bar is about the workspace it shows, and keys are about the one
//! with the focus.

use super::*;
use quartz_core::{
    flyout::{Act, Sheet},
    tiling::{self, Exception, Layout, Place, engine::Setup, layouts::Size, layouts::areas, map},
};

impl App {
    /// Follows the settings, however they changed. Gives whether they're other ones for tiling.
    pub(super) fn go_on_tiling(&mut self) -> bool {
        let settings = &self.settings;
        let setup = settings.auto_tiling.then(|| Setup {
            tiling: settings.tiling.clone(),
            live: settings.live_window_sizes,
        });
        let other = setup != self.tiled;
        if other {
            self.tiled.clone_from(&setup);
            self.may_tile = self.glaze.tile(setup);
            if !self.may_tile {
                self.files.log(
                    "tiling: refused, as this is a test. It needs QUARTZ_GLAZEWM_PORT with the port of a stand-in",
                );
            }
        }
        other
    }

    /// The workspace with the focus, by its id.
    pub(super) fn focused_workspace(&self) -> Option<String> {
        tiling::current(&self.desk.monitors).map(|(_, workspace)| workspace.id.clone())
    }

    /// The one the bar of this monitor shows.
    pub(super) fn shown_workspace(&self, monitor: &str) -> Option<String> {
        let (_, monitor) = self.desk.on(monitor)?;
        let shown = monitor
            .workspaces
            .iter()
            .find(|workspace| workspace.is_displayed);
        shown.map(|workspace| workspace.id.clone())
    }

    /// A workspace as a place to pick a layout for.
    fn place_of(&self, id: &str) -> Option<Place> {
        let (on, workspace) = tiling::find(&self.desk.monitors, id)?;
        let name = workspace.name.clone();
        Some(Place::Workspace { name, on })
    }

    /// Gives a workspace another layout, and turns auto tiling on with it. The one it has already puts moved windows back.
    pub(super) fn pick_layout(&mut self, id: &str, layout: Layout) {
        let Some(place) = self.place_of(id) else {
            return;
        };
        let on = self.settings.auto_tiling;
        let same = self.settings.tiling.at(&place).layout == layout;
        if on && same {
            return self.glaze.reset(id);
        }
        let picked = self.settings.tiling.picked(&place, layout);
        let mut changes: Vec<_> = picked.filter(|_| !same).into_iter().collect();
        if on {
            for (path, all) in changes {
                self.set(path, all);
            }
        } else {
            changes.push(("autoTiling", json!(true)));
            self.set_all(changes);
        }
    }

    /// The layout so many further on. Nothing while auto tiling is off, as it's easily done by accident.
    pub(super) fn switch_layout(&mut self, id: Option<String>, by: isize) {
        let Some(id) = id.filter(|_| self.settings.auto_tiling) else {
            return;
        };
        let next = self
            .place_of(&id)
            .and_then(|place| self.settings.tiling.next(&place, by));
        if let Some(layout) = next {
            self.pick_layout(&id, layout);
        }
    }

    /// Puts windows that were moved by hand back.
    pub(super) fn reset_layout(&self, id: Option<String>) {
        if let Some(id) = id.filter(|_| self.settings.auto_tiling) {
            self.glaze.reset(&id);
        }
    }

    /// What's on the flyout of this monitor's bar.
    pub(super) fn tiling_sheet(&self, monitor: &str) -> Sheet {
        let rem = self.settings.theme.font_size;
        let shown = self.shown_workspace(monitor);
        let found = shown.and_then(|id| tiling::find(&self.desk.monitors, &id));
        let Some((on, workspace)) = found else {
            return map::unreachable(rem);
        };
        let place = Place::Workspace {
            name: workspace.name.clone(),
            on,
        };
        let label = match workspace.label() {
            label if label.chars().count() > 2 => label.to_owned(),
            label => format!("Workspace {label}"),
        };
        map::sheet(&map::Now {
            rem,
            label: &label,
            tiling: &self.settings.tiling.at(&place),
            on: self.settings.auto_tiling,
            size: Size {
                width: if on.width > 0.0 { on.width } else { 1920.0 },
                height: if on.height > 0.0 { on.height } else { 1080.0 },
            },
            paused: self.desk.paused,
            by_hand: self.glaze.is_by_hand(&workspace.id),
            own: self.settings.tiling.is_own(&place),
            dragged: self.master_dragged,
        })
    }

    /// Something that was clicked on that flyout.
    pub(super) fn act_on_tiling(&mut self, act: Act) {
        let monitor = self
            .open_flyout()
            .map(|open| open.anchor.screen.name.clone());
        let id = monitor.and_then(|monitor| self.shown_workspace(&monitor));
        match act {
            Act::Tiling => self.set("autoTiling", json!(true)),
            Act::TilingSettings => {
                let done = self.close_flyout(false).and_then(|()| self.open_panel());
                let done = done.and_then(|()| match &mut self.panel {
                    Some(panel) => panel.turn_to("tiling"),
                    None => Ok(()),
                });
                if let Err(error) = done {
                    self.files.log(&format!("the settings failed: {error}"));
                }
            }
            Act::ResetWindows => self.reset_layout(id),
            Act::Layout(layout) => {
                if let Some(id) = id {
                    self.pick_layout(&id, layout);
                }
            }
            Act::TileHere(on) => {
                let Some(id) = id else { return };
                let tiling = &self.settings.tiling;
                let layout = self.place_of(&id).map(|place| {
                    // What it would have without settings of its own, unless that's off too.
                    let usual = match &place {
                        Place::Workspace { on, .. } => tiling.at(&Place::Workspace {
                            name: String::new(),
                            on: *on,
                        }),
                        _ => tiling.clone(),
                    };
                    match usual.layout {
                        _ if !on => Layout::Off,
                        Layout::Off => tiling.layout,
                        usual => usual,
                    }
                });
                if let Some(layout) = layout {
                    self.pick_layout(&id, layout);
                }
            }
            Act::UseDefault => {
                let place = id.and_then(|id| self.place_of(&id));
                let change = place.and_then(|place| self.settings.tiling.forgotten(&place));
                if let Some((path, all)) = change {
                    self.set(path, all);
                }
            }
            _ => {}
        }
    }

    /// The share of the master window, which is taken over once it's let go.
    pub(super) fn set_master_size(&mut self, value: f32, done: bool) {
        let value = value.clamp(10.0, 90.0).round();
        self.master_dragged = (!done).then_some(value);
        if !done {
            return;
        }
        let monitor = self
            .open_flyout()
            .map(|open| open.anchor.screen.name.clone());
        let id = monitor.and_then(|monitor| self.shown_workspace(&monitor));
        let place = id.and_then(|id| self.place_of(&id));
        let change = Exception::only("master.size", json!(value));
        let changed = place
            .zip(change)
            .and_then(|(place, change)| self.settings.tiling.changed(&place, &change));
        if let Some((path, all)) = changed {
            self.set(path, all);
        }
    }

    pub(super) fn report_tiling(&self) -> Value {
        let here = tiling::current(&self.desk.monitors);
        let layout = here.and_then(|(_, workspace)| {
            let place = self.place_of(&workspace.id)?;
            Some(self.settings.tiling.at(&place).layout)
        });
        json!({
            "on": self.settings.auto_tiling,
            "refused": !self.may_tile,
            "layout": layout,
            "byHand": here.is_some_and(|(_, workspace)| self.glaze.is_by_hand(&workspace.id)),
            "windows": here.map(|(_, workspace)| {
                let part = |of: f64| (of * 1e3).round() / 1e3;
                let areas = areas(workspace).into_iter();
                areas.map(|a| (a.window, json!([part(a.x), part(a.y), part(a.width), part(a.height)])))
                    .collect::<serde_json::Map<_, _>>()
            }),
        })
    }
}
