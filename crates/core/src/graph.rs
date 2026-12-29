//! Readings over the last minutes, and the scale they're drawn to.

use crate::{load, settings::NetworkUnits};
use std::collections::VecDeque;

/// How many seconds a graph shows.
pub const SPAN: f64 = 120.0;
/// Without a reading for this long, what's there isn't what has just been.
const GAP: f64 = 6.0;
/// Two that are closer than this are one.
const SAME: f64 = 0.5;

/// Pairs of values with when they were read, in seconds. A graph of one thing leaves the other at 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History(VecDeque<(f64, [f64; 2])>);

impl History {
    pub fn push(&mut self, at: f64, values: [f64; 2]) {
        if let Some(&(last, _)) = self.0.back() {
            if at - last > GAP || at < last {
                self.0.clear();
            } else if at - last < SAME {
                if let Some(back) = self.0.back_mut() {
                    back.1 = values;
                }
                return;
            }
        }
        self.0.push_back((at, values));
        // Two from before the span stay, for the line to reach the edge also while it glides on to the next one.
        while self.0.get(2).is_some_and(|(then, _)| *then <= at - SPAN) {
            self.0.pop_front();
        }
    }

    pub fn last(&self) -> [f64; 2] {
        self.0.back().map_or([0.0; 2], |(_, values)| *values)
    }

    /// The most there is of either.
    pub fn peak(&self) -> f64 {
        let all = self.0.iter().flat_map(|(_, values)| values);
        all.fold(0.0, |most, value| most.max(*value))
    }

    /// One of the two as points from 0 to 1: across by when it was read, the newest at the right end, and up to `top`.
    /// The root keeps small values in sight beside a burst.
    pub fn line(&self, which: usize, top: f64) -> Vec<(f32, f32)> {
        let up = self.levels(which, top).into_iter();
        up.map(|(across, up)| (across, up.sqrt())).collect()
    }

    /// The same without the root, for percentages.
    pub fn levels(&self, which: usize, top: f64) -> Vec<(f32, f32)> {
        let Some(&(end, _)) = self.0.back() else {
            return Vec::new();
        };
        let point = |&(at, values): &(f64, [f64; 2])| {
            let up = (values[which] / top).clamp(0.0, 1.0);
            ((1.0 - (end - at) / SPAN) as f32, up as f32)
        };
        self.0.iter().map(point).collect()
    }
}

/// How far a line has moved to the left since it was `old`, by the width of the graph: 0 unless it only got one more.
pub fn moved(old: &[(f32, f32)], new: &[(f32, f32)]) -> f32 {
    const CLOSE: f32 = 0.002;
    let ([.., before, last], [.., second, next]) = (old, new) else {
        return 0.0;
    };
    let by = next.0 - second.0;
    // The step before is the same one in both, unless nothing was added.
    let steps = new.len() > 2 && {
        let third = new[new.len() - 3];
        ((last.0 - before.0) - (second.0 - third.0)).abs() < CLOSE
    };
    let replaced = old.len() == new.len() && old[..old.len() - 1] == new[..new.len() - 1];
    if steps && !replaced { by } else { 0.0 }
}

/// The top of a graph of rates with this peak, both in bytes a second, and how it's said: 1, 2 or 5 of a unit, or ten or
/// a hundred times that. It's never so low that a quiet line looks busy.
pub fn top(peak: f64, units: NetworkUnits) -> (f64, String) {
    let (step, per_byte, least): (f64, f64, f64) = match units {
        NetworkUnits::Bytes => (1024.0, 1.0, 1024.0 * 1024.0),
        NetworkUnits::Bits => (1000.0, 8.0, 10e6),
    };
    let wanted = (peak * per_byte).max(least);
    let mut unit = 1.0;
    while wanted / unit >= step {
        unit *= step;
    }
    let mut ten = 1.0;
    let round = loop {
        let found = [1.0, 2.0, 5.0].map(|n| n * ten);
        if let Some(found) = found.into_iter().find(|n| n * unit >= wanted) {
            break found;
        }
        ten *= 10.0;
    };
    // A thousand of one is said as one of the next.
    let top = if round >= 1000.0 {
        step * unit
    } else {
        round * unit
    };
    let (number, name) = load::rate(top / per_byte, units);
    let number = match number.split_once('.') {
        Some((whole, after)) if after.bytes().all(|b| b == b'0') => whole.to_owned(),
        _ => number,
    };
    (top / per_byte, format!("{number} {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: f64 = 1048576.0;

    #[test]
    fn the_scale_is_round_and_never_too_low() {
        let bytes = |peak| top(peak, NetworkUnits::Bytes);
        assert_eq!(bytes(0.0), (MIB, "1 MiB/s".into()));
        assert_eq!(bytes(3000.0).1, "1 MiB/s");
        assert_eq!(bytes(1.2 * MIB).1, "2 MiB/s");
        assert_eq!(bytes(120.0 * MIB).1, "200 MiB/s");
        assert_eq!(bytes(700.0 * MIB), (1024.0 * MIB, "1 GiB/s".into()));
        assert_eq!(bytes(3.0 * 1024.0 * MIB).1, "5 GiB/s");
        let bits = |peak| top(peak, NetworkUnits::Bits);
        assert_eq!(bits(0.0), (10e6 / 8.0, "10 Mb/s".into()));
        assert_eq!(bits(3e9 / 8.0).1, "5 Gb/s");
        for peak in [1.0, 5e3, 7e6, 2e9, 9e12] {
            assert!(bytes(peak).0 >= peak && bits(peak).0 >= peak, "{peak}");
        }
    }

    #[test]
    fn a_line_moves_by_what_was_added() {
        let mut history = History::default();
        for at in 0..80 {
            history.push(f64::from(at) * 2.0, [f64::from(at % 7), 0.0]);
        }
        let old = history.levels(0, 10.0);
        assert_eq!(moved(&old, &old), 0.0);
        assert_eq!(moved(&[], &old), 0.0);
        // Read again at once, it takes the place of the last.
        history.push(158.2, [9.0, 0.0]);
        assert_eq!(moved(&old, &history.levels(0, 10.0)), 0.0);
        history.push(160.1, [3.0, 0.0]);
        let new = history.levels(0, 10.0);
        let by = moved(&old, &new);
        assert!((by - 2.1 / 120.0).abs() < 1e-4, "{by}");
        // Put back by that, it still reaches the left end.
        assert!(new[0].0 + by <= 0.0);
        // Another scale is no other movement.
        assert_eq!(moved(&old, &history.levels(0, 20.0)), by);
    }

    #[test]
    fn history_keeps_the_last_minutes() {
        let mut history = History::default();
        assert_eq!((history.last(), history.peak()), ([0.0; 2], 0.0));
        assert!(history.line(0, 1.0).is_empty());
        for second in 0..200 {
            history.push(f64::from(second) * 2.0, [f64::from(second), 1.0]);
        }
        let line = history.line(0, 199.0);
        assert_eq!(line.len(), 62);
        assert_eq!((line[1].0, line[61]), (0.0, (1.0, 1.0)));
        assert_eq!(history.peak(), 199.0);
        // A quarter of the top is halfway up.
        assert_eq!(history.line(1, 4.0)[61].1, 0.5);
        history.push(398.1, [5.0, 6.0]);
        assert_eq!(
            (history.line(0, 1.0).len(), history.last()),
            (62, [5.0, 6.0])
        );
        // After a while without any, as after sleep, it starts over.
        history.push(500.0, [2.0, 2.0]);
        assert_eq!((history.line(0, 2.0).len(), history.peak()), (1, 2.0));
    }
}
