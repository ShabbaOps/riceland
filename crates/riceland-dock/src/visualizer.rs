use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use riceland_core::ColorRgba;
use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, BOOL, COLORREF, HWND, LPARAM, POINT, RECT, SIZE};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, MonitorFromRect,
    MonitorFromWindow, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, AudioSessionStateActive, IAudioCaptureClient, IAudioClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongW, GetWindowPlacement, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, UpdateLayeredWindow, GWL_EXSTYLE,
    GW_OWNER, ULW_ALPHA, WINDOWPLACEMENT, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::events::{post_to_controller, WM_APP_VIZ_WAKE};

pub const NUM_BARS: usize = 32;
const FFT_N: usize = 512;

#[derive(Clone)]
pub struct SpectrumState {
    pub bars: [f32; NUM_BARS],
    pub active: bool,
    pub active_audio_pids: Vec<u32>,
}

impl Default for SpectrumState {
    fn default() -> Self {
        Self {
            bars: [0.0; NUM_BARS],
            active: false,
            active_audio_pids: Vec::new(),
        }
    }
}

fn fft_512(re: &mut [f32; FFT_N], im: &mut [f32; FFT_N]) {
    let mut j = 0usize;
    for i in 1..FFT_N {
        let mut bit = FFT_N >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= FFT_N {
        let half = len >> 1;
        let ang = -2.0 * PI / len as f32;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0;
        while i < FFT_N {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let vr = re[i + k + half];
                let vi = im[i + k + half];
                let v_re = vr * w_re - vi * w_im;
                let v_im = vr * w_im + vi * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let nw_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = nw_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

pub fn start_visualizer_thread(shared: Arc<Mutex<SpectrumState>>, enabled: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let mut hann = [0.0f32; FFT_N];
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_N - 1) as f32).cos());
        }

        let mut ring = [0.0f32; FFT_N];
        let mut ring_pos: usize = 0;

        loop {
            if !enabled.load(Ordering::Relaxed) {
                if let Ok(mut g) = shared.lock() {
                    if g.active {
                        *g = SpectrumState::default();
                    }
                }
                std::thread::sleep(Duration::from_millis(220));
                continue;
            }

            let stream = init_wasapi_loopback();
            let Some((
                client,
                capture,
                session_mgr,
                sample_rate,
                channels,
                is_float,
                bits_per_sample,
            )) = stream
            else {
                std::thread::sleep(Duration::from_millis(800));
                continue;
            };

            let bin_hz = sample_rate as f32 / FFT_N as f32;
            let f_min = 45.0f32;
            let f_max = (sample_rate as f32 * 0.42).min(12000.0);
            let mut band_bins = [(1usize, 2usize); 16];
            for (b, slot) in band_bins.iter_mut().enumerate() {
                let f0 = f_min * (f_max / f_min).powf(b as f32 / 16.0);
                let f1 = f_min * (f_max / f_min).powf((b + 1) as f32 / 16.0);
                let b0 = ((f0 / bin_hz).floor() as usize).clamp(1, FFT_N / 2 - 2);
                let b1 = ((f1 / bin_hz).ceil() as usize).clamp(b0 + 1, FFT_N / 2 - 1);
                *slot = (b0, b1);
            }

            let mut local = SpectrumState::default();
            let mut was_active = false;
            let mut silent_ticks: u32 = 0;
            let mut pid_poll_tick: u32 = 0;
            let mut agc_env: f32 = 0.08;
            let mut re = [0.0f32; FFT_N];
            let mut im = [0.0f32; FFT_N];

            while enabled.load(Ordering::Relaxed) {
                let mut got_audio = false;
                let mut stream_err = false;

                unsafe {
                    loop {
                        let pkt_len = match capture.GetNextPacketSize() {
                            Ok(n) => n,
                            Err(_) => {
                                stream_err = true;
                                break;
                            }
                        };
                        if pkt_len == 0 {
                            break;
                        }
                        let mut data_ptr: *mut u8 = std::ptr::null_mut();
                        let mut num_frames: u32 = 0;
                        let mut flags: u32 = 0;
                        if capture
                            .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                            .is_err()
                        {
                            stream_err = true;
                            break;
                        }

                        let is_silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;
                        if is_silent || data_ptr.is_null() {
                            for _ in 0..num_frames {
                                ring[ring_pos] = 0.0;
                                ring_pos = (ring_pos + 1) % FFT_N;
                            }
                        } else {
                            let ch = channels.max(1) as usize;
                            if is_float && bits_per_sample == 32 {
                                let samples = std::slice::from_raw_parts(
                                    data_ptr as *const f32,
                                    num_frames as usize * ch,
                                );
                                for frame in samples.chunks_exact(ch) {
                                    let mut mono = 0.0f32;
                                    for &s in frame {
                                        mono += s;
                                    }
                                    mono /= ch as f32;
                                    if mono.abs() > 0.0002 {
                                        got_audio = true;
                                    }
                                    ring[ring_pos] = mono;
                                    ring_pos = (ring_pos + 1) % FFT_N;
                                }
                            } else if bits_per_sample == 16 {
                                let samples = std::slice::from_raw_parts(
                                    data_ptr as *const i16,
                                    num_frames as usize * ch,
                                );
                                for frame in samples.chunks_exact(ch) {
                                    let mut mono = 0.0f32;
                                    for &s in frame {
                                        mono += s as f32 / 32768.0;
                                    }
                                    mono /= ch as f32;
                                    if mono.abs() > 0.0002 {
                                        got_audio = true;
                                    }
                                    ring[ring_pos] = mono;
                                    ring_pos = (ring_pos + 1) % FFT_N;
                                }
                            }
                        }

                        let _ = capture.ReleaseBuffer(num_frames);
                    }
                }

                if stream_err {
                    break;
                }

                let mut raw16 = [0.0f32; 16];
                if got_audio || silent_ticks < 20 {
                    for i in 0..FFT_N {
                        let idx = (ring_pos + i) % FFT_N;
                        re[i] = ring[idx] * hann[i];
                        im[i] = 0.0;
                    }
                    fft_512(&mut re, &mut im);

                    let mut frame_max = 0.0f32;
                    for (b, &(b0, b1)) in band_bins.iter().enumerate() {
                        let mut sum_sq = 0.0f32;
                        let mut peak_bin = 0.0f32;
                        let count = (b1 - b0).max(1) as f32;
                        for k in b0..b1 {
                            let mag =
                                (re[k] * re[k] + im[k] * im[k]).sqrt() / (FFT_N as f32 * 0.25);
                            sum_sq += mag * mag;
                            if mag > peak_bin {
                                peak_bin = mag;
                            }
                        }
                        let rms = (sum_sq / count).sqrt();
                        let lift = 1.0 + (b as f32 / 15.0).powf(1.2) * 3.4;
                        let energy = (peak_bin * 0.65 + rms * 0.35) * lift;
                        raw16[b] = energy;
                        if energy > frame_max {
                            frame_max = energy;
                        }
                    }

                    if frame_max > agc_env {
                        agc_env += (frame_max - agc_env) * 0.28;
                    } else {
                        agc_env = (agc_env * 0.985).max(0.015);
                    }
                    let norm_denom = agc_env.max(0.015);
                    for v in raw16.iter_mut() {
                        let norm = (*v / norm_denom).clamp(0.0, 1.3);
                        *v = norm.powf(0.72).clamp(0.0, 1.0);
                    }
                }

                let mut target32 = [0.0f32; NUM_BARS];
                let half_span = (NUM_BARS as f32 - 1.0) * 0.5;
                for (i, slot) in target32.iter_mut().enumerate() {
                    let dist = ((i as f32 - half_span).abs() / half_span).clamp(0.0, 1.0);
                    let f_idx = dist * 15.0;
                    let i0 = (f_idx.floor() as usize).min(15);
                    let i1 = (i0 + 1).min(15);
                    let frac = f_idx - i0 as f32;
                    let interp = raw16[i0] * (1.0 - frac) + raw16[i1] * frac;
                    let wave_env = (1.0 - dist.powf(2.4) * 0.16).clamp(0.76, 1.0);
                    *slot = (interp * wave_env).clamp(0.0, 1.0);
                }

                let mut blended = [0.0f32; NUM_BARS];
                for i in 0..NUM_BARS {
                    let l2 = if i >= 2 { target32[i - 2] } else { target32[0] };
                    let l1 = if i >= 1 { target32[i - 1] } else { target32[0] };
                    let r1 = if i + 1 < NUM_BARS {
                        target32[i + 1]
                    } else {
                        target32[NUM_BARS - 1]
                    };
                    let r2 = if i + 2 < NUM_BARS {
                        target32[i + 2]
                    } else {
                        target32[NUM_BARS - 1]
                    };
                    blended[i] = target32[i] * 0.44 + (l1 + r1) * 0.21 + (l2 + r2) * 0.07;
                }

                let mut max_level = 0.0f32;
                for i in 0..NUM_BARS {
                    let t = blended[i];
                    if t > local.bars[i] {
                        local.bars[i] += (t - local.bars[i]) * 0.46;
                    } else {
                        local.bars[i] = (local.bars[i] * 0.87 - 0.005).max(0.0);
                    }
                    max_level = max_level.max(local.bars[i]);
                }

                if got_audio {
                    silent_ticks = 0;
                } else {
                    silent_ticks = silent_ticks.saturating_add(1);
                }
                local.active = max_level > 0.015;
                if local.active {
                    if !was_active || pid_poll_tick == 0 {
                        if let Some(mgr) = session_mgr.as_ref() {
                            local.active_audio_pids = query_active_audio_pids(mgr);
                        }
                    }
                    pid_poll_tick = (pid_poll_tick + 1) % 12;
                } else {
                    pid_poll_tick = 0;
                    if !local.active_audio_pids.is_empty() {
                        local.active_audio_pids.clear();
                    }
                }

                if let Ok(mut g) = shared.lock() {
                    *g = local.clone();
                }
                if local.active && !was_active {
                    post_to_controller(WM_APP_VIZ_WAKE);
                }
                was_active = local.active;

                if local.active || got_audio {
                    std::thread::sleep(Duration::from_millis(20));
                } else {
                    std::thread::sleep(Duration::from_millis(90));
                }
            }

            unsafe {
                let _ = client.Stop();
            }
        }
        #[allow(unreachable_code)]
        unsafe {
            CoUninitialize();
        }
    });
}

