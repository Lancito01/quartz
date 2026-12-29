//! Every device sound comes out of or goes into, for as long as someone looks at them. Windows says when one comes, goes or
//! changes.
//!
//! Windows has no documented way to make another device the default. The sound settings use an interface called
//! IPolicyConfig for it, which has stayed the same since Windows 7 and which every program that switches devices uses. If an
//! update changes it, switching fails or does nothing, and everything else here goes on.

use quartz_core::sound::{Device, Form};
use std::sync::mpsc::{self, Sender};
use windows::Win32::{
    Devices::FunctionDiscovery::{PKEY_Device_DeviceDesc, PKEY_DeviceInterface_FriendlyName},
    Foundation::PROPERTYKEY,
    Media::Audio::{
        AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE,
        DigitalAudioDisplayDevice, EDataFlow, ERole, EndpointFormFactor,
        Endpoints::{
            IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
        },
        Headphones, Headset, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
        IMMNotificationClient_Impl, LineLevel, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor,
        SPDIF, eCapture, eCommunications, eConsole, eMultimedia, eRender,
    },
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        STGM_READ,
    },
};
use windows_core::{BSTR, HSTRING, PCWSTR, Result, implement};

enum Message {
    /// A volume, or whether something is muted.
    Changed,
    /// Which there are, or which one's used.
    Listed,
    Set(String, f32),
    Mute(String, bool),
    Use(String),
    Ask,
    Stop,
}

/// Ends with whoever looked at them.
pub struct Devices(Sender<Message>);

impl Drop for Devices {
    fn drop(&mut self) {
        _ = self.0.send(Message::Stop);
    }
}

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Listener(Sender<Message>);

impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        _ = self.0.send(Message::Changed);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        _ = self.0.send(Message::Listed);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        _ = self.0.send(Message::Listed);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        _ = self.0.send(Message::Listed);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// With the names others use for it, as Windows has none.
#[allow(non_snake_case, dead_code)]
mod policy {
    use windows::Win32::Media::Audio::ERole;
    use windows_core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

    pub const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    /// Only the last one is used. The others keep it at its place.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self) -> HRESULT;
        fn GetDeviceFormat(&self) -> HRESULT;
        fn ResetDeviceFormat(&self) -> HRESULT;
        fn SetDeviceFormat(&self) -> HRESULT;
        fn GetProcessingPeriod(&self) -> HRESULT;
        fn SetProcessingPeriod(&self) -> HRESULT;
        fn GetShareMode(&self) -> HRESULT;
        fn SetShareMode(&self) -> HRESULT;
        fn GetPropertyValue(&self) -> HRESULT;
        fn SetPropertyValue(&self) -> HRESULT;
        pub fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
    }
}

struct Open {
    about: Device,
    volume: IAudioEndpointVolume,
}

impl Devices {
    /// Calls `report` with all of them now, and whenever something changed. Without any, or without sound at all, it's empty.
    pub fn start(
        report: impl Fn(Vec<Device>) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let own = tx.clone();
        let run = move || -> Result<()> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            let there: IMMDeviceEnumerator =
                match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
                    Ok(there) => there,
                    Err(error) => {
                        log(format!("devices: {error}"));
                        report(Vec::new());
                        return Err(error);
                    }
                };
            let changes: IMMNotificationClient = Listener(own.clone()).into();
            _ = unsafe { there.RegisterEndpointNotificationCallback(&changes) };
            let listener: IAudioEndpointVolumeCallback = Listener(own).into();
            let forget = |devices: &[Open]| {
                for device in devices {
                    _ = unsafe { device.volume.UnregisterControlChangeNotify(&listener) };
                }
            };
            let mut devices = list(&there, &listener);
            let mut last = None;
            loop {
                for device in &mut devices {
                    _ = level(device);
                }
                let now: Vec<_> = devices.iter().map(|open| open.about.clone()).collect();
                if last.as_ref() != Some(&now) {
                    last = Some(now.clone());
                    report(now);
                }
                // One turn of a slider is many messages, and only the last of each counts.
                let Ok(first) = rx.recv() else { break };
                let (mut stop, mut again) = (false, false);
                for message in std::iter::once(first).chain(rx.try_iter()) {
                    let find = |id: &str| devices.iter().find(|open| open.about.id == id);
                    let nothing = std::ptr::null();
                    let result = match message {
                        Message::Changed => Ok(()),
                        Message::Listed => {
                            again = true;
                            Ok(())
                        }
                        Message::Set(id, percent) => find(&id).map_or(Ok(()), |open| unsafe {
                            open.volume.SetMasterVolumeLevelScalar(
                                percent.clamp(0.0, 100.0) / 100.0,
                                nothing,
                            )
                        }),
                        Message::Mute(id, on) => find(&id)
                            .map_or(Ok(()), |open| unsafe { open.volume.SetMute(on, nothing) }),
                        Message::Use(id) => {
                            again = true;
                            choose(&there, &id)
                        }
                        Message::Ask => {
                            last = None;
                            Ok(())
                        }
                        Message::Stop => {
                            stop = true;
                            Ok(())
                        }
                    };
                    if let Err(error) = result {
                        log(format!("devices: {error}"));
                    }
                }
                if stop {
                    break;
                }
                if again {
                    forget(&devices);
                    devices = list(&there, &listener);
                    // Even when nothing changed, as someone may have been shown that it did.
                    last = None;
                }
            }
            forget(&devices);
            unsafe { there.UnregisterEndpointNotificationCallback(&changes) }
        };
        _ = std::thread::Builder::new()
            .name("devices".into())
            .stack_size(256 << 10)
            .spawn(move || _ = run());
        Self(tx)
    }

    /// From 0 to 100.
    pub fn set(&self, id: &str, percent: f32) {
        _ = self.0.send(Message::Set(id.into(), percent));
    }

    pub fn mute(&self, id: &str, on: bool) {
        _ = self.0.send(Message::Mute(id.into(), on));
    }

    /// Has all of them reported again, whether something changed or not.
    pub fn ask(&self) {
        _ = self.0.send(Message::Ask);
    }

    /// Makes it the default.
    pub fn choose(&self, id: &str) {
        _ = self.0.send(Message::Use(id.into()));
    }
}

