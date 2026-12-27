use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};

use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, SetMonitorBrightness,
    SetVCPFeature, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::HMONITOR;

use crate::events::{post_to_controller, WM_APP_WIDGETS_UPDATED};
use crate::monitors::enumerate_monitors;

const VCP_LUMINANCE: u8 = 0x10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrightnessBackend {
    DdcHighLevel,
    DdcVcp,
}

#[derive(Debug, Clone)]
pub struct MonitorBrightness {
    pub id: String,
    pub name: String,
    pub hmonitor: isize,
    pub phys_index: usize,
    pub is_primary: bool,
    pub current: u32,
    pub min: u32,
    pub max: u32,
    pub backend: BrightnessBackend,
}

impl MonitorBrightness {
    pub fn percent(&self) -> u32 {
        let span = self.max.saturating_sub(self.min);
        if span == 0 {
            return self.current.min(100);
        }
        (((self.current.saturating_sub(self.min)) as f32 / span as f32) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u32
    }

    pub fn raw_for_percent(&self, pct: u32) -> u32 {
        let clamped = pct.min(100);
        let span = self.max.saturating_sub(self.min);
        if span == 0 {
            return clamped;
        }
        self.min + ((span as f32 * (clamped as f32 / 100.0)).round() as u32)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BrightnessState {
    pub monitors: Vec<MonitorBrightness>,
    pub loading: bool,
}

impl BrightnessState {
    pub fn average_percent(&self) -> u32 {
        if self.monitors.is_empty() {
            return 100;
        }
        let sum: u32 = self.monitors.iter().map(MonitorBrightness::percent).sum();
        (sum as f32 / self.monitors.len() as f32).round() as u32
    }
}

pub struct BrightnessController {
    pub state: Arc<Mutex<BrightnessState>>,
    pending: Arc<(Mutex<HashMap<String, u32>>, Condvar)>,
}

impl BrightnessController {
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(BrightnessState {
            monitors: Vec::new(),
            loading: false,
        }));
        let pending: Arc<(Mutex<HashMap<String, u32>>, Condvar)> =
            Arc::new((Mutex::new(HashMap::new()), Condvar::new()));

        let state_bg = state.clone();
        let pending_bg = pending.clone();
        std::thread::spawn(move || {
            let (lock, cvar) = &*pending_bg;
            loop {
                let batch = {
                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    while guard.is_empty() {
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                    std::mem::take(&mut *guard)
                };

                let snapshot = state_bg
                    .lock()
                    .map(|g| g.monitors.clone())
                    .unwrap_or_default();
                for (id, pct) in batch {
                    if let Some(mon) = snapshot.iter().find(|m| m.id == id) {
                        let raw = mon.raw_for_percent(pct);
                        let _ = apply_monitor_brightness(mon, raw);
                    }
                }
            }
        });

        Self { state, pending }
    }

    pub fn refresh_async(&self) {
        if let Ok(mut g) = self.state.lock() {
            if g.loading {
                return;
            }
            g.loading = true;
        }
        let state_bg = self.state.clone();
        std::thread::spawn(move || {
            let discovered = discover_brightness_monitors();
            if let Ok(mut g) = state_bg.lock() {
                g.monitors = discovered;
                g.loading = false;
            }
            post_to_controller(WM_APP_WIDGETS_UPDATED);
        });
    }

    pub fn set_monitor_percent(&self, id: &str, pct: u32) {
        let clamped = pct.min(100);
        if let Ok(mut g) = self.state.lock() {
            if let Some(mon) = g.monitors.iter_mut().find(|m| m.id == id) {
                mon.current = mon.raw_for_percent(clamped);
            }
        }
        let (lock, cvar) = &*self.pending;
        if let Ok(mut map) = lock.lock() {
            map.insert(id.to_string(), clamped);
            cvar.notify_one();
        }
    }

    pub fn set_all_percent(&self, pct: u32) {
        let clamped = pct.min(100);
        let ids: Vec<String> = if let Ok(mut g) = self.state.lock() {
            for mon in &mut g.monitors {
                mon.current = mon.raw_for_percent(clamped);
            }
            g.monitors.iter().map(|m| m.id.clone()).collect()
        } else {
            Vec::new()
        };
        let (lock, cvar) = &*self.pending;
        if let Ok(mut map) = lock.lock() {
            for id in ids {
                map.insert(id, clamped);
            }
            cvar.notify_one();
        }
    }
}

fn friendly_physical_name(desc: &[u16], fallback_idx: usize, is_primary: bool) -> String {
    let len = desc.iter().position(|&c| c == 0).unwrap_or(desc.len());
    let text = String::from_utf16_lossy(&desc[..len]).trim().to_string();
    if text.is_empty()
        || text.eq_ignore_ascii_case("Generic PnP Monitor")
        || text.eq_ignore_ascii_case("Generic Non-PnP Monitor")
    {
        if is_primary {
            format!("Display {} (Main)", fallback_idx + 1)
        } else {
            format!("Display {}", fallback_idx + 1)
        }
    } else {
        text
    }
}

fn read_handle_brightness(handle: HANDLE) -> Option<(u32, u32, u32, BrightnessBackend)> {
    unsafe {
        let mut min = 0u32;
        let mut cur = 0u32;
        let mut max = 0u32;
        if GetMonitorBrightness(handle, &mut min, &mut cur, &mut max) != 0 && max > min {
            return Some((min, cur, max, BrightnessBackend::DdcHighLevel));
        }

        let mut vcp_cur = 0u32;
        let mut vcp_max = 0u32;
        if GetVCPFeatureAndVCPFeatureReply(
            handle,
            VCP_LUMINANCE,
            None,
            &mut vcp_cur,
            Some(&mut vcp_max),
        ) != 0
            && vcp_max > 0
        {
            return Some((0, vcp_cur.min(vcp_max), vcp_max, BrightnessBackend::DdcVcp));
        }
    }
    None
}

pub fn discover_brightness_monitors() -> Vec<MonitorBrightness> {
    let monitors = enumerate_monitors();
    let mut out = Vec::new();

    for (mon_idx, mon) in monitors.iter().enumerate() {
        let hmon = HMONITOR(mon.hmonitor as *mut core::ffi::c_void);
        let mut count = 0u32;
        unsafe {
            if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
                continue;
            }
            let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmon, &mut phys).is_err() {
                continue;
            }
            for (phys_idx, pm) in phys.iter().enumerate() {
                if let Some((min, cur, max, backend)) = read_handle_brightness(pm.hPhysicalMonitor)
                {
                    let desc = pm.szPhysicalMonitorDescription;
                    let name = friendly_physical_name(&desc, mon_idx, mon.is_primary);
                    out.push(MonitorBrightness {
                        id: format!("{}#{}", mon.device_name, phys_idx),
                        name,
                        hmonitor: mon.hmonitor,
                        phys_index: phys_idx,
                        is_primary: mon.is_primary,
                        current: cur,
                        min,
                        max,
                        backend,
                    });
                }
            }
            let _ = DestroyPhysicalMonitors(&phys);
        }
    }
    out.sort_by_key(|m| !m.is_primary);
    out
}

fn apply_monitor_brightness(mon: &MonitorBrightness, raw_value: u32) -> bool {
    let hmon = HMONITOR(mon.hmonitor as *mut core::ffi::c_void);
    let mut count = 0u32;
    unsafe {
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
            return false;
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, &mut phys).is_err() {
            return false;
        }
        let ok = if let Some(pm) = phys.get(mon.phys_index) {
            match mon.backend {
                BrightnessBackend::DdcHighLevel => {
                    SetMonitorBrightness(pm.hPhysicalMonitor, raw_value) != 0
                        || SetVCPFeature(pm.hPhysicalMonitor, VCP_LUMINANCE, raw_value) != 0
                }
                BrightnessBackend::DdcVcp => {
                    SetVCPFeature(pm.hPhysicalMonitor, VCP_LUMINANCE, raw_value) != 0
                        || SetMonitorBrightness(pm.hPhysicalMonitor, raw_value) != 0
                }
            }
        } else {
            false
        };
        let _ = DestroyPhysicalMonitors(&phys);
        ok
    }
}
