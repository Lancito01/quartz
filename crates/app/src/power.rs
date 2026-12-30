//! Whether this copy is the owner's own, and so may touch what's theirs.

/// Only the owner's own copy may, which has neither variable and isn't built for tests.
fn allowed(home: bool, pretend: bool, test: bool) -> bool {
    !home && !pretend && !test
}

/// Whether this can only be the owner's own copy.
pub fn is_real() -> bool {
    let set = |name| std::env::var_os(name).is_some();
    allowed(set("QUARTZ_HOME"), set("QUARTZ_PRETEND"), cfg!(test))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the decision, as nothing here may come near the rest.
    #[test]
    fn nothing_that_could_be_a_test_reaches_windows() {
        for bits in 0..8 {
            let [home, pretend, test] = [1, 2, 4].map(|bit| bits & bit != 0);
            assert_eq!(allowed(home, pretend, test), bits == 0, "{bits:03b}");
        }
        assert!(!allowed(false, false, cfg!(test)));
    }
}
