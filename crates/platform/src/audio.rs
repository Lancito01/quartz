//! The sound of the app that's playing, as bar heights. Windows can record one app and its helpers whatever device they
//! play to, so a game or a call doesn't move the bars.

use crate::processes::name as process_name;
use quartz_core::{
    equalizer::{BARS, Equalizer},
    music::process_names,
    spectrum::{SAMPLE_RATE, Spectrum},
};
use std::{
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Media::Audio::*,
    System::{
        Com::{
            BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0},
        },
        Threading::{CreateEventW, SetEvent, WaitForSingleObject},
        Variant::VT_BLOB,
    },
};
use windows_core::{IUnknown, Interface, Ref, Result, implement};

/// How often the bars move.
pub const INTERVAL: Duration = Duration::from_millis(50);
/// After this long without the app's sound it's looked for again, as it may have a new process.
const LOST: Duration = Duration::from_secs(5);
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

pub type Heights = [f32; BARS];

/// Listens only while asked to. Otherwise the thread sleeps and nothing is recorded.
#[derive(Clone)]
pub struct Audio(Sender<Option<String>>);

impl Audio {
    /// Calls `report` each time the bars change.
    pub fn start(
        report: impl Fn(Heights) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<Option<String>>();
        std::thread::Builder::new()
            .name("audio".into())
            .stack_size(256 << 10)
            .spawn(move || {
                unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
                let mut wanted: Option<String> = None;
                loop {
                    let Some(app_id) = wanted.take() else {
                        match rx.recv() {
                            Ok(next) => wanted = next,
                            Err(_) => return,
                        }
                        continue;
                    };
                    let mut wait = Duration::from_secs(2);
                    match Capture::open(&app_id) {
                        Ok((mut capture, source)) => {
                            log(format!("audio: listening to {source}"));
                            match listen(&mut capture, &rx, &report) {
                                Ok(Heard::Asked(next)) => {
                                    wanted = next;
                                    continue;
                                }
                                Ok(Heard::Nothing) => wait = Duration::ZERO,
                                Err(error) => log(format!("audio: stopped: {error}")),
                            }
                        }
                        Err(error) => log(format!("audio: can't listen: {error}")),
                    }
                    // The device went, or the app has another process now.
                    match rx.recv_timeout(wait) {
                        Ok(next) => wanted = next,
                        Err(RecvTimeoutError::Timeout) => wanted = Some(app_id),
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            })
            .expect("a thread can be started");
        Self(tx)
    }

    /// Follows the app with this media id, or nothing.
    pub fn follow(&self, app_id: Option<String>) {
        _ = self.0.send(app_id);
    }
}

enum Heard {
    Asked(Option<String>),
    Nothing,
}

fn listen(
    capture: &mut Capture,
    rx: &mpsc::Receiver<Option<String>>,
    report: &impl Fn(Heights),
) -> Result<Heard> {
    let mut spectrum = Spectrum::default();
    let mut equalizer = Equalizer::default();
    let mut shown = [0.0; BARS];
    let mut last = Instant::now();
    let mut heard = Instant::now();
    loop {
        match rx.recv_timeout(INTERVAL) {
            Ok(next) => {
                // Falls to rest, whatever comes after.
                report([0.0; BARS]);
                return Ok(Heard::Asked(next));
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(Heard::Asked(None)),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        let elapsed = (now - last).as_secs_f32();
        last = now;
        if !capture.read(&mut spectrum)? {
            // Nothing arrives while nothing plays, and what was heard last would stay.
            spectrum.push(&vec![0.0; (elapsed * SAMPLE_RATE as f32) as usize]);
        }
        let bands = spectrum.bands();
        if bands.iter().any(|band| *band > 1e-5) {
            heard = now;
        } else if capture.of_process && now - heard > LOST {
            return Ok(Heard::Nothing);
        }
        let heights = equalizer.update(bands, elapsed);
        // Less than half a pixel isn't worth a frame.
        if heights.iter().zip(shown).any(|(a, b)| (a - b).abs() > 0.02) {
            shown = heights;
            report(heights);
        }
    }
}

struct Capture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    of_process: bool,
    samples: Vec<f32>,
}

impl Capture {
    /// The app's own sound, or else everything on the default device.
    fn open(app_id: &str) -> Result<(Self, String)> {
        if let Some((pid, name)) = playing_process(&process_names(app_id))
            && let Ok(capture) = process_client(pid).and_then(|client| Self::begin(client, true))
        {
            return Ok((capture, format!("{name} ({pid})")));
        }
        let client = unsafe { default_device()?.Activate::<IAudioClient>(CLSCTX_ALL, None)? };
        Ok((Self::begin(client, false)?, "the default device".into()))
    }

    fn begin(client: IAudioClient, of_process: bool) -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        unsafe {
            // Room for 200 ms, in units of 100 ns, as it's emptied every 50.
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self {
                client,
                capture,
                of_process,
                samples: Vec::new(),
            })
        }
    }

    /// Hands over what was recorded since the last time. `false` when that's nothing.
    fn read(&mut self, spectrum: &mut Spectrum) -> Result<bool> {
        let mut any = false;
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                self.samples.clear();
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    self.samples.resize(frames as usize, 0.0);
                } else {
                    self.samples.extend_from_slice(std::slice::from_raw_parts(
                        data.cast::<f32>(),
                        frames as usize,
                    ));
                }
                self.capture.ReleaseBuffer(frames)?;
                spectrum.push(&self.samples);
                any = true;
            }
        }
        Ok(any)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe { _ = self.client.Stop() };
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn default_device() -> Result<IMMDevice> {
    unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole) }
}