fn list(there: &IMMDeviceEnumerator, listener: &IAudioEndpointVolumeCallback) -> Vec<Open> {
    let mut all = Vec::new();
    for flow in [eRender, eCapture] {
        let default = default(there, flow, eConsole).unwrap_or_default();
        let Ok(some) = (unsafe { there.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }) else {
            continue;
        };
        let count = unsafe { some.GetCount() }.unwrap_or_default();
        for index in 0..count {
            let open = || -> Result<Open> {
                let device = unsafe { some.Item(index)? };
                let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None)? };
                let id = id(&device)?;
                let about = Device {
                    name: text(&device, &PKEY_Device_DeviceDesc)?,
                    about: text(&device, &PKEY_DeviceInterface_FriendlyName).unwrap_or_default(),
                    form: form(&device).unwrap_or_default(),
                    input: flow == eCapture,
                    default: id == default,
                    id,
                    ..Device::default()
                };
                unsafe { volume.RegisterControlChangeNotify(listener)? };
                Ok(Open { about, volume })
            };
            // One that's just going away can fail, and the others are still there.
            all.extend(open());
        }
    }
    all
}

fn id(device: &IMMDevice) -> Result<String> {
    unsafe {
        let id = device.GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.0.cast()));
        Ok(text?)
    }
}

fn default(there: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Result<String> {
    id(&unsafe { there.GetDefaultAudioEndpoint(flow, role)? })
}

fn text(device: &IMMDevice, key: &PROPERTYKEY) -> Result<String> {
    unsafe {
        let value = device.OpenPropertyStore(STGM_READ)?.GetValue(key)?;
        Ok(BSTR::try_from(&value)?.to_string())
    }
}

#[allow(non_upper_case_globals)]
fn form(device: &IMMDevice) -> Result<Form> {
    let value = unsafe {
        device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_AudioEndpoint_FormFactor)?
    };
    Ok(match EndpointFormFactor(u32::try_from(&value)? as i32) {
        Headphones | Headset => Form::Headphones,
        DigitalAudioDisplayDevice => Form::Screen,
        LineLevel | SPDIF => Form::Plug,
        _ => Form::Usual,
    })
}

fn level(open: &mut Open) -> Result<()> {
    unsafe {
        open.about.percent = (open.volume.GetMasterVolumeLevelScalar()? * 100.0).round();
        open.about.muted = open.volume.GetMute()?.as_bool();
    }
    Ok(())
}

/// The one for calls is only taken along if it was the same as the default, as with someone who has a headset for those.
fn choose(there: &IMMDeviceEnumerator, id: &str) -> Result<()> {
    let known = [eRender, eCapture].into_iter().find(|flow| {
        let all = unsafe { there.EnumAudioEndpoints(*flow, DEVICE_STATE_ACTIVE) };
        all.is_ok_and(|all| {
            let count = unsafe { all.GetCount() }.unwrap_or_default();
            (0..count).any(|i| {
                let device = unsafe { all.Item(i) };
                device.and_then(|device| self::id(&device)).as_deref() == Ok(id)
            })
        })
    });
    let Some(flow) = known else {
        return Ok(());
    };
    let before = default(there, flow, eConsole);
    let calls = default(there, flow, eCommunications);
    set_default(id, eConsole)?;
    set_default(id, eMultimedia)?;
    if before.is_ok() && before == calls {
        set_default(id, eCommunications)?;
    }
    Ok(())
}

fn set_default(id: &str, role: ERole) -> Result<()> {
    let id = HSTRING::from(id);
    unsafe {
        let policy: policy::IPolicyConfig = CoCreateInstance(&policy::CLIENT, None, CLSCTX_ALL)?;
        policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Only reads. What there is depends on the PC, so it's compared with what Windows says otherwise.
    #[test]
    fn it_lists_what_there_is_and_ends_when_it_is_dropped() {
        let (tx, rx) = mpsc::channel();
        let devices = Devices::start(move |all| _ = tx.send(all), |error| panic!("{error}"));
        let all = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        for input in [false, true] {
            let some = all.iter().filter(|device| device.input == input);
            let some: Vec<_> = some.collect();
            let used = some.iter().filter(|device| device.default).count();
            assert_eq!(used, usize::from(!some.is_empty()), "{all:?}");
        }
        for device in &all {
            assert!(!device.name.is_empty() && !device.id.is_empty());
            assert!((0.0..=100.0).contains(&device.percent));
        }
        println!("{all:#?}");
        // One that isn't there changes nothing.
        devices.set("gone", 50.0);
        devices.mute("gone", true);
        devices.choose("gone");
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), all);
        drop(devices);
        // Its end of the line goes with the thread.
        let ended = rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(ended, Err(mpsc::RecvTimeoutError::Disconnected));
    }

    /// Asks for a device that can't be there, so nothing changes, but Windows has to know the interface to refuse it.
    #[test]
    #[ignore = "calls the interface that changes the default device"]
    fn windows_still_has_the_interface() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let there: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.unwrap();
        let used = || [eRender, eCapture].map(|flow| default(&there, flow, eConsole).ok());
        let before = used();
        let nobody = "{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}";
        let refused = set_default(nobody, eConsole);
        println!("{refused:?}");
        assert!(refused.is_err());
        assert_eq!(used(), before);
    }
}
