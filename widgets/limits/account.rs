//! Reading what they and the owner keep about it, telling accounts apart, and what
//! that means now. Moments are seconds since 1970, so neither the time zone nor summer time changes them.

use quartz_widget::{
    Day,
    duration,
    flyout::{Ink, Look, Part, Role, Sheet, Sign},
    json::{self, Value},
    lay::{self, Column, NEAR, PAD, SMALL, TITLE},
    Rect,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
/// An account nothing was heard of for so long is left out once all of its limits have started over.
const FORGET: i64 = 7 * DAY;
/// How far apart two ends of the same limit can be said to be.
const SAME_END: i64 = 120;
/// More of these than this in one file aren't looked at.
const MOST: usize = 20;

const HOURS_5: &str = "5 hours";
const WEEK: &str = "Week";

/// How much of a limit was used at one moment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// Tells it from others of the account.
    pub label: String,
    /// In percent.
    pub used: f32,
    /// When it starts over, if that's said.
    pub resets: Option<i64>,
    /// How long it goes on for.
    pub minutes: Option<i64>,
    /// When it was read.
    pub at: i64,
}

/// Whether it lasts until it starts over, if it's used on as fast as it was until it was read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Lasts,
    /// Used up at this moment.
    Until(i64),
}

impl Limit {
    fn end(&self) -> Option<i64> {
        // Without knowing when it started, it's over at the latest once all of its time has passed.
        self.resets
            .or_else(|| Some(self.at.saturating_add(self.minutes?.saturating_mul(60))))
    }

    /// Whether it has started over since it was read, so that what was used says nothing any more.
    pub fn is_over(&self, now: i64) -> bool {
        self.end().is_some_and(|end| end <= now)
    }

    /// Whether nothing can be said of it: it was read longer ago than it goes on for, and when it starts over wasn't said. It
    /// may have started over long ago and been used a lot since.
    pub fn is_unknown(&self, now: i64) -> bool {
        self.resets.is_none() && self.is_over(now)
    }

    /// What's left, in percent. Never nothing while there's something, and full once it has started over.
    pub fn left(&self, now: i64) -> u8 {
        if self.is_over(now) {
            return 100;
        }
        let left = 100 - self.used.clamp(0.0, 100.0).round() as u8;
        if self.used < 100.0 { left.max(1) } else { left }
    }

    /// None while it can't be told, as at the very start.
    pub fn pace(&self) -> Option<Pace> {
        let (end, long) = (self.resets?, self.minutes?.checked_mul(60)?);
        let start = end.checked_sub(long)?;
        let gone = self.at.checked_sub(start)?;
        if long <= 0 || gone < long / 20 || gone > long || self.used >= 100.0 {
            return None;
        }
        if self.used <= 0.0 {
            return Some(Pace::Lasts);
        }
        let out = start + (gone as f64 * 100.0 / f64::from(self.used)) as i64;
        Some(if out >= end {
            Pace::Lasts
        } else {
            Pace::Until(out)
        })
    }

    /// The same limit from two places: the newer reading, with what only the other says if that's still about it.
    fn join(self, other: Self) -> Self {
        let (mut new, old) = if (other.at, other.used) > (self.at, self.used) {
            (other, self)
        } else {
            (self, other)
        };
        if new.resets.is_none() {
            let same = |end: &i64| *end > new.at && new.used + 1.0 >= old.used;
            new.resets = old.resets.filter(same);
        }
        new.minutes = new.minutes.or(old.minutes);
        new
    }
}

/// Whose plan it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    Claude,
    Codex,
    Own,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    /// The same from two places is the same account.
    pub id: String,
    pub name: String,
    pub maker: Maker,
    pub limits: Vec<Limit>,
}

impl Account {
    fn new(name: &str, maker: Maker, limits: Vec<Limit>) -> Self {
        Self {
            id: name.to_lowercase(),
            name: name.into(),
            maker,
            limits,
        }
    }

    /// Until when it's worth showing.
    fn until(&self) -> Option<i64> {
        let ends = self
            .limits
            .iter()
            .map(|limit| Some(limit.end()?.max(limit.at + FORGET)));
        // One that never ends is worth it for good.
        ends.collect::<Option<Vec<_>>>()?.into_iter().max()
    }

    pub fn is_known(&self, now: i64) -> bool {
        self.limits.iter().any(|limit| !limit.is_unknown(now)) && self.until().is_none_or(|until| until > now)
    }

    /// Of the limit that's soonest full again, which is the shortest: the plan's own before those of a model.
    pub fn left(&self, now: i64) -> u8 {
        let known = self.limits.iter().filter(|limit| !limit.is_unknown(now));
        let soonest = known.min_by_key(|limit| {
            let minutes = limit.minutes.unwrap_or(i64::MAX);
            (limit.label.contains(','), minutes, limit.left(now))
        });
        soonest.map_or(100, |limit| limit.left(now))
    }
}

/// The next moment at which something is different by itself.
pub fn next(accounts: &[Account], now: i64) -> Option<i64> {
    let ends = accounts
        .iter()
        .flat_map(|one| one.limits.iter().filter_map(Limit::end));
    let gone = accounts.iter().filter_map(Account::until);
    ends.chain(gone).filter(|at| *at > now).min()
}

/// Each account once, with the newest of each limit.
pub fn merge(all: Vec<Account>) -> Vec<Account> {
    let mut merged: Vec<Account> = Vec::new();
    for account in all {
        let Some(there) = merged.iter_mut().find(|one| one.id == account.id) else {
            merged.push(account);
            continue;
        };
        for limit in account.limits {
            match there.limits.iter_mut().find(|one| one.label == limit.label) {
                Some(same) => *same = same.clone().join(limit),
                None => there.limits.push(limit),
            }
        }
    }
    merged
}

fn percent(used: f64) -> Option<f32> {
    (used.is_finite() && used >= 0.0).then_some(used as f32)
}

/// How long a limit goes on for, in words.
fn long(minutes: Option<i64>) -> String {
    let some = |count: i64, unit: &str| {
        let more = if count == 1 { "" } else { "s" };
        format!("{count} {unit}{more}")
    };
    match minutes {
        None => "Limit".into(),
        Some(300) => HOURS_5.into(),
        Some(1440) => "Day".into(),
        Some(10080) => WEEK.into(),
        Some(40320..=44640) => "Month".into(),
        Some(many) if many % 1440 == 0 => some(many / 1440, "day"),
        Some(many) if many % 60 == 0 => some(many / 60, "hour"),
        Some(many) => some(many, "minute"),
    }
}

