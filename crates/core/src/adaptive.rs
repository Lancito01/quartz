//! Whether what's behind an island is light or dark, and when that has changed for good.

/// How far past the threshold it has to go to change, either way, so that something near it doesn't go back and forth.
const HYSTERESIS: f32 = 5.0;
/// How long a page or a video has to stay on the other side, in seconds: longer than between two pictures, so that a flash
/// is over by then. Another window counts at once.
pub const HOLD: f64 = 0.15;
/// The same once it went back and forth, so that the cuts of a film don't have it do so all the time.
const RESTLESS: f64 = 0.75;
/// Even then this much longer than the time between two pictures is enough if there's no other. A film goes on after a cut,
/// and a page doesn't.
const QUIET: f64 = 0.1;
/// How soon one change has to follow another for that.
const CALM: f64 = 3.0;

/// Lightness from 0 to 100, as eyes see it (L* of CIE Lab).
pub fn lightness([blue, green, red]: [u8; 3]) -> f32 {
    let linear = |c: u8| (f32::from(c) / 255.0).powf(2.2);
    let y = 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
    if y > 0.008_856 {
        116.0 * y.cbrt() - 16.0
    } else {
        903.3 * y
    }
}

/// How light pixels (blue, green, red, alpha) are together. None if most of it can be seen through.
pub fn light_of(pixels: impl Iterator<Item = [u8; 4]>) -> Option<f32> {
    let (mut light, mut alpha, mut count) = (0.0, 0.0, 0.0);
    for [b, g, r, a] in pixels {
        light += lightness([b, g, r]);
        alpha += f32::from(a) / 255.0;
        count += 1.0;
    }
    (count > 0.0 && alpha / count > 0.5).then(|| light / count)
}

/// How light it is behind a whole bar: what's behind each of its groups, by their widths. Those not seen don't count,
/// and it's None if that's all of them.
pub fn average(groups: impl Iterator<Item = (Option<f32>, f32)>) -> Option<f32> {
    let seen = groups.filter_map(|(light, width)| Some((light?, width)));
    let (sum, all) = seen.fold((0.0, 0.0), |(sum, all), (light, width)| {
        (sum + light * width, all + width)
    });
    (all > 0.0).then(|| sum / all)
}

/// What was last seen of a window, as one pixel in every few. It tells what's behind an island when the window moves or
/// comes back, before there's another picture of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    size: (usize, usize),
    /// Lightness and alpha, by rows.
    points: Vec<[u8; 2]>,
}

impl Seen {
    /// How far these pixels are apart.
    pub const STEP: usize = 8;
    /// The lightness where nothing was seen yet.
    const NOTHING: u8 = 255;

    pub fn new(width: usize, height: usize) -> Self {
        let count = width.div_ceil(Self::STEP) * height.div_ceil(Self::STEP);
        Self {
            size: (width, height),
            points: vec![[Self::NOTHING, 0]; count],
        }
    }

    pub fn size(&self) -> (usize, usize) {
        self.size
    }

    /// Takes in a pixel (blue, green, red, alpha), if it's one of those.
    pub fn put(&mut self, x: usize, y: usize, [b, g, r, a]: [u8; 4]) {
        let (width, height) = self.size;
        if x < width && y < height && x.is_multiple_of(Self::STEP) && y.is_multiple_of(Self::STEP) {
            let at = y / Self::STEP * width.div_ceil(Self::STEP) + x / Self::STEP;
            self.points[at] = [lightness([b, g, r]).round() as u8, a];
        }
    }

    /// How light it is from one corner to another. None if nothing was seen there, or most of it can be seen through.
    pub fn light(&self, (left, top): (i32, i32), (right, bottom): (i32, i32)) -> Option<f32> {
        let points = |from: i32, to: i32, size: usize| {
            let on = |at: i32| (at.max(0) as usize).min(size).div_ceil(Self::STEP);
            on(from)..on(to)
        };
        let (columns, rows) = (
            points(left, right, self.size.0),
            points(top, bottom, self.size.1),
        );
        let (mut light, mut alpha, mut count) = (0.0, 0.0, 0.0);
        for row in rows {
            let start = row * self.size.0.div_ceil(Self::STEP);
            for [l, a] in columns.clone().map(|column| self.points[start + column]) {
                if l != Self::NOTHING {
                    light += f32::from(l);
                    alpha += f32::from(a) / 255.0;
                    count += 1.0;
                }
            }
        }
        (count > 0.0 && alpha / count > 0.5).then(|| light / count)
    }
}

