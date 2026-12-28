use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName,
    SHGetFileInfoW, SHGetImageList, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SYSICONINDEX,
    SHIL_EXTRALARGE, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, GetClassLongPtrW, GetIconInfo, GetWindowThreadProcessId,
    LookupIconIdFromDirectoryEx, SendMessageTimeoutW, GCLP_HICON, GCLP_HICONSM, HICON, ICONINFO,
    ICON_BIG, ICON_SMALL2, LR_DEFAULTCOLOR, SMTO_ABORTIFHUNG, WM_GETICON,
};

#[link(name = "kernel32")]
extern "system" {
    fn GetApplicationUserModelId(
        hprocess: HANDLE,
        applicationusermodelidlength: *mut u32,
        applicationusermodelid: *mut u16,
    ) -> i32;
}

pub static EMBEDDED_ICO: &[u8] = include_bytes!("../../../assets/riceland.ico");

#[derive(Clone)]
pub struct IconBitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub struct IconCache {
    by_key: HashMap<String, IconBitmap>,
    fallback: IconBitmap,
}

impl IconCache {
    pub fn new() -> Self {
        Self {
            by_key: HashMap::new(),
            fallback: make_fallback_icon(),
        }
    }

    pub fn get_for_window(&mut self, hwnd: HWND, exe_path: &str) -> IconBitmap {
        let key = if !exe_path.is_empty() {
            exe_path.to_lowercase()
        } else {
            format!("hwnd:{}", hwnd.0 as isize)
        };

        if let Some(bmp) = self.by_key.get(&key) {
            return bmp.clone();
        }

        let is_packaged_or_iconless = exe_path.is_empty()
            || exe_path.to_lowercase().contains("\\windowsapps\\")
            || !exe_has_embedded_icons(exe_path);

        let extracted = if is_packaged_or_iconless {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            let from_aumid = if pid != 0 {
                query_pid_aumid(pid).and_then(|id| {
                    extract_icon_from_shell_parsing_name(&format!("shell:AppsFolder\\{}", id))
                })
            } else {
                None
            };
            from_aumid
                .or_else(|| extract_icon_from_hwnd(hwnd))
                .or_else(|| {
                    if !exe_path.is_empty() {
                        extract_icon_from_path(exe_path)
                    } else {
                        None
                    }
                })
        } else {
            extract_icon_from_path(exe_path).or_else(|| extract_icon_from_hwnd(hwnd))
        };

        let bmp = extracted.unwrap_or_else(|| self.fallback.clone());
        self.by_key.insert(key, bmp.clone());
        bmp
    }

    pub fn get_for_tray_app(
        &mut self,
        exe_path: &str,
        aumid: Option<&str>,
        icon_snapshot: Option<&[u8]>,
    ) -> IconBitmap {
        if exe_path.to_lowercase().ends_with("riceland.exe") {
            return self.get_riceland_logo();
        }
        let key = format!("tray:{}", aumid.unwrap_or(exe_path).to_lowercase());
        if let Some(bmp) = self.by_key.get(&key) {
            return bmp.clone();
        }

        let extracted = if let Some(id) = aumid {
            extract_icon_from_shell_parsing_name(&format!("shell:AppsFolder\\{}", id))
                .or_else(|| icon_snapshot.and_then(decode_png_bytes))
                .or_else(|| extract_icon_from_path(exe_path))
        } else if !exe_path.is_empty() && exe_has_embedded_icons(exe_path) {
            extract_icon_from_path(exe_path).or_else(|| icon_snapshot.and_then(decode_png_bytes))
        } else {
            icon_snapshot
                .and_then(decode_png_bytes)
                .or_else(|| extract_icon_from_path(exe_path))
        };

        let bmp = extracted.unwrap_or_else(|| self.fallback.clone());
        self.by_key.insert(key, bmp.clone());
        bmp
    }