/// A moment as programs write it: `2027-02-01`, with or without a time like `T18:30:00.5`, and that with `Z` or an offset
/// like `+02:00`. Without one it's that of Greenwich.
pub fn moment(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, time) = text.split_once(['T', 't', ' ']).unwrap_or((text, ""));
    let day = Day::parse(date)?.number().checked_mul(DAY)?;
    let pair = |text: &str| -> Option<(i64, i64)> {
        let (hours, minutes) = text.split_once(':')?;
        let number = |text: &str| text.parse::<u8>().ok().map(i64::from);
        Some((number(hours)?, number(minutes)?)).filter(|(h, m)| *h < 24 && *m < 60)
    };
    if time.is_empty() {
        return Some(day);
    }
    let time = time.trim_end_matches(['Z', 'z']);
    let (time, off) = match time.rfind(['+', '-']) {
        Some(at) => {
            let (hours, minutes) = pair(&time[at + 1..])?;
            let off = hours * HOUR + minutes * 60;
            (
                &time[..at],
                if time[at..].starts_with('-') {
                    -off
                } else {
                    off
                },
            )
        }
        None => (time, 0),
    };
    let (clock, seconds) = match time.match_indices(':').nth(1) {
        Some((at, _)) => (&time[..at], time[at + 1..].parse::<f64>().ok()?),
        None => (time, 0.0),
    };
    let (hours, minutes) = pair(clock)?;
    let seconds = (0.0..61.0).contains(&seconds).then_some(seconds as i64)?;
    Some(day + hours * HOUR + minutes * 60 + seconds - off)
}

// The Claude app ------------------------------------------------------------------------------------------------------------

/// What the Claude app keeps for each organization, the oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Org {
    id: String,
    samples: Vec<Vec<Limit>>,
}

/// Enough to compare with what Claude Code says.
const SAMPLES: usize = 64;

/// The app's names. There are more, for things that never got a name people know, and for what's paid on top.
const APP: [(&str, &str, i64); 6] = [
    ("fh", HOURS_5, 300),
    ("sd", WEEK, 10080),
    ("so", "Week, Opus", 10080),
    ("sn", "Week, Sonnet", 10080),
    ("oa", "Week, other apps", 10080),
    ("cw", "Week, Cowork", 10080),
];

/// `plan-usage-history.json` of the Claude app. It doesn't say when anything starts over. None if it isn't as expected.
pub fn claude_app(text: &str) -> Option<Vec<Org>> {
    #[derive(Deserialize)]
    struct File {
        version: u32,
        samples: Vec<Sample>,
    }
    #[derive(Deserialize)]
    struct Sample {
        t: f64,
        org: Option<String>,
        u: Option<HashMap<String, Option<f64>>>,
        // Before the second version.
        fh: Option<f64>,
        sd: Option<f64>,
    }
    let File { version, samples } = json::from_str(text).ok()?;
    if !(1..=2).contains(&version) {
        return None;
    }
    let mut orgs: Vec<Org> = Vec::new();
    for sample in samples {
        let at = (sample.t / 1000.0) as i64;
        let old = || HashMap::from([("fh".into(), sample.fh), ("sd".into(), sample.sd)]);
        let used = sample.u.unwrap_or_else(old);
        let limits = APP.iter().filter_map(|(key, label, minutes)| {
            Some(Limit {
                label: (*label).into(),
                used: percent((*used.get(*key)?)?)?,
                resets: None,
                minutes: Some(*minutes),
                at,
            })
        });
        let (limits, id) = (limits.collect::<Vec<_>>(), sample.org.unwrap_or_default());
        if limits.is_empty() {
            continue;
        }
        match orgs.iter_mut().find(|org| org.id == id) {
            Some(org) => org.samples.push(limits),
            None => orgs.push(Org {
                id,
                samples: vec![limits],
            }),
        }
    }
    for org in &mut orgs {
        org.samples.sort_by_key(|sample| sample[0].at);
        org.samples
            .drain(..org.samples.len().saturating_sub(SAMPLES));
    }
    // From before the app told them apart, which can be any of them.
    if orgs.len() > 1 {
        orgs.retain(|org| !org.id.is_empty());
    }
    Some(orgs)
}

impl Org {
    fn latest(&self) -> &[Limit] {
        self.samples.last().map_or(&[], Vec::as_slice)
    }

    /// How far what Claude Code says is from what this one had at the time: up to 1 can be the same. None if there's nothing
    /// to compare.
    fn away(&self, code: &[Limit]) -> Option<f32> {
        const NEAR: i64 = 600;
        let mut most = None;
        for limit in code {
            let all = self
                .samples
                .iter()
                .flatten()
                .filter(|one| one.label == limit.label);
            let Some(near) = all.min_by_key(|one| (one.at - limit.at).abs()) else {
                continue;
            };
            let between = limit.at.min(near.at)..=limit.at.max(near.at);
            if (near.at - limit.at).abs() > NEAR
                || limit.resets.is_some_and(|end| between.contains(&end))
            {
                continue;
            }
            // A short one can go fast in those minutes.
            let fine = if limit.minutes > Some(1440) {
                5.0
            } else {
                25.0
            };
            let away = (near.used - limit.used).abs() / fine;
            most = Some(away.max(most.unwrap_or(0.0)));
        }
        most
    }
}