/// The process with one of these names that has a sound session, on any device. One that's making sound comes first.
fn playing_process(names: &[String]) -> Option<(u32, String)> {
    let mut found = None;
    unsafe {
        let devices = enumerator()
            .ok()?
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .ok()?;
        for device in 0..devices.GetCount().ok()? {
            let sessions = devices
                .Item(device)
                .and_then(|device| device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                .and_then(|manager| manager.GetSessionEnumerator());
            let Ok(sessions) = sessions else { continue };
            for index in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(index) else {
                    continue;
                };
                let Ok(pid) = session
                    .cast::<IAudioSessionControl2>()
                    .and_then(|control| control.GetProcessId())
                else {
                    continue;
                };
                let Some(name) = process_name(pid).filter(|name| names.contains(name)) else {
                    continue;
                };
                if session.GetState() == Ok(AudioSessionStateActive) {
                    return Some((pid, name));
                }
                found.get_or_insert((pid, name));
            }
        }
    }
    found
}

/// An event that's closed with its last user.
struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.0) };
    }
}

#[implement(
    IActivateAudioInterfaceCompletionHandler,
    windows::Win32::System::Com::IAgileObject
)]
struct Ready(Arc<Event>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        unsafe { SetEvent(self.0.0) }
    }
}
impl windows::Win32::System::Com::IAgileObject_Impl for Ready_Impl {}

fn process_client(pid: u32) -> Result<IAudioClient> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // Points at `params` on the stack, so it must not be cleared like one that owns its memory.
    let variant = std::mem::ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&params) as u32,
                        pBlobData: (&raw mut params).cast(),
                    },
                },
                ..Default::default()
            }),
        },
    });
    unsafe {
        let ready = Arc::new(Event(CreateEventW(None, false, false, None)?));
        let handler: IActivateAudioInterfaceCompletionHandler = Ready(ready.clone()).into();
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant),
            &handler,
        )?;
        WaitForSingleObject(ready.0, 3000);
        let mut result = windows_core::HRESULT(0);
        let mut client: Option<IUnknown> = None;
        operation.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        client.ok_or_else(windows_core::Error::empty)?.cast()
    }
}
