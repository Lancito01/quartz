//! Which programs use a microphone or a camera, for as long as someone wants to know. Windows says when that changes: for
//! microphones by the sound sessions on them, for cameras by its sensor monitor. Neither is opened for it.

use crate::processes;
use quartz_core::capture::{User, joined};
use std::sync::mpsc::{self, Sender};
use windows::Win32::{
    Foundation::PROPERTYKEY,
    Media::{Audio::*, MediaFoundation::*},
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    System::{
        Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
        LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
};
use windows_core::{
    BOOL, GUID, HRESULT, HSTRING, Interface, PCSTR, PCWSTR, Ref, Result, Type, implement, s, w,
};

/// A name with more letters than this is rather what a program is than what it's called.
const LONG: usize = 32;

enum Message {
    /// One began or stopped to listen.
    Turned,
    /// Which sessions or microphones there are.
    Listed,
    /// The processes that look through a camera.
    Looking(Vec<u32>),
    Stop,
}

/// Ends with whoever wanted to know.
pub struct Capture(Sender<Message>);

impl Drop for Capture {
    fn drop(&mut self) {
        _ = self.0.send(Message::Stop);
    }
}

/// Only sends, as nothing of a session may be asked or let go while Windows calls.
#[implement(
    IAudioSessionEvents,
    IAudioSessionNotification,
    IMMNotificationClient,
    IMFSensorActivitiesReportCallback
)]
struct Listener(Sender<Message>);

impl Listener_Impl {
    fn tell(&self, message: Message) -> Result<()> {
        _ = self.0.send(message);
        Ok(())
    }
}

impl IAudioSessionEvents_Impl for Listener_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, state: AudioSessionState) -> Result<()> {
        self.tell(if state == AudioSessionStateExpired {
            Message::Listed
        } else {
            Message::Turned
        })
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.tell(Message::Listed)
    }
}

impl IAudioSessionNotification_Impl for Listener_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.tell(Message::Listed)
    }
}

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.tell(Message::Listed)
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.tell(Message::Listed)
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

impl IMFSensorActivitiesReportCallback_Impl for Listener_Impl {
    fn OnActivitiesReport(&self, report: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        self.tell(Message::Looking(looking(report.ok()?)?))
    }
}

/// A report has every camera, with all that use it.
fn looking(report: &IMFSensorActivitiesReport) -> Result<Vec<u32>> {
    let mut all = Vec::new();
    unsafe {
        for camera in 0..report.GetCount()? {
            let camera = report.GetActivityReport(camera)?;
            for process in 0..camera.GetProcessCount()? {
                let process = camera.GetProcessActivity(process)?;
                if process.GetStreamingState()?.as_bool() {
                    all.push(process.GetProcessId()?);
                }
            }
        }
    }
    Ok(all)
}

/// Looks at cameras until it's let go.
struct Cameras(IMFSensorActivityMonitor);

impl Drop for Cameras {
    fn drop(&mut self) {
        unsafe {
            _ = self.0.Stop();
            if let Ok(end) = function(w!("mfplat.dll"), s!("MFShutdown")) {
                let end: unsafe extern "system" fn() -> HRESULT = std::mem::transmute(end);
                _ = end();
            }
        }
    }
}

/// These libraries aren't on every PC, as editions without media lack them, and Quartz has to start there too.
fn function(library: PCWSTR, name: PCSTR) -> Result<unsafe extern "system" fn() -> isize> {
    unsafe {
        let library = LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(library, name).ok_or_else(windows_core::Error::from_thread)
    }
}

fn cameras(listener: &IMFSensorActivitiesReportCallback) -> Result<Cameras> {
    type Begin = unsafe extern "system" fn(u32, u32) -> HRESULT;
    type Create =
        unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT;
    unsafe {
        let begin: Begin = std::mem::transmute(function(w!("mfplat.dll"), s!("MFStartup"))?);
        let create = function(w!("mfsensorgroup.dll"), s!("MFCreateSensorActivityMonitor"))?;
        let create: Create = std::mem::transmute(create);
        begin(MF_VERSION, MFSTARTUP_LITE).ok()?;
        let mut monitor = std::ptr::null_mut();
        create(listener.as_raw(), &mut monitor).ok()?;
        let cameras = Cameras(IMFSensorActivityMonitor::from_abi(monitor)?);
        cameras.0.Start()?;
        Ok(cameras)
    }
}