/// What one island, or a whole bar, goes by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Judge {
    /// None until something has been seen.
    pub light: Option<bool>,
    /// Since when it has been on the other side.
    since: Option<f64>,
    /// When it last changed sides.
    changed: Option<f64>,
    /// How many changes there were in a row, each soon after the last, with the same thing being there.
    row: u8,
    /// When there would have been another picture of a film.
    quiet: f64,
}

impl Judge {
    fn side(&self, lightness: f32, threshold: f32) -> bool {
        match self.light {
            None => lightness >= threshold,
            Some(true) => lightness >= threshold - HYSTERESIS,
            Some(false) => lightness > threshold + HYSTERESIS,
        }
    }

    /// Takes in what's there at a time. `new` is for something else being there than before. Gives whether it changed sides.
    pub fn see(&mut self, lightness: f32, threshold: f32, new: bool, now: f64) -> bool {
        let side = self.side(lightness, threshold);
        if self.light == Some(side) {
            // A film that tried goes on.
            if self.since.take().is_some() && self.row > 1 {
                self.changed = Some(now);
            }
            return false;
        }
        let since = *self.since.get_or_insert(now);
        // A little early is a rounding of the timer.
        if self.light.is_some() && !new && now < self.until(since) - 0.02 {
            return false;
        }
        let soon = self.changed.is_some_and(|changed| now - changed <= CALM);
        self.row = match (new, soon) {
            (true, _) => 0,
            (_, true) => self.row.saturating_add(1),
            _ => 1,
        };
        // The first look isn't a change.
        self.changed = self.light.map(|_| now);
        (self.light, self.since) = (Some(side), None);
        true
    }

    /// When to look again if nothing new comes in.
    pub fn due(&self) -> Option<f64> {
        self.since.map(|since| self.until(since))
    }

    /// There was a picture, whatever is on it, and the next comes this much later at the soonest.
    pub fn drew(&mut self, now: f64, every: f64) {
        self.quiet = now + every + QUIET;
    }

