//! What flyouts of the PC show, read only while they're there. It only asks: no process, drive or setting is touched, and
//! nothing takes more rights than any program has.

use quartz_core::{
    load::{Times, processor},
    system::{Battery, Disk, Reading, grouped},
};
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::{CloseHandle, FILETIME, GENERIC_READ, GENERIC_WRITE},
        Storage::FileSystem::*,
        System::{
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode},
            IO::DeviceIoControl,
            Power::*,
            ProcessStatus::{ENUM_PAGE_FILE_INFORMATION, K32EnumPageFilesW},
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
            SystemInformation::*,
            Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetSystemTimes},
        },
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, w},
};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(
        class: u32,
        into: *mut c_void,
        length: u32,
        needed: *mut u32,
    ) -> i32;
}

/// The start of what Windows tells about each process. It's how Task Manager sees them all without any rights to them.
#[repr(C)]
struct Entry {
    next: u32,
    threads: u32,
    private: i64,
    faults: u32,
    most_threads: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    name_bytes: u16,
    name_room: u16,
    name: *const u16,
    priority: i32,
    id: usize,
}

struct Seen {
    name: String,
    /// Its number and when it started, as numbers are given out again.
    key: (usize, i64),
    /// Processor time it has had, in units of 100 ns.
    had: u64,
    memory: u64,
}

fn processes() -> Vec<Seen> {
    const PROCESSES: u32 = 5;
    const TOO_SMALL: i32 = 0xc000_0004u32 as i32;
    let mut room = Vec::<u64>::new();
    let mut size = 512 * 1024u32;
    // More can start between asking how much there is and asking for it.
    for _ in 0..4 {
        room.resize(size.div_ceil(8) as usize, 0);
        let into = room.as_mut_ptr().cast();
        match unsafe { NtQuerySystemInformation(PROCESSES, into, size, &mut size) } {
            0 => break,
            TOO_SMALL => size += 64 * 1024,
            _ => return Vec::new(),
        }
        room.clear();
    }
    let mut all = Vec::new();
    if room.is_empty() {
        return all;
    }
    let mut at = room.as_ptr().cast::<u8>();
    loop {
        let entry = unsafe { &*at.cast::<Entry>() };
        // The first is the time nothing ran.
        if entry.id != 0 {
            let name = if entry.name.is_null() {
                String::new()
            } else {
                let units = usize::from(entry.name_bytes / 2);
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(entry.name, units) })
            };
            let name = match name.len().checked_sub(4) {
                Some(end)
                    if name.is_char_boundary(end) && name[end..].eq_ignore_ascii_case(".exe") =>
                {
                    name[..end].to_owned()
                }
                _ => name,
            };
            all.push(Seen {
                name,
                key: (entry.id, entry.created),
                had: (entry.user + entry.kernel) as u64,
                memory: entry.private.max(0) as u64,
            });
        }
        if entry.next == 0 {
            return all;
        }
        at = unsafe { at.add(entry.next as usize) };
    }
}

fn times() -> Option<Times> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let whole =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Some(Times {
        idle: whole(idle),
        kernel: whole(kernel),
        user: whole(user),
    })
}

fn memory() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.map_or((0, 0), |()| {
        (
            status.ullTotalPhys - status.ullAvailPhys,
            status.ullTotalPhys,
        )
    })
}

/// Used and all of the page files.
fn swap() -> Option<(u64, u64)> {
    unsafe extern "system" fn each(
        into: *mut c_void,
        file: *mut ENUM_PAGE_FILE_INFORMATION,
        _: PCWSTR,
    ) -> BOOL {
        let (sum, file) = unsafe { (&mut *into.cast::<(u64, u64)>(), &*file) };
        sum.0 += file.TotalInUse as u64;
        sum.1 += file.TotalSize as u64;
        true.into()
    }
    let mut pages = (0u64, 0u64);
    let mut system = SYSTEM_INFO::default();
    unsafe {
        GetSystemInfo(&mut system);
        K32EnumPageFilesW(Some(each), (&raw mut pages).cast())
            .ok()
            .ok()?;
    }
    let size = u64::from(system.dwPageSize);
    (pages.1 > 0).then_some((pages.0 * size, pages.1 * size))
}

/// Of all groups of processors.
fn cores() -> u32 {
    let mut size = 0;
    unsafe { _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut size) };
    let mut room = vec![0u64; size.div_ceil(8) as usize];
    let into = room
        .as_mut_ptr()
        .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
    if unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, Some(into), &mut size) }
        .is_err()
    {
        return 0;
    }
    // Each says after its kind how long it is.
    let (mut at, mut count) = (0, 0);
    while at < size {
        let length = unsafe {
            *room
                .as_ptr()
                .cast::<u8>()
                .add(at as usize + 4)
                .cast::<u32>()
        };
        if length == 0 {
            break;
        }
        (at, count) = (at + length, count + 1);
    }
    count
}