#[allow(clippy::type_complexity)]
fn init_wasapi_loopback() -> Option<(
    IAudioClient,
    IAudioCaptureClient,
    Option<IAudioSessionManager2>,
    u32,
    u16,
    bool,
    u16,
)> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?;
        let session_mgr = device
            .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
            .ok();
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
        let mix_ptr = client.GetMixFormat().ok()?;
        if mix_ptr.is_null() {
            return None;
        }
        let wf: WAVEFORMATEX = *mix_ptr;
        let sample_rate = wf.nSamplesPerSec.max(8000);
        let channels = wf.nChannels.max(1);
        let bits = wf.wBitsPerSample;
        let is_float = wf.wFormatTag == 3 || (wf.wFormatTag == 0xFFFE && bits == 32);

        let init_res = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            400_000,
            0,
            mix_ptr,
            None,
        );
        CoTaskMemFree(Some(mix_ptr as *const core::ffi::c_void));
        if init_res.is_err() {
            return None;
        }

        let capture: IAudioCaptureClient = client.GetService().ok()?;
        if client.Start().is_err() {
            return None;
        }
        Some((
            client,
            capture,
            session_mgr,
            sample_rate,
            channels,
            is_float,
            bits,
        ))
    }
}

fn query_active_audio_pids(mgr: &IAudioSessionManager2) -> Vec<u32> {
    let our_pid = std::process::id();
    let mut peaked: Vec<(u32, f32)> = Vec::new();
    let mut active_only: Vec<u32> = Vec::new();
    unsafe {
        let Ok(enumerator) = mgr.GetSessionEnumerator() else {
            return Vec::new();
        };
        let count = enumerator.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = enumerator.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let state = ctrl2.GetState().ok();
            if state != Some(AudioSessionStateActive) {
                continue;
            }
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            if pid == 0 || pid == our_pid {
                continue;
            }
            let peak = ctrl
                .cast::<IAudioMeterInformation>()
                .ok()
                .and_then(|m| m.GetPeakValue().ok())
                .unwrap_or(0.0);
            if peak > 0.001 {
                peaked.push((pid, peak));
            } else if !active_only.contains(&pid) {
                active_only.push(pid);
            }
        }
    }
    peaked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    for (pid, _) in peaked {
        if !out.contains(&pid) {
            out.push(pid);
        }
    }
    if out.is_empty() {
        out = active_only;
    }
    out
}