/// The accounts of the Claude app and of Claude Code. The latter doesn't say whose it is, so it's the one of the app whose
/// numbers were the same then, and one of its own if none were.
pub fn claude(orgs: &[Org], code: &[Limit]) -> Vec<Account> {
    let name = |at: usize| match orgs.len() {
        1 => "Claude".to_owned(),
        _ => format!("Claude {}", at + 1),
    };
    let mut all: Vec<_> = orgs
        .iter()
        .enumerate()
        .map(|(at, org)| Account::new(&name(at), Maker::Claude, org.latest().to_vec()))
        .collect();
    if code.is_empty() {
        return all;
    }
    let away: Vec<_> = orgs.iter().map(|org| org.away(code)).collect();
    let numbered = away.iter().enumerate();
    let close = numbered
        .filter_map(|(at, away)| Some((at, (*away)?)))
        .filter(|(_, away)| *away <= 1.0);
    let close = close.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(at, _)| at);
    let latest = |at: &usize| orgs[*at].latest().first().map(|limit| limit.at);
    let unsaid = || {
        (0..orgs.len())
            .filter(|at| away[*at].is_none())
            .max_by_key(latest)
    };
    let mut same = match close.or_else(unsaid) {
        Some(at) => all[at].clone(),
        None => Account::new(
            if orgs.is_empty() {
                "Claude"
            } else {
                "Claude Code"
            },
            Maker::Claude,
            Vec::new(),
        ),
    };
    same.limits = code.to_vec();
    all.push(same);
    merge(all)
}

// Claude Code ---------------------------------------------------------------------------------------------------------------

/// The limits in what Claude Code gives its status line.
pub fn status_line(given: &Value, now: i64) -> Vec<Limit> {
    let all = &given["rate_limits"];
    let limit = |key: &str, label: &str, minutes| {
        let one = &all[key];
        Some(Limit {
            label: label.into(),
            used: percent(one["used_percentage"].as_f64()?)?,
            resets: one["resets_at"].as_i64(),
            minutes,
            at: now,
        })
    };
    let spending = match all["spend_limit"]["period"].as_str() {
        Some("daily") => Some(1440),
        Some("weekly") => Some(10080),
        // Months aren't all as long.
        _ => None,
    };
    let all = [
        limit("five_hour", HOURS_5, Some(300)),
        limit("seven_day", WEEK, Some(10080)),
        limit("spend_limit", "Spending", spending),
    ];
    all.into_iter().flatten().collect()
}

/// What's known once a session has said something. Each only knows what its own last answer said, so one that waits says old
/// numbers again: within the same time, what's used can only have grown.
pub fn keep(before: &[Limit], given: Vec<Limit>, now: i64) -> Vec<Limit> {
    let mut all = before.to_vec();
    for new in given {
        let Some(old) = all.iter_mut().find(|old| old.label == new.label) else {
            all.push(new);
            continue;
        };
        let same = match (old.resets, new.resets) {
            (Some(a), Some(b)) => (a - b).abs() <= SAME_END,
            (a, b) => a == b,
        };
        let newer = if same && !old.is_over(now) {
            new.used > old.used
        } else {
            !new.is_over(now)
        };
        if newer {
            *old = new;
        }
    }
    all.sort_by_key(|limit| limit.minutes.unwrap_or(i64::MAX));
    all
}

/// What the status line says if there was none before.
pub fn in_a_line(limits: &[Limit], now: i64, used: bool) -> String {
    let there = limits.iter().filter(|limit| !limit.is_over(now));
    let words = there.map(|limit| format!("{} {}", limit.label, amount(limit.left(now), used)));
    words.collect::<Vec<_>>().join(" · ")
}

// Codex ---------------------------------------------------------------------------------------------------------------------

