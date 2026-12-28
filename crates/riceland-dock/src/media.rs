use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{Buffer, InputStreamOptions};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};

use crate::events::{post_to_controller, WM_APP_WIDGETS_UPDATED};
use crate::icons::IconBitmap;

#[derive(Clone, Default)]
pub struct MediaState {
    pub active: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub can_seek: bool,
    pub polled_at: Option<Instant>,
    pub cover_key: String,
    pub cover_art: Option<Arc<IconBitmap>>,
}

impl MediaState {
    pub fn estimated_position_secs(&self) -> f64 {
        let base = self.position_secs.max(0.0);
        let pos = if self.is_playing {
            if let Some(t) = self.polled_at {
                base + t.elapsed().as_secs_f64()
            } else {
                base
            }
        } else {
            base
        };
        if self.duration_secs > 0.0 {
            pos.clamp(0.0, self.duration_secs)
        } else {
            pos
        }
    }

    pub fn progress_fraction(&self) -> f32 {
        if self.duration_secs <= 0.1 {
            return 0.0;
        }
        (self.estimated_position_secs() / self.duration_secs).clamp(0.0, 1.0) as f32
    }

    fn meta_eq(&self, other: &Self) -> bool {
        self.active == other.active
            && self.is_playing == other.is_playing
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
            && self.source_app == other.source_app
            && self.cover_key == other.cover_key
            && self.cover_art.is_some() == other.cover_art.is_some()
            && (self.duration_secs - other.duration_secs).abs() < 0.5
            && (self.position_secs - other.position_secs).abs() < 1.5
    }
}

static MEDIA_SHARED: OnceLock<Arc<Mutex<MediaState>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    Prev,
    PlayPause,
    Next,
}

pub fn start_media_poller(shared: Arc<Mutex<MediaState>>) {
    let _ = MEDIA_SHARED.set(shared.clone());
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut cached_cover_key = String::new();
        let mut cached_cover: Option<Arc<IconBitmap>> = None;

        loop {
            let next =
                poll_media_once(&mut cached_cover_key, &mut cached_cover).unwrap_or_default();
            let changed = if let Ok(mut guard) = shared.lock() {
                if !guard.meta_eq(&next) {
                    *guard = next;
                    true
                } else {
                    guard.position_secs = next.position_secs;
                    guard.duration_secs = next.duration_secs;
                    guard.polled_at = next.polled_at;
                    false
                }
            } else {
                false
            };
            if changed {
                post_to_controller(WM_APP_WIDGETS_UPDATED);
            }
            std::thread::sleep(Duration::from_millis(900));
        }
    });
}

fn select_best_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    if let Ok(cur) = mgr.GetCurrentSession() {
        if let Ok(pb) = cur.GetPlaybackInfo() {
            if let Ok(st) = pb.PlaybackStatus() {
                if st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
                    return Some(cur);
                }
            }
        }
    }
    if let Ok(sessions) = mgr.GetSessions() {
        let count = sessions.Size().unwrap_or(0);
        let mut paused_fallback = None;
        for i in 0..count {
            if let Ok(s) = sessions.GetAt(i) {
                if let Ok(pb) = s.GetPlaybackInfo() {
                    if let Ok(st) = pb.PlaybackStatus() {
                        if st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
                            return Some(s);
                        }
                        if st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused
                            && paused_fallback.is_none()
                        {
                            paused_fallback = Some(s);
                        }
                    }
                }
            }
        }
        if paused_fallback.is_some() {
            return paused_fallback;
        }
    }
    mgr.GetCurrentSession().ok()
}

