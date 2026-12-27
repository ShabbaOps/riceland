use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use riceland_core::CustomQuickToggle;
use windows::core::{w, IUnknown, Interface, GUID, HRESULT, PCWSTR};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
    BluetoothFindNextDevice, BluetoothFindRadioClose, BluetoothSetServiceState, BLUETOOTH_ADDRESS,
    BLUETOOTH_ADDRESS_0, BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_SERVICE_DISABLE, BLUETOOTH_SERVICE_ENABLE,
};
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, ERole, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_infrastructure, wlan_connection_mode_profile, WlanCloseHandle, WlanConnect,
    WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanOpenHandle, WlanScan, WLAN_AVAILABLE_NETWORK_CONNECTED, WLAN_AVAILABLE_NETWORK_HAS_PROFILE,
    WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

use crate::events::{post_to_controller, WM_APP_WIDGETS_UPDATED};
use crate::windows_tracker::launch_app;

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

const NIGHT_LIGHT_REG: PCWSTR = w!(
    r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"
);
const FOCUS_REG: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings");

#[repr(C)]
struct PolicyConfigVtbl {
    query_interface: *const c_void,
    add_ref: *const c_void,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_mix_format: *const c_void,
    get_device_format: *const c_void,
    reset_device_format: *const c_void,
    set_device_format: *const c_void,
    get_processing_period: *const c_void,
    set_processing_period: *const c_void,
    get_share_mode: *const c_void,
    set_share_mode: *const c_void,
    get_property_value: *const c_void,
    set_property_value: *const c_void,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
    set_endpoint_visibility: *const c_void,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct AudioState {
    pub volume: f32,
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
pub struct SystemControlStatus {
    pub wifi_on: Option<bool>,
    pub bluetooth_on: Option<bool>,
    pub night_light_on: bool,
    pub focus_on: bool,
    pub airplane_on: bool,
    pub power_saver_on: bool,
}

fn get_default_audio_device() -> Option<IMMDevice> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()
    }
}

fn read_device_id(device: &IMMDevice) -> String {
    unsafe {
        if let Ok(pw) = device.GetId() {
            let s = pw.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pw.0 as *const c_void));
            return s;
        }
    }
    String::new()
}

fn read_device_name(device: &IMMDevice) -> String {
    unsafe {
        if let Ok(store) = device.OpenPropertyStore(STGM_READ) {
            if let Ok(val) = store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) {
                if let Ok(pw) = PropVariantToStringAlloc(&val) {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const c_void));
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        return trimmed.to_string();
                    }
                }
            }
        }
    }
    "Default Output".into()
}