/// The limits Codex said last in the end of one of its logs, which can start in the middle of a line and end in one. Nothing
/// else of it is looked at.
pub fn codex(end: &str) -> Vec<Limit> {
    #[derive(Deserialize)]
    struct Line {
        timestamp: String,
        payload: Payload,
    }
    #[derive(Deserialize)]
    struct Payload {
        r#type: String,
        rate_limits: Snapshot,
    }
    #[derive(Deserialize)]
    struct Snapshot {
        limit_id: Option<String>,
        limit_name: Option<String>,
        primary: Option<Window>,
        secondary: Option<Window>,
    }
    #[derive(Deserialize)]
    struct Window {
        used_percent: f64,
        window_minutes: Option<i64>,
        resets_at: Option<i64>,
    }
    let mut all: Vec<Limit> = Vec::new();
    let mut seen = Vec::new();
    for line in end.lines().rev() {
        if !(line.contains("\"rate_limits\"") && line.contains("\"token_count\"")) {
            continue;
        }
        let Ok(line) = json::from_str::<Line>(line) else {
            continue;
        };
        let (Some(at), "token_count") = (moment(&line.timestamp), line.payload.r#type.as_str())
        else {
            continue;
        };
        let given = line.payload.rate_limits;
        // The plan's own is called that, and others are of a model.
        let id = given.limit_id.unwrap_or_else(|| "codex".into());
        if seen.contains(&id) || (given.primary.is_none() && given.secondary.is_none()) {
            continue;
        }
        let of = (id != "codex").then(|| given.limit_name.unwrap_or_else(|| id.clone()));
        seen.push(id);
        for window in [given.primary, given.secondary].into_iter().flatten() {
            let long = long(window.window_minutes);
            let Some(used) = percent(window.used_percent) else {
                continue;
            };
            all.push(Limit {
                label: of
                    .as_ref()
                    .map_or(long.clone(), |of| format!("{of}, {}", long.to_lowercase())),
                used,
                resets: window.resets_at,
                minutes: window.window_minutes,
                at,
            });
        }
    }
    all
}

/// The one account from all of its logs.
pub fn codex_account(limits: impl IntoIterator<Item = Vec<Limit>>) -> Option<Account> {
    let all = limits
        .into_iter()
        .map(|limits| Account::new("Codex", Maker::Codex, limits));
    let mut one = merge(all.collect())
        .pop()
        .filter(|one| !one.limits.is_empty())?;
    // The plan's own first.
    one.limits
        .sort_by_key(|limit| (limit.label.contains(','), limit.minutes));
    Some(one)
}

// Asked of the programs themselves -----------------------------------------------------------------------------------------

/// What Claude Code answers when asked for its usage.
pub fn claude_live(given: &Value, now: i64) -> Vec<Limit> {
    let all = given["rate_limits"]["limits"].as_array().into_iter().flatten();
    all.filter_map(|one| {
        let (label, minutes) = match one["group"].as_str()? {
            "session" => (HOURS_5.to_owned(), 300),
            "weekly" => (WEEK.to_owned(), 10080),
            _ => return None,
        };
        let scope = &one["scope"];
        let of = scope["model"]["display_name"]
            .as_str()
            .or_else(|| scope["surface"].as_str());
        // One of something that has no name can't be told from the plan's own.
        if !scope.is_null() && of.is_none() {
            return None;
        }
        Some(Limit {
            label: of.map_or(label.clone(), |of| format!("{label}, {of}")),
            used: percent(one["percent"].as_f64()?)?,
            resets: one["resets_at"].as_str().and_then(moment),
            minutes: Some(minutes),
            at: now,
        })
    })
    .collect()
}

/// What Codex's app server answers to `account/rateLimits/read`.
pub fn codex_live(given: &Value, now: i64) -> Vec<Limit> {
    let by_id = given["rateLimitsByLimitId"].as_object();
    let all: Vec<_> = match by_id.filter(|all| !all.is_empty()) {
        Some(all) => all.iter().map(|(id, one)| (id.as_str(), one)).collect(),
        None => vec![("codex", &given["rateLimits"])],
    };
    let mut limits = Vec::new();
    for (id, one) in all {
        let of = (id != "codex").then(|| one["limitName"].as_str().unwrap_or(id));
        for window in [&one["primary"], &one["secondary"]] {
            let Some(used) = window["usedPercent"].as_f64().and_then(percent) else {
                continue;
            };
            let minutes = window["windowDurationMins"].as_i64();
            let long = long(minutes);
            limits.push(Limit {
                label: of.map_or(long.clone(), |of| format!("{of}, {}", long.to_lowercase())),
                used,
                resets: window["resetsAt"].as_i64(),
                minutes,
                at: now,
            });
        }
    }
    limits
}

// The owner's own file or address -------------------------------------------------------------------------------------------

/// Limits in a file or from an address of the owner's: an object, a list of them, or `{"accounts": [..]}`. `at` is when it was
/// read, for those that don't say.
pub fn own(text: &str, at: i64) -> Result<Vec<Account>, String> {
    #[derive(Deserialize)]
    struct Given {
        name: String,
        id: Option<String>,
        at: Option<Value>,
        windows: Vec<Window>,
    }
    #[derive(Deserialize)]
    struct Window {
        label: Option<String>,
        used: f64,
        of: Option<f64>,
        resets_at: Option<Value>,
        minutes: Option<i64>,
    }
    let when = |value: Option<Value>| match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(seconds)) => Ok(seconds.as_f64().map(|seconds| seconds as i64)),
        Some(Value::String(text)) => moment(&text)
            .map(Some)
            .ok_or(format!("\"{text}\" isn't a date")),
        Some(_) => Err("a date has to be text or a number".to_owned()),
    };
    let text = text.trim_start_matches('\u{feff}');
    let mut given: Value = json::from_str(text).map_err(|_| "it isn't JSON")?;
    if let Some(accounts) = given.get_mut("accounts") {
        given = accounts.take();
    }
    let given = match given {
        Value::Array(all) => all,
        one => vec![one],
    };
    let mut all = Vec::new();
    for one in given.into_iter().take(MOST) {
        let one: Given = json::from_value(one).map_err(|error| error.to_string())?;
        let name: String = one.name.trim().chars().take(40).collect();
        if name.is_empty() {
            return Err("an account has no name".into());
        }
        let at = when(one.at)?.unwrap_or(at);
        let mut limits: Vec<Limit> = Vec::new();
        for window in one.windows.into_iter().take(MOST) {
            let used = window.of.map_or(window.used, |of| 100.0 * window.used / of);
            let minutes = window.minutes.filter(|minutes| *minutes > 0);
            let label = window
                .label
                .map(|label| label.trim().chars().take(40).collect::<String>());
            let limit = Limit {
                label: label
                    .filter(|label| !label.is_empty())
                    .unwrap_or_else(|| long(minutes)),
                used: percent(used).ok_or("\"used\" and \"of\" make no sense")?,
                resets: when(window.resets_at)?,
                minutes,
                at,
            };
            if limits.iter().all(|one| one.label != limit.label) {
                limits.push(limit);
            }
        }
        let mut account = Account::new(&name, Maker::Own, limits);
        if let Some(id) = one.id {
            account.id = id.trim().to_lowercase();
        }
        all.push(account);
    }
    Ok(all)
}

// What's shown --------------------------------------------------------------------------------------------------------------

/// Whether numbers are what's left or what's used.
fn amount(left: u8, used: bool) -> String {
    if used {
        format!("{}% used", 100 - left)
    } else {
        format!("{left}% left")
    }
}

/// An account on the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub name: String,
    pub maker: Maker,
    pub left: u8,
    /// Whether that's little.
    pub low: bool,
}

/// More would take too much of the bar. Those with the least left count.
pub const MOST_RINGS: usize = 4;

/// Which accounts the bar shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Show {
    #[default]
    Each,
    Claude,
    Codex,
    /// One ring for all of them.
    Average,
}

impl Show {
    pub fn named(name: &str) -> Self {
        match name {
            "claude" => Self::Claude,
            "codex" => Self::Codex,
            "average" => Self::Average,
            _ => Self::Each,
        }
    }
}

/// Up to what's `low`, in percent, it stands out.
pub fn rings(accounts: &[Account], show: Show, now: i64, low: f32) -> Vec<Ring> {
    let known = accounts.iter().filter(|one| {
        one.is_known(now)
            && match show {
                Show::Claude => one.maker == Maker::Claude,
                Show::Codex => one.maker == Maker::Codex,
                Show::Each | Show::Average => true,
            }
    });
    let mut rings: Vec<_> = known
        .map(|one| {
            let left = one.left(now);
            Ring {
                name: one.name.clone(),
                maker: one.maker,
                left,
                low: f32::from(left) <= low,
            }
        })
        .collect();
    if show == Show::Average && rings.len() > 1 {
        let sum: usize = rings.iter().map(|ring| usize::from(ring.left)).sum();
        let left = ((sum + rings.len() / 2) / rings.len()) as u8;
        return vec![Ring {
            name: "Average".into(),
            maker: Maker::Own,
            left,
            low: f32::from(left) <= low,
        }];
    }
    while rings.len() > MOST_RINGS {
        let numbered = rings.iter().enumerate();
        let most = numbered
            .max_by_key(|(at, ring)| (ring.left, *at))
            .map_or(0, |(at, _)| at);
        rings.remove(most);
    }
    rings
}