struct WindowCandidate {
    pid: u32,
    title_lower: String,
    hmonitor: isize,
    iconic: bool,
}

unsafe extern "system" fn enum_audio_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let is_tool = (ex & WS_EX_TOOLWINDOW.0) != 0;
    let is_app = (ex & WS_EX_APPWINDOW.0) != 0;
    if is_tool && !is_app {
        return BOOL(1);
    }
    let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
    if !owner.0.is_null() && !is_app {
        return BOOL(1);
    }
    let mut cloaked: u32 = 0;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut core::ffi::c_void,
        std::mem::size_of::<u32>() as u32,
    );
    if cloaked != 0 {
        return BOOL(1);
    }

    let iconic = IsIconic(hwnd).as_bool();
    let hmonitor = if iconic {
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if GetWindowPlacement(hwnd, &mut wp).is_ok() {
            MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST).0 as isize
        } else {
            return BOOL(1);
        }
    } else {
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err() {
            return BOOL(1);
        }
        if (rc.right - rc.left) < 40 || (rc.bottom - rc.top) < 40 {
            return BOOL(1);
        }
        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST).0 as isize
    };

    let mut pid: u32 = 0;
    let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return BOOL(1);
    }

    let mut buf = [0u16; 256];
    let len = GetWindowTextW(hwnd, &mut buf);
    let title_lower = if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()
    } else {
        String::new()
    };

    let list = &mut *(lparam.0 as *mut Vec<WindowCandidate>);
    list.push(WindowCandidate {
        pid,
        title_lower,
        hmonitor,
        iconic,
    });
    BOOL(1)
}

