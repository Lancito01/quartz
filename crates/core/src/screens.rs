//! Which monitors have a bar.

/// What `bar.monitor` says for a bar on each, and for the main one.
pub const ALL: &str = "all";
pub const PRIMARY: &str = "primary";

/// The numbers of the monitors that get a bar, the main one first. `all` has their names, and whether they're the primary
/// one. A monitor that isn't there gives the primary one, so that there's always a bar.
pub fn chosen(setting: &str, all: &[(&str, bool)]) -> Vec<usize> {
    let primary = all.iter().position(|(_, primary)| *primary).unwrap_or(0);
    let named = all
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case(setting));
    match named {
        _ if all.is_empty() => Vec::new(),
        Some(index) => vec![index],
        None if setting.eq_ignore_ascii_case(ALL) => {
            let others = (0..all.len()).filter(|index| *index != primary);
            std::iter::once(primary).chain(others).collect()
        }
        None => vec![primary],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUR: [(&str, bool); 4] = [
        (r"\\.\DISPLAY2", false),
        (r"\\.\DISPLAY1", true),
        (r"\\.\DISPLAY3", false),
        (r"\\.\DISPLAY4", false),
    ];

    #[test]
    fn the_main_one_is_first() {
        assert_eq!(chosen(ALL, &FOUR), [1, 0, 2, 3]);
        assert_eq!(chosen(PRIMARY, &FOUR), [1]);
    }

    #[test]
    fn one_can_be_chosen_and_be_gone() {
        assert_eq!(chosen(r"\\.\display3", &FOUR), [2]);
        assert_eq!(chosen(r"\\.\DISPLAY9", &FOUR), [1]);
        assert_eq!(chosen(ALL, &FOUR[2..]), [0, 1]);
        assert_eq!(chosen(ALL, &[]), [0; 0]);
    }
}