/// The sessions on every microphone, listened to until it's let go.
struct Sessions {
    managers: Vec<IAudioSessionManager2>,
    all: Vec<IAudioSessionControl2>,
    created: IAudioSessionNotification,
    events: IAudioSessionEvents,
}

impl Sessions {
    fn list(there: &IMMDeviceEnumerator, tx: &Sender<Message>) -> Result<Self> {
        let mut sessions = Self {
            managers: Vec::new(),
            all: Vec::new(),
            created: Listener(tx.clone()).into(),
            events: Listener(tx.clone()).into(),
        };
        unsafe {
            let devices = there.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            for index in 0..devices.GetCount()? {
                // One that's just going away can fail, and the others are still there.
                _ = devices
                    .Item(index)
                    .and_then(|device| device.Activate(CLSCTX_ALL, None))
                    .and_then(|manager| sessions.add(manager));
            }
        }
        Ok(sessions)
    }

    fn add(&mut self, manager: IAudioSessionManager2) -> Result<()> {
        unsafe {
            manager.RegisterSessionNotification(&self.created)?;
            self.managers.push(manager.clone());
            // New ones are only told of once the list was asked for.
            let list = manager.GetSessionEnumerator()?;
            for index in 0..list.GetCount()? {
                let one: IAudioSessionControl2 = list.GetSession(index)?.cast()?;
                one.RegisterAudioSessionNotification(&self.events)?;
                self.all.push(one);
            }
        }
        Ok(())
    }

    fn listening(&self) -> Vec<u32> {
        let active = |one: &&IAudioSessionControl2| {
            unsafe { one.GetState() }.is_ok_and(|state| state == AudioSessionStateActive)
        };
        let of = |one: &IAudioSessionControl2| unsafe { one.GetProcessId() }.ok();
        self.all.iter().filter(active).filter_map(of).collect()
    }
}

impl Drop for Sessions {
    fn drop(&mut self) {
        unsafe {
            for one in &self.all {
                _ = one.UnregisterAudioSessionNotification(&self.events);
            }
            for manager in &self.managers {
                _ = manager.UnregisterSessionNotification(&self.created);
            }
        }
    }
}

/// What a program calls itself, or else its file.
fn title(path: &str) -> Option<String> {
    let file = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, info.as_mut_ptr().cast()).ok()?;
        let ask = |what: &HSTRING| {
            let (mut found, mut length) = (std::ptr::null_mut(), 0);
            let there = VerQueryValueW(info.as_ptr().cast(), what, &mut found, &mut length);
            (there.as_bool() && length > 0).then_some((found, length as usize))
        };
        let (language, _) = ask(&HSTRING::from(r"\VarFileInfo\Translation"))?;
        let [language, page] = language.cast::<[u16; 2]>().read_unaligned();
        let say = |what: &str| {
            let what = format!(r"\StringFileInfo\{language:04x}{page:04x}\{what}");
            let (text, length) = ask(&HSTRING::from(what))?;
            let text = std::slice::from_raw_parts(text.cast::<u16>(), length);
            let text = String::from_utf16_lossy(text);
            let text = text.trim_end_matches('\0').trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        // Some tell a story there, and are called something short.
        let name = say("FileDescription").filter(|name| name.chars().count() <= LONG);
        name.or_else(|| say("ProductName"))
            .or_else(|| say("FileDescription"))
    }
}

fn user(pid: u32, camera: bool) -> Option<User> {
    if pid == std::process::id() {
        return None;
    }
    // One that Windows says nothing about is still one that listens.
    let path = processes::path(pid).unwrap_or_default();
    let file = processes::name(pid).unwrap_or_default();
    let own = path.rsplit('\\').next().unwrap_or_default();
    let own = own.strip_suffix(".exe").unwrap_or(own);
    let name = title(&path).unwrap_or_else(|| match own {
        "" => "A program".into(),
        own => own.into(),
    });
    Some(User {
        file,
        name,
        microphone: !camera,
        camera,
    })
}