fn snapshot_process_parents() -> HashMap<u32, (u32, String)> {
    let mut map = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return map;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                map.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe));
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

fn is_shell_boundary(exe: &str) -> bool {
    matches!(
        exe,
        "explorer.exe"
            | "svchost.exe"
            | "services.exe"
            | "wininit.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "system"
    )
}

pub fn resolve_audio_monitors(audio_pids: &[u32], media_title: &str) -> Vec<isize> {
    if audio_pids.is_empty() {
        return Vec::new();
    }
    let our_pid = std::process::id();
    let mut windows: Vec<WindowCandidate> = Vec::new();
    unsafe {
        let ptr = &mut windows as *mut Vec<WindowCandidate>;
        let _ = EnumWindows(Some(enum_audio_windows_cb), LPARAM(ptr as isize));
    }
    windows.retain(|w| w.pid != our_pid);

    let title_needle = media_title.trim().to_lowercase();
    let mut proc_map: Option<HashMap<u32, (u32, String)>> = None;
    let mut out: Vec<isize> = Vec::new();

    for &apid in audio_pids {
        let mut matched: Vec<&WindowCandidate> = windows
            .iter()
            .filter(|w| w.pid == apid && !w.iconic)
            .collect();

        if matched.is_empty() {
            let pmap = proc_map.get_or_insert_with(snapshot_process_parents);
            let mut cur = apid;
            for _ in 0..4 {
                let Some(&(parent, _)) = pmap.get(&cur) else {
                    break;
                };
                if parent == 0 || parent == cur {
                    break;
                }
                if let Some((_, pexe)) = pmap.get(&parent) {
                    if is_shell_boundary(pexe) {
                        break;
                    }
                }
                matched = windows
                    .iter()
                    .filter(|w| w.pid == parent && !w.iconic)
                    .collect();
                if !matched.is_empty() {
                    break;
                }
                cur = parent;
            }

            if matched.is_empty() {
                if let Some((_, exe)) = pmap.get(&apid) {
                    if !exe.is_empty() && !is_shell_boundary(exe) {
                        matched = windows
                            .iter()
                            .filter(|w| {
                                !w.iconic
                                    && pmap.get(&w.pid).map(|(_, e)| e == exe).unwrap_or(false)
                            })
                            .collect();
                    }
                }
            }

            if matched.is_empty() {
                matched = windows
                    .iter()
                    .filter(|w| w.pid == apid && w.iconic)
                    .collect();
            }
            if matched.is_empty() {
                if let Some((_, exe)) = pmap.get(&apid) {
                    if !exe.is_empty() && !is_shell_boundary(exe) {
                        matched = windows
                            .iter()
                            .filter(|w| {
                                w.iconic && pmap.get(&w.pid).map(|(_, e)| e == exe).unwrap_or(false)
                            })
                            .collect();
                    }
                }
            }
        }

        if let Some(pick) = (!title_needle.is_empty())
            .then(|| {
                matched
                    .iter()
                    .copied()
                    .find(|w| !w.title_lower.is_empty() && w.title_lower.contains(&title_needle))
            })
            .flatten()
            .or_else(|| matched.first().copied())
        {
            if !out.contains(&pick.hmonitor) {
                out.push(pick.hmonitor);
            }
        }
    }

    out
}