    pub fn get_for_path(&mut self, path: &str) -> IconBitmap {
        let key = path.to_lowercase();
        if let Some(bmp) = self.by_key.get(&key) {
            return bmp.clone();
        }
        let lower = key.as_str();
        let is_image = lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".webp")
            || lower.ends_with(".bmp")
            || lower.ends_with(".gif");
        let bmp = if path.starts_with("shell:") {
            extract_icon_from_shell_parsing_name(path)
        } else if is_image {
            std::fs::read(path)
                .ok()
                .and_then(|bytes| decode_png_bytes(&bytes))
                .or_else(|| extract_icon_from_path(path))
        } else {
            extract_icon_from_path(path)
        }
        .unwrap_or_else(|| self.fallback.clone());
        self.by_key.insert(key, bmp.clone());
        bmp
    }

    pub fn get_riceland_logo(&mut self) -> IconBitmap {
        let key = "__riceland_logo__";
        if let Some(bmp) = self.by_key.get(key) {
            return bmp.clone();
        }
        let bmp = load_embedded_hicon(48)
            .and_then(|h| {
                let res = unsafe { hicon_to_bgra(h) };
                unsafe {
                    let _ = DestroyIcon(h);
                }
                res
            })
            .unwrap_or_else(|| self.fallback.clone());
        self.by_key.insert(key.to_string(), bmp.clone());
        bmp
    }
}

pub fn query_pid_aumid(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let rc = GetApplicationUserModelId(handle, &mut len, buf.as_mut_ptr());
        let _ = CloseHandle(handle);
        if rc == 0 && len > 1 {
            let slice = &buf[..(len as usize).min(buf.len())];
            let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
            if end > 0 {
                return Some(String::from_utf16_lossy(&slice[..end]));
            }
        }
        None
    }
}

fn exe_has_embedded_icons(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), -1, None, None, 0) > 0 }
}

pub fn decode_png_bytes(bytes: &[u8]) -> Option<IconBitmap> {
    if bytes.is_empty() {
        return None;
    }
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 512 || h > 512 {
            return None;
        }
        let converter = factory.CreateFormatConverter().ok()?;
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
        let stride = w * 4;
        let mut bgra = vec![0u8; (stride * h) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut bgra)
            .ok()?;
        Some(IconBitmap {
            width: w,
            height: h,
            bgra,
        })
    }
}

pub fn load_embedded_hicon(desired_size: i32) -> Option<HICON> {
    unsafe {
        let offset = LookupIconIdFromDirectoryEx(
            EMBEDDED_ICO.as_ptr(),
            true,
            desired_size,
            desired_size,
            LR_DEFAULTCOLOR,
        );
        if offset <= 0 || (offset as usize) >= EMBEDDED_ICO.len() {
            return None;
        }
        let slice = &EMBEDDED_ICO[offset as usize..];
        CreateIconFromResourceEx(
            slice,
            true,
            0x00030000,
            desired_size,
            desired_size,
            LR_DEFAULTCOLOR,
        )
        .ok()
    }
}

fn extract_icon_from_hwnd(hwnd: HWND) -> Option<IconBitmap> {
    unsafe {
        let mut raw: usize = 0;
        let _ = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(ICON_BIG as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            80,
            Some(&mut raw),
        );
        if raw == 0 {
            let _ = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(ICON_SMALL2 as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                80,
                Some(&mut raw),
            );
        }
        if raw == 0 {
            raw = GetClassLongPtrW(hwnd, GCLP_HICON);
        }
        if raw == 0 {
            raw = GetClassLongPtrW(hwnd, GCLP_HICONSM);
        }
        if raw == 0 {
            return None;
        }
        let hicon = HICON(raw as *mut core::ffi::c_void);
        hicon_to_bgra(hicon)
    }
}

fn extract_icon_from_path(path: &str) -> Option<IconBitmap> {
    let wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut shfi_idx = SHFILEINFOW::default();
        let res_idx = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi_idx),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX,
        );
        if res_idx != 0 {
            if let Ok(img_list) = SHGetImageList::<IImageList>(SHIL_EXTRALARGE as i32) {
                if let Ok(hicon) = img_list.GetIcon(shfi_idx.iIcon, ILD_TRANSPARENT.0) {
                    if !hicon.0.is_null() {
                        let bmp = hicon_to_bgra(hicon);
                        let _ = DestroyIcon(hicon);
                        if bmp.is_some() {
                            return bmp;
                        }
                    }
                }
            }
        }

        let mut shfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || shfi.hIcon.0.is_null() {
            return None;
        }
        let bmp = hicon_to_bgra(shfi.hIcon);
        let _ = DestroyIcon(shfi.hIcon);
        bmp
    }
}

