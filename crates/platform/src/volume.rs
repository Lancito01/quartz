//! The volume of the device Windows plays to. Windows says when it changes, or when it's another device.

use std::sync::mpsc::{self, Sender};
use windows::Win32::{
    Foundation::PROPERTYKEY,
    Media::Audio::{
        AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole,
        Endpoints::{
            IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
        },
        IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
        eConsole, eRender,
    },
    System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
};
use windows_core::{PCWSTR, Result, implement};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// From 0 to 100.
    pub percent: u8,
    pub muted: bool,
}

enum Message {
    /// By this many percent.
    Step(f32),
    Mute,
    Changed,
    Device,
}

pub struct Volume(Sender<Message>);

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
        _ = self.0.send(Message::Device);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        _ = self.0.send(Message::Device);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

impl Volume {
    /// Calls `report` with the volume now and whenever it changes, or with nothing while there's no device.
    pub fn start(
        report: impl Fn(Option<Level>) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let own = tx.clone();
        let run = move || -> Result<()> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            let devices: IMMDeviceEnumerator =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
            let changes: IMMNotificationClient = Listener(own.clone()).into();
            unsafe { devices.RegisterEndpointNotificationCallback(&changes)? };
            let listener: IAudioEndpointVolumeCallback = Listener(own).into();
            let mut device = open(&devices, &listener);
            let mut last = None;
            loop {
                let level = device.as_ref().and_then(|device| level(device).ok());
                if last != Some(level) {
                    last = Some(level);
                    report(level);
                }
                // One turn of a slider is many messages, and only the last counts.
                let Ok(first) = rx.recv() else { return Ok(()) };
                for message in std::iter::once(first).chain(rx.try_iter()) {
                    let result = match (message, &device) {
                        (Message::Device, _) => {
                            if let Some(old) = device.take() {
                                _ = unsafe { old.UnregisterControlChangeNotify(&listener) };
                            }
                            device = open(&devices, &listener);
                            Ok(())
                        }
                        (Message::Step(by), Some(device)) => step(device, by),
                        (Message::Mute, Some(device)) => unsafe {
                            device.GetMute().and_then(|muted| {
                                device.SetMute(!muted.as_bool(), std::ptr::null())
                            })
                        },
                        _ => Ok(()),
                    };
                    if let Err(error) = result {
                        log(format!("volume: {error}"));
                    }
                }
            }
        };
        _ = std::thread::Builder::new()
            .name("volume".into())
            .stack_size(256 << 10)
            .spawn(move || _ = run());
        Self(tx)
    }

    pub fn step(&self, by: f32) {
        _ = self.0.send(Message::Step(by));
    }

    pub fn toggle_mute(&self) {
        _ = self.0.send(Message::Mute);
    }
}

fn open(
    devices: &IMMDeviceEnumerator,
    listener: &IAudioEndpointVolumeCallback,
) -> Option<IAudioEndpointVolume> {
    unsafe {
        let device: IAudioEndpointVolume = devices
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .ok()?
            .Activate(CLSCTX_ALL, None)
            .ok()?;
        device.RegisterControlChangeNotify(listener).ok()?;
        Some(device)
    }
}

fn level(device: &IAudioEndpointVolume) -> Result<Level> {
    unsafe {
        let percent = (device.GetMasterVolumeLevelScalar()? * 100.0).round() as u8;
        Ok(Level {
            percent,
            muted: device.GetMute()?.as_bool(),
        })
    }
}

fn step(device: &IAudioEndpointVolume, by: f32) -> Result<()> {
    unsafe {
        let now = (device.GetMasterVolumeLevelScalar()? * 100.0).round();
        device
            .SetMasterVolumeLevelScalar((now + by).clamp(0.0, 100.0) / 100.0, std::ptr::null())?;
        // Turning it up is asking to hear it.
        if by > 0.0 && device.GetMute()?.as_bool() {
            device.SetMute(false, std::ptr::null())?;
        }
    }
    Ok(())
}