pub struct CachedLayeredDib {
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    w_px: i32,
    h_px: i32,
}

impl Default for CachedLayeredDib {
    fn default() -> Self {
        Self {
            mem_dc: HDC::default(),
            hbmp: HBITMAP::default(),
            old_obj: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            w_px: 0,
            h_px: 0,
        }
    }
}

impl CachedLayeredDib {
    pub fn ensure(&mut self, w_px: i32, h_px: i32) -> bool {
        if w_px <= 0 || h_px <= 0 {
            return false;
        }
        if self.w_px == w_px && self.h_px == h_px && !self.bits.is_null() {
            return true;
        }
        self.destroy();
        unsafe {
            let screen_dc = GetDC(HWND::default());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w_px,
                    biHeight: -h_px,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            let ok = if let Ok(hbmp) =
                CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            {
                if !bits_ptr.is_null() {
                    let old_obj = SelectObject(mem_dc, hbmp);
                    self.mem_dc = mem_dc;
                    self.hbmp = hbmp;
                    self.old_obj = old_obj;
                    self.bits = bits_ptr as *mut u8;
                    self.w_px = w_px;
                    self.h_px = h_px;
                    true
                } else {
                    let _ = DeleteObject(hbmp);
                    let _ = DeleteDC(mem_dc);
                    false
                }
            } else {
                let _ = DeleteDC(mem_dc);
                false
            };
            let _ = ReleaseDC(HWND::default(), screen_dc);
            ok
        }
    }

    pub fn dc(&self) -> HDC {
        self.mem_dc
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        let len = (self.w_px as usize) * (self.h_px as usize) * 4;
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }

    pub fn release(&mut self) {
        self.destroy();
    }

    pub fn present(&self, hwnd: HWND, x_px: i32, y_px: i32) {
        self.present_alpha(hwnd, x_px, y_px, 255);
    }

