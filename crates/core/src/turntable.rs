//! Where a cover that turns like a record is. The compositor turns it; this knows the angle when it has to stop, start or
//! be built again, so it never jumps.

use std::f64::consts::TAU;

/// One turn, in seconds.
pub const TURN: f64 = 5.0;
/// From standing still to full speed, or back.
pub const RAMP: f64 = 0.5;
/// Back to straight, however far that is.
pub const HOME: f64 = 0.4;
const SPEED: f64 = TAU / TURN;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Rest,
    /// Started at this time.
    Up(f64),
    Down(f64),
    /// Back to where it's straight.
    Home(f64),
}

#[derive(Clone, Copy, Debug)]
pub struct Turntable {
    state: State,
    /// The angle when the state began, in radians.
    from: f64,
    /// The speed then, as a part of full speed.
    speed: f64,
}

impl Default for Turntable {
    fn default() -> Self {
        Self {
            state: State::Rest,
            from: 0.0,
            speed: 0.0,
        }
    }
}

impl Turntable {
    pub fn turning(&self) -> bool {
        matches!(self.state, State::Up(_))
    }

    /// How long the ramp of this state takes, as one that starts partway is shorter.
    pub fn ramp(&self) -> f64 {
        match self.state {
            State::Rest => 0.0,
            State::Up(_) => RAMP * (1.0 - self.speed),
            State::Down(_) => RAMP * self.speed,
            State::Home(_) => HOME,
        }
    }

    /// Speed (a part of full speed) and angle at `now`.
    fn sample(&self, now: f64) -> (f64, f64) {
        let (start, goal) = match self.state {
            State::Rest => return (0.0, self.from),
            State::Up(start) => (start, 1.0),
            State::Down(start) => (start, 0.0),
            State::Home(start) => {
                let t = ((now - start) / HOME).clamp(0.0, 1.0);
                // The short way.
                let to = if self.from > TAU / 2.0 { TAU } else { 0.0 };
                return (0.0, self.from + (to - self.from) * t * t * (3.0 - 2.0 * t));
            }
        };
        let (t, ramp) = ((now - start).max(0.0), self.ramp());
        if t >= ramp {
            let ramped = (self.speed + goal) / 2.0 * ramp;
            return (goal, self.from + SPEED * (ramped + goal * (t - ramp)));
        }
        let speed = self.speed + (goal - self.speed) * t / ramp;
        (speed, self.from + SPEED * (self.speed + speed) / 2.0 * t)
    }

    pub fn angle(&self, now: f64) -> f64 {
        self.sample(now).1
    }

    /// The angle at the end of the ramp.
    pub fn after_ramp(&self) -> f64 {
        match self.state {
            State::Rest => self.from,
            State::Up(start) | State::Down(start) | State::Home(start) => {
                self.angle(start + self.ramp())
            }
        }
    }

    /// Gives `false` when it's already doing that.
    pub fn turn(&mut self, on: bool, now: f64) -> bool {
        if on == self.turning()
            || (!on && self.state == State::Rest)
            || (!on && matches!(self.state, State::Down(_) | State::Home(_)))
        {
            return false;
        }
        self.restart(on, now);
        true
    }

    /// Whether it goes to where it's straight, or is there.
    pub fn is_home(&self) -> bool {
        matches!(self.state, State::Home(_)) || (self.state == State::Rest && self.from == 0.0)
    }

    /// Turns back to where it's straight, as it doesn't turn any more. Gives `false` when it's already doing that.
    pub fn home(&mut self, now: f64) -> bool {
        if self.is_home() {
            return false;
        }
        let angle = self.angle(now).rem_euclid(TAU);
        (self.state, self.from, self.speed) = (State::Home(now), angle, 0.0);
        true
    }

    /// Begins again from the current angle, which is kept small so that it stays exact.
    pub fn restart(&mut self, on: bool, now: f64) {
        let (speed, angle) = self.sample(now);
        *self = Self {
            state: match self.state {
                _ if on => State::Up(now),
                State::Home(_) => State::Home(now),
                _ => State::Down(now),
            },
            from: angle.rem_euclid(TAU),
            speed,
        };
    }

    pub fn start_angle(&self) -> f64 {
        self.from
    }

    /// The speed at the start of the ramp, as a part of full speed.
    pub fn start_speed(&self) -> f64 {
        self.speed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        let gap = (a - b).rem_euclid(TAU);
        gap.min(TAU - gap) < 1e-6
    }

    #[test]
    fn turns_once_every_five_seconds() {
        let mut table = Turntable::default();
        assert!(table.turn(true, 0.0));
        assert!(near(table.angle(10.0), table.angle(15.0)));
        assert!((table.angle(11.25) - table.angle(10.0) - TAU / 4.0).abs() < 1e-9);
    }

    #[test]
    fn never_jumps() {
        let mut table = Turntable::default();
        for (time, on) in [
            (0.0, true),
            (0.2, false),
            (0.3, true),
            (9.0, false),
            (9.1, true),
            (20.0, false),
        ] {
            let before = table.angle(time);
            table.turn(on, time);
            assert!(near(before, table.angle(time)), "at {time}");
        }
        assert!(near(table.angle(30.0), table.after_ramp()));
    }

    #[test]
    fn it_goes_back_to_straight_the_short_way() {
        for (time, way) in [(1.5, -1.0), (4.0, 1.0)] {
            let mut table = Turntable::default();
            assert!(table.is_home() && !table.home(0.0));
            table.turn(true, 0.0);
            let from = table.angle(time);
            assert!(table.home(time) && !table.home(time + 0.1) && !table.turning());
            assert!(near(table.angle(time), from) && near(table.after_ramp(), 0.0));
            assert!(near(table.angle(time + 9.0), 0.0));
            let went = table.angle(time + 0.1) - table.angle(time);
            assert!(went * way > 0.0 && !table.turn(false, time + 0.1));
            // Built anew on the way, it still gets there.
            table.restart(false, time + 0.2);
            assert!(near(table.angle(time + 1.0), 0.0));
            assert!(table.turn(true, time + 2.0) && near(table.start_angle(), 0.0));
        }
    }

    #[test]
    fn a_ramp_from_partway_is_shorter() {
        let mut table = Turntable::default();
        table.turn(true, 0.0);
        table.turn(false, 0.25);
        assert!((table.ramp() - 0.25).abs() < 1e-9);
    }

    #[test]
    fn repeating_itself_changes_nothing() {
        let mut table = Turntable::default();
        assert!(!table.turn(false, 0.0));
        assert!(table.turn(true, 0.0) && !table.turn(true, 1.0));
        assert!(table.turn(false, 2.0) && !table.turn(false, 2.1));
    }
}