fn speed(threads: u32) -> Option<u32> {
    let mut all = vec![PROCESSOR_POWER_INFORMATION::default(); threads.max(1) as usize];
    let size = (all.len() * size_of::<PROCESSOR_POWER_INFORMATION>()) as u32;
    let into = Some(all.as_mut_ptr().cast());
    let status = unsafe { CallNtPowerInformation(ProcessorInformation, None, 0, into, size) };
    (status.0 == 0)
        .then_some(all[0].MaxMhz)
        .filter(|mhz| *mhz > 0)
}

fn registered(name: PCWSTR) -> String {
    let mut value = [0u16; 128];
    let mut size = size_of_val(&value) as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            name,
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if found.is_err() {
        return String::new();
    }
    let end = value.iter().position(|unit| *unit == 0).unwrap_or(0);
    String::from_utf16_lossy(&value[..end])
}

/// Like `Windows 11 Pro 24H2`. The name Windows has for itself still says 10.
fn version() -> String {
    let mut name = registered(w!("ProductName"));
    if registered(w!("CurrentBuildNumber"))
        .parse::<u32>()
        .is_ok_and(|build| build >= 22000)
    {
        name = name.replace("Windows 10", "Windows 11");
    }
    let release = registered(w!("DisplayVersion"));
    format!("{name} {release}").trim().to_owned()
}

fn pc_name() -> String {
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    let into = Some(PWSTR(name.as_mut_ptr()));
    let found = unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, into, &mut length) };
    found.map_or(String::new(), |()| {
        String::from_utf16_lossy(&name[..length as usize])
    })
}

/// What only the battery's driver knows, which anyone may ask it: what it was made to hold, holds, has and takes in, and how
/// often it has been charged.
fn counters() -> Option<(u32, u32, Option<u32>, Option<i32>, u32)> {
    const UNKNOWN: u32 = u32::MAX;
    const NO_RATE: i32 = i32::MIN;
    unsafe {
        let class = Some(&GUID_DEVICE_BATTERY as *const _);
        let set =
            SetupDiGetClassDevsW(class, None, None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
        let path = (|| {
            let mut found = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVICE_BATTERY, 0, &mut found).ok()?;
            let mut size = 0;
            _ = SetupDiGetDeviceInterfaceDetailW(set, &found, None, 0, Some(&mut size), None);
            let mut room = vec![0u32; size.div_ceil(4) as usize];
            let detail = room
                .as_mut_ptr()
                .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            SetupDiGetDeviceInterfaceDetailW(set, &found, Some(detail), size, None, None).ok()?;
            Some(HSTRING::from_wide(
                PCWSTR((&raw const (*detail).DevicePath).cast()).as_wide(),
            ))
        })();
        _ = SetupDiDestroyDeviceInfoList(set);
        let battery = CreateFileW(
            &path?,
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        fn ask<A, B: Default>(
            of: windows::Win32::Foundation::HANDLE,
            code: u32,
            with: &A,
        ) -> Option<B> {
            let mut answer = B::default();
            unsafe {
                DeviceIoControl(
                    of,
                    code,
                    Some(std::ptr::from_ref(with).cast()),
                    size_of::<A>() as u32,
                    Some((&raw mut answer).cast()),
                    size_of::<B>() as u32,
                    None,
                    None,
                )
            }
            .ok()?;
            Some(answer)
        }
        let all = (|| {
            let tag: u32 = ask(battery, IOCTL_BATTERY_QUERY_TAG, &0u32).filter(|tag| *tag != 0)?;
            let query = BATTERY_QUERY_INFORMATION {
                BatteryTag: tag,
                InformationLevel: BatteryInformation,
                AtRate: 0,
            };
            let about: BATTERY_INFORMATION = ask(battery, IOCTL_BATTERY_QUERY_INFORMATION, &query)?;
            let wait = BATTERY_WAIT_STATUS {
                BatteryTag: tag,
                ..Default::default()
            };
            let now: Option<BATTERY_STATUS> = ask(battery, IOCTL_BATTERY_QUERY_STATUS, &wait);
            Some((
                about.DesignedCapacity,
                about.FullChargedCapacity,
                now.map(|now| now.Capacity).filter(|c| *c != UNKNOWN),
                now.map(|now| now.Rate).filter(|r| *r != NO_RATE),
                about.CycleCount,
            ))
        })();
        _ = CloseHandle(battery);
        all
    }
}

fn battery() -> Option<Battery> {
    const NO_BATTERY: u8 = 128;
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    if status.BatteryFlag & NO_BATTERY != 0 || status.BatteryLifePercent == 255 {
        return None;
    }
    let plugged = status.ACLineStatus == 1;
    let mut battery = Battery {
        charge: status.BatteryLifePercent.min(100),
        plugged,
        left: (!plugged && status.BatteryLifeTime != u32::MAX)
            .then_some(status.BatteryLifeTime.into()),
        ..Battery::default()
    };
    if let Some((designed, full, now, rate, cycles)) = counters() {
        battery.count(designed, full, now, rate);
        battery.cycles = (cycles > 0).then_some(cycles);
    }
    Some(battery)
}

/// The processor's time and each process's are counted from the look before.
#[derive(Default)]
pub struct Reader {
    before: Option<(Times, HashMap<(usize, i64), u64>, Instant)>,
    /// What doesn't change: cores, threads, speed, name and version.
    fixed: Option<(u32, u32, Option<u32>, String, String)>,
}

/// What a flyout shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Processor,
    Memory,
    Battery,
}

