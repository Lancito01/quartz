//! Which player the bar shows, and how far along it is.

/// Windows counts time in these.
const PER_SECOND: f64 = 1e7;
/// What a player says about its time is of no use after this long, and neither from the future.
const STALE: i64 = 24 * 3600 * PER_SECOND as i64;

/// How far a player was at one moment, as moments are counted by Windows. Players only say so now and then.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Timeline {
    /// In seconds.
    pub position: f64,
    pub end: f64,
    /// When it was there.
    pub at: i64,
}

impl Timeline {
    /// From what a player says, heard at `now`. None without a length, as with a live stream.
    pub fn of(position: i64, start: i64, end: i64, at: i64, now: i64) -> Option<Self> {
        let seconds = |ticks: i64| ticks as f64 / PER_SECOND;
        let known = (0..STALE).contains(&(now - at));
        (end > start).then(|| Self {
            position: seconds(position - start),
            end: seconds(end - start),
            at: if known { at } else { now },
        })
    }

    /// Where it is at `now`, in seconds.
    pub fn position(&self, now: i64, playing: bool) -> f64 {
        let since = if playing {
            (now - self.at) as f64 / PER_SECOND
        } else {
            0.0
        };
        (self.position + since.max(0.0)).clamp(0.0, self.end)
    }

    /// The same, but as it is at `now`, for when it stops or goes on.
    pub fn held(&self, now: i64, was_playing: bool) -> Self {
        Self {
            position: self.position(now, was_playing),
            at: now,
            ..*self
        }
    }

    /// How long until that's something else to see, in milliseconds: the next second, or a small step around a ring.
    /// None at the end, where some players stay without saying so.
    pub fn next(&self, now: i64, as_text: bool) -> Option<u32> {
        let position = self.position(now, true);
        if position >= self.end {
            return None;
        }
        let wait = if as_text {
            // A little later, so as not to wake up just before.
            (position.floor() + 1.0 - position) * 1000.0 + 15.0
        } else {
            self.end * 1000.0 / 200.0
        };
        let least = if as_text { 15.0 } else { 1000.0 };
        Some(wait.clamp(least, 5000.0) as u32)
    }

    /// Seconds like `1:05`.
    pub fn clock(seconds: f64) -> String {
        clock(seconds)
    }

    /// Like `1:05/3:20`.
    pub fn text(&self, now: i64, playing: bool) -> String {
        format!("{}/{}", clock(self.position(now, playing)), clock(self.end))
    }

    /// The widest that text can get.
    pub fn widest(&self) -> String {
        format!("{0}/{0}", clock(self.end))
    }
}

/// Like `1:05`.
fn clock(seconds: f64) -> String {
    let whole = seconds as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A player picked with the wheel. It lasts until Windows moves on to another, which `over` remembers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub over: Option<String>,
}

/// Which of the players shows: the picked one while that counts, or the one Windows has in front.
pub fn shown(ids: &[String], current: Option<&str>, choice: Option<&Choice>) -> Option<usize> {
    let find = |id: &str| ids.iter().position(|other| other == id);
    choice
        .filter(|choice| choice.over.as_deref() == current)
        .and_then(|choice| find(&choice.id))
        .or_else(|| find(current?))
}

/// The ones to try after `from`, in turn, going `by` steps and round at the ends.
pub fn after(count: usize, from: usize, by: i32) -> impl Iterator<Item = usize> {
    let step = by.signum() as isize;
    (1..count as isize)
        .map(move |far| (from as isize + step * far).rem_euclid(count as isize) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: i64 = PER_SECOND as i64;

    #[test]
    fn time_goes_on_only_while_it_plays() {
        let now = 1_000 * SECOND;
        let line = Timeline::of(65 * SECOND, 0, 200 * SECOND, now - 5 * SECOND, now).unwrap();
        assert_eq!(line.position(now, true), 70.0);
        assert_eq!(line.position(now, false), 65.0);
        assert_eq!(line.text(now, true), "1:10/3:20");
        assert_eq!(line.widest(), "3:20/3:20");
        assert_eq!(line.position(now + 900 * SECOND, true), 200.0);
        // Paused ten seconds later, it stays there.
        let held = line.held(now + 10 * SECOND, true);
        assert_eq!(held.position(now + 60 * SECOND, false), 80.0);
        assert_eq!(line.next(now + SECOND / 4, true), Some(765));
        assert_eq!(line.next(now, false), Some(1000));
        assert_eq!(line.next(now + 900 * SECOND, true), None);
        let long = Timeline::of(0, 0, 3_725 * SECOND, now, now).unwrap();
        assert_eq!(long.text(now, true), "0:00/1:02:05");
        assert_eq!(long.next(now, false), Some(5000));
    }

    #[test]
    fn what_a_player_says_can_make_no_sense() {
        let now = 9 * STALE;
        assert_eq!(Timeline::of(5, 0, 0, now, now), None);
        for at in [0, now + SECOND] {
            let line = Timeline::of(3 * SECOND, 0, 9 * SECOND, at, now).unwrap();
            assert_eq!(line.position(now, true), 3.0);
        }
        // Counted from its start, which isn't always zero.
        let line = Timeline::of(13 * SECOND, 10 * SECOND, 20 * SECOND, now, now).unwrap();
        assert_eq!((line.position, line.end), (3.0, 10.0));
    }

    #[test]
    fn a_picked_player_stays_until_windows_moves_on() {
        let ids = ["a", "b", "c"].map(String::from);
        let choice = Choice {
            id: "c".into(),
            over: Some("a".into()),
        };
        assert_eq!(shown(&ids, Some("a"), None), Some(0));
        assert_eq!(shown(&ids, Some("a"), Some(&choice)), Some(2));
        assert_eq!(shown(&ids, Some("b"), Some(&choice)), Some(1));
        // The picked one is gone.
        assert_eq!(shown(&ids[..2], Some("a"), Some(&choice)), Some(0));
        assert_eq!(shown(&[], None, Some(&choice)), None);
        assert_eq!(after(3, 2, 1).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(after(3, 0, -1).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(after(1, 0, 1).count(), 0);
    }
}
