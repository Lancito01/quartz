//! Readings of this PC. None of them announces changes, so they're taken only while something shows them.

use quartz_core::load::{Times, Traffic, processor, rates};
use std::time::Instant;
use windows::Win32::{
    Foundation::FILETIME,
    NetworkManagement::IpHelper::{
        GetBestInterface, GetIfEntry2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IF_TYPE_PPP,
        IF_TYPE_PROP_VIRTUAL, IF_TYPE_TUNNEL, MIB_IF_ROW2,
    },
    Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
    System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};
use windows_core::HSTRING;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Connection {
    #[default]
    None,
    Wired,
    Wireless,
    Vpn,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Network {
    pub connection: Connection,
    /// Bytes a second.
    pub down: f64,
    pub up: f64,
}

/// What to read.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Wanted {
    pub processor: bool,
    pub memory: bool,
    pub network: bool,
    pub battery: bool,
    /// Like `C:\`.
    pub disk: Option<String>,
}

impl Wanted {
    pub fn anything(&self) -> bool {
        *self != Self::default()
    }
}

/// Percentages, as whole numbers so that a change is one that can be seen.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Load {
    pub processor: u8,
    pub memory: u8,
    pub disk: u8,
    /// Its charge, and whether it's charging. None without a battery.
    pub battery: Option<(u8, bool)>,
    pub network: Network,
}

#[derive(Default)]
pub struct Meter {
    times: Option<Times>,
    traffic: Option<(Traffic, Instant)>,
}

impl Meter {
    pub fn read(&mut self, wanted: &Wanted) -> Load {
        Load {
            processor: if wanted.processor {
                self.processor()
            } else {
                0
            },
            memory: if wanted.memory { memory() } else { 0 },
            disk: wanted.disk.as_deref().map_or(0, disk),
            battery: wanted.battery.then(battery).flatten(),
            network: if wanted.network {
                self.network()
            } else {
                Network::default()
            },
        }
    }

    fn processor(&mut self) -> u8 {
        let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0;
        }
        let whole =
            |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        let now = Times {
            idle: whole(idle),
            kernel: whole(kernel),
            user: whole(user),
        };
        let before = self.times.replace(now);
        before.map_or(0, |before| processor(before, now).round() as u8)
    }

    fn network(&mut self) -> Network {
        let mut row = MIB_IF_ROW2::default();
        // Asks Windows which way a packet to the internet would go, without sending one.
        let found = unsafe {
            GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut row.InterfaceIndex) == 0
                && GetIfEntry2(&mut row).is_ok()
        };
        if !found {
            self.traffic = None;
            return Network::default();
        }
        let now = Traffic {
            interface: row.InterfaceIndex,
            received: row.InOctets,
            sent: row.OutOctets,
        };
        let before = self.traffic.replace((now, Instant::now()));
        let (down, up) = before.map_or((0.0, 0.0), |(before, at)| {
            rates(before, now, at.elapsed().as_secs_f64())
        });
        let connection = match row.Type {
            IF_TYPE_ETHERNET_CSMACD => Connection::Wired,
            IF_TYPE_IEEE80211 => Connection::Wireless,
            IF_TYPE_TUNNEL | IF_TYPE_PROP_VIRTUAL | IF_TYPE_PPP => Connection::Vpn,
            _ => Connection::Other,
        };
        Network {
            connection,
            down,
            up,
        }
    }
}

fn memory() -> u8 {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.map_or(0, |()| status.dwMemoryLoad as u8)
}

fn disk(drive: &str) -> u8 {
    let (mut all, mut free) = (0, 0);
    let read = unsafe {
        GetDiskFreeSpaceExW(&HSTRING::from(drive), None, Some(&mut all), Some(&mut free))
    };
    if read.is_err() || all == 0 {
        0
    } else {
        (100.0 * (1.0 - free as f64 / all as f64)).round() as u8
    }
}

pub fn battery() -> Option<(u8, bool)> {
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    let there = status.BatteryFlag & NO_BATTERY == 0 && status.BatteryLifePercent != UNKNOWN;
    there.then_some((status.BatteryLifePercent.min(100), status.ACLineStatus == 1))
}

/// The drives that stay in the PC, like `C:\`.
pub fn drives() -> Vec<String> {
    const FIXED: u32 = 3;
    let there = unsafe { GetLogicalDrives() };
    let letters = (0..26u8)
        .filter(|i| there & (1 << i) != 0)
        .map(|i| format!("{}:\\", char::from(b'A' + i)));
    letters
        .filter(|drive| unsafe { GetDriveTypeW(&HSTRING::from(drive.as_str())) } == FIXED)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_pc() {
        let wanted = Wanted {
            processor: true,
            memory: true,
            network: true,
            battery: true,
            disk: drives().into_iter().next(),
        };
        let mut meter = Meter::default();
        meter.read(&wanted);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let load = meter.read(&wanted);
        assert!(
            (1..=100).contains(&load.memory)
                && load.processor <= 100
                && (1..=100).contains(&load.disk),
            "{load:?}"
        );
        assert!(load.network.down >= 0.0);
        assert_eq!(Meter::default().read(&Wanted::default()), Load::default());
        assert!(!Wanted::default().anything() && wanted.anything());
    }

    #[test]
    fn a_missing_drive_is_empty() {
        assert_eq!(disk(r"?:\"), 0);
    }
}
