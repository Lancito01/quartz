//! For tests, with `QUARTZ_PACE` set: how long each move of the pointer over the settings window takes, and what it starts.
//! Without it that's one look at a flag.

use quartz_gfx::moves::started;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, time::Instant};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

#[derive(Default)]
struct Pace {
    /// The milliseconds of each turn with moves in it, and how many there were in it.
    turns: Vec<(f64, usize)>,
    parts: BTreeMap<&'static str, f64>,
    /// When what's held went where, on the clock that all programs share, in microseconds.
    held: Vec<(i64, f32)>,
    animations: u64,
}

thread_local! {
    static PACE: RefCell<Option<Pace>> =
        RefCell::new(std::env::var_os("QUARTZ_PACE").map(|_| Pace::default()));
}

fn on() -> bool {
    PACE.with_borrow(Option::is_some)
}

pub fn timed<T>(name: &'static str, what: impl FnOnce() -> T) -> T {
    if !on() {
        return what();
    }
    let start = Instant::now();
    let done = what();
    let spent = start.elapsed().as_secs_f64() * 1000.0;
    PACE.with_borrow_mut(|pace| {
        *pace
            .iter_mut()
            .next()
            .unwrap()
            .parts
            .entry(name)
            .or_default() += spent;
    });
    done
}

/// All of a turn, with so many moves in it.
pub fn turn<T>(moves: usize, what: impl FnOnce() -> T) -> T {
    if moves == 0 || !on() {
        return what();
    }
    let (start, before) = (Instant::now(), started());
    let done = what();
    let spent = start.elapsed().as_secs_f64() * 1000.0;
    PACE.with_borrow_mut(|pace| {
        let pace = pace.iter_mut().next().unwrap();
        pace.turns.push((spent, moves));
        pace.animations += started() - before;
    });
    done
}

pub fn held(x: f32) {
    PACE.with_borrow_mut(|pace| {
        if let Some(pace) = pace {
            let (mut now, mut second) = (0, 1);
            unsafe {
                _ = QueryPerformanceCounter(&mut now);
                _ = QueryPerformanceFrequency(&mut second);
            }
            let at = (i128::from(now) * 1_000_000 / i128::from(second)) as i64;
            pace.held.push((at, x));
        }
    });
}

/// What there is so far, and starts again.
pub fn take() -> Value {
    PACE.with_borrow_mut(|pace| {
        let Some(pace) = pace.as_mut().map(std::mem::take) else {
            return Value::Null;
        };
        json!({"turns": pace.turns, "parts": pace.parts, "held": pace.held, "animations": pace.animations})
    })
}