#[derive(Clone, Copy)]
pub struct Style<'a> {
    pub rem: f32,
    pub now: i64,
    /// Whether it says what's used, and not what's left.
    pub used: bool,
    pub low: f32,
    /// Writes a moment, as `now` is on the clock.
    pub when: &'a dyn Fn(i64) -> String,
}

fn ago(at: i64, now: i64) -> String {
    match now - at {
        // It can also be ahead, once the clock was set back.
        ..60 => "Just now".into(),
        gone => format!("{} ago", duration(gone as u64)),
    }
}

/// When it starts over, whether it lasts, and whether that's something to look at.
fn words(limit: &Limit, style: Style) -> (String, Option<(String, bool)>) {
    let Style { now, when, .. } = style;
    if limit.is_over(now) {
        let over = match limit.resets {
            Some(end) => format!("Started over {}, not read since", when(end)),
            None => "Not read recently enough to say".into(),
        };
        return (over, None);
    }
    let over = match limit.resets {
        Some(end) => format!(
            "Starts over {}, in {}",
            when(end),
            duration((end - now + 59) as u64)
        ),
        None => "When it starts over isn't said".into(),
    };
    let pace = match limit.pace() {
        _ if limit.used >= 100.0 => Some(("Used up".into(), true)),
        None => None,
        Some(Pace::Lasts) => Some(("Lasts at this pace".into(), false)),
        Some(Pace::Until(at)) if at <= now => {
            Some(("May be used up by now, at the pace it had".into(), true))
        }
        Some(Pace::Until(at)) => Some((format!("At this pace it runs out {}", when(at)), true)),
    };
    (over, pace)
}

fn tile(column: &mut Column, account: &str, limit: &Limit, style: Style) {
    const NUMBER: f32 = 1.7;
    const LINE: f32 = 1.35;
    let rem = column.rem;
    let (over, pace) = words(limit, style);
    let lines = if pace.is_some() { 2.0 } else { 1.0 };
    let tile = column.tile((0.5 + NUMBER + 0.95 + LINE * lines + 0.45) * rem, NEAR);
    let id = |what: &str| format!("{account} {} {what}", limit.label);
    column.put(lay::part(&id("tile"), tile, Look::Tile { lit: false }));
    let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
    let mut line = |y: f32, high: f32, share: f32, of: &str, look: Look, name: String| {
        // The first from the left, and the second up to the right.
        let from = if share < 0.0 {
            x + wide * (1.0 + share)
        } else {
            x
        };
        let rect = Rect::new(from, tile.y + y * rem, wide * share.abs(), high * rem);
        let role = if name.is_empty() {
            Role::None
        } else {
            Role::Text
        };
        column.put(Part {
            name,
            role,
            ..lay::part(&id(of), rect, look)
        });
    };
    let left = limit.left(style.now);
    let unknown = limit.is_unknown(style.now);
    let low = !unknown && f32::from(left) <= style.low;
    let ink = if low { Ink::Alert } else { Ink::Text };
    let number = if unknown { "Not known".into() } else { amount(left, style.used) };
    let look = lay::text(&limit.label, rem, Ink::Text);
    line(0.5, NUMBER, 0.62, "label", look, String::new());
    let look = lay::aligned(lay::text(&number, TITLE * rem, ink), true, 1.0);
    line(
        0.5,
        NUMBER,
        -0.36,
        "number",
        look,
        format!("{}: {number}", limit.label),
    );
    let share = if unknown { 0.0 } else { f32::from(left) / 100.0 };
    let ink = if low { Ink::Alert } else { Ink::Accent };
    line(
        0.7 + NUMBER,
        0.45,
        1.0,
        "meter",
        Look::Meter { share, ink },
        String::new(),
    );
    let y = 1.45 + NUMBER;
    let age = ago(limit.at, style.now);
    line(
        y,
        LINE,
        0.78,
        "reset",
        lay::text(&over, SMALL * rem, Ink::Quiet),
        over.clone(),
    );
    let look = lay::aligned(lay::text(&age, SMALL * rem, Ink::Quiet), false, 1.0);
    line(
        y,
        LINE,
        -0.22,
        "age",
        look,
        format!("Read {}", age.to_lowercase()),
    );
    if let Some((words, bad)) = pace {
        let ink = if bad { Ink::Alert } else { Ink::Quiet };
        line(
            y + LINE,
            LINE,
            1.0,
            "pace",
            lay::text(&words, SMALL * rem, ink),
            words.clone(),
        );
    }
}

pub fn sheet(accounts: &[Account], style: Style) -> Sheet {
    let mut column = Column::new(style.rem);
    for account in accounts.iter().filter(|one| one.is_known(style.now)) {
        column.heading(&account.name);
        for limit in &account.limits {
            tile(&mut column, &account.name, limit, style);
        }
        column.apart();
    }
    if column.sheet.parts.is_empty() {
        column.nothing(
            Sign::Gauge,
            "No program has said anything about limits yet",
        );
    }
    column.end()
}

#[cfg(test)]
mod tests {
    use super::*;
    use quartz_widget::json::json;

    /// Some made-up moment.
    const T: i64 = 1_800_000_000;

    fn limit(label: &str, used: f32, resets: Option<i64>, minutes: Option<i64>, at: i64) -> Limit {
        Limit {
            label: label.into(),
            used,
            resets,
            minutes,
            at,
        }
    }

