//! Which programs listen through a microphone or look through a camera right now.

/// One program, with all of its processes.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct User {
    /// What its file is called, lowercase and without `.exe`.
    pub file: String,
    pub name: String,
    pub microphone: bool,
    pub camera: bool,
}

impl User {
    pub fn uses(&self) -> &'static str {
        match (self.microphone, self.camera) {
            (true, true) => "Microphone and camera",
            (false, true) => "Camera",
            _ => "Microphone",
        }
    }
}

/// One for each program, by name.
pub fn joined(all: impl IntoIterator<Item = User>) -> Vec<User> {
    let mut joined: Vec<User> = Vec::new();
    for user in all {
        match joined.iter_mut().find(|known| known.file == user.file) {
            Some(known) => {
                known.microphone |= user.microphone;
                known.camera |= user.camera;
            }
            None => joined.push(user),
        }
    }
    joined.sort_by_cached_key(|user| (user.name.to_lowercase(), user.file.clone()));
    joined
}

fn names(quiet: &str) -> impl Iterator<Item = &str> {
    quiet
        .split(';')
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

/// Whether someone wrote this program down, by its name or its file.
pub fn is_quiet(user: &User, quiet: &str) -> bool {
    names(quiet).any(|name| {
        let name = name.to_lowercase();
        let file = name.strip_suffix(".exe").unwrap_or(&name);
        name == user.name.to_lowercase() || file == user.file && !file.is_empty()
    })
}

/// The names with this program added, or taken out if it's one of them.
pub fn turned(user: &User, quiet: &str) -> String {
    let others = names(quiet).filter(|name| !is_quiet(user, name));
    let mut all: Vec<&str> = others.collect();
    if !is_quiet(user, quiet) {
        all.push(&user.name);
    }
    all.join("; ")
}

/// Whether a microphone and a camera are in use by any but the `quiet` ones, which are names with `;` between.
pub fn seen(all: &[User], quiet: &str) -> [bool; 2] {
    let counted = all.iter().filter(|user| !is_quiet(user, quiet));
    counted.fold([false; 2], |[microphone, camera], user| {
        [microphone | user.microphone, camera | user.camera]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(file: &str, name: &str, microphone: bool, camera: bool) -> User {
        User {
            file: file.into(),
            name: name.into(),
            microphone,
            camera,
        }
    }

    #[test]
    fn a_program_is_there_once_and_can_be_left_out() {
        let all = joined([
            user("zoom", "Zoom", true, false),
            user("wavelink", "Wave Link", true, false),
            user("zoom", "Zoom", false, true),
        ]);
        let uses: Vec<_> = all.iter().map(|one| (&*one.name, one.uses())).collect();
        assert_eq!(
            uses,
            [
                ("Wave Link", "Microphone"),
                ("Zoom", "Microphone and camera")
            ]
        );
        assert_eq!(seen(&all, ""), [true, true]);
        assert_eq!(seen(&all, " ZOOM ;"), [true, false]);
        assert_eq!(seen(&all, "wave link; zoom.exe"), [false, false]);
        assert_eq!(seen(&all, "Zoo"), [true, true]);
        assert_eq!(seen(&[], ""), [false, false]);
        let (link, zoom) = (&all[0], &all[1]);
        let quiet = turned(link, "Other;");
        assert_eq!(quiet, "Other; Wave Link");
        assert_eq!(turned(zoom, "wavelink.exe; ZOOM"), "wavelink.exe");
        assert_eq!(turned(link, &quiet), "Other");
        // One Windows says nothing about isn't meant by nothing.
        assert!(!is_quiet(&user("", "A program", true, false), ";.exe;"));
    }
}
