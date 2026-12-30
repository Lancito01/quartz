//! The icons programs have in the tray, as they're told by them. What's made of them is in `widgets\\tray`.

pub mod wire;

use wire::{Does, Owner, Said};
/// One of them, with its picture as whoever keeps it has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon<P> {
    pub of: Owner,
    pub window: u32,
    pub id: u32,
    pub tip: String,
    /// The name of its program, for one that says nothing.
    pub program: String,
    pub picture: Option<P>,
    pub callback: Option<u32>,
    pub version: u32,
    pub hidden: bool,
}

/// All that programs have told, in the order they came.
#[derive(Clone, Debug)]
pub struct Icons<P>(pub Vec<Icon<P>>);

impl<P> Default for Icons<P> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<P: Clone + PartialEq> Icons<P> {
    /// Takes in what the real tray has agreed to. `picture` turns the handle in it into a picture, and `program` names the one
    /// a window is of. Whether anything shows differently now.
    pub fn take(
        &mut self,
        said: &Said,
        picture: impl FnOnce(u32) -> Option<P>,
        program: impl FnOnce(u32) -> String,
    ) -> bool {
        let of = said.owner();
        let at = self.0.iter().position(|icon| icon.of == of);
        match (said.does, at) {
            (Does::Remove, Some(at)) => {
                return !self.0.remove(at).hidden;
            }
            (Does::Add | Does::Change, _) => {}
            (Does::Version, Some(at)) => {
                self.0[at].version = said.version;
                return false;
            }
            _ => return false,
        }
        // One that's changed may be from before anyone listened.
        let at = at.unwrap_or_else(|| {
            self.0.push(Icon {
                of,
                window: said.window,
                id: said.id,
                tip: String::new(),
                program: program(said.window),
                picture: None,
                callback: None,
                version: 0,
                hidden: false,
            });
            self.0.len() - 1
        });
        let icon = &mut self.0[at];
        let before = icon.clone();
        if said.does == Does::Add {
            // Its program has started again and is another window now, or says it once more.
            (icon.window, icon.id) = (said.window, said.id);
        }
        icon.callback = said.callback.or(icon.callback);
        icon.hidden = said.hidden.unwrap_or(icon.hidden);
        if let Some(tip) = &said.tip {
            icon.tip = tip.trim().to_owned();
        }
        if let Some(handle) = said.picture {
            // One that can't be read stays as it was, as it's most likely about to change again.
            let new = if handle == 0 {
                None
            } else {
                picture(handle).or(icon.picture.take())
            };
            icon.picture = new;
        }
        let seen = |icon: &Icon<P>| {
            let all = (icon.window, icon.tip.clone(), icon.picture.clone());
            (!icon.hidden).then_some(all)
        };
        seen(&before) != seen(icon)
    }

    /// Without those whose window is gone. Whether there were any.
    pub fn sweep(&mut self, is_there: impl Fn(u32) -> bool) -> bool {
        let count = self.0.len();
        self.0.retain(|icon| is_there(icon.window));
        self.0.len() != count
    }

    /// Those that show.
    pub fn seen(&self) -> Vec<Icon<P>> {
        let seen = self.0.iter().filter(|icon| !icon.hidden);
        seen.cloned().collect()
    }
}

/// Why there's nothing to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Another program stands in for the tray already.
    Taken,
    /// It would let programs without rights reach one that has them.
    Elevated,
    /// Explorer isn't running, or has no taskbar.
    NoTaskbar,
    Failed,
    /// Its section is.
    Off,
}

impl Trouble {
    pub fn why(self) -> &'static str {
        match self {
            Self::Taken => "Another program shows the tray already, such as Zebar",
            Self::Elevated => "Not while Quartz runs as administrator",
            Self::NoTaskbar => "Explorer's taskbar isn't there",
            Self::Off => "The tray is off. It's turned on in the settings",
            Self::Failed => "Windows didn't allow it. The log says more",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(does: Does, id: u32) -> Said {
        Said {
            does,
            window: 100 + id,
            id,
            named: None,
            callback: None,
            picture: None,
            tip: None,
            hidden: None,
            version: 0,
        }
    }

    fn tips(icons: &Icons<u32>) -> Vec<String> {
        icons.seen().into_iter().map(|icon| icon.tip).collect()
    }

    fn take(icons: &mut Icons<u32>, said: Said) -> bool {
        icons.take(
            &said,
            |handle| (handle != 13).then_some(handle),
            |_| "app".into(),
        )
    }

    #[test]
    fn icons_come_change_hide_and_go() {
        let mut icons = Icons::default();
        let with = |does, id, tip: &str, picture| Said {
            tip: Some(tip.into()),
            picture: Some(picture),
            callback: Some(0x8000),
            ..said(does, id)
        };
        assert!(take(&mut icons, with(Does::Add, 1, "One", 1)));
        assert!(
            take(&mut icons, with(Does::Change, 2, "Two", 2)),
            "it was there before us"
        );
        assert_eq!(tips(&icons), ["One", "Two"]);
        // The same again is nothing new, and only what's said changes.
        assert!(!take(&mut icons, with(Does::Add, 1, "One", 1)));
        let picture = |id, picture| Said {
            picture: Some(picture),
            ..said(Does::Change, id)
        };
        assert!(take(&mut icons, picture(1, 5)) && !take(&mut icons, picture(1, 5)));
        assert!(
            !take(&mut icons, picture(1, 13)),
            "a picture that can't be read"
        );
        assert_eq!((icons.0[0].picture, &*icons.0[0].tip), (Some(5), "One"));
        assert!(take(&mut icons, picture(1, 0)) && icons.0[0].picture.is_none());
        assert!(!take(
            &mut icons,
            Said {
                version: 4,
                ..said(Does::Version, 1)
            }
        ));
        assert_eq!((icons.0[0].version, icons.0[0].callback), (4, Some(0x8000)));

        let hidden = |on| Said {
            hidden: Some(on),
            ..said(Does::Change, 1)
        };
        assert!(take(&mut icons, hidden(true)) && tips(&icons) == ["Two"]);
        assert!(!take(&mut icons, picture(1, 8)), "nobody sees it");
        assert!(take(&mut icons, hidden(false)) && tips(&icons) == ["One", "Two"]);

        assert!(
            !take(&mut icons, said(Does::Focus, 1)) && !take(&mut icons, said(Does::Remove, 9))
        );
        assert!(take(&mut icons, said(Does::Remove, 1)) && tips(&icons) == ["Two"]);
        assert!(!icons.sweep(|window| window == 102) && icons.sweep(|_| false));
        assert!(icons.0.is_empty());
    }

    #[test]
    fn one_with_a_name_of_its_own_stays_itself_when_its_program_starts_again() {
        let mut icons = Icons::default();
        let named = |window| Said {
            window,
            named: Some([1; 16]),
            tip: Some("Named".into()),
            ..said(Does::Add, 1)
        };
        assert!(take(&mut icons, named(1)) && take(&mut icons, named(2)));
        assert_eq!((icons.0.len(), icons.0[0].window), (1, 2));
    }
}