fn extract_icon_from_shell_parsing_name(parsing_name: &str) -> Option<IconBitmap> {
    let wide: Vec<u16> = OsStr::new(parsing_name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let factory: IShellItemImageFactory = item.cast().ok()?;
        let hbmp = factory
            .GetImage(SIZE { cx: 48, cy: 48 }, SIIGBF_ICONONLY)
            .ok()?;
        if hbmp.0.is_null() {
            return None;
        }
        let bmp = hbitmap_to_bgra(hbmp);
        let _ = DeleteObject(hbmp);
        bmp
    }
}

unsafe fn hbitmap_to_bgra(hbmp: HBITMAP) -> Option<IconBitmap> {
    let mut bm = BITMAP::default();
    if GetObjectW(
        hbmp,
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut BITMAP as *mut core::ffi::c_void),
    ) <= 0
        || bm.bmWidth <= 0
        || bm.bmHeight <= 0
    {
        return None;
    }
    let w = bm.bmWidth as u32;
    let h = bm.bmHeight as u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let hdc = CreateCompatibleDC(None);
    let lines = GetDIBits(
        hdc,
        hbmp,
        0,
        h,
        Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(hdc);
    if lines <= 0 {
        return None;
    }
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    if !has_alpha {
        for px in pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        px[0] = ((px[0] as u32 * a) / 255) as u8;
        px[1] = ((px[1] as u32 * a) / 255) as u8;
        px[2] = ((px[2] as u32 * a) / 255) as u8;
    }
    Some(IconBitmap {
        width: w,
        height: h,
        bgra: pixels,
    })
}

unsafe fn hicon_to_bgra(hicon: HICON) -> Option<IconBitmap> {
    let mut info = ICONINFO::default();
    if GetIconInfo(hicon, &mut info).is_err() {
        return None;
    }

    let result = if !info.hbmColor.0.is_null() {
        let mut bm = BITMAP::default();
        if GetObjectW(
            info.hbmColor,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut BITMAP as *mut core::ffi::c_void),
        ) > 0
            && bm.bmWidth > 0
            && bm.bmHeight > 0
        {
            let w = bm.bmWidth as u32;
            let h = bm.bmHeight as u32;
            let mut pixels = vec![0u8; (w * h * 4) as usize];

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let hdc = CreateCompatibleDC(None);
            let lines = GetDIBits(
                hdc,
                info.hbmColor,
                0,
                h,
                Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );

            if lines > 0 {
                let has_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
                if !has_alpha && !info.hbmMask.0.is_null() {
                    let mut mask_pixels = vec![0u8; (w * h * 4) as usize];
                    let _ = GetDIBits(
                        hdc,
                        info.hbmMask,
                        0,
                        h,
                        Some(mask_pixels.as_mut_ptr() as *mut core::ffi::c_void),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );
                    for (px, m) in pixels
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(mask_pixels.as_chunks::<4>().0.iter())
                    {
                        px[3] = if m[0] == 0 { 255 } else { 0 };
                    }
                }

                for px in pixels.as_chunks_mut::<4>().0 {
                    let a = px[3] as u32;
                    px[0] = ((px[0] as u32 * a) / 255) as u8;
                    px[1] = ((px[1] as u32 * a) / 255) as u8;
                    px[2] = ((px[2] as u32 * a) / 255) as u8;
                }

                let _ = DeleteDC(hdc);
                Some(IconBitmap {
                    width: w,
                    height: h,
                    bgra: pixels,
                })
            } else {
                let _ = DeleteDC(hdc);
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if !info.hbmColor.0.is_null() {
        let _ = DeleteObject(info.hbmColor);
    }
    if !info.hbmMask.0.is_null() {
        let _ = DeleteObject(info.hbmMask);
    }

    result
}

fn make_fallback_icon() -> IconBitmap {
    let size = 32u32;
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = dx.abs().max(dy.abs());
            let idx = ((y * size + x) * 4) as usize;
            if dist <= 12.5 {
                let t = (x + y) as f32 / 62.0;
                let r = (125.0 + t * 65.0) as u8;
                let g = (175.0 - t * 40.0) as u8;
                let b = (245.0) as u8;
                let a = 220u8;
                bgra[idx] = ((b as u32 * a as u32) / 255) as u8;
                bgra[idx + 1] = ((g as u32 * a as u32) / 255) as u8;
                bgra[idx + 2] = ((r as u32 * a as u32) / 255) as u8;
                bgra[idx + 3] = a;
            }
        }
    }
    IconBitmap {
        width: size,
        height: size,
        bgra,
    }
}