    /// When something that has been there since a time counts.
    fn until(&self, since: f64) -> f64 {
        let soon = self.changed.is_some_and(|changed| since - changed <= CALM);
        if soon && self.row > 1 {
            (since + RESTLESS).min(self.quiet.max(since + HOLD))
        } else {
            since + HOLD
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightness_is_as_eyes_see_it() {
        assert!(lightness([0; 3]).abs() < 0.01 && (lightness([255; 3]) - 100.0).abs() < 0.01);
        // The grey in the middle for eyes isn't the one in the middle of the numbers.
        assert!((lightness([119; 3]) - 50.0).abs() < 1.5);
        assert!(lightness([0, 255, 0]) > lightness([0, 0, 255]));
        assert!(lightness([0, 0, 255]) > lightness([255, 0, 0]));
    }

    #[test]
    fn what_can_be_seen_through_says_nothing() {
        let white = [255; 4];
        assert_eq!(
            light_of([white; 4].into_iter()).map(f32::round),
            Some(100.0)
        );
        assert_eq!(light_of([[0; 4], [0; 4], white].into_iter()), None);
        assert_eq!(light_of(std::iter::empty()), None);
        let half = light_of([white, [0, 0, 0, 255]].into_iter()).unwrap();
        assert!((half - 50.0).abs() < 0.1);
    }

    #[test]
    fn a_whole_bar_goes_by_the_average_by_width() {
        let of = |groups: &[(Option<f32>, f32)]| average(groups.iter().copied());
        assert_eq!(of(&[(Some(90.0), 300.0), (Some(10.0), 100.0)]), Some(70.0));
        // One not seen yet, and an empty one.
        assert_eq!(
            of(&[(Some(20.0), 100.0), (None, 900.0), (Some(90.0), 0.0)]),
            Some(20.0)
        );
        assert_eq!(of(&[(None, 100.0)]), None);
        assert_eq!(of(&[]), None);
    }

    #[test]
    fn what_was_seen_of_a_window_tells_any_part_of_it() {
        let mut seen = Seen::new(100, 50);
        assert_eq!(seen.light((0, 0), (100, 50)), None);
        for (x, y) in (0..50).flat_map(|y| (0..100).map(move |x| (x, y))) {
            let grey = if x < 48 { 0 } else { 255 };
            seen.put(x, y, [grey, grey, grey, if y < 24 { 255 } else { 0 }]);
        }
        assert_eq!(seen.light((0, 0), (48, 20)), Some(0.0));
        assert_eq!(seen.light((48, 3), (100, 20)), Some(100.0));
        assert_eq!(seen.light((16, 0), (80, 20)), Some(50.0));
        // Beyond its edges there's nothing, and below it can be seen through.
        assert_eq!(seen.light((-500, -9), (40, 20)), Some(0.0));
        assert_eq!(seen.light((100, 0), (300, 20)), None);
        assert_eq!(seen.light((0, 24), (100, 50)), None);
        assert_eq!(seen.light((40, 20), (10, 0)), None);
        seen.put(100, 0, [0; 4]);
        assert_eq!(seen.size(), (100, 50));
    }

    #[test]
    fn the_first_look_and_another_window_count_at_once() {
        let mut judge = Judge::default();
        assert!(judge.see(80.0, 50.0, false, 0.0) && judge.light == Some(true));
        assert!(!judge.see(90.0, 50.0, true, 1.0));
        assert!(judge.see(10.0, 50.0, true, 1.1) && judge.light == Some(false));
        assert_eq!(judge.due(), None);
    }

    #[test]
    fn near_the_threshold_it_stays() {
        let mut judge = Judge::default();
        judge.see(50.0, 50.0, true, 0.0);
        for (time, light) in [47.0, 53.0, 45.0, 55.0].into_iter().enumerate() {
            assert!(!judge.see(light, 50.0, true, time as f64));
        }
        assert!(judge.see(44.9, 50.0, true, 9.0));
        assert!(!judge.see(55.0, 50.0, true, 10.0));
        assert!(judge.see(55.1, 50.0, true, 11.0));
    }

    #[test]
    fn a_flash_in_a_video_changes_nothing() {
        let mut judge = Judge::default();
        judge.see(10.0, 50.0, true, 0.0);
        assert!(!judge.see(95.0, 50.0, false, 1.0) && !judge.see(10.0, 50.0, false, 1.07));
        // Of cuts twice a second only the first ones count, however long that goes on, also with few pictures.
        for each in [2, 5] {
            judge = Judge::default();
            judge.see(10.0, 50.0, true, 0.0);
            let cuts = (40..400).filter(|step| step % each == 0).filter(|step| {
                let light = if step / 10 % 2 == 0 { 95.0 } else { 10.0 };
                let at = f64::from(*step) * 0.05;
                judge.drew(at, f64::from(each) * 0.05);
                judge.see(light, 50.0, false, at)
            });
            assert!(cuts.count() <= 8);
        }
        // A page that goes back and forth and then stops is right soon after.
        judge = Judge::default();
        judge.see(10.0, 50.0, true, 0.0);
        for step in 1..=9 {
            let at = f64::from(step) * 0.2;
            judge.drew(at, 0.1);
            let light = if step % 2 == 1 { 95.0 } else { 10.0 };
            judge.see(light, 50.0, false, at);
            if let Some(due) = judge.due().filter(|due| *due < at + 0.2) {
                judge.see(light, 50.0, false, due);
            }
        }
        assert!(
            judge
                .due()
                .is_none_or(|due| due <= 1.8 + 0.1 + QUIET + 0.001)
        );
        if let Some(due) = judge.due() {
            judge.see(95.0, 50.0, false, due);
        }
        assert_eq!(judge.light, Some(true));
        judge = Judge::default();
        judge.see(10.0, 50.0, true, 22.0);
        assert!(!judge.see(95.0, 50.0, false, 30.0));
        // A page that stays that way doesn't draw itself again, so it's asked for.
        assert_eq!(judge.due(), Some(30.0 + HOLD));
        assert!(judge.see(95.0, 50.0, false, 30.0 + HOLD - 0.01));
        assert_eq!(judge.due(), None);
    }
}