    #[test]
    fn moments_are_read_as_programs_write_them() {
        assert_eq!(moment("1970-01-02"), Some(DAY));
        assert_eq!(moment("2027-01-15T08:00:00Z"), Some(T));
        assert_eq!(moment("2027-01-15T08:00:00.999Z"), Some(T));
        assert_eq!(moment("2027-01-15 10:30+02:30"), Some(T));
        assert_eq!(moment("2027-01-14T23:00:00-09:00"), Some(T));
        for wrong in [
            "",
            "soon",
            "2027-02-30",
            "2027-01-15T25:00",
            "2027-01-15T08",
            "2027-01-15T08:00+x",
        ] {
            assert_eq!(moment(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn an_old_reading_does_not_outlive_its_limit() {
        let five = limit("a", 90.4, Some(T), Some(300), T - 3600);
        assert_eq!((five.left(T - 1), five.left(T)), (10, 100));
        assert!(!five.is_over(T - 1) && five.is_over(T));
        // The clock was set back.
        assert_eq!(five.left(T - 90_000), 10);
        // Without its end nothing can be said once all of its time has passed, and one without either stays as read.
        let app = limit("a", 90.0, None, Some(300), T);
        assert_eq!(app.left(T + 5 * HOUR - 1), 10);
        assert!(!app.is_unknown(T + 5 * HOUR - 1) && app.is_unknown(T + 5 * HOUR));
        assert_eq!(limit("a", 90.0, None, None, T).left(T + 999 * DAY), 10);
        // A little is never nothing, and more than all is nothing.
        let left = |used| limit("a", used, None, None, T).left(T);
        assert_eq!(
            (left(99.9), left(100.0), left(140.0), left(0.2)),
            (1, 0, 0, 100)
        );
    }

    #[test]
    fn the_pace_says_whether_it_lasts() {
        // Two of five hours gone.
        let pace = |used| limit("a", used, Some(T + 3 * HOUR), Some(300), T).pace();
        assert_eq!(
            (pace(0.0), pace(40.0)),
            (Some(Pace::Lasts), Some(Pace::Lasts))
        );
        assert_eq!(pace(50.0), Some(Pace::Until(T + 2 * HOUR)));
        assert_eq!(pace(100.0), None);
        // It has only just begun, hasn't yet as the clock is wrong, or not all of it is known.
        for (resets, minutes) in [
            (Some(T + 5 * HOUR - 60), Some(300)),
            (Some(T + 9 * HOUR), Some(300)),
            (Some(T - 1), Some(300)),
            (Some(T + HOUR), None),
            (None, Some(300)),
            (Some(i64::MIN), Some(i64::MAX)),
        ] {
            assert_eq!(limit("a", 50.0, resets, minutes, T).pace(), None);
        }
    }

    #[test]
    fn an_account_goes_once_nothing_is_known_of_it() {
        let of = |limits| Account::new("A", Maker::Own, limits);
        let short = of(vec![limit("a", 9.0, Some(T + 60), Some(300), T)]);
        // It's full again first.
        assert_eq!(next(std::slice::from_ref(&short), T), Some(T + 60));
        assert_eq!(
            rings(std::slice::from_ref(&short), Show::Each, T + 60, 20.0)[0].left,
            100
        );
        assert_eq!(next(std::slice::from_ref(&short), T + 60), Some(T + FORGET));
        assert!(rings(std::slice::from_ref(&short), Show::Each, T + FORGET, 20.0).is_empty());
        assert_eq!(next(&[short], T + FORGET), None);
        let month = of(vec![limit("a", 9.0, Some(T + 30 * DAY), None, T)]);
        assert!(month.is_known(T + 29 * DAY) && !month.is_known(T + 30 * DAY));
        assert!(of(vec![limit("a", 9.0, None, None, T)]).is_known(T + 999 * DAY));
        assert!(!of(Vec::new()).is_known(T));
    }

    fn app(samples: Value) -> Vec<Org> {
        claude_app(&json!({"version": 2, "samples": samples}).to_string()).unwrap()
    }

    #[test]
    fn the_claude_apps_file_is_read() {
        let ms = |at: i64| at * 1000 + 7;
        let orgs = app(json!([
            {"t": ms(T + 60), "org": "b", "u": {"fh": 7, "sd": 8, "so": 9, "om": 50, "xu": 60}},
            {"t": ms(T), "org": "a", "u": {"fh": 1, "sd": 2}},
            {"t": ms(T + 900), "org": "a", "u": {"fh": 3, "sd": null}},
            {"t": ms(T + 901), "org": "a", "u": {}},
            {"t": ms(T - 9), "org": null, "u": {"fh": 99}},
        ]));
        let all = claude(&orgs, &[]);
        assert_eq!(
            all.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(),
            ["Claude 1", "Claude 2"]
        );
        assert_eq!(all[0].limits.len(), 3);
        assert_eq!(
            all[1].limits,
            [limit(HOURS_5, 3.0, None, Some(300), T + 900)]
        );
        let old = r#"{"version":1,"samples":[{"t":1800000000000,"fh":5,"sd":null}]}"#;
        let all = claude(&claude_app(old).unwrap(), &[]);
        assert_eq!((all[0].name.as_str(), all[0].limits.len()), ("Claude", 1));
        for wrong in [
            "",
            "{",
            r#"{"version":3,"samples":[]}"#,
            r#"{"version":2,"samples":[{"#,
            r#"{"version":2,"samples":{}}"#,
        ] {
            assert_eq!(claude_app(wrong), None);
        }
    }

    #[test]
    fn claude_code_and_the_app_are_one_account_if_their_numbers_are() {
        let sample = |at: i64, org: &str, fh: i32, sd: i32| json!({"t": at * 1000, "org": org, "u": {"fh": fh, "sd": sd}});
        let ends = (T + HOUR, T + 3 * DAY);
        let code = |five, week, at| {
            vec![
                limit(HOURS_5, five, Some(ends.0), Some(300), at),
                limit(WEEK, week, Some(ends.1), Some(10080), at),
            ]
        };
        // The app knows more by now, and Claude Code when it starts over.
        let one = app(json!([
            sample(T, "a", 40, 30),
            sample(T + 1800, "a", 55, 32)
        ]));
        let all = claude(&one, &code(42.0, 30.0, T + 60));
        assert_eq!(all.len(), 1);
        assert_eq!(
            all[0].limits,
            [
                limit(HOURS_5, 55.0, Some(ends.0), Some(300), T + 1800),
                limit(WEEK, 32.0, Some(ends.1), Some(10080), T + 1800),
            ]
        );
        // Read once more after it started over, the old end says nothing.
        let later = app(json!([
            sample(T, "a", 40, 30),
            sample(T + 2 * HOUR, "a", 5, 33)
        ]));
        assert_eq!(
            claude(&later, &code(42.0, 30.0, T))[0].limits[0].resets,
            None
        );
        // Someone else's, one of two, and none to compare with.
        let names = |orgs: &[Org], code: &[Limit]| -> Vec<_> {
            claude(orgs, code)
                .into_iter()
                .map(|one| (one.name, one.limits[0].resets.is_some()))
                .collect()
        };
        let name = |name: &str, ends| (name.to_owned(), ends);
        assert_eq!(
            names(&one, &code(42.0, 80.0, T)),
            [name("Claude", false), name("Claude Code", true)]
        );
        let two = app(json!([sample(T, "a", 40, 30), sample(T, "b", 40, 80)]));
        assert_eq!(
            names(&two, &code(40.0, 80.0, T + 9)),
            [name("Claude 1", false), name("Claude 2", true)]
        );
        assert_eq!(
            names(&one, &code(1.0, 1.0, T + DAY)),
            [name("Claude", true)]
        );
        assert_eq!(names(&[], &code(1.0, 1.0, T)), [name("Claude", true)]);
    }

    #[test]
    fn a_waiting_session_does_not_bring_old_numbers_back() {
        let given = |used, end| {
            let given = json!({"session_id": "x", "rate_limits": {
                "five_hour": {"used_percentage": used, "resets_at": end},
                "spend_limit": {"used_percentage": 120, "resets_at": T + DAY, "period": "monthly"},
            }});
            status_line(&given, T)
        };
        let first = keep(&[], given(23.5, T + 60), T);
        assert_eq!(
            first
                .iter()
                .map(|one| one.label.as_str())
                .collect::<Vec<_>>(),
            [HOURS_5, "Spending"]
        );
        let used = |given, now| keep(&first, given, now)[0].used;
        assert_eq!(used(given(20.0, T + 60), T), 23.5);
        assert_eq!(used(given(30.0, T + 61), T), 30.0);
        // Another time, and one that's over.
        assert_eq!(used(given(1.0, T + 5 * HOUR), T + 70), 1.0);
        assert_eq!(used(given(50.0, T - 5 * HOUR), T), 23.5);
        for nothing in [
            json!({}),
            json!({"rate_limits": null}),
            json!({"rate_limits": {"five_hour": {"used_percentage": "9"}}}),
            json!([]),
        ] {
            assert_eq!(status_line(&nothing, T), []);
            assert_eq!(keep(&first, Vec::new(), T), first);
        }
        assert_eq!(
            in_a_line(&first, T, false),
            "5 hours 76% left · Spending 0% left"
        );
        assert_eq!(in_a_line(&first, T + 60, true), "Spending 100% used");
    }

    #[test]
    fn codex_says_it_in_its_logs() {
        let line = |time: &str, limits: Value| {
            let payload = json!({"type": "token_count", "info": null, "rate_limits": limits});
            json!({"timestamp": time, "type": "event_msg", "payload": payload, "ordinal": 1})
                .to_string()
        };
        let window = |used: f64, minutes: i64| json!({"used_percent": used, "window_minutes": minutes, "resets_at": T + 60});
        let model = json!({"limit_id": "m", "limit_name": "Small", "primary": window(1.0, 300), "secondary": null});
        let text = [
            r#"0}},"payload":{"type":"token_count","rate_limits":{"primary":"cut off"#.to_owned(),
            line("2027-01-15T07:00:00Z", json!({"limit_id": "codex", "primary": window(10.0, 300), "secondary": window(5.0, 10080)})),
            line("2027-01-15T07:30:00Z", model),
            line("2027-01-15T08:00:00.123Z", json!({"limit_id": null, "primary": window(12.5, 300), "secondary": window(6.0, 10080), "new": 1})),
            line("2027-01-15T08:01:00Z", Value::Null),
            line("2027-01-15T08:02:00Z", json!({"limit_id": "codex", "primary": null, "secondary": null})),
            json!({"timestamp": "2027-01-15T09:00:00Z", "payload": {"type": "message", "text": "\"token_count\" \"rate_limits\""}}).to_string(),
            line("2027-01-15T09:00:00Z", json!({"primary": window(99.0, 300)}))[..150].to_owned(),
        ];
        let limits = codex(&text.join("\n"));
        let account = codex_account([
            limits,
            vec![limit(WEEK, 4.0, None, Some(10080), T - DAY)],
            Vec::new(),
        ])
        .unwrap();
        assert_eq!(
            account.limits,
            [
                limit(HOURS_5, 12.5, Some(T + 60), Some(300), T),
                limit(WEEK, 6.0, Some(T + 60), Some(10080), T),
                limit("Small, 5 hours", 1.0, Some(T + 60), Some(300), T - 1800),
            ]
        );
        assert_eq!(codex("").len() + codex("\u{fffd}\n\n{}").len(), 0);
        assert_eq!(codex_account([Vec::new()]), None);
    }

    #[test]
    fn an_own_file_is_one_account_or_several() {
        let one = json!({"name": " Budget ", "windows": [
            {"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-01-15T08:00:00Z", "minutes": 43200},
            {"used": 7, "minutes": 180}, {"used": 8, "minutes": 180},
        ]});
        let read = own(&one.to_string(), T).unwrap();
        assert_eq!(
            (read[0].name.as_str(), read[0].id.as_str()),
            ("Budget", "budget")
        );
        assert_eq!(
            read[0].limits,
            [
                limit("Tokens", 20.0, Some(T), Some(43200), T),
                limit("3 hours", 7.0, None, Some(180), T),
            ]
        );
        let other = json!({"name": "B", "id": "budget", "at": T + 5, "windows": [{"label": "Tokens", "used": 30, "resets_at": null}]});
        for several in [json!([one, other]), json!({"accounts": [one, other]})] {
            // The same one, of which the newer counts.
            let all = merge(own(&several.to_string(), T).unwrap());
            assert_eq!(
                (all.len(), all[0].limits[0].used, all[0].limits[0].at),
                (1, 30.0, T + 5)
            );
        }
        for wrong in [
            "",
            "[",
            "3",
            r#"{"name":"A"}"#,
            r#"{"name":"","windows":[]}"#,
            r#"{"name":"A","windows":[{"used":1,"of":0}]}"#,
            r#"{"name":"A","windows":[{"used":-1}]}"#,
            r#"{"name":"A","windows":[{"used":1,"resets_at":"soon"}]}"#,
        ] {
            assert!(own(wrong, T).is_err(), "{wrong}");
        }
        assert_eq!(own("[]", T), Ok(Vec::new()));
    }

    #[test]
    fn the_bar_has_a_few_rings_that_stand_out_when_low() {
        let account = |name: &str, used| {
            Account::new(
                name,
                Maker::Own,
                vec![
                    limit("a", 1.0, None, None, T),
                    limit("b", used, None, None, T),
                ],
            )
        };
        let all: Vec<_> = [
            ("A", 10.0),
            ("B", 80.0),
            ("C", 79.0),
            ("D", 5.0),
            ("E", 99.0),
        ]
        .map(|(name, used)| account(name, used))
        .into();
        let rings = rings(&all, Show::Each, T, 20.0);
        let short: Vec<_> = rings
            .iter()
            .map(|ring| (ring.name.as_str(), ring.left, ring.low))
            .collect();
        assert_eq!(
            short,
            [
                ("A", 90, false),
                ("B", 20, true),
                ("C", 21, false),
                ("E", 1, true)
            ]
        );
    }

    #[test]
    fn the_bar_can_show_one_program_or_the_average_of_the_soonest_full_again() {
        let of = |name: &str, maker, five, week| {
            let five = limit(HOURS_5, five, Some(T + HOUR), Some(300), T);
            let week = limit(WEEK, week, Some(T + DAY), Some(10080), T);
            Account::new(name, maker, vec![week, five])
        };
        let all = [
            of("Claude", Maker::Claude, 70.0, 95.0),
            of("Codex", Maker::Codex, 30.0, 10.0),
        ];
        let shown = |show| -> Vec<_> {
            let rings = rings(&all, show, T, 20.0);
            rings.into_iter().map(|ring| (ring.name, ring.left)).collect()
        };
        let one = |name: &str, left| (name.to_owned(), left);
        assert_eq!(shown(Show::Each), [one("Claude", 30), one("Codex", 70)]);
        assert_eq!(shown(Show::Claude), [one("Claude", 30)]);
        assert_eq!(shown(Show::Codex), [one("Codex", 70)]);
        assert_eq!(shown(Show::Average), [one("Average", 50)]);
        assert!(rings(&all[..1], Show::Codex, T, 20.0).is_empty());
    }

    #[test]
    fn the_programs_answers_are_read() {
        let claude = json!({"rate_limits": {"limits": [
            {"group": "session", "percent": 30, "resets_at": "2027-01-15T08:00:00.5+00:00", "scope": null},
            {"group": "weekly", "percent": 71, "resets_at": null, "scope": null},
            {"group": "weekly", "percent": 5, "scope": {"model": {"display_name": "Opus"}}},
            {"group": "weekly", "percent": 5, "scope": {"other": 1}},
            {"group": "new", "percent": 5},
        ]}});
        assert_eq!(
            claude_live(&claude, T),
            [
                limit(HOURS_5, 30.0, Some(T), Some(300), T),
                limit(WEEK, 71.0, None, Some(10080), T),
                limit("Week, Opus", 5.0, None, Some(10080), T),
            ]
        );
        let window = |used, minutes| json!({"usedPercent": used, "windowDurationMins": minutes, "resetsAt": T});
        let own = json!({"primary": window(12, 300), "secondary": window(6, 10080)});
        let both = [
            limit(HOURS_5, 12.0, Some(T), Some(300), T),
            limit(WEEK, 6.0, Some(T), Some(10080), T),
        ];
        assert_eq!(codex_live(&json!({"rateLimits": own}), T), both);
        let by_id = json!({"rateLimitsByLimitId": {"codex": own, "m": {"limitName": "Small", "primary": window(1, 300)}}});
        let all = codex_live(&by_id, T);
        assert_eq!(all[..2], both);
        assert_eq!(all[2], limit("Small, 5 hours", 1.0, Some(T), Some(300), T));
        assert_eq!(claude_live(&json!({}), T).len() + codex_live(&json!({}), T).len(), 0);
    }

    #[test]
    fn the_flyout_says_everything_about_each_limit() {
        let when = |at: i64| format!("<{}>", at - T);
        let style = |now, used| Style {
            rem: 14.0,
            now,
            used,
            low: 20.0,
            when: &when,
        };
        let accounts = [
            Account::new(
                "A",
                Maker::Claude,
                vec![
                    limit(HOURS_5, 50.0, Some(T + 3 * HOUR), Some(300), T),
                    limit(WEEK, 90.0, None, Some(10080), T - 90),
                ],
            ),
            Account::new(
                "Gone",
                Maker::Own,
                vec![limit("a", 5.0, Some(T - 9 * DAY), None, T - 10 * DAY)],
            ),
        ];
        let said = |now, used, id: &str| {
            let sheet = sheet(&accounts, style(now, used));
            sheet.find(id).map(|part| part.name.clone())
        };
        for (id, words) in [
            ("A 5 hours number", "5 hours: 50% left"),
            ("A 5 hours reset", "Starts over <10800>, in 3 h 0 min"),
            ("A 5 hours pace", "At this pace it runs out <7200>"),
            ("A 5 hours age", "Read just now"),
            ("A Week number", "Week: 10% left"),
            ("A Week reset", "When it starts over isn't said"),
            ("A Week age", "Read 1 min ago"),
        ] {
            assert_eq!(said(T, false, id).as_deref(), Some(words));
        }
        assert_eq!(said(T, false, "A Week pace"), None);
        assert_eq!(
            said(T, true, "A Week number").as_deref(),
            Some("Week: 90% used")
        );
        let later = T + 2 * HOUR;
        assert!(
            said(later, false, "A 5 hours pace")
                .unwrap()
                .starts_with("May be used up")
        );
        let over = T + 3 * HOUR;
        assert_eq!(
            said(over, false, "A 5 hours number").as_deref(),
            Some("5 hours: 100% left")
        );
        assert_eq!(
            said(over, false, "A 5 hours reset").as_deref(),
            Some("Started over <10800>, not read since")
        );
        assert_eq!(said(over, false, "Gone"), None);
        assert!(sheet(&[], style(T, false)).find("nothing").is_some());
        // Nothing is over anything else, or beyond the end.
        let sheet = sheet(&accounts, style(T, false));
        let tiles: Vec<_> = sheet
            .parts
            .iter()
            .filter(|part| matches!(part.look, Look::Tile { .. }))
            .collect();
        assert!(tiles[0].rect.bottom() < tiles[1].rect.y && tiles[1].rect.bottom() < sheet.height);
        let last = sheet.find("A 5 hours pace").unwrap().rect;
        assert!(last.bottom() < tiles[0].rect.bottom());
    }
}