fn format_source_app(aumid: &str) -> String {
    let lower = aumid.to_lowercase();
    if lower.contains("spotify") {
        "Spotify".into()
    } else if lower.contains("brave") {
        "Brave".into()
    } else if lower.contains("chrome") {
        "Chrome".into()
    } else if lower.contains("msedge") || lower.contains("edge") {
        "Edge".into()
    } else if lower.contains("firefox") {
        "Firefox".into()
    } else if lower.contains("zunemusic") || lower.contains("media.player") {
        "Media Player".into()
    } else if lower.contains("apple") || lower.contains("itunes") {
        "Apple Music".into()
    } else if lower.contains("foobar") {
        "foobar2000".into()
    } else if lower.contains("vlc") {
        "VLC".into()
    } else if lower.contains("tidal") {
        "TIDAL".into()
    } else if lower.contains("discord") {
        "Discord".into()
    } else {
        let base = aumid
            .rsplit(['\\', '/', '!'])
            .next()
            .unwrap_or(aumid)
            .trim_end_matches(".exe");
        let base = base.split('_').next().unwrap_or(base);
        let base = base.rsplit('.').next().unwrap_or(base);
        if base.is_empty() {
            "Media".into()
        } else {
            base.to_string()
        }
    }
}

fn poll_media_once(
    cached_cover_key: &mut String,
    cached_cover: &mut Option<Arc<IconBitmap>>,
) -> Option<MediaState> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    let session = select_best_session(&mgr)?;
    let playback = session.GetPlaybackInfo().ok()?;
    let status = playback.PlaybackStatus().ok()?;
    let is_playing = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let is_paused = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused;
    if !is_playing && !is_paused {
        cached_cover_key.clear();
        *cached_cover = None;
        return Some(MediaState::default());
    }

    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().map(|s| s.to_string()).unwrap_or_default();
    let artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
    let album = props
        .AlbumTitle()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let source_raw = session
        .SourceAppUserModelId()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let source_app = format_source_app(&source_raw);

    let (position_secs, duration_secs, can_seek) = if let Ok(tl) = session.GetTimelineProperties() {
        let start = tl.StartTime().map(|d| d.Duration).unwrap_or(0) as f64 / 10_000_000.0;
        let end = tl.EndTime().map(|d| d.Duration).unwrap_or(0) as f64 / 10_000_000.0;
        let pos = tl.Position().map(|d| d.Duration).unwrap_or(0) as f64 / 10_000_000.0;
        let dur = (end - start).max(0.0);
        let rel_pos = (pos - start).clamp(0.0, dur.max(0.0));
        (rel_pos, dur, dur > 1.0)
    } else {
        (0.0, 0.0, false)
    };

    let cover_key = format!("{}|{}|{}|{}", source_app, title, artist, album);
    if cover_key != *cached_cover_key {
        *cached_cover_key = cover_key.clone();
        *cached_cover = props
            .Thumbnail()
            .ok()
            .and_then(|thumb| load_thumbnail_bitmap(&thumb))
            .map(Arc::new);
    }

    Some(MediaState {
        active: !title.is_empty() || is_playing || is_paused,
        is_playing,
        title,
        artist,
        album,
        source_app,
        position_secs,
        duration_secs,
        can_seek,
        polled_at: Some(Instant::now()),
        cover_key,
        cover_art: cached_cover.clone(),
    })
}

fn load_thumbnail_bitmap(
    thumb: &windows::Storage::Streams::IRandomAccessStreamReference,
) -> Option<IconBitmap> {
    let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()? as usize;
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let buf = Buffer::Create(size as u32).ok()?;
    let filled = stream
        .ReadAsync(&buf, size as u32, InputStreamOptions::None)
        .ok()?
        .get()
        .ok()?;
    let len = filled.Length().ok()? as usize;
    if len == 0 {
        return None;
    }
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&filled).ok()?;
    let mut bytes = vec![0u8; len];
    reader.ReadBytes(&mut bytes).ok()?;
    decode_image_bytes_wic(&bytes)
}

fn decode_image_bytes_wic(bytes: &[u8]) -> Option<IconBitmap> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wic_stream = factory.CreateStream().ok()?;
        wic_stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&wic_stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;

        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }

        let max_dim = 160u32;
        let (tw, th) = if w > max_dim || h > max_dim {
            if w >= h {
                (
                    max_dim,
                    ((h as f32 / w as f32) * max_dim as f32).round().max(1.0) as u32,
                )
            } else {
                (
                    ((w as f32 / h as f32) * max_dim as f32).round().max(1.0) as u32,
                    max_dim,
                )
            }
        } else {
            (w, h)
        };

        let converter = factory.CreateFormatConverter().ok()?;
        if tw != w || th != h {
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(
                    &frame,
                    tw,
                    th,
                    windows::Win32::Graphics::Imaging::WICBitmapInterpolationModeFant,
                )
                .ok()?;
            converter
                .Initialize(
                    &scaler,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
        } else {
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
        }

        let stride = tw * 4;
        let mut bgra = vec![0u8; (stride * th) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut bgra)
            .ok()?;
        Some(IconBitmap {
            width: tw,
            height: th,
            bgra,
        })
    }
}

