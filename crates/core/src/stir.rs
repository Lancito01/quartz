//! When to have Windows look anew at what's behind the glass: while windows move, and for a while after, as its own
//! animations say nothing of themselves.

/// The least time between two looks, in seconds.
const EVERY: f64 = 0.016;
/// When it's done once more after the last thing that happened.
const AFTER: [f64; 3] = [0.05, 0.15, 0.3];

#[derive(Clone, Copy, Debug, Default)]
pub struct Stir {
    /// The last thing that happened, while something is still to be done for it.
    at: Option<f64>,
    /// Whether that has been looked at.
    seen: bool,
    /// How many looks there were since.
    after: usize,
    looked: Option<f64>,
}

impl Stir {
    /// Something happened.
    pub fn stir(&mut self, now: f64) {
        (self.at, self.seen, self.after) = (Some(now), false, 0);
    }

    /// When to look. None while nothing goes on.
    pub fn due(&self) -> Option<f64> {
        let at = self.at?;
        if self.seen {
            return AFTER.get(self.after).map(|after| at + after);
        }
        Some(self.looked.map_or(at, |looked| at.max(looked + EVERY)))
    }

    /// Gives whether to look now.
    pub fn look(&mut self, now: f64) -> bool {
        if self.due().is_none_or(|due| now < due) {
            return false;
        }
        if self.seen {
            // One that comes late is for all it's late for.
            let gone = now - self.at.unwrap_or(now);
            self.after = AFTER.iter().filter(|after| **after <= gone).count();
        }
        (self.seen, self.looked) = (true, Some(now));
        if self.after == AFTER.len() {
            self.at = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When it looks, by a clock of a thousandth of a second.
    fn looks(happens: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut stir = Stir::default();
        let step = |ms: u32| {
            let now = f64::from(ms) / 1000.0;
            if happens(ms) {
                stir.stir(now);
            }
            stir.look(now).then_some(ms)
        };
        (0..2000).filter_map(step).collect()
    }

    #[test]
    fn it_looks_at_once_and_a_few_times_after() {
        // A thousandth late is the rounding of the clock here.
        let near = |all: &[u32], wanted: &[u32]| {
            let late = |(at, want): (&u32, &u32)| (0..=1).contains(&(at - want));
            all.len() == wanted.len() && all.iter().zip(wanted).all(late)
        };
        assert!(near(&looks(|ms| ms == 100), &[100, 150, 250, 400]));
        assert!(looks(|_| false).is_empty());
    }

    #[test]
    fn a_window_that_is_dragged_is_not_looked_at_for_every_step() {
        let all = looks(|ms| (100..600).contains(&ms));
        assert!(all[0] == 100 && all.windows(2).all(|pair| pair[1] - pair[0] >= 16));
        assert!((30..36).contains(&all.len()), "{all:?}");
        assert!(all.iter().filter(|at| **at > 610).count() == 3 && all[all.len() - 1] < 902);
    }

    #[test]
    fn a_late_look_is_one() {
        let mut stir = Stir::default();
        stir.stir(0.0);
        assert!(stir.look(0.0) && stir.look(0.2));
        assert_eq!(stir.due(), Some(0.3));
        assert!(stir.look(0.9) && stir.due().is_none() && !stir.look(1.0));
    }
}