impl Reader {
    /// Only that.
    pub fn read(&mut self, of: Of) -> Reading {
        match of {
            Of::Memory => Reading {
                memory: memory(),
                swap: swap(),
                processes: grouped(
                    processes()
                        .into_iter()
                        .map(|one| (one.name, 0.0, one.memory)),
                ),
                ..Reading::default()
            },
            Of::Battery => Reading {
                battery: battery(),
                ..Reading::default()
            },
            Of::Processor => self.read_processor(),
        }
    }

    /// The first look takes a moment, to have something to count from.
    fn read_processor(&mut self) -> Reading {
        const FIRST: Duration = Duration::from_millis(250);
        if self.before.is_none() {
            self.look();
            thread::sleep(FIRST);
        }
        let (cores, threads, speed, name, system) = self
            .fixed
            .get_or_insert_with(|| {
                let threads = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) };
                (cores(), threads, speed(threads), pc_name(), version())
            })
            .clone();
        let (usage, all, seconds) = self.look();
        // Units of 100 ns that all of the processor had meanwhile.
        let whole = seconds * 1e7 * f64::from(threads.max(1));
        let processes = grouped(all.into_iter().map(|(seen, since)| {
            let share = (100.0 * since as f64 / whole.max(1.0)).min(100.0) as f32;
            (seen.name, share, seen.memory)
        }));
        Reading {
            processor: usage,
            speed,
            cores,
            threads,
            processes,
            name,
            system,
            uptime: unsafe { GetTickCount64() } / 1000,
            ..Reading::default()
        }
    }

    /// The processor's use, every process with the time it has had since the look before, and how long that's ago.
    fn look(&mut self) -> (f32, Vec<(Seen, u64)>, f64) {
        let now = times().unwrap_or_default();
        let all = processes();
        let had = all.iter().map(|one| (one.key, one.had)).collect();
        let before = self.before.replace((now, had, Instant::now()));
        let Some((then, earlier, at)) = before else {
            return (0.0, Vec::new(), 0.0);
        };
        let all = all.into_iter().map(|one| {
            // One that's new has had all of it since.
            let since = one
                .had
                .saturating_sub(earlier.get(&one.key).copied().unwrap_or(one.had));
            (one, since)
        });
        (
            processor(then, now),
            all.collect(),
            at.elapsed().as_secs_f64(),
        )
    }
}

/// The drives in the PC and those plugged into it, like `C:`. Network drives and discs are left alone: asking them can take
/// long, and wakes them.
fn letters() -> Vec<String> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const IN_MEMORY: u32 = 6;
    let there = unsafe { GetLogicalDrives() };
    let letters = (0..26u8)
        .filter(|i| there & (1 << i) != 0)
        .map(|i| format!("{}:", char::from(b'A' + i)));
    letters
        .filter(|letter| {
            let kind = unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}\\"))) };
            [REMOVABLE, FIXED, IN_MEMORY].contains(&kind)
        })
        .collect()
}

/// None for one with nothing in it, like a card reader.
fn disk(letter: &str) -> Option<Disk> {
    // Or Windows may ask for a disk in a box of its own.
    unsafe { _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, None) };
    let root = HSTRING::from(format!("{letter}\\"));
    let (mut all, mut free) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut all), Some(&mut free)) }.ok()?;
    let mut label = [0u16; 261];
    let named = unsafe { GetVolumeInformationW(&root, Some(&mut label), None, None, None, None) };
    let end = label.iter().position(|unit| *unit == 0).unwrap_or(0);
    Some(Disk {
        letter: letter.into(),
        name: named.map_or(String::new(), |()| String::from_utf16_lossy(&label[..end])),
        space: Some((free, all)),
    })
}

