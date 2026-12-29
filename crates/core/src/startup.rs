//! Whether Quartz starts with Windows, from what the registry says: the program to start, and whether Windows' own settings
//! allow it.

/// What's written for this program to be started: its path in quotes, as it can have spaces.
pub fn line(exe: &str) -> String {
    format!("\"{exe}\"")
}

/// The program a line starts.
fn program(line: &str) -> &str {
    let line = line.trim();
    match line.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        // Without quotes it can only be told by its ending.
        None => {
            let end = line.to_ascii_lowercase().find(".exe").map(|at| at + 4);
            &line[..end.unwrap_or(line.len())]
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Startup {
    #[default]
    Off,
    On,
    /// A copy at another place starts, which this one may have been before it was moved.
    Elsewhere(String),
    /// Turned off in Windows' own settings, or the task manager.
    Forbidden,
}

impl Startup {
    /// `run` is the line for Quartz, and `approved` what Windows' settings keep about it.
    pub fn of(run: Option<&str>, approved: Option<&[u8]>, exe: &str) -> Self {
        let Some(run) = run else { return Self::Off };
        let there = program(run);
        // An odd first byte is off, and the rest says since when.
        if approved
            .and_then(<[u8]>::first)
            .is_some_and(|first| first & 1 == 1)
        {
            Self::Forbidden
        } else if there
            .replace('/', "\\")
            .eq_ignore_ascii_case(&exe.replace('/', "\\"))
        {
            Self::On
        } else {
            Self::Elsewhere(there.into())
        }
    }

    pub fn is_on(&self) -> bool {
        *self == Self::On
    }

    /// What the settings say about it, and whether it can't be changed there.
    pub fn about(&self) -> Option<(String, bool)> {
        match self {
            Self::Off | Self::On => None,
            Self::Elsewhere(path) => Some((
                format!(
                    "Windows starts another copy now, which may be gone:\n{path}\nTurned on, this one starts instead."
                ),
                false,
            )),
            Self::Forbidden => Some((
                "Turned off in Windows' own settings, which come first.\n\
                 Turn Quartz on under Apps > Startup there."
                    .into(),
                true,
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_on_only_for_this_program_and_if_windows_allows_it() {
        let exe = r"D:\My apps\Quartz\quartz.exe";
        let of = |run: Option<&str>, approved: Option<&[u8]>| Startup::of(run, approved, exe);
        assert_eq!(of(None, None), Startup::Off);
        assert_eq!(of(None, Some(&[3])), Startup::Off);
        let ours = line(exe);
        for approved in [None, Some(&[2, 0, 0][..]), Some(&[6]), Some(&[])] {
            assert_eq!(of(Some(&ours), approved), Startup::On);
        }
        assert_eq!(of(Some(&ours.to_uppercase()), None), Startup::On);
        assert_eq!(of(Some(exe), None), Startup::On);
        assert_eq!(of(Some(&ours), Some(&[3, 0, 0, 0, 9])), Startup::Forbidden);
        let moved = of(Some(r#""C:\old place\quartz.exe" more"#), None);
        assert_eq!(moved, Startup::Elsewhere(r"C:\old place\quartz.exe".into()));
        assert!(
            !moved.is_on()
                && moved
                    .about()
                    .is_some_and(|(text, off)| text.contains("old place") && !off)
        );
        assert!(Startup::Forbidden.about().unwrap().1 && Startup::On.about().is_none());
    }
}
