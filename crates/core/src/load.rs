//! How busy the PC is, worked out from counters that only go up.

use crate::settings::NetworkUnits;

/// Running totals of processor time. The kernel's includes the idle one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// How busy the processor was between two readings, in percent.
pub fn processor(before: Times, now: Times) -> f32 {
    let since = |now: u64, before: u64| now.saturating_sub(before) as f32;
    let all = since(now.kernel, before.kernel) + since(now.user, before.user);
    if all <= 0.0 {
        return 0.0;
    }
    (100.0 * (1.0 - since(now.idle, before.idle) / all)).clamp(0.0, 100.0)
}

/// Bytes received and sent by one network interface since it came up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    pub interface: u32,
    pub received: u64,
    pub sent: u64,
}

/// Bytes a second, down and up. There's nothing to tell yet when it's another interface or its counters started again.
pub fn rates(before: Traffic, now: Traffic, seconds: f64) -> (f64, f64) {
    if before.interface != now.interface || seconds <= 0.0 {
        return (0.0, 0.0);
    }
    let rate = |now: u64, before: u64| now.checked_sub(before).unwrap_or_default() as f64 / seconds;
    (
        rate(now.received, before.received),
        rate(now.sent, before.sent),
    )
}

/// To three digits, like `2.93` and `MiB/s`. Bytes go up in steps of 1024 and bits in steps of 1000, as usual for each.
pub fn rate(bytes: f64, units: NetworkUnits) -> (String, &'static str) {
    let (step, names, mut value) = match units {
        NetworkUnits::Bytes => (1024.0, ["B/s", "KiB/s", "MiB/s", "GiB/s"], bytes.max(0.0)),
        NetworkUnits::Bits => (
            1000.0,
            ["b/s", "kb/s", "Mb/s", "Gb/s"],
            bytes.max(0.0) * 8.0,
        ),
    };
    let mut unit = 0;
    while value >= 999.5 && unit < names.len() - 1 {
        value /= step;
        unit += 1;
    }
    let decimals = if unit == 0 || value >= 99.95 {
        0
    } else if value >= 9.995 {
        1
    } else {
        2
    };
    (format!("{value:.decimals$}"), names[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_time_becomes_a_percentage() {
        let before = Times {
            idle: 100,
            kernel: 200,
            user: 100,
        };
        assert_eq!(
            processor(
                before,
                Times {
                    idle: 175,
                    kernel: 280,
                    user: 120
                }
            ),
            25.0
        );
        assert_eq!(processor(before, before), 0.0);
        // After sleep the counters can disagree a little.
        assert_eq!(
            processor(
                before,
                Times {
                    idle: 500,
                    kernel: 300,
                    user: 100
                }
            ),
            0.0
        );
    }

    #[test]
    fn rates_need_two_readings_of_one_interface() {
        let before = Traffic {
            interface: 1,
            received: 1000,
            sent: 500,
        };
        assert_eq!(
            rates(
                before,
                Traffic {
                    interface: 1,
                    received: 5000,
                    sent: 700
                },
                2.0
            ),
            (2000.0, 100.0)
        );
        assert_eq!(
            rates(
                before,
                Traffic {
                    interface: 2,
                    received: 5000,
                    sent: 700
                },
                2.0
            ),
            (0.0, 0.0)
        );
        assert_eq!(
            rates(
                before,
                Traffic {
                    interface: 1,
                    received: 10,
                    sent: 5
                },
                2.0
            ),
            (0.0, 0.0)
        );
        assert_eq!(rates(before, before, 0.0), (0.0, 0.0));
    }

    #[test]
    fn rates_have_three_digits() {
        let bytes = |value: f64| {
            let (number, unit) = rate(value, NetworkUnits::Bytes);
            format!("{number} {unit}")
        };
        assert_eq!(bytes(0.0), "0 B/s");
        assert_eq!(bytes(999.0), "999 B/s");
        assert_eq!(bytes(1000.0), "0.98 KiB/s");
        assert_eq!(bytes(2.93 * 1048576.0), "2.93 MiB/s");
        assert_eq!(bytes(24.61 * 1048576.0), "24.6 MiB/s");
        assert_eq!(bytes(5e15), "4656613 GiB/s");
        assert_eq!(
            rate(3_075_000.0, NetworkUnits::Bits),
            ("24.6".into(), "Mb/s")
        );
    }
}