/// Who has been asked and hasn't answered, so that one that hangs is only asked once.
#[derive(Default)]
struct Asking(Option<HashMap<String, mpsc::Receiver<Option<Disk>>>>);

impl Asking {
    /// Each on a thread of its own, waited for no longer than `patience` for all together.
    fn read(
        &mut self,
        letters: &[String],
        ask: impl Fn(&str) -> Option<Disk> + Clone + Send + 'static,
        patience: Duration,
    ) -> Vec<Disk> {
        let asked = self.0.get_or_insert_default();
        asked.retain(|letter, _| letters.contains(letter));
        for letter in letters {
            asked.entry(letter.clone()).or_insert_with(|| {
                let (send, answer) = mpsc::channel();
                let (letter, ask) = (letter.clone(), ask.clone());
                thread::spawn(move || _ = send.send(ask(&letter)));
                answer
            });
        }
        let until = Instant::now() + patience;
        let mut all = Vec::new();
        for letter in letters {
            let wait = until.saturating_duration_since(Instant::now());
            match asked[letter].recv_timeout(wait) {
                Err(mpsc::RecvTimeoutError::Timeout) => all.push(Disk {
                    letter: letter.clone(),
                    ..Disk::default()
                }),
                answer => {
                    all.extend(answer.ok().flatten());
                    asked.remove(letter);
                }
            }
        }
        all
    }
}

/// The drives there are now. One that doesn't answer in time is there without its size.
pub fn disks() -> Vec<Disk> {
    static ASKING: Mutex<Asking> = Mutex::new(Asking(None));
    let mut asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
    asking.read(&letters(), disk, Duration::from_millis(500))
}

#[cfg(test)]
mod tests {
    use super::*;
    use quartz_core::system::Process;

    fn names(all: &[Process]) -> usize {
        all.iter().map(|one| one.count as usize).sum()
    }

    /// Nothing of what's found is printed, as it names programs, drives and the PC.
    #[test]
    fn reads_this_pc() {
        let mut reader = Reader::default();
        let reading = reader.read(Of::Processor);
        assert!((0.0..=100.0).contains(&reading.processor));
        assert!(reading.cores > 0 && reading.threads >= reading.cores);
        assert!(reading.speed.is_some_and(|mhz| mhz > 100));
        assert!(!reading.name.is_empty() && reading.system.starts_with("Windows"));
        assert!(reading.uptime > 0);
        // All of them are there, also those of the system, and this one with its memory.
        assert!(names(&reading.processes) > 10);
        let memory = reader.read(Of::Memory);
        assert!(memory.memory.0 > 0 && memory.memory.0 < memory.memory.1);
        assert!(names(&memory.processes) > 10 && memory.name.is_empty());
        let ours = memory
            .processes
            .iter()
            .find(|one| one.name.starts_with("quartz_platform"));
        assert!(ours.is_some_and(|one| one.memory > 0));
        assert!(reading.processes.iter().any(|one| one.name == "System"));
        let share: f32 = reading.processes.iter().map(|one| one.cpu).sum();
        assert!((0.0..=110.0).contains(&share), "{share}");
        let start = Instant::now();
        let drives = disks();
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(!drives.is_empty());
        for one in drives {
            assert!(one.letter.len() == 2 && one.space.is_none_or(|(free, all)| free <= all));
        }
    }

    #[test]
    fn a_drive_that_does_not_answer_holds_nothing_up() {
        use std::sync::{
            Arc,
            atomic::{AtomicU32, Ordering},
        };
        let letters = ["A:".to_owned(), "B:".to_owned(), "C:".to_owned()];
        // Long enough for the others to answer on a PC that's busy with more tests: 0.1 s once wasn't.
        let (stuck, times) = (Arc::new(AtomicU32::new(0)), Duration::from_millis(500));
        let count = stuck.clone();
        let ask = move |letter: &str| {
            if letter == "A:" {
                count.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_secs(10));
            }
            (letter != "B:").then(|| Disk {
                letter: letter.into(),
                space: Some((1, 2)),
                ..Disk::default()
            })
        };
        let mut asking = Asking::default();
        for _ in 0..3 {
            let start = Instant::now();
            let found = asking.read(&letters, ask.clone(), times);
            assert!(start.elapsed() < Duration::from_secs(2));
            let said: Vec<_> = found
                .iter()
                .map(|one| (one.letter.as_str(), one.space))
                .collect();
            assert_eq!(said, [("A:", None), ("C:", Some((1, 2)))]);
        }
        assert_eq!(stuck.load(Ordering::SeqCst), 1);
        // It's gone, and forgotten.
        assert_eq!(asking.read(&letters[2..], ask, times).len(), 1);
    }
}