impl Capture {
    /// Calls `report` with who does now, and whenever that changes.
    pub fn start(
        report: impl Fn(Vec<User>) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let own = tx.clone();
        let run = move || -> Result<()> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            let listener = Listener(own.clone()).into();
            let cameras = cameras(&listener)
                .inspect_err(|error| log(format!("cameras can't be watched: {error}")))
                .ok();
            let there: Option<IMMDeviceEnumerator> =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                    .inspect_err(|error| log(format!("microphones can't be watched: {error}")))
                    .ok();
            let changes: IMMNotificationClient = Listener(own.clone()).into();
            if let Some(there) = &there {
                _ = unsafe { there.RegisterEndpointNotificationCallback(&changes) };
            }
            let list = || {
                there
                    .as_ref()
                    .and_then(|there| Sessions::list(there, &own).ok())
            };
            let mut sessions = list();
            let (mut looking, mut pids, mut last) = (Vec::new(), None, None);
            loop {
                let listening = sessions.as_ref().map_or_else(Vec::new, Sessions::listening);
                let now = (listening, looking.clone());
                // What a process is stays the same, so it's only asked for others.
                if pids.as_ref() != Some(&now) {
                    let listening = now.0.iter().filter_map(|pid| user(*pid, false));
                    let looking = now.1.iter().filter_map(|pid| user(*pid, true));
                    let users = joined(listening.chain(looking));
                    pids = Some(now);
                    if last.as_ref() != Some(&users) {
                        last = Some(users.clone());
                        report(users);
                    }
                }
                let Ok(first) = rx.recv() else { break };
                let (mut stop, mut again) = (false, false);
                for message in std::iter::once(first).chain(rx.try_iter()) {
                    match message {
                        Message::Turned => {}
                        Message::Listed => again = true,
                        Message::Looking(pids) => looking = pids,
                        Message::Stop => stop = true,
                    }
                }
                if stop {
                    break;
                }
                if again {
                    sessions = list();
                }
            }
            drop(sessions);
            drop(cameras);
            match there {
                Some(there) => unsafe { there.UnregisterEndpointNotificationCallback(&changes) },
                None => Ok(()),
            }
        };
        _ = std::thread::Builder::new()
            .name("capture".into())
            .spawn(run);
        Self(tx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Whoever listens on this PC meanwhile isn't the test's, so only that it answers counts.
    #[test]
    fn it_says_who_listens_and_ends_when_it_is_dropped() {
        let (tx, rx) = mpsc::channel();
        let (log, logged) = mpsc::channel();
        let capture = Capture::start(
            move |users| _ = tx.send(users),
            move |text| _ = log.send(text),
        );
        let users = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        println!("{users:?}");
        println!("{:?}", logged.try_iter().collect::<Vec<_>>());
        drop(capture);
        while rx.recv_timeout(Duration::from_secs(10)).is_ok() {}
    }

    /// `cargo test -p quartz-platform --lib -- capture --ignored --nocapture --test-threads 1`
    #[test]
    #[ignore = "a measurement"]
    fn what_it_costs() {
        use windows::Win32::System::{
            ProcessStatus::{
                GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
            },
            Threading::GetCurrentProcess,
        };
        let private = || unsafe {
            let mut now = PROCESS_MEMORY_COUNTERS_EX::default();
            let size = size_of_val(&now) as u32;
            let into = (&raw mut now).cast::<PROCESS_MEMORY_COUNTERS>();
            GetProcessMemoryInfo(GetCurrentProcess(), into, size).unwrap();
            now.PrivateUsage as f64 / f64::from(1 << 20)
        };
        let before = private();
        let (tx, rx) = mpsc::channel();
        let capture = Capture::start(move |users| _ = tx.send(users), |text| println!("{text}"));
        rx.recv_timeout(Duration::from_secs(10)).unwrap();
        std::thread::sleep(Duration::from_secs(5));
        let during = private();
        drop(capture);
        std::thread::sleep(Duration::from_secs(1));
        println!(
            "{before:.1} MB, {during:.1} listening, {:.1} after",
            private()
        );
    }

    #[test]
    fn a_program_says_what_it_is_called() {
        let explorer = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap());
        assert!(title(&explorer).is_some_and(|name| name.contains("Explorer")));
        assert_eq!(title(r"C:\not there.exe"), None);
    }
}