fn refresh_shared_media_once(shared: &Arc<Mutex<MediaState>>) {
    let mut cached_key = shared
        .lock()
        .map(|g| g.cover_key.clone())
        .unwrap_or_default();
    let mut cached_art = shared.lock().ok().and_then(|g| g.cover_art.clone());
    let next = poll_media_once(&mut cached_key, &mut cached_art).unwrap_or_default();
    if let Ok(mut guard) = shared.lock() {
        *guard = next;
    }
    post_to_controller(WM_APP_WIDGETS_UPDATED);
}

pub fn trigger_media_action(action: MediaAction) {
    if action == MediaAction::PlayPause {
        if let Some(shared) = MEDIA_SHARED.get() {
            if let Ok(mut guard) = shared.lock() {
                if guard.active {
                    guard.position_secs = guard.estimated_position_secs();
                    guard.is_playing = !guard.is_playing;
                    guard.polled_at = Some(Instant::now());
                }
            }
            post_to_controller(WM_APP_WIDGETS_UPDATED);
        }
    }
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let handled = try_winrt_action(action).unwrap_or(false);
        if !handled {
            let vk = match action {
                MediaAction::Prev => VK_MEDIA_PREV_TRACK,
                MediaAction::PlayPause => VK_MEDIA_PLAY_PAUSE,
                MediaAction::Next => VK_MEDIA_NEXT_TRACK,
            };
            send_media_key(vk);
        }
        std::thread::sleep(Duration::from_millis(160));
        if let Some(shared) = MEDIA_SHARED.get() {
            refresh_shared_media_once(shared);
            std::thread::sleep(Duration::from_millis(420));
            refresh_shared_media_once(shared);
        } else {
            post_to_controller(WM_APP_WIDGETS_UPDATED);
        }
        unsafe {
            CoUninitialize();
        }
    });
}

pub fn seek_media_to(position_secs: f64) {
    if let Some(shared) = MEDIA_SHARED.get() {
        if let Ok(mut guard) = shared.lock() {
            guard.position_secs = position_secs.clamp(0.0, guard.duration_secs.max(0.0));
            guard.polled_at = Some(Instant::now());
        }
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    }
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
            if let Ok(mgr) = op.get() {
                if let Some(session) = select_best_session(&mgr) {
                    let start_ticks = session
                        .GetTimelineProperties()
                        .ok()
                        .and_then(|tl| tl.StartTime().ok())
                        .map(|d| d.Duration)
                        .unwrap_or(0);
                    let target_ticks = start_ticks + (position_secs.max(0.0) * 10_000_000.0) as i64;
                    if let Ok(seek_op) = session.TryChangePlaybackPositionAsync(target_ticks) {
                        let _ = seek_op.get();
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(140));
        if let Some(shared) = MEDIA_SHARED.get() {
            refresh_shared_media_once(shared);
        } else {
            post_to_controller(WM_APP_WIDGETS_UPDATED);
        }
        unsafe {
            CoUninitialize();
        }
    });
}

fn try_winrt_action(action: MediaAction) -> Option<bool> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    let session = select_best_session(&mgr)?;
    let res = match action {
        MediaAction::Prev => session.TrySkipPreviousAsync().ok()?.get().ok()?,
        MediaAction::PlayPause => session.TryTogglePlayPauseAsync().ok()?.get().ok()?,
        MediaAction::Next => session.TrySkipNextAsync().ok()?.get().ok()?,
    };
    Some(res)
}

fn send_media_key(vk: VIRTUAL_KEY) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_EXTENDEDKEY,
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn format_mm_ss(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{m}:{s:02}")
}