    pub fn present_alpha(&self, hwnd: HWND, x_px: i32, y_px: i32, alpha: u8) {
        if self.bits.is_null() {
            return;
        }
        unsafe {
            let screen_dc = GetDC(HWND::default());
            let dst_pt = POINT { x: x_px, y: y_px };
            let src_pt = POINT { x: 0, y: 0 };
            let sz = SIZE {
                cx: self.w_px,
                cy: self.h_px,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                screen_dc,
                Some(&dst_pt),
                Some(&sz),
                self.mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = ReleaseDC(HWND::default(), screen_dc);
        }
    }

    fn destroy(&mut self) {
        unsafe {
            if !self.mem_dc.0.is_null() {
                if !self.old_obj.0.is_null() {
                    let _ = SelectObject(self.mem_dc, self.old_obj);
                    self.old_obj = HGDIOBJ::default();
                }
                if !self.hbmp.0.is_null() {
                    let _ = DeleteObject(self.hbmp);
                    self.hbmp = HBITMAP::default();
                }
                let _ = DeleteDC(self.mem_dc);
                self.mem_dc = HDC::default();
            }
        }
        self.bits = std::ptr::null_mut();
        self.w_px = 0;
        self.h_px = 0;
    }
}

impl Drop for CachedLayeredDib {
    fn drop(&mut self) {
        self.destroy();
    }
}

#[derive(Clone, Copy)]
pub struct VizStyle {
    pub accent: ColorRgba,
    pub text: ColorRgba,
    pub corner_radius: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn present_psp_bars_layered(
    dib: &mut CachedLayeredDib,
    hwnd: HWND,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
    scale: f32,
    style: VizStyle,
    spec: &SpectrumState,
) {
    if !dib.ensure(w_px, h_px) {
        return;
    }
    let w = w_px as usize;
    let h = h_px as usize;

    let accent = style.accent;
    let text = style.text;
    let tint_r = accent.r * 0.78 + text.r * 0.22;
    let tint_g = accent.g * 0.78 + text.g * 0.22;
    let tint_b = accent.b * 0.78 + text.b * 0.22;

    let pixels = dib.pixels_mut();
    pixels.fill(0);

    let inset_x = (style.corner_radius * 0.75 * scale).round().max(5.0);
    let usable_w = (w as f32 - inset_x * 2.0).max(16.0);
    let bar_w = (2.0 * scale).clamp(2.0, 3.0);
    let target_gap = (3.5 * scale).max(3.0);
    let bar_count = (((usable_w + target_gap) / (bar_w + target_gap)).round() as usize).max(10);
    let pitch = if bar_count > 1 {
        (usable_w - bar_w) / (bar_count - 1) as f32
    } else {
        0.0
    };

    let half_w = bar_w * 0.5;
    let max_bar_h = (h as f32 - 2.0).max(4.0);

    for b in 0..bar_count {
        let src_f = if bar_count > 1 {
            (b as f32 / (bar_count - 1) as f32) * (NUM_BARS - 1) as f32
        } else {
            (NUM_BARS / 2) as f32
        };
        let s0 = (src_f.floor() as usize).min(NUM_BARS - 1);
        let s1 = (s0 + 1).min(NUM_BARS - 1);
        let sf = src_f - s0 as f32;
        let val = (spec.bars[s0] * (1.0 - sf) + spec.bars[s1] * sf).clamp(0.0, 1.0);

        let bar_h = val * max_bar_h;
        if bar_h < 1.2 {
            continue;
        }

        let cx = inset_x + b as f32 * pitch + half_w;
        let top_y = (h as f32 - bar_h).max(0.5);
        let cap_cy = top_y + half_w;

        let x_start = ((cx - half_w - 1.0).floor() as isize).max(0) as usize;
        let x_end = ((cx + half_w + 1.0).ceil() as isize).min(w as isize) as usize;
        let y_start = ((top_y - 1.0).floor() as isize).max(0) as usize;

        for py in y_start..h {
            let py_f = py as f32 + 0.5;
            let t_up = ((h as f32 - py_f) / bar_h).clamp(0.0, 1.0);
            let base_alpha = (0.14 + 0.56 * t_up.powf(0.85)).clamp(0.0, 0.72);

            for px in x_start..x_end {
                let px_f = px as f32 + 0.5;
                let dx = (px_f - cx).abs();
                let cov = if py_f < cap_cy {
                    let dy = cap_cy - py_f;
                    let dist = (dx * dx + dy * dy).sqrt();
                    (half_w + 0.5 - dist).clamp(0.0, 1.0)
                } else {
                    (half_w + 0.5 - dx).clamp(0.0, 1.0)
                };
                if cov <= 0.004 {
                    continue;
                }
                let a = base_alpha * cov;
                let idx = (py * w + px) * 4;
                pixels[idx] = (tint_b * a * 255.0).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 1] = (tint_g * a * 255.0).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 2] = (tint_r * a * 255.0).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    dib.present(hwnd, x_px, y_px);
}