pub fn list_audio_output_devices() -> Vec<AudioOutputDevice> {
    let mut out = Vec::new();
    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };
        let default_id = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()
            .map(|d| read_device_id(&d))
            .unwrap_or_default();
        let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        let count = coll.GetCount().unwrap_or(0);
        for i in 0..count {
            if let Ok(dev) = coll.Item(i) {
                let id = read_device_id(&dev);
                if id.is_empty() {
                    continue;
                }
                let name = read_device_name(&dev);
                let is_default = id == default_id;
                out.push(AudioOutputDevice {
                    id,
                    name,
                    is_default,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

pub fn set_default_audio_output(device_id: &str) -> bool {
    let wide: Vec<u16> = OsStr::new(device_id)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let Ok(unk): windows::core::Result<IUnknown> =
            CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
        else {
            return false;
        };
        let mut raw: *mut c_void = std::ptr::null_mut();
        if unk.query(&IID_POLICY_CONFIG, &mut raw).is_err() || raw.is_null() {
            return false;
        }
        let vtbl = *(raw as *const *const PolicyConfigVtbl);
        let mut ok = false;
        for role in [eConsole, eMultimedia, eCommunications] {
            if ((*vtbl).set_default_endpoint)(raw, PCWSTR(wide.as_ptr()), role).is_ok() {
                ok = true;
            }
        }
        ((*vtbl).release)(raw);
        ok
    }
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
        let level = vol
            .GetMasterVolumeLevelScalar()
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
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

fn read_night_light_bytes() -> Option<Vec<u8>> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, NIGHT_LIGHT_REG, 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut size = 0u32;
        let mut rtype = REG_VALUE_TYPE(0);
        let ok = RegQueryValueExW(
            hkey,
            w!("Data"),
            None,
            Some(&mut rtype),
            None,
            Some(&mut size),
        )
        .is_ok()
            && rtype == REG_BINARY
            && size >= 24;
        let out = if ok {
            let mut buf = vec![0u8; size as usize];
            if RegQueryValueExW(
                hkey,
                w!("Data"),
                None,
                Some(&mut rtype),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            )
            .is_ok()
            {
                Some(buf)
            } else {
                None
            }
        } else {
            None
        };
        let _ = RegCloseKey(hkey);
        out
    }
}

fn is_night_light_enabled() -> bool {
    read_night_light_bytes()
        .map(|b| b.len() > 18 && b[18] == 0x15)
        .unwrap_or(false)
}

fn toggle_night_light_registry() -> bool {
    let Some(mut data) = read_night_light_bytes() else {
        return false;
    };
    if data.len() < 41 {
        return false;
    }
    let currently_on = data[18] == 0x15;
    let next = if currently_on {
        let mut v = vec![0u8; data.len().saturating_sub(2)];
        let copy_head = 23.min(data.len()).min(v.len());
        v[..copy_head].copy_from_slice(&data[..copy_head]);
        if data.len() > 25 && v.len() > 23 {
            let tail = (data.len() - 25).min(v.len() - 23);
            v[23..23 + tail].copy_from_slice(&data[25..25 + tail]);
        }
        v[18] = 0x13;
        v
    } else {
        let mut v = vec![0u8; data.len() + 2];
        let copy_head = 23.min(data.len());
        v[..copy_head].copy_from_slice(&data[..copy_head]);
        v[23] = 0x10;
        v[24] = 0x00;
        if data.len() > 23 {
            let tail = data.len() - 23;
            v[25..25 + tail].copy_from_slice(&data[23..]);
        }
        v[18] = 0x15;
        v
    };
    data = next;
    for byte in &mut data[10..15] {
        if *byte != 0xff {
            *byte = byte.wrapping_add(1);
            break;
        }
    }
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, NIGHT_LIGHT_REG, 0, KEY_WRITE, &mut hkey).is_err() {
            return false;
        }
        let ok = RegSetValueExW(hkey, w!("Data"), 0, REG_BINARY, Some(&data)).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

fn is_focus_on() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, FOCUS_REG, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut val: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut rtype = REG_VALUE_TYPE(0);
        let on = RegQueryValueExW(
            hkey,
            w!("NOC_GLOBAL_SETTING_TOASTS_ENABLED"),
            None,
            Some(&mut rtype),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok()
            && rtype == REG_DWORD
            && val == 0;
        let _ = RegCloseKey(hkey);
        on
    }
}

fn toggle_focus_registry() -> bool {
    let currently_on = is_focus_on();
    let new_toasts_enabled: u32 = if currently_on { 1 } else { 0 };
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, FOCUS_REG, 0, KEY_WRITE, &mut hkey).is_err() {
            return false;
        }
        let bytes = new_toasts_enabled.to_le_bytes();
        let ok = RegSetValueExW(
            hkey,
            w!("NOC_GLOBAL_SETTING_TOASTS_ENABLED"),
            0,
            REG_DWORD,
            Some(&bytes),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

fn read_system_status_once() -> SystemControlStatus {
    let mut status = SystemControlStatus {
        night_light_on: is_night_light_enabled(),
        focus_on: is_focus_on(),
        ..Default::default()
    };
    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(radios) = op.get() {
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
        }
    }
    status.airplane_on = status.wifi_on == Some(false) && status.bluetooth_on == Some(false);
    status
}

pub fn refresh_system_status_async(shared: Arc<Mutex<SystemControlStatus>>) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let next = read_system_status_once();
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

fn toggle_radio_kind(
    kind: RadioKind,
    fallback_uri: &'static str,
    shared: Arc<Mutex<SystemControlStatus>>,
) {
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
                        if r.Kind().ok() == Some(kind) {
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
            launch_app(fallback_uri, "");
        } else {
            std::thread::sleep(Duration::from_millis(320));
            let next = read_system_status_once();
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

pub fn built_in_tile_label(id: &str) -> &'static str {
    match id {
        "wifi" => "Wi-Fi",
        "bluetooth" => "Bluetooth",
        "night_light" => "Night Light",
        "focus" => "Focus",
        "airplane" => "Airplane",
        "power_saver" => "Energy Saver",
        "snip" => "Screen Snip",
        "project" => "Project",
        "nearby_share" => "Nearby Share",
        "accessibility" => "Accessibility",
        _ => "Toggle",
    }
}

pub fn tile_is_active(id: &str, status: &SystemControlStatus) -> bool {
    match id {
        "wifi" => status.wifi_on.unwrap_or(true),
        "bluetooth" => status.bluetooth_on.unwrap_or(false),
        "night_light" => status.night_light_on,
        "focus" => status.focus_on,
        "airplane" => status.airplane_on,
        "power_saver" => status.power_saver_on,
        _ => false,
    }
}

pub fn tile_is_async_toggle(id: &str) -> bool {
    matches!(id, "wifi" | "bluetooth" | "night_light" | "focus")
}

pub fn trigger_tile_by_id(
    id: &str,
    custom_toggles: &[CustomQuickToggle],
    shared: Arc<Mutex<SystemControlStatus>>,
) -> bool {
    match id {
        "wifi" => {
            toggle_radio_kind(RadioKind::WiFi, "ms-settings:network-wifi", shared);
            false
        }
        "bluetooth" => {
            toggle_radio_kind(RadioKind::Bluetooth, "ms-settings:bluetooth", shared);
            false
        }
        "night_light" => {
            std::thread::spawn(move || {
                if !toggle_night_light_registry() {
                    launch_app("ms-settings:nightlight", "");
                } else {
                    std::thread::sleep(Duration::from_millis(120));
                    let next = read_system_status_once();
                    if let Ok(mut guard) = shared.lock() {
                        *guard = next;
                    }
                    post_to_controller(WM_APP_WIDGETS_UPDATED);
                }
            });
            false
        }
        "focus" => {
            std::thread::spawn(move || {
                if !toggle_focus_registry() {
                    launch_app("ms-settings:quiethours", "");
                } else {
                    std::thread::sleep(Duration::from_millis(100));
                    let next = read_system_status_once();
                    if let Ok(mut guard) = shared.lock() {
                        *guard = next;
                    }
                    post_to_controller(WM_APP_WIDGETS_UPDATED);
                }
            });
            false
        }
        "airplane" => {
            launch_app("ms-settings:network-airplanemode", "");
            true
        }
        "power_saver" => {
            launch_app("ms-settings:powersleep", "");
            true
        }
        "snip" => {
            launch_app("ms-screenclip:", "");
            true
        }
        "project" => {
            launch_app("DisplaySwitch.exe", "");
            true
        }
        "nearby_share" => {
            launch_app("ms-settings:crossdevice", "");
            true
        }
        "accessibility" => {
            launch_app("ms-settings:easeofaccess", "");
            true
        }
        _ => {
            if let Some(custom) = custom_toggles.iter().find(|t| t.id == id) {
                if !custom.command.trim().is_empty() {
                    launch_app(&custom.command, &custom.args);
                }
                return true;
            }
            false
        }
    }
}

const BT_AUDIO_SINK_GUID: GUID = GUID::from_u128(0x0000110b_0000_1000_8000_00805f9b34fb);
const BT_HANDSFREE_GUID: GUID = GUID::from_u128(0x0000111e_0000_1000_8000_00805f9b34fb);
const BT_HID_GUID: GUID = GUID::from_u128(0x00001124_0000_1000_8000_00805f9b34fb);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDeviceEntry {
    pub address: u64,
    pub name: String,
    pub connected: bool,
    pub paired: bool,
    pub is_audio: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BluetoothListState {
    pub devices: Vec<BluetoothDeviceEntry>,
    pub scanning: bool,
    pub busy_address: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetworkEntry {
    pub ssid: String,
    pub signal: u32,
    pub secured: bool,
    pub connected: bool,
    pub has_profile: bool,
    pub profile_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct WifiListState {
    pub networks: Vec<WifiNetworkEntry>,
    pub scanning: bool,
    pub busy_ssid: Option<String>,
}

pub fn list_bluetooth_devices(scan: bool) -> Vec<BluetoothDeviceEntry> {
    let mut out: Vec<BluetoothDeviceEntry> = Vec::new();
    unsafe {
        let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: BOOL(1),
            fReturnRemembered: BOOL(1),
            fReturnUnknown: BOOL(if scan { 1 } else { 0 }),
            fReturnConnected: BOOL(1),
            fIssueInquiry: BOOL(if scan { 1 } else { 0 }),
            cTimeoutMultiplier: if scan { 3 } else { 0 },
            hRadio: HANDLE::default(),
        };
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        if let Ok(find) = BluetoothFindFirstDevice(&params, &mut info) {
            loop {
                let len = info
                    .szName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szName.len());
                let name = String::from_utf16_lossy(&info.szName[..len])
                    .trim()
                    .to_string();
                let addr = info.Address.Anonymous.ullLong;
                if !name.is_empty() && addr != 0 {
                    let connected = info.fConnected.as_bool();
                    let paired = info.fAuthenticated.as_bool() || info.fRemembered.as_bool();
                    let major_class = (info.ulClassofDevice >> 8) & 0x1F;
                    let is_audio = major_class == 4 || (info.ulClassofDevice & 0x240000) != 0;
                    if let Some(existing) = out.iter_mut().find(|d| d.address == addr) {
                        existing.connected |= connected;
                        existing.paired |= paired;
                    } else {
                        out.push(BluetoothDeviceEntry {
                            address: addr,
                            name,
                            connected,
                            paired,
                            is_audio,
                        });
                    }
                }
                info = BLUETOOTH_DEVICE_INFO {
                    dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    ..Default::default()
                };
                if BluetoothFindNextDevice(find, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find);
        }
    }
    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

pub fn refresh_bluetooth_async(shared: Arc<Mutex<BluetoothListState>>, scan: bool) {
    if let Ok(mut g) = shared.lock() {
        if scan && g.scanning {
            return;
        }
        if scan {
            g.scanning = true;
        }
    }
    if scan {
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    }
    std::thread::spawn(move || {
        let devices = list_bluetooth_devices(scan);
        if let Ok(mut g) = shared.lock() {
            g.devices = devices;
            if scan {
                g.scanning = false;
            }
        }
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    });
}

pub fn toggle_bluetooth_device_async(
    dev: BluetoothDeviceEntry,
    shared: Arc<Mutex<BluetoothListState>>,
) {
    if !dev.paired {
        launch_app("ms-settings:bluetooth", "");
        return;
    }
    if let Ok(mut g) = shared.lock() {
        if g.busy_address == Some(dev.address) {
            return;
        }
        g.busy_address = Some(dev.address);
    }
    post_to_controller(WM_APP_WIDGETS_UPDATED);
    std::thread::spawn(move || {
        unsafe {
            let radio_params = BLUETOOTH_FIND_RADIO_PARAMS {
                dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
            };
            let mut hradio = HANDLE::default();
            if let Ok(find) = BluetoothFindFirstRadio(&radio_params, &mut hradio) {
                let mut dev_info = BLUETOOTH_DEVICE_INFO {
                    dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    Address: BLUETOOTH_ADDRESS {
                        Anonymous: BLUETOOTH_ADDRESS_0 {
                            ullLong: dev.address,
                        },
                    },
                    ..Default::default()
                };
                let target_flag = if dev.connected {
                    BLUETOOTH_SERVICE_DISABLE
                } else {
                    BLUETOOTH_SERVICE_ENABLE
                };
                if dev.is_audio {
                    if !dev.connected {
                        let _ = BluetoothSetServiceState(
                            hradio,
                            &dev_info,
                            &BT_AUDIO_SINK_GUID,
                            BLUETOOTH_SERVICE_DISABLE,
                        );
                        let _ = BluetoothSetServiceState(
                            hradio,
                            &dev_info,
                            &BT_HANDSFREE_GUID,
                            BLUETOOTH_SERVICE_DISABLE,
                        );
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    let _ = BluetoothSetServiceState(
                        hradio,
                        &dev_info,
                        &BT_AUDIO_SINK_GUID,
                        target_flag,
                    );
                    let _ = BluetoothSetServiceState(
                        hradio,
                        &dev_info,
                        &BT_HANDSFREE_GUID,
                        target_flag,
                    );
                } else {
                    let _ = BluetoothSetServiceState(hradio, &dev_info, &BT_HID_GUID, target_flag);
                }
                let _ = &mut dev_info;
                let _ = CloseHandle(hradio);
                let _ = BluetoothFindRadioClose(find);
            }
        }
        std::thread::sleep(Duration::from_millis(650));
        let updated = list_bluetooth_devices(false);
        if let Ok(mut g) = shared.lock() {
            g.devices = updated;
            g.busy_address = None;
        }
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    });
}

pub fn list_wifi_networks() -> Vec<WifiNetworkEntry> {
    let mut out: Vec<WifiNetworkEntry> = Vec::new();
    unsafe {
        let mut neg_ver = 0u32;
        let mut client = HANDLE::default();
        if WlanOpenHandle(2, None, &mut neg_ver, &mut client) != 0 {
            return out;
        }
        let mut if_list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(client, None, &mut if_list_ptr) == 0 && !if_list_ptr.is_null() {
            let count = (*if_list_ptr).dwNumberOfItems as usize;
            let ifaces = std::slice::from_raw_parts((*if_list_ptr).InterfaceInfo.as_ptr(), count);
            for iface in ifaces {
                let mut net_list_ptr: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
                if WlanGetAvailableNetworkList(
                    client,
                    &iface.InterfaceGuid,
                    0,
                    None,
                    &mut net_list_ptr,
                ) == 0
                    && !net_list_ptr.is_null()
                {
                    let ncount = (*net_list_ptr).dwNumberOfItems as usize;
                    let nets = std::slice::from_raw_parts((*net_list_ptr).Network.as_ptr(), ncount);
                    for net in nets {
                        let slen =
                            (net.dot11Ssid.uSSIDLength as usize).min(net.dot11Ssid.ucSSID.len());
                        if slen == 0 {
                            continue;
                        }
                        let ssid = String::from_utf8_lossy(&net.dot11Ssid.ucSSID[..slen])
                            .trim()
                            .to_string();
                        if ssid.is_empty() {
                            continue;
                        }
                        let plen = net
                            .strProfileName
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(net.strProfileName.len());
                        let profile_name = String::from_utf16_lossy(&net.strProfileName[..plen])
                            .trim()
                            .to_string();
                        let connected = (net.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED) != 0;
                        let has_profile = (net.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0
                            && !profile_name.is_empty();
                        let secured = net.bSecurityEnabled.as_bool();
                        let signal = net.wlanSignalQuality;

                        if let Some(existing) = out.iter_mut().find(|e| e.ssid == ssid) {
                            if connected {
                                existing.connected = true;
                            }
                            if has_profile && !existing.has_profile {
                                existing.has_profile = true;
                                existing.profile_name = profile_name;
                            }
                            if signal > existing.signal {
                                existing.signal = signal;
                            }
                        } else {
                            out.push(WifiNetworkEntry {
                                ssid,
                                signal,
                                secured,
                                connected,
                                has_profile,
                                profile_name,
                            });
                        }
                    }
                    WlanFreeMemory(net_list_ptr as *const c_void);
                }
            }
            WlanFreeMemory(if_list_ptr as *const c_void);
        }
        let _ = WlanCloseHandle(client, None);
    }
    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.has_profile.cmp(&a.has_profile))
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
    });
    out
}

pub fn refresh_wifi_async(shared: Arc<Mutex<WifiListState>>, scan: bool) {
    if let Ok(mut g) = shared.lock() {
        if scan && g.scanning {
            return;
        }
        if scan {
            g.scanning = true;
        }
    }
    if scan {
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    }
    std::thread::spawn(move || {
        if scan {
            unsafe {
                let mut neg_ver = 0u32;
                let mut client = HANDLE::default();
                if WlanOpenHandle(2, None, &mut neg_ver, &mut client) == 0 {
                    let mut if_list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
                    if WlanEnumInterfaces(client, None, &mut if_list_ptr) == 0
                        && !if_list_ptr.is_null()
                    {
                        let count = (*if_list_ptr).dwNumberOfItems as usize;
                        let ifaces = std::slice::from_raw_parts(
                            (*if_list_ptr).InterfaceInfo.as_ptr(),
                            count,
                        );
                        for iface in ifaces {
                            let _ = WlanScan(client, &iface.InterfaceGuid, None, None, None);
                        }
                        WlanFreeMemory(if_list_ptr as *const c_void);
                    }
                    let _ = WlanCloseHandle(client, None);
                }
            }
            std::thread::sleep(Duration::from_millis(1400));
        }
        let networks = list_wifi_networks();
        if let Ok(mut g) = shared.lock() {
            g.networks = networks;
            if scan {
                g.scanning = false;
            }
        }
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    });
}

pub fn toggle_wifi_network_async(net: WifiNetworkEntry, shared: Arc<Mutex<WifiListState>>) {
    if !net.connected && !net.has_profile {
        launch_app("ms-settings:network-wifi", "");
        return;
    }
    if let Ok(mut g) = shared.lock() {
        if g.busy_ssid.as_deref() == Some(net.ssid.as_str()) {
            return;
        }
        g.busy_ssid = Some(net.ssid.clone());
    }
    post_to_controller(WM_APP_WIDGETS_UPDATED);
    std::thread::spawn(move || {
        unsafe {
            let mut neg_ver = 0u32;
            let mut client = HANDLE::default();
            if WlanOpenHandle(2, None, &mut neg_ver, &mut client) == 0 {
                let mut if_list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
                if WlanEnumInterfaces(client, None, &mut if_list_ptr) == 0 && !if_list_ptr.is_null()
                {
                    let count = (*if_list_ptr).dwNumberOfItems as usize;
                    let ifaces =
                        std::slice::from_raw_parts((*if_list_ptr).InterfaceInfo.as_ptr(), count);
                    if let Some(iface) = ifaces.first() {
                        if net.connected {
                            let _ = WlanDisconnect(client, &iface.InterfaceGuid, None);
                        } else {
                            let wide_profile: Vec<u16> = OsStr::new(&net.profile_name)
                                .encode_wide()
                                .chain(std::iter::once(0))
                                .collect();
                            let params = WLAN_CONNECTION_PARAMETERS {
                                wlanConnectionMode: wlan_connection_mode_profile,
                                strProfile: PCWSTR(wide_profile.as_ptr()),
                                pDot11Ssid: std::ptr::null_mut(),
                                pDesiredBssidList: std::ptr::null_mut(),
                                dot11BssType: dot11_BSS_type_infrastructure,
                                dwFlags: 0,
                            };
                            let _ = WlanConnect(client, &iface.InterfaceGuid, &params, None);
                        }
                    }
                    WlanFreeMemory(if_list_ptr as *const c_void);
                }
                let _ = WlanCloseHandle(client, None);
            }
        }
        std::thread::sleep(Duration::from_millis(900));
        let updated = list_wifi_networks();
        if let Ok(mut g) = shared.lock() {
            g.networks = updated;
            g.busy_ssid = None;
        }
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    });
}
