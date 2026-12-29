//! Whether this copy may take over a part of Windows: stand in for the tray, or start with Windows. Whatever does so needs
//! a `Yes`, which only `ask` gives, and never to anything that could be a test.

use std::path::Path;

/// That this is the owner's own copy.
#[derive(Clone, Copy, Debug)]
pub struct Yes(());

/// The owner's has neither variable, isn't built for tests, and isn't one of the programs cargo builds to run them.
fn allowed(home: bool, pretend: bool, test: bool, exe: Option<&Path>) -> bool {
    let folder = exe.and_then(Path::parent).and_then(Path::file_name);
    !home && !pretend && !test && folder.is_some_and(|folder| !folder.eq_ignore_ascii_case("deps"))
}

/// `test` is the caller's own `cfg!(test)`, as this crate is built without it for the tests of others.
pub fn ask(test: bool) -> Option<Yes> {
    let set = |name| std::env::var_os(name).is_some();
    let exe = std::env::current_exe().ok();
    let test = test || cfg!(test);
    let allowed = allowed(
        set("QUARTZ_HOME"),
        set("QUARTZ_PRETEND"),
        test,
        exe.as_deref(),
    );
    allowed.then_some(Yes(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the decision, as nothing here may come near the rest.
    #[test]
    fn nothing_that_could_be_a_test_takes_over_anything() {
        let exe = Path::new(r"C:\Quartz\quartz.exe");
        for bits in 0..8 {
            let [home, pretend, test] = [1, 2, 4].map(|bit| bits & bit != 0);
            assert_eq!(allowed(home, pretend, test, Some(exe)), bits == 0);
        }
        let deps = Path::new(r"C:\p\target\release\Deps\tray-0123.exe");
        assert!(!allowed(false, false, false, Some(deps)));
        assert!(!allowed(false, false, false, None));
        assert!(ask(false).is_none());
    }
}
