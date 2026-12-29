use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use base64::Engine;
use serde::Serialize;
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, SIZE};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory,
    SHCreateItemFromParsingName, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    SIIGBF_ICONONLY,
};

use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId,
    IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
};

const LINK_TARGET: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
    pid: 2,
};
const LINK_ARGUMENTS: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674),
    pid: 100,
};
const ICON_PX: i32 = 48;

#[derive(Serialize)]
pub struct AppEntry {
    name: String,
    target: String,
    icon: Option<String>,
}

fn in_com<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    std::thread::spawn(move || unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let out = work();
        if ready {
            CoUninitialize();
        }
        out
    })
    .join()
    .map_err(|_| "Could not read the installed apps".to_string())
}

unsafe fn item_for(path: &str) -> Option<IShellItem> {
    let wide: Vec<u16> = OsStr::new(path).encode_wide().chain([0]).collect();
    SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()
}

unsafe fn label(item: &IShellItem, kind: SIGDN) -> Option<String> {
    let raw = item.GetDisplayName(kind).ok()?;
    let text = raw.to_string().ok();
    CoTaskMemFree(Some(raw.0 as *const _));
    text
}

fn data_url(width: i32, height: i32, pixels: &[u8]) -> String {
    let mut bmp = Vec::with_capacity(122 + pixels.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(122 + pixels.len() as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&122u32.to_le_bytes());
    bmp.extend_from_slice(&108u32.to_le_bytes());
    bmp.extend_from_slice(&width.to_le_bytes());
    bmp.extend_from_slice(&(-height).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&3u32.to_le_bytes());
    bmp.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 16]);
    for mask in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000] {
        bmp.extend_from_slice(&mask.to_le_bytes());
    }
    bmp.extend_from_slice(b"BGRs");
    bmp.extend_from_slice(&[0; 48]);
    bmp.extend_from_slice(pixels);
    format!(
        "data:image/bmp;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bmp)
    )
}

unsafe fn icon_of(item: &IShellItem, trim: bool) -> Option<String> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let size = SIZE {
        cx: ICON_PX,
        cy: ICON_PX,
    };
    let bitmap = factory.GetImage(size, SIIGBF_ICONONLY).ok()?;
    let mut info = BITMAP::default();
    GetObjectW(
        bitmap,
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut info as *mut _ as *mut _),
    );
    let (width, height) = (info.bmWidth, info.bmHeight.abs());
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4).max(0) as usize];
    let screen = GetDC(None);
    let rows = GetDIBits(
        screen,
        bitmap,
        0,
        height as u32,
        Some(pixels.as_mut_ptr() as *mut _),
        &mut header,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, screen);
    let _ = DeleteObject(bitmap);
    if rows == 0 || pixels.is_empty() {
        return None;
    }
    let opaque = pixels.as_chunks::<4>().0.iter().all(|px| px[3] == 0);
    for px in pixels.as_chunks_mut::<4>().0 {
        if opaque {
            px[3] = 255;
        } else if px[3] > 0 {
            let a = px[3] as u32;
            for c in &mut px[..3] {
                *c = (*c as u32 * 255 / a).min(255) as u8;
            }
        }
    }
    if trim {
        if let Some((side, fitted)) = riceland_core::fit_icon(&pixels, width as u32, height as u32)
        {
            return Some(data_url(side as i32, side as i32, &fitted));
        }
    }
    Some(data_url(width, height, &pixels))
}

fn installed() -> Vec<AppEntry> {
    let mut apps = Vec::new();
    unsafe {
        let Some(folder) = item_for("shell:AppsFolder") else {
            return apps;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return apps;
        };
        loop {
            let mut next = [None];
            if items.Next(&mut next, None).is_err() {
                break;
            }
            let Some(item) = next[0].take() else {
                break;
            };
            let (Some(name), Some(id)) = (
                label(&item, SIGDN_NORMALDISPLAY),
                label(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            if id.starts_with("http") || name.to_lowercase().contains("uninstall") {
                continue;
            }
            apps.push(AppEntry {
                name,
                target: format!("shell:AppsFolder\\{id}"),
                icon: icon_of(&item, false),
            });
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

#[tauri::command]
pub async fn list_apps() -> Result<Vec<AppEntry>, String> {
    in_com(installed)
}

#[tauri::command]
pub async fn file_icons(paths: Vec<String>) -> Result<HashMap<String, String>, String> {
    in_com(move || {
        paths
            .into_iter()
            .filter_map(|path| unsafe {
                let icon = icon_of(&item_for(&path)?, true)?;
                Some((path, icon))
            })
            .collect()
    })
}

unsafe fn program_of(app: &str) -> Option<String> {
    let item: IShellItem2 = item_for(app)?.cast().ok()?;
    let read = |key: &PROPERTYKEY| {
        let raw = item.GetString(key).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        text.filter(|t| !t.trim().is_empty())
    };
    if read(&LINK_ARGUMENTS).is_some() {
        return None;
    }
    read(&LINK_TARGET)
        .filter(|p| p.to_lowercase().ends_with(".exe") && std::path::Path::new(p).exists())
}

pub fn pin_path(target: String) -> Result<(String, Option<String>), String> {
    let target = target.trim().to_string();
    if target.is_empty() {
        return Err("Nothing to pin".into());
    }
    if !target.starts_with("shell:AppsFolder") {
        return Ok((target, None));
    }
    let app = target.clone();
    let program = in_com(move || unsafe { program_of(&app) })?;
    Ok((program.unwrap_or_else(|| target.clone()), Some(target)))
}

unsafe extern "system" fn note_window(hwnd: HWND, found: LPARAM) -> BOOL {
    let found = &mut *(found.0 as *mut Vec<String>);
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut _,
        std::mem::size_of::<u32>() as u32,
    );
    if !IsWindowVisible(hwnd).as_bool()
        || cloaked != 0
        || GetWindowTextLengthW(hwnd) == 0
        || GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
        || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
    {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return BOOL(1);
    };
    let mut text = [0u16; 1024];
    let mut len = text.len() as u32;
    let read = QueryFullProcessImageNameW(
        process,
        PROCESS_NAME_WIN32,
        PWSTR(text.as_mut_ptr()),
        &mut len,
    );
    let _ = CloseHandle(process);
    if read.is_err() {
        return BOOL(1);
    }
    let path = String::from_utf16_lossy(&text[..len as usize]);
    let lower = path.to_lowercase();
    let ours = lower.ends_with("\\riceland.exe") || lower.ends_with("\\riceland-settings.exe");
    if !ours && !lower.ends_with("\\applicationframehost.exe") && !found.contains(&path) {
        found.push(path);
    }
    BOOL(1)
}

pub fn open_exes() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(note_window), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_apps_with_icons() {
        let apps = in_com(installed).unwrap();
        assert!(apps.iter().any(|a| a.icon.is_some()));
        assert!(apps
            .iter()
            .all(|a| a.target.starts_with("shell:AppsFolder\\")));
    }
}
