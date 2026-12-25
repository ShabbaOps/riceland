use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::core::GUID;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

use crate::dock_window::{post_to_controller, WM_APP_WIDGETS_UPDATED};
use crate::windows_tracker::launch_app;

/// PKEY_Device_FriendlyName: {a45c254e-df1c-4efd-8020-67d146a850e0}, pid 14
const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

#[derive(Debug, Clone)]
pub struct AudioState {
    pub volume: f32, // 0.0 ..= 1.0
    pub muted: bool,
    pub device_name: String,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            volume: 0.5,
            muted: false,
            device_name: "Speakers".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadioStatus {
    pub wifi_on: Option<bool>,
    pub bluetooth_on: Option<bool>,
}

fn get_default_audio_device() -> Option<IMMDevice> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()
    }
}

fn read_device_name(device: &IMMDevice) -> String {
    unsafe {
        if let Ok(store) = device.OpenPropertyStore(STGM_READ) {
            if let Ok(val) = store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) {
                if let Ok(pw) = PropVariantToStringAlloc(&val) {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        // Trim long parenthetical driver suffixes for clean UI
                        if let Some(idx) = trimmed.find(" (") {
                            let head = trimmed[..idx].trim();
                            if !head.is_empty() {
                                return head.to_string();
                            }
                        }
                        return trimmed.to_string();
                    }
                }
            }
        }
    }
    "Default Output".into()
}

pub fn read_audio_state() -> AudioState {
    let Some(device) = get_default_audio_device() else {
        return AudioState::default();
    };
    let device_name = read_device_name(&device);
    let Ok(vol) = (unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }) else {
        return AudioState {
            volume: 0.5,
            muted: false,
            device_name,
        };
    };
    unsafe {
        let level = vol.GetMasterVolumeLevelScalar().unwrap_or(0.5).clamp(0.0, 1.0);
        let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        AudioState {
            volume: level,
            muted,
            device_name,
        }
    }
}

pub fn set_master_volume(level: f32) -> AudioState {
    let clamped = level.clamp(0.0, 1.0);
    if let Some(device) = get_default_audio_device() {
        if let Ok(vol) = unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) } {
            unsafe {
                let _ = vol.SetMasterVolumeLevelScalar(clamped, std::ptr::null());
                if clamped > 0.0 {
                    let _ = vol.SetMute(false, std::ptr::null());
                }
            }
        }
    }
    read_audio_state()
}

pub fn adjust_volume_delta(delta: f32) -> AudioState {
    let cur = read_audio_state();
    set_master_volume(cur.volume + delta)
}

pub fn toggle_mute() -> AudioState {
    if let Some(device) = get_default_audio_device() {
        if let Ok(vol) = unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) } {
            unsafe {
                let cur = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                let _ = vol.SetMute(!cur, std::ptr::null());
            }
        }
    }
    read_audio_state()
}

pub fn refresh_radio_status_async(shared: Arc<Mutex<RadioStatus>>) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let next = read_radio_status_once();
        let changed = if let Ok(mut guard) = shared.lock() {
            if *guard != next {
                *guard = next;
                true
            } else {
                false
            }
        } else {
            false
        };
        unsafe {
            CoUninitialize();
        }
        if changed {
            post_to_controller(WM_APP_WIDGETS_UPDATED);
        }
    });
}

fn read_radio_status_once() -> RadioStatus {
    let mut status = RadioStatus::default();
    let Ok(op) = Radio::GetRadiosAsync() else {
        return status;
    };
    let Ok(radios) = op.get() else {
        return status;
    };
    let count = radios.Size().unwrap_or(0);
    for i in 0..count {
        if let Ok(r) = radios.GetAt(i) {
            if let (Ok(kind), Ok(st)) = (r.Kind(), r.State()) {
                let is_on = st == RadioState::On;
                if kind == RadioKind::WiFi {
                    status.wifi_on = Some(is_on);
                } else if kind == RadioKind::Bluetooth {
                    status.bluetooth_on = Some(is_on);
                }
            }
        }
    }
    status
}

pub fn toggle_bluetooth_radio(shared: Arc<Mutex<RadioStatus>>) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut toggled = false;
        if let Ok(op) = Radio::GetRadiosAsync() {
            if let Ok(radios) = op.get() {
                let count = radios.Size().unwrap_or(0);
                for i in 0..count {
                    if let Ok(r) = radios.GetAt(i) {
                        if r.Kind().ok() == Some(RadioKind::Bluetooth) {
                            let target = if r.State().ok() == Some(RadioState::On) {
                                RadioState::Off
                            } else {
                                RadioState::On
                            };
                            if let Ok(set_op) = r.SetStateAsync(target) {
                                let _ = set_op.get();
                                toggled = true;
                            }
                            break;
                        }
                    }
                }
            }
        }
        if !toggled {
            launch_app("ms-settings:bluetooth", "");
        } else {
            std::thread::sleep(Duration::from_millis(250));
            let next = read_radio_status_once();
            if let Ok(mut guard) = shared.lock() {
                *guard = next;
            }
            post_to_controller(WM_APP_WIDGETS_UPDATED);
        }
        unsafe {
            CoUninitialize();
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickTileAction {
    Wifi,
    Bluetooth,
    Display,
    Sound,
}

pub fn trigger_quick_tile(action: QuickTileAction, radios: Arc<Mutex<RadioStatus>>) {
    match action {
        QuickTileAction::Bluetooth => toggle_bluetooth_radio(radios),
        QuickTileAction::Wifi => launch_app("ms-settings:network-wifi", ""),
        QuickTileAction::Display => launch_app("ms-settings:display", ""),
        QuickTileAction::Sound => launch_app("ms-settings:sound", ""),
    }
}
