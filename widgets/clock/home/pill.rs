//! What the section says on the bar while something runs.

use super::{Focus, Phase, Run, State, time};

/// Which of those that run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Focus,
    Timer(u64),
    /// Something in a calendar, by when it starts on the clock here.
    Event(i64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pill {
    pub key: Key,
    pub title: String,
    /// What's left, if it's anything, and the widest that gets while this runs.
    pub left: Option<String>,
    pub widest: String,
    /// How much of it is over, from 0 to 1.
    pub share: f32,
    /// Neither running nor over.
    pub paused: bool,
    /// It ended, or what was before it, and nobody has seen that.
    pub lit: bool,
}

impl Pill {
    /// Of what's next in the calendars, in so many minutes.
    pub fn event(start: i64, title: &str, minutes: i64) -> Self {
        Self {
            key: Key::Event(start),
            title: title.into(),
            left: Some(match minutes {
                0 => "now".into(),
                _ => format!("{minutes} min"),
            }),
            widest: "00 min".into(),
            share: (1.0 - minutes as f32 / 60.0).clamp(0.0, 1.0),
            paused: false,
            lit: false,
        }
    }
}

/// As wide as anything counted down from `length`, as all digits are.
pub fn widest(length: i64) -> String {
    time::clock(length)
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

fn share(run: Run, length: i64, now: i64) -> f32 {
    // By whole seconds, so that it only changes when the numbers do.
    let left = time::seconds(run.left(now)) * time::SECOND;
    (1.0 - left as f32 / length.max(1) as f32).clamp(0.0, 1.0)
}

impl State {
    /// All there is to show: what ended first, then what runs, by when it ends, and then what's paused.
    pub fn pills(&self, now: i64) -> Vec<Pill> {
        let mut all = Vec::new();
        for timer in &self.timers {
            let ended = matches!(timer.run, Run::Ended(_));
            if ended && self.seen.contains(&timer.id) {
                continue;
            }
            let pill = Pill {
                key: Key::Timer(timer.id),
                title: if ended {
                    format!("{} is over", timer.title())
                } else {
                    timer.title().into()
                },
                left: (!ended).then(|| time::clock(timer.run.left(now))),
                widest: if ended {
                    String::new()
                } else {
                    widest(timer.length)
                },
                share: share(timer.run, timer.length, now),
                paused: matches!(timer.run, Run::Left(_)),
                lit: ended,
            };
            all.push((timer.run, pill));
        }
        if let Some(Focus {
            phase, length, run, ..
        }) = self.focus
        {
            let ended = matches!(run, Run::Ended(_));
            let lit = self.over.is_some();
            let title = match (ended, lit) {
                (false, _) => phase.title().into(),
                (true, true) => format!("{} is over", phase.title()),
                (true, false) => Phase::Work.title().into(),
            };
            let pill = Pill {
                key: Key::Focus,
                title,
                left: (!ended).then(|| time::clock(run.left(now))),
                widest: if ended { String::new() } else { widest(length) },
                share: if ended && !lit {
                    0.0
                } else {
                    share(run, length, now)
                },
                paused: matches!(run, Run::Left(_)) || ended && !lit,
                lit,
            };
            all.push((run, pill));
        }
        all.sort_by_key(|(run, pill)| match *run {
            _ if pill.lit => (0, self.over.map_or(0, |over| over.1)),
            Run::Ends(at) => (1, at),
            Run::Left(left) => (2, left),
            Run::Ended(at) => (3, at),
        });
        all.into_iter().map(|(_, pill)| pill).collect()
    }

    /// The one to show: the one someone turned to while it's there, unless something ended, or else the first.
    pub fn pill(&self, now: i64, turned: Option<Key>) -> Option<Pill> {
        let mut all = self.pills(now);
        let lit = all.first().is_some_and(|pill| pill.lit);
        let at = all
            .iter()
            .position(|pill| turned.is_some_and(|key| key == pill.key));
        let at = at.filter(|at| !lit || all[*at].lit).unwrap_or(0);
        (at < all.len()).then(|| all.swap_remove(at))
    }

    /// The one `by` further from the one that shows now, and around.
    pub fn turn(&self, now: i64, turned: Option<Key>, by: i32) -> Option<Key> {
        let all = self.pills(now);
        let shown = self.pill(now, turned)?.key;
        let at = all.iter().position(|pill| pill.key == shown)?;
        let to = (at as i32 + by).rem_euclid(all.len() as i32);
        Some(all[to as usize].key)
    }
}

