use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use riceland_core::{ColorRgba, Config};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

pub const NUM_BARS: usize = 32;
const FFT_N: usize = 512;

#[derive(Clone)]
pub struct SpectrumState {
    pub bars: [f32; NUM_BARS],
    pub active: bool,
}

impl Default for SpectrumState {
    fn default() -> Self {
        Self {
            bars: [0.0; NUM_BARS],
            active: false,
        }
    }
}

/// In-place iterative Radix-2 Cooley-Tukey FFT on `FFT_N = 512` complex samples.
/// Captures EVERY frequency bin (0..256) with zero gaps in <0.04ms!
fn fft_512(re: &mut [f32; FFT_N], im: &mut [f32; FFT_N]) {
    // Bit-reversal permutation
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

/// Spawns a lightweight background thread capturing real Windows system audio via WASAPI Loopback
/// whenever `enabled` is true. Sleeps cleanly with 0% CPU when disabled.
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
            let Some((client, capture, sample_rate, channels, is_float, bits_per_sample)) = stream
            else {
                std::thread::sleep(Duration::from_millis(800));
                continue;
            };

            // Precompute 16 log-spaced FFT bin ranges covering 45 Hz .. 12 kHz
            let bin_hz = sample_rate as f32 / FFT_N as f32;
            let f_min = 45.0f32;
            let f_max = (sample_rate as f32 * 0.42).min(12000.0);
            let mut band_bins = [(1usize, 2usize); 16];
            for b in 0..16 {
                let f0 = f_min * (f_max / f_min).powf(b as f32 / 16.0);
                let f1 = f_min * (f_max / f_min).powf((b + 1) as f32 / 16.0);
                let b0 = ((f0 / bin_hz).floor() as usize).clamp(1, FFT_N / 2 - 2);
                let b1 = ((f1 / bin_hz).ceil() as usize).clamp(b0 + 1, FFT_N / 2 - 1);
                band_bins[b] = (b0, b1);
            }

            let mut local = SpectrumState::default();
            let mut silent_ticks: u32 = 0;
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
                            let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() / (FFT_N as f32 * 0.25);
                            sum_sq += mag * mag;
                            if mag > peak_bin {
                                peak_bin = mag;
                            }
                        }
                        let rms = (sum_sq / count).sqrt();
                        // Perceptual treble boost so high frequencies dance vividly alongside bass
                        let lift = 1.0 + (b as f32 / 15.0).powf(1.2) * 3.4;
                        let energy = (peak_bin * 0.65 + rms * 0.35) * lift;
                        raw16[b] = energy;
                        if energy > frame_max {
                            frame_max = energy;
                        }
                    }

                    // Smooth Automatic Gain Control: adapts to quiet lo-fi AND loud tracks alike!
                    if frame_max > agc_env {
                        agc_env += (frame_max - agc_env) * 0.28;
                    } else {
                        agc_env = (agc_env * 0.985).max(0.015);
                    }
                    let norm_denom = agc_env.max(0.015);
                    for v in raw16.iter_mut() {
                        // Gentle power curve for punchy dynamic contrast
                        let norm = (*v / norm_denom).clamp(0.0, 1.3);
                        *v = norm.powf(0.72).clamp(0.0, 1.0);
                    }
                }

                // Map 16 bands symmetrically into 32 PSP wave bars with natural wave roll-off
                let mut target32 = [0.0f32; NUM_BARS];
                let half_span = (NUM_BARS as f32 - 1.0) * 0.5;
                for i in 0..NUM_BARS {
                    let dist = ((i as f32 - half_span).abs() / half_span).clamp(0.0, 1.0);
                    let f_idx = dist * 15.0;
                    let i0 = (f_idx.floor() as usize).min(15);
                    let i1 = (i0 + 1).min(15);
                    let frac = f_idx - i0 as f32;
                    let interp = raw16[i0] * (1.0 - frac) + raw16[i1] * frac;
                    let wave_env = (1.0 - dist.powf(2.4) * 0.16).clamp(0.76, 1.0);
                    target32[i] = (interp * wave_env).clamp(0.0, 1.0);
                }

                // Extra-silky horizontal wave continuity (liquid Cava-style flow)
                let mut blended = [0.0f32; NUM_BARS];
                for i in 0..NUM_BARS {
                    let l2 = if i >= 2 { target32[i - 2] } else { target32[0] };
                    let l1 = if i >= 1 { target32[i - 1] } else { target32[0] };
                    let r1 = if i + 1 < NUM_BARS { target32[i + 1] } else { target32[NUM_BARS - 1] };
                    let r2 = if i + 2 < NUM_BARS { target32[i + 2] } else { target32[NUM_BARS - 1] };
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

                if let Ok(mut g) = shared.lock() {
                    *g = local.clone();
                }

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

fn init_wasapi_loopback() -> Option<(IAudioClient, IAudioCaptureClient, u32, u16, bool, u16)> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?;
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
        Some((client, capture, sample_rate, channels, is_float, bits))
    }
}

/// Reusable 32-bit premultiplied BGRA DIBSection cache — zero GDI/heap allocations per animation frame!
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
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w_px,
                biHeight: -h_px,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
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

    pub fn present(&self, hwnd: HWND, x_px: i32, y_px: i32) {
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
                SourceConstantAlpha: 255,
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

/// Renders refined, minimal, per-pixel antialiased hairline wave bars (no tacky floating caps)
/// directly onto a click-through `WS_EX_LAYERED` window using a cached DIBSection.
#[allow(clippy::too_many_arguments)]
pub fn present_psp_bars_layered(
    dib: &mut CachedLayeredDib,
    hwnd: HWND,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
    scale: f32,
    config: &Config,
    spec: &SpectrumState,
) {
    if !dib.ensure(w_px, h_px) {
        return;
    }
    let w = w_px as usize;
    let h = h_px as usize;

    let accent = ColorRgba::from_hex(&config.appearance.accent_color);
    let text = ColorRgba::from_hex(&config.appearance.text_color);
    let tint_r = accent.r * 0.78 + text.r * 0.22;
    let tint_g = accent.g * 0.78 + text.g * 0.22;
    let tint_b = accent.b * 0.78 + text.b * 0.22;

    let pixels = dib.pixels_mut();
    pixels.fill(0);

    // Stretch end-to-end flush with the dock's rounded corners at ANY dock width
    let inset_x = (config.layout.corner_radius * 0.75 * scale).round().max(5.0);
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
            // Subtle vertical alpha ramp: softly emerges out of the dock edge -> crisp satin tip
            let t_up = ((h as f32 - py_f) / bar_h).clamp(0.0, 1.0);
            let base_alpha = (0.14 + 0.56 * t_up.powf(0.85)).clamp(0.0, 0.72);

            for px in x_start..x_end {
                let px_f = px as f32 + 0.5;
                let dx = (px_f - cx).abs();
                // True SDF coverage for a slim vertical capsule with rounded top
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
