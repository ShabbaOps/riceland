use std::collections::HashMap;
use std::ffi::c_void;

use chrono::{Datelike, Local, NaiveDate};
use riceland_core::{ColorRgba, Config};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1HwndRenderTarget, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::control_center::{AudioState, QuickTileAction, RadioStatus};
use crate::icons::{IconBitmap, IconCache};
use crate::media::{format_mm_ss, MediaState};
use crate::notifications::NotificationState;
use crate::renderer::{
    create_software_rt, draw_music_icon, draw_next_icon, draw_pause_icon, draw_play_icon,
    draw_prev_icon, draw_rounded_bitmap, D2DContext,
};
use crate::start_menu::{PowerAction, StartAppEntry};

fn to_d2d(c: ColorRgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn upload_bitmap(
    rt: &ID2D1HwndRenderTarget,
    cache: &mut HashMap<String, ID2D1Bitmap>,
    key: &str,
    bmp: &IconBitmap,
) -> Option<ID2D1Bitmap> {
    if let Some(existing) = cache.get(key) {
        return Some(existing.clone());
    }
    unsafe {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let created = rt
            .CreateBitmap(
                D2D_SIZE_U {
                    width: bmp.width,
                    height: bmp.height,
                },
                Some(bmp.bgra.as_ptr() as *const c_void),
                bmp.width * 4,
                &props,
            )
            .ok()?;
        cache.insert(key.to_string(), created.clone());
        Some(created)
    }
}

pub struct StartMenuSurface {
    rt: ID2D1HwndRenderTarget,
    bitmaps: HashMap<String, ID2D1Bitmap>,
}

impl StartMenuSurface {
    pub const W_DIP: f32 = 440.0;
    pub const H_DIP: f32 = 416.0;
    pub const GRID_COLS: usize = 4;
    pub const GRID_ROWS: usize = 3;
    pub const GRID_MAX: usize = 12;
    pub const LIST_MAX: usize = 7;

    pub fn new(
        d2d: &D2DContext,
        hwnd: HWND,
        w_px: u32,
        h_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        let rt = create_software_rt(d2d, hwnd, w_px, h_px, dpi)?;
        Ok(Self {
            rt,
            bitmaps: HashMap::new(),
        })
    }

    pub fn resize(&mut self, w_px: u32, h_px: u32, dpi: u32) {
        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
            let _ = self.rt.Resize(&D2D_SIZE_U {
                width: w_px.max(1),
                height: h_px.max(1),
            });
        }
    }

    pub fn grid_cell_rect(index: usize) -> D2D_RECT_F {
        let col = index % Self::GRID_COLS;
        let row = index / Self::GRID_COLS;
        let cell_w = 96.0;
        let cell_h = 84.0;
        let gap_x = 8.0;
        let gap_y = 6.0;
        let x = 14.0 + col as f32 * (cell_w + gap_x);
        let y = 62.0 + row as f32 * (cell_h + gap_y);
        D2D_RECT_F {
            left: x,
            top: y,
            right: x + cell_w,
            bottom: y + cell_h,
        }
    }

    pub fn list_row_rect(index: usize) -> D2D_RECT_F {
        let row_h = 38.0;
        let y = 62.0 + index as f32 * (row_h + 2.0);
        D2D_RECT_F {
            left: 14.0,
            top: y,
            right: Self::W_DIP - 18.0,
            bottom: y + row_h,
        }
    }

    pub fn power_button_rects() -> [(PowerAction, D2D_RECT_F); 5] {
        let y0 = Self::H_DIP - 46.0;
        let y1 = Self::H_DIP - 14.0;
        [
            (
                PowerAction::Settings,
                D2D_RECT_F {
                    left: 14.0,
                    top: y0,
                    right: 94.0,
                    bottom: y1,
                },
            ),
            (
                PowerAction::Lock,
                D2D_RECT_F {
                    left: 178.0,
                    top: y0,
                    right: 234.0,
                    bottom: y1,
                },
            ),
            (
                PowerAction::Sleep,
                D2D_RECT_F {
                    left: 240.0,
                    top: y0,
                    right: 300.0,
                    bottom: y1,
                },
            ),
            (
                PowerAction::Restart,
                D2D_RECT_F {
                    left: 306.0,
                    top: y0,
                    right: 368.0,
                    bottom: y1,
                },
            ),
            (
                PowerAction::Shutdown,
                D2D_RECT_F {
                    left: 374.0,
                    top: y0,
                    right: 426.0,
                    bottom: y1,
                },
            ),
        ]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        query: &str,
        all_filtered: &[&StartAppEntry],
        scroll_offset: usize,
        selected_index: usize,
        hover_power: Option<PowerAction>,
        confirm_power: Option<PowerAction>,
        icon_cache: &mut IconCache,
    ) {
        let is_search = !query.trim().is_empty();
        let page_start = if is_search {
            scroll_offset
        } else {
            scroll_offset * Self::GRID_COLS
        };
        let page_cap = if is_search {
            Self::LIST_MAX
        } else {
            Self::GRID_MAX
        };
        let visible: Vec<&StartAppEntry> = all_filtered
            .iter()
            .skip(page_start)
            .take(page_cap)
            .copied()
            .collect();

        let mut icons: Vec<Option<ID2D1Bitmap>> = Vec::with_capacity(visible.len());
        for app in &visible {
            let bmp = icon_cache.get_for_path(&app.lnk_path);
            let key = app.lnk_path.to_lowercase();
            icons.push(upload_bitmap(&self.rt, &mut self.bitmaps, &key, &bmp));
        }

        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg_col = ColorRgba::from_hex(&config.appearance.background_color);
            let surf_col = ColorRgba::from_hex(&config.appearance.surface_color);
            let border_col = ColorRgba::from_hex(&config.appearance.border_color);
            let accent_col = ColorRgba::from_hex(&config.appearance.accent_color);
            let hover_col = ColorRgba::from_hex(&config.appearance.hover_pill_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: Self::W_DIP - 0.5,
                    bottom: Self::H_DIP - 0.5,
                },
                radiusX: 10.0,
                radiusY: 10.0,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&rr, &b, 1.0, None);
            }

            let surf_b = self.rt.CreateSolidColorBrush(&to_d2d(surf_col), None).ok();
            let border_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(border_col), None)
                .ok();
            let accent_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(accent_col), None)
                .ok();
            let hover_b = self.rt.CreateSolidColorBrush(&to_d2d(hover_col), None).ok();
            let text_b = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None).ok();
            let muted_b = self.rt.CreateSolidColorBrush(&to_d2d(muted_col), None).ok();

            let search_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 14.0,
                    top: 14.0,
                    right: Self::W_DIP - 14.0,
                    bottom: 48.0,
                },
                radiusX: 7.0,
                radiusY: 7.0,
            };
            if let Some(ref sb) = surf_b {
                self.rt.FillRoundedRectangle(&search_rr, sb);
            }
            if let Some(ref ab) = accent_b {
                self.rt.DrawRoundedRectangle(&search_rr, ab, 1.0, None);
            }

            let search_txt_r = D2D_RECT_F {
                left: 26.0,
                top: 14.0,
                right: Self::W_DIP - 26.0,
                bottom: 48.0,
            };
            if query.is_empty() {
                if let Some(ref mb) = muted_b {
                    let ph: Vec<u16> = "Type to search apps...".encode_utf16().collect();
                    self.rt.DrawText(
                        &ph,
                        &d2d.popover_label_format,
                        &search_txt_r,
                        mb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            } else if let Some(ref tb) = text_b {
                let qw: Vec<u16> = format!("{query}|").encode_utf16().collect();
                self.rt.DrawText(
                    &qw,
                    &d2d.popover_label_format,
                    &search_txt_r,
                    tb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            if visible.is_empty() {
                if let Some(ref mb) = muted_b {
                    let empty_w: Vec<u16> = "No matching apps".encode_utf16().collect();
                    let er = D2D_RECT_F {
                        left: 14.0,
                        top: 150.0,
                        right: Self::W_DIP - 14.0,
                        bottom: 190.0,
                    };
                    self.rt.DrawText(
                        &empty_w,
                        &d2d.tray_footer_format,
                        &er,
                        mb,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            } else if !is_search {
                for (i, app) in visible.iter().enumerate() {
                    let abs_idx = page_start + i;
                    let cr = Self::grid_cell_rect(i);
                    if abs_idx == selected_index {
                        if let Some(ref hb) = hover_b {
                            let hrr = D2D1_ROUNDED_RECT {
                                rect: cr,
                                radiusX: 8.0,
                                radiusY: 8.0,
                            };
                            self.rt.FillRoundedRectangle(&hrr, hb);
                        }
                    }
                    let cx = (cr.left + cr.right) * 0.5;
                    let icon_r = D2D_RECT_F {
                        left: cx - 16.0,
                        top: cr.top + 12.0,
                        right: cx + 16.0,
                        bottom: cr.top + 44.0,
                    };
                    if let Some(Some(bmp)) = icons.get(i) {
                        self.rt.DrawBitmap(
                            bmp,
                            Some(&icon_r),
                            1.0,
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }
                    if let Some(ref tb) = text_b {
                        let lbl = if app.name.chars().count() > 13 {
                            format!("{}…", app.name.chars().take(12).collect::<String>())
                        } else {
                            app.name.clone()
                        };
                        let lw: Vec<u16> = lbl.encode_utf16().collect();
                        let lr = D2D_RECT_F {
                            left: cr.left + 4.0,
                            top: cr.top + 50.0,
                            right: cr.right - 4.0,
                            bottom: cr.bottom - 6.0,
                        };
                        self.rt.DrawText(
                            &lw,
                            &d2d.tray_footer_format,
                            &lr,
                            tb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
            } else {
                for (i, app) in visible.iter().enumerate() {
                    let abs_idx = page_start + i;
                    let rr_box = Self::list_row_rect(i);
                    if abs_idx == selected_index {
                        if let Some(ref hb) = hover_b {
                            let hrr = D2D1_ROUNDED_RECT {
                                rect: rr_box,
                                radiusX: 7.0,
                                radiusY: 7.0,
                            };
                            self.rt.FillRoundedRectangle(&hrr, hb);
                        }
                    }
                    let icon_r = D2D_RECT_F {
                        left: rr_box.left + 10.0,
                        top: rr_box.top + 7.0,
                        right: rr_box.left + 34.0,
                        bottom: rr_box.top + 31.0,
                    };
                    if let Some(Some(bmp)) = icons.get(i) {
                        self.rt.DrawBitmap(
                            bmp,
                            Some(&icon_r),
                            1.0,
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }
                    if let Some(ref tb) = text_b {
                        let lw: Vec<u16> = app.name.encode_utf16().collect();
                        let lr = D2D_RECT_F {
                            left: rr_box.left + 44.0,
                            top: rr_box.top,
                            right: rr_box.right - 10.0,
                            bottom: rr_box.bottom,
                        };
                        self.rt.DrawText(
                            &lw,
                            &d2d.popover_label_format,
                            &lr,
                            tb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
            }

            let total_rows = if is_search {
                all_filtered.len()
            } else {
                all_filtered.len().div_ceil(Self::GRID_COLS)
            };
            let visible_rows = if is_search {
                Self::LIST_MAX
            } else {
                Self::GRID_ROWS
            };
            if total_rows > visible_rows {
                let track_top = 64.0f32;
                let track_h = 276.0f32;
                let thumb_h =
                    ((visible_rows as f32 / total_rows as f32) * track_h).clamp(24.0, track_h);
                let max_scroll = (total_rows - visible_rows).max(1);
                let frac = (scroll_offset as f32 / max_scroll as f32).clamp(0.0, 1.0);
                let thumb_y = track_top + (track_h - thumb_h) * frac;
                if let Some(ref bb) = border_b {
                    let sb = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: Self::W_DIP - 8.0,
                            top: thumb_y,
                            right: Self::W_DIP - 5.0,
                            bottom: thumb_y + thumb_h,
                        },
                        radiusX: 1.5,
                        radiusY: 1.5,
                    };
                    self.rt.FillRoundedRectangle(&sb, bb);
                }
            }

            if let Some(ref bb) = border_b {
                self.rt.DrawLine(
                    D2D_POINT_2F {
                        x: 14.0,
                        y: Self::H_DIP - 58.0,
                    },
                    D2D_POINT_2F {
                        x: Self::W_DIP - 14.0,
                        y: Self::H_DIP - 58.0,
                    },
                    bb,
                    1.0,
                    None,
                );
            }

            let danger_b = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.95,
                        g: 0.55,
                        b: 0.66,
                        a: 0.28,
                    },
                    None,
                )
                .ok();

            for (act, rect) in Self::power_button_rects() {
                let is_confirm = confirm_power == Some(act);
                let is_hover = hover_power == Some(act);
                let bg_b = if is_confirm {
                    danger_b.as_ref().or(hover_b.as_ref())
                } else if is_hover {
                    hover_b.as_ref().or(surf_b.as_ref())
                } else {
                    surf_b.as_ref()
                };
                if let Some(b) = bg_b {
                    let brr = D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: 6.0,
                        radiusY: 6.0,
                    };
                    self.rt.FillRoundedRectangle(&brr, b);
                }
                if let Some(ref tb) = text_b {
                    let lbl = if is_confirm {
                        "Sure?"
                    } else {
                        match act {
                            PowerAction::Settings => "Settings",
                            PowerAction::Lock => "Lock",
                            PowerAction::Sleep => "Sleep",
                            PowerAction::Restart => "Restart",
                            PowerAction::Shutdown => "Power",
                        }
                    };
                    let lw: Vec<u16> = lbl.encode_utf16().collect();
                    self.rt.DrawText(
                        &lw,
                        &d2d.tray_footer_format,
                        &rect,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

pub struct UnifiedCenterSurface {
    rt: ID2D1HwndRenderTarget,
}

impl UnifiedCenterSurface {
    pub const W_DIP: f32 = 336.0;
    pub const H_DIP: f32 = 504.0;
    pub const VISIBLE_CARDS: usize = 2;

    pub fn new(
        d2d: &D2DContext,
        hwnd: HWND,
        w_px: u32,
        h_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        let rt = create_software_rt(d2d, hwnd, w_px, h_px, dpi)?;
        Ok(Self { rt })
    }

    pub fn resize(&mut self, w_px: u32, h_px: u32, dpi: u32) {
        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
            let _ = self.rt.Resize(&D2D_SIZE_U {
                width: w_px.max(1),
                height: h_px.max(1),
            });
        }
    }

    pub fn mute_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 14.0,
            top: 36.0,
            right: 40.0,
            bottom: 62.0,
        }
    }

    pub fn volume_track_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 48.0,
            top: 38.0,
            right: Self::W_DIP - 52.0,
            bottom: 60.0,
        }
    }

    pub fn quick_tile_rects() -> [(QuickTileAction, D2D_RECT_F); 4] {
        let w = (Self::W_DIP - 28.0 - 8.0) * 0.5;
        let h = 39.0;
        let y0 = 70.0;
        let y1 = y0 + h + 8.0;
        [
            (
                QuickTileAction::Wifi,
                D2D_RECT_F {
                    left: 14.0,
                    top: y0,
                    right: 14.0 + w,
                    bottom: y0 + h,
                },
            ),
            (
                QuickTileAction::Bluetooth,
                D2D_RECT_F {
                    left: 14.0 + w + 8.0,
                    top: y0,
                    right: Self::W_DIP - 14.0,
                    bottom: y0 + h,
                },
            ),
            (
                QuickTileAction::Display,
                D2D_RECT_F {
                    left: 14.0,
                    top: y1,
                    right: 14.0 + w,
                    bottom: y1 + h,
                },
            ),
            (
                QuickTileAction::Sound,
                D2D_RECT_F {
                    left: 14.0 + w + 8.0,
                    top: y1,
                    right: Self::W_DIP - 14.0,
                    bottom: y1 + h,
                },
            ),
        ]
    }

    pub fn clear_or_action_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: Self::W_DIP - 84.0,
            top: 171.0,
            right: Self::W_DIP - 14.0,
            bottom: 193.0,
        }
    }

    pub fn grant_access_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 76.0,
            top: 266.0,
            right: Self::W_DIP - 76.0,
            bottom: 294.0,
        }
    }

    pub fn dismiss_button_rect(visible_index: usize) -> D2D_RECT_F {
        let y = 200.0 + visible_index as f32 * 64.0;
        D2D_RECT_F {
            left: Self::W_DIP - 36.0,
            top: y + 6.0,
            right: Self::W_DIP - 18.0,
            bottom: y + 24.0,
        }
    }

    pub fn notif_area_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 0.0,
            top: 165.0,
            right: Self::W_DIP,
            bottom: 332.0,
        }
    }

    pub fn cal_prev_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: Self::W_DIP - 62.0,
            top: 338.0,
            right: Self::W_DIP - 40.0,
            bottom: 356.0,
        }
    }

    pub fn cal_next_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: Self::W_DIP - 36.0,
            top: 338.0,
            right: Self::W_DIP - 14.0,
            bottom: 356.0,
        }
    }

    pub fn cal_header_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 16.0,
            top: 338.0,
            right: Self::W_DIP - 68.0,
            bottom: 356.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        audio: &AudioState,
        radios: &RadioStatus,
        hover_tile: Option<QuickTileAction>,
        notifs: &NotificationState,
        scroll_offset: usize,
        month_offset: i32,
    ) {
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg_col = ColorRgba::from_hex(&config.appearance.background_color);
            let surf_col = ColorRgba::from_hex(&config.appearance.surface_color);
            let border_col = ColorRgba::from_hex(&config.appearance.border_color);
            let accent_col = ColorRgba::from_hex(&config.appearance.accent_color);
            let hover_col = ColorRgba::from_hex(&config.appearance.hover_pill_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: Self::W_DIP - 0.5,
                    bottom: Self::H_DIP - 0.5,
                },
                radiusX: 10.0,
                radiusY: 10.0,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&rr, &b, 1.0, None);
            }

            let surf_b = self.rt.CreateSolidColorBrush(&to_d2d(surf_col), None).ok();
            let border_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(border_col), None)
                .ok();
            let hover_b = self.rt.CreateSolidColorBrush(&to_d2d(hover_col), None).ok();
            let accent_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(accent_col), None)
                .ok();
            let accent_soft_b = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: accent_col.r,
                        g: accent_col.g,
                        b: accent_col.b,
                        a: 0.22,
                    },
                    None,
                )
                .ok();
            let text_b = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None).ok();
            let muted_b = self.rt.CreateSolidColorBrush(&to_d2d(muted_col), None).ok();
            let bg_b = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None).ok();

            let now = Local::now();

            if let Some(ref tb) = text_b {
                let date_hdr = now.format("%A, %b %d").to_string();
                let hw: Vec<u16> = date_hdr.encode_utf16().collect();
                let hr = D2D_RECT_F {
                    left: 16.0,
                    top: 10.0,
                    right: 176.0,
                    bottom: 30.0,
                };
                self.rt.DrawText(
                    &hw,
                    &d2d.popover_header_format,
                    &hr,
                    tb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            if let Some(ref mb) = muted_b {
                let dw: Vec<u16> = audio.device_name.encode_utf16().collect();
                let dr = D2D_RECT_F {
                    left: 176.0,
                    top: 11.0,
                    right: Self::W_DIP - 14.0,
                    bottom: 30.0,
                };
                self.rt.DrawText(
                    &dw,
                    &d2d.popover_value_format,
                    &dr,
                    mb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let mr = Self::mute_rect();
            if let Some(ref sb) = surf_b {
                let mrr = D2D1_ROUNDED_RECT {
                    rect: mr,
                    radiusX: 6.0,
                    radiusY: 6.0,
                };
                self.rt.FillRoundedRectangle(&mrr, sb);
            }
            if let Some(ref tb) = text_b {
                let cx = (mr.left + mr.right) * 0.5;
                let cy = (mr.top + mr.bottom) * 0.5;
                let b = if audio.muted {
                    muted_b.as_ref().unwrap_or(tb)
                } else {
                    tb
                };
                let body = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 5.5,
                        top: cy - 2.8,
                        right: cx - 1.2,
                        bottom: cy + 2.8,
                    },
                    radiusX: 1.0,
                    radiusY: 1.0,
                };
                self.rt.FillRoundedRectangle(&body, b);
                let cone = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 1.8,
                        top: cy - 5.2,
                        right: cx + 1.4,
                        bottom: cy + 5.2,
                    },
                    radiusX: 1.2,
                    radiusY: 1.2,
                };
                self.rt.FillRoundedRectangle(&cone, b);
                if audio.muted {
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 3.2,
                            y: cy - 2.8,
                        },
                        D2D_POINT_2F {
                            x: cx + 7.0,
                            y: cy + 2.8,
                        },
                        b,
                        1.5,
                        &d2d.round_stroke,
                    );
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 7.0,
                            y: cy - 2.8,
                        },
                        D2D_POINT_2F {
                            x: cx + 3.2,
                            y: cy + 2.8,
                        },
                        b,
                        1.5,
                        &d2d.round_stroke,
                    );
                } else {
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 4.0,
                            y: cy - 2.4,
                        },
                        D2D_POINT_2F {
                            x: cx + 4.0,
                            y: cy + 2.4,
                        },
                        b,
                        1.4,
                        &d2d.round_stroke,
                    );
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 6.6,
                            y: cy - 4.4,
                        },
                        D2D_POINT_2F {
                            x: cx + 6.6,
                            y: cy + 4.4,
                        },
                        b,
                        1.4,
                        &d2d.round_stroke,
                    );
                }
            }

            let tr = Self::volume_track_rect();
            let cy = (tr.top + tr.bottom) * 0.5;
            let track_w = tr.right - tr.left;
            let fill_frac = if audio.muted {
                0.0
            } else {
                audio.volume.clamp(0.0, 1.0)
            };
            let fill_x = tr.left + track_w * fill_frac;

            if let Some(ref sb) = surf_b {
                let bg_bar = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: tr.left,
                        top: cy - 2.8,
                        right: tr.right,
                        bottom: cy + 2.8,
                    },
                    radiusX: 2.8,
                    radiusY: 2.8,
                };
                self.rt.FillRoundedRectangle(&bg_bar, sb);
            }
            if fill_frac > 0.01 {
                if let Some(ref ab) = accent_b {
                    let fg_bar = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: tr.left,
                            top: cy - 2.8,
                            right: fill_x.max(tr.left + 5.5),
                            bottom: cy + 2.8,
                        },
                        radiusX: 2.8,
                        radiusY: 2.8,
                    };
                    self.rt.FillRoundedRectangle(&fg_bar, ab);
                }
            }
            if let Some(ref ab) = accent_b {
                self.rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: fill_x, y: cy },
                        radiusX: 5.2,
                        radiusY: 5.2,
                    },
                    ab,
                );
            }
            if let Some(ref tb) = text_b {
                let pct = if audio.muted {
                    "Mute".to_string()
                } else {
                    format!("{}%", (audio.volume * 100.0).round() as u32)
                };
                let pw: Vec<u16> = pct.encode_utf16().collect();
                let pr = D2D_RECT_F {
                    left: tr.right + 4.0,
                    top: tr.top,
                    right: Self::W_DIP - 14.0,
                    bottom: tr.bottom,
                };
                self.rt.DrawText(
                    &pw,
                    &d2d.popover_value_format,
                    &pr,
                    tb,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            for (act, rect) in Self::quick_tile_rects() {
                let is_active = match act {
                    QuickTileAction::Wifi => radios.wifi_on == Some(true),
                    QuickTileAction::Bluetooth => radios.bluetooth_on == Some(true),
                    _ => false,
                };
                let is_hover = hover_tile == Some(act);
                let fill_b = if is_active {
                    accent_soft_b.as_ref().or(surf_b.as_ref())
                } else if is_hover {
                    hover_b.as_ref().or(surf_b.as_ref())
                } else {
                    surf_b.as_ref()
                };
                if let Some(b) = fill_b {
                    let trr = D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    self.rt.FillRoundedRectangle(&trr, b);
                    if is_active {
                        if let Some(ref ab) = accent_b {
                            self.rt.DrawRoundedRectangle(&trr, ab, 1.0, None);
                        }
                    }
                }
                let (title, sub) = match act {
                    QuickTileAction::Wifi => (
                        "Wi-Fi",
                        match radios.wifi_on {
                            Some(true) => "On · Settings",
                            Some(false) => "Off · Settings",
                            None => "Network",
                        },
                    ),
                    QuickTileAction::Bluetooth => (
                        "Bluetooth",
                        match radios.bluetooth_on {
                            Some(true) => "On · Toggle",
                            Some(false) => "Off · Toggle",
                            None => "Devices",
                        },
                    ),
                    QuickTileAction::Display => ("Display", "Monitors"),
                    QuickTileAction::Sound => ("Sound Output", "Audio devices"),
                };
                if let Some(ref tb) = text_b {
                    let tw: Vec<u16> = title.encode_utf16().collect();
                    let lr = D2D_RECT_F {
                        left: rect.left + 10.0,
                        top: rect.top + 3.0,
                        right: rect.right - 8.0,
                        bottom: rect.top + 20.0,
                    };
                    self.rt.DrawText(
                        &tw,
                        &d2d.popover_label_format,
                        &lr,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                if let Some(ref mb) = muted_b {
                    let sw: Vec<u16> = sub.encode_utf16().collect();
                    let sr = D2D_RECT_F {
                        left: rect.left + 10.0,
                        top: rect.top + 20.0,
                        right: rect.right - 8.0,
                        bottom: rect.bottom - 3.0,
                    };
                    self.rt.DrawText(
                        &sw,
                        &d2d.popover_sub_format,
                        &sr,
                        if is_active {
                            accent_b.as_ref().unwrap_or(mb)
                        } else {
                            mb
                        },
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }

            if let Some(ref bb) = border_b {
                self.rt.DrawLine(
                    D2D_POINT_2F { x: 14.0, y: 164.0 },
                    D2D_POINT_2F {
                        x: Self::W_DIP - 14.0,
                        y: 164.0,
                    },
                    bb,
                    1.0,
                    None,
                );
            }

            if let Some(ref tb) = text_b {
                let nh = if notifs.items.is_empty() {
                    "Notifications".to_string()
                } else {
                    format!("Notifications ({})", notifs.items.len())
                };
                let nw: Vec<u16> = nh.encode_utf16().collect();
                let nr = D2D_RECT_F {
                    left: 16.0,
                    top: 171.0,
                    right: Self::W_DIP - 92.0,
                    bottom: 193.0,
                };
                self.rt.DrawText(
                    &nw,
                    &d2d.popover_label_format,
                    &nr,
                    tb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let act_r = Self::clear_or_action_rect();
            if let Some(ref sb) = surf_b {
                let arr = D2D1_ROUNDED_RECT {
                    rect: act_r,
                    radiusX: 6.0,
                    radiusY: 6.0,
                };
                self.rt.FillRoundedRectangle(&arr, sb);
            }
            if let Some(ref tb) = text_b {
                let lbl = if notifs.access_allowed && !notifs.items.is_empty() {
                    "Clear all"
                } else {
                    "Action Ctr"
                };
                let lw: Vec<u16> = lbl.encode_utf16().collect();
                self.rt.DrawText(
                    &lw,
                    &d2d.tray_footer_format,
                    &act_r,
                    tb,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            if !notifs.access_allowed {
                if let Some(ref mb) = muted_b {
                    let msg: Vec<u16> = "Enable Notification access to view alerts here"
                        .encode_utf16()
                        .collect();
                    let mr = D2D_RECT_F {
                        left: 22.0,
                        top: 222.0,
                        right: Self::W_DIP - 22.0,
                        bottom: 256.0,
                    };
                    self.rt.DrawText(
                        &msg,
                        &d2d.tray_footer_format,
                        &mr,
                        mb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                let gr = Self::grant_access_rect();
                if let Some(ref sb) = surf_b {
                    let grr = D2D1_ROUNDED_RECT {
                        rect: gr,
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    self.rt.FillRoundedRectangle(&grr, sb);
                }
                if let Some(ref tb) = text_b {
                    let gw: Vec<u16> = "Notification Settings".encode_utf16().collect();
                    self.rt.DrawText(
                        &gw,
                        &d2d.tray_footer_format,
                        &gr,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            } else if notifs.items.is_empty() {
                if let Some(ref mb) = muted_b {
                    let msg: Vec<u16> = "No new notifications".encode_utf16().collect();
                    let mr = D2D_RECT_F {
                        left: 16.0,
                        top: 244.0,
                        right: Self::W_DIP - 16.0,
                        bottom: 278.0,
                    };
                    self.rt.DrawText(
                        &msg,
                        &d2d.tray_footer_format,
                        &mr,
                        mb,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            } else {
                let max_scroll = notifs.items.len().saturating_sub(Self::VISIBLE_CARDS);
                let eff_scroll = scroll_offset.min(max_scroll);
                for (i, item) in notifs
                    .items
                    .iter()
                    .skip(eff_scroll)
                    .take(Self::VISIBLE_CARDS)
                    .enumerate()
                {
                    let y = 200.0 + i as f32 * 64.0;
                    let card = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: 14.0,
                            top: y,
                            right: Self::W_DIP - 14.0,
                            bottom: y + 57.0,
                        },
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    if let Some(ref sb) = surf_b {
                        self.rt.FillRoundedRectangle(&card, sb);
                    }
                    if let Some(ref tb) = text_b {
                        let top_line = format!("{} · {}", item.app_name, item.title);
                        let tw: Vec<u16> = top_line.encode_utf16().collect();
                        let tr = D2D_RECT_F {
                            left: 22.0,
                            top: y + 5.0,
                            right: Self::W_DIP - 40.0,
                            bottom: y + 21.0,
                        };
                        self.rt.DrawText(
                            &tw,
                            &d2d.popover_label_format,
                            &tr,
                            tb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                    if let Some(ref mb) = muted_b {
                        let bw: Vec<u16> = item.body.encode_utf16().collect();
                        let br = D2D_RECT_F {
                            left: 22.0,
                            top: y + 23.0,
                            right: Self::W_DIP - 22.0,
                            bottom: y + 53.0,
                        };
                        self.rt.DrawText(
                            &bw,
                            &d2d.popover_sub_format,
                            &br,
                            mb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                        let xr = Self::dismiss_button_rect(i);
                        let cx = (xr.left + xr.right) * 0.5;
                        let cy = (xr.top + xr.bottom) * 0.5;
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx - 3.5,
                                y: cy - 3.5,
                            },
                            D2D_POINT_2F {
                                x: cx + 3.5,
                                y: cy + 3.5,
                            },
                            mb,
                            1.4,
                            &d2d.round_stroke,
                        );
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx + 3.5,
                                y: cy - 3.5,
                            },
                            D2D_POINT_2F {
                                x: cx - 3.5,
                                y: cy + 3.5,
                            },
                            mb,
                            1.4,
                            &d2d.round_stroke,
                        );
                    }
                }
                if notifs.items.len() > Self::VISIBLE_CARDS {
                    let track_top = 202.0f32;
                    let track_h = 118.0f32;
                    let thumb_h = ((Self::VISIBLE_CARDS as f32 / notifs.items.len() as f32)
                        * track_h)
                        .clamp(20.0, track_h);
                    let frac = (eff_scroll as f32 / max_scroll.max(1) as f32).clamp(0.0, 1.0);
                    let thumb_y = track_top + (track_h - thumb_h) * frac;
                    if let Some(ref bb) = border_b {
                        let sb = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: Self::W_DIP - 7.0,
                                top: thumb_y,
                                right: Self::W_DIP - 4.0,
                                bottom: thumb_y + thumb_h,
                            },
                            radiusX: 1.5,
                            radiusY: 1.5,
                        };
                        self.rt.FillRoundedRectangle(&sb, bb);
                    }
                }
            }

            if let Some(ref bb) = border_b {
                self.rt.DrawLine(
                    D2D_POINT_2F { x: 14.0, y: 330.0 },
                    D2D_POINT_2F {
                        x: Self::W_DIP - 14.0,
                        y: 330.0,
                    },
                    bb,
                    1.0,
                    None,
                );
            }

            let cur_total_months = now.year() * 12 + (now.month() as i32 - 1) + month_offset;
            let year = cur_total_months.div_euclid(12);
            let month = (cur_total_months.rem_euclid(12) + 1) as u32;
            let is_current_month = year == now.year() && month == now.month();
            let today = now.day();

            let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(now.date_naive());
            let month_title = first.format("%B %Y").to_string();

            if let Some(ref tb) = text_b {
                let mw: Vec<u16> = month_title.encode_utf16().collect();
                self.rt.DrawText(
                    &mw,
                    &d2d.popover_label_format,
                    &Self::cal_header_rect(),
                    tb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            for (rect, is_next) in [
                (Self::cal_prev_rect(), false),
                (Self::cal_next_rect(), true),
            ] {
                if let Some(ref sb) = surf_b {
                    let br = D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: 5.0,
                        radiusY: 5.0,
                    };
                    self.rt.FillRoundedRectangle(&br, sb);
                }
                if let Some(ref tb) = text_b {
                    let cx = (rect.left + rect.right) * 0.5;
                    let cy = (rect.top + rect.bottom) * 0.5;
                    let dx = if is_next { 2.0 } else { -2.0 };
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx - dx,
                            y: cy - 3.2,
                        },
                        D2D_POINT_2F { x: cx + dx, y: cy },
                        tb,
                        1.5,
                        &d2d.round_stroke,
                    );
                    self.rt.DrawLine(
                        D2D_POINT_2F { x: cx + dx, y: cy },
                        D2D_POINT_2F {
                            x: cx - dx,
                            y: cy + 3.2,
                        },
                        tb,
                        1.5,
                        &d2d.round_stroke,
                    );
                }
            }

            let start_wd = first.weekday().num_days_from_sunday() as usize;
            let next_month_first = if month == 12 {
                NaiveDate::from_ymd_opt(year + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(year, month + 1, 1)
            }
            .unwrap_or(first);
            let days_in_month = (next_month_first - first).num_days().max(28) as u32;

            let col_w = (Self::W_DIP - 28.0) / 7.0;
            let days_hdr = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
            for (c, lbl) in days_hdr.iter().enumerate() {
                if let Some(ref mb) = muted_b {
                    let lw: Vec<u16> = lbl.encode_utf16().collect();
                    let r = D2D_RECT_F {
                        left: 14.0 + c as f32 * col_w,
                        top: 360.0,
                        right: 14.0 + (c + 1) as f32 * col_w,
                        bottom: 376.0,
                    };
                    self.rt.DrawText(
                        &lw,
                        &d2d.tray_footer_format,
                        &r,
                        mb,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }

            for day in 1..=days_in_month {
                let slot = start_wd + (day as usize - 1);
                let col = slot % 7;
                let row = slot / 7;
                if row >= 6 {
                    break;
                }
                let x = 14.0 + col as f32 * col_w;
                let y = 378.0 + row as f32 * 19.5;
                let r = D2D_RECT_F {
                    left: x + 7.0,
                    top: y,
                    right: x + col_w - 7.0,
                    bottom: y + 18.0,
                };
                if is_current_month && day == today {
                    if let Some(ref ab) = accent_b {
                        let trr = D2D1_ROUNDED_RECT {
                            rect: r,
                            radiusX: 5.0,
                            radiusY: 5.0,
                        };
                        self.rt.FillRoundedRectangle(&trr, ab);
                    }
                    if let Some(ref b) = bg_b {
                        let ds = format!("{day}");
                        let dw: Vec<u16> = ds.encode_utf16().collect();
                        self.rt.DrawText(
                            &dw,
                            &d2d.tray_footer_format,
                            &r,
                            b,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                } else if let Some(ref tb) = text_b {
                    let ds = format!("{day}");
                    let dw: Vec<u16> = ds.encode_utf16().collect();
                    self.rt.DrawText(
                        &dw,
                        &d2d.tray_footer_format,
                        &r,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCardHover {
    None,
    Prev,
    PlayPause,
    Next,
}

pub struct MediaCardSurface {
    rt: ID2D1HwndRenderTarget,
    cover_cache_key: String,
    cover_bmp: Option<ID2D1Bitmap>,
}

impl MediaCardSurface {
    pub const W_DIP: f32 = 316.0;
    pub const H_DIP: f32 = 178.0;

    pub fn new(
        d2d: &D2DContext,
        hwnd: HWND,
        w_px: u32,
        h_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        let rt = create_software_rt(d2d, hwnd, w_px, h_px, dpi)?;
        Ok(Self {
            rt,
            cover_cache_key: String::new(),
            cover_bmp: None,
        })
    }

    pub fn resize(&mut self, w_px: u32, h_px: u32, dpi: u32) {
        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
            let _ = self.rt.Resize(&D2D_SIZE_U {
                width: w_px.max(1),
                height: h_px.max(1),
            });
        }
    }

    pub fn timeline_rect() -> D2D_RECT_F {
        D2D_RECT_F {
            left: 16.0,
            top: 102.0,
            right: Self::W_DIP - 16.0,
            bottom: 120.0,
        }
    }

    pub fn transport_rects() -> (D2D_RECT_F, D2D_RECT_F, D2D_RECT_F) {
        let cx = Self::W_DIP * 0.5;
        let y0 = 134.0;
        let y1 = 166.0;
        (
            D2D_RECT_F {
                left: cx - 64.0,
                top: y0,
                right: cx - 28.0,
                bottom: y1,
            },
            D2D_RECT_F {
                left: cx - 18.0,
                top: y0 - 2.0,
                right: cx + 18.0,
                bottom: y1 + 2.0,
            },
            D2D_RECT_F {
                left: cx + 28.0,
                top: y0,
                right: cx + 64.0,
                bottom: y1,
            },
        )
    }

    fn ensure_cover(&mut self, media: &MediaState) -> Option<ID2D1Bitmap> {
        if self.cover_cache_key == media.cover_key {
            return self.cover_bmp.clone();
        }
        self.cover_cache_key = media.cover_key.clone();
        self.cover_bmp = media.cover_art.as_ref().and_then(|bmp| unsafe {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            self.rt
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: bmp.width,
                        height: bmp.height,
                    },
                    Some(bmp.bgra.as_ptr() as *const c_void),
                    bmp.width * 4,
                    &props,
                )
                .ok()
        });
        self.cover_bmp.clone()
    }

    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        media: &MediaState,
        hover: MediaCardHover,
    ) {
        let cover = self.ensure_cover(media);
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg_col = ColorRgba::from_hex(&config.appearance.background_color);
            let surf_col = ColorRgba::from_hex(&config.appearance.surface_color);
            let border_col = ColorRgba::from_hex(&config.appearance.border_color);
            let accent_col = ColorRgba::from_hex(&config.appearance.accent_color);
            let hover_col = ColorRgba::from_hex(&config.appearance.hover_pill_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: Self::W_DIP - 0.5,
                    bottom: Self::H_DIP - 0.5,
                },
                radiusX: 10.0,
                radiusY: 10.0,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&rr, &b, 1.0, None);
            }

            let surf_b = self.rt.CreateSolidColorBrush(&to_d2d(surf_col), None).ok();
            let border_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(border_col), None)
                .ok();
            let hover_b = self.rt.CreateSolidColorBrush(&to_d2d(hover_col), None).ok();
            let accent_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(accent_col), None)
                .ok();
            let text_b = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None).ok();
            let muted_b = self.rt.CreateSolidColorBrush(&to_d2d(muted_col), None).ok();
            let bg_b = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None).ok();

            let art_r = D2D_RECT_F {
                left: 16.0,
                top: 16.0,
                right: 92.0,
                bottom: 92.0,
            };
            if let Some(ref bmp) = cover {
                draw_rounded_bitmap(&self.rt, &d2d.factory, bmp, art_r, 8.0);
                if let Some(ref bb) = border_b {
                    let frame = D2D1_ROUNDED_RECT {
                        rect: art_r,
                        radiusX: 8.0,
                        radiusY: 8.0,
                    };
                    self.rt.DrawRoundedRectangle(&frame, bb, 1.0, None);
                }
            } else {
                if let Some(ref sb) = surf_b {
                    let frame = D2D1_ROUNDED_RECT {
                        rect: art_r,
                        radiusX: 8.0,
                        radiusY: 8.0,
                    };
                    self.rt.FillRoundedRectangle(&frame, sb);
                }
                if let Some(ref ab) = accent_b {
                    draw_music_icon(
                        &self.rt,
                        (art_r.left + art_r.right) * 0.5,
                        (art_r.top + art_r.bottom) * 0.5,
                        &d2d.round_stroke,
                        ab,
                    );
                }
            }

            let tx = 104.0;
            let tr_right = Self::W_DIP - 16.0;

            if let Some(ref ab) = accent_b {
                let src = if media.source_app.is_empty() {
                    "NOW PLAYING".to_string()
                } else {
                    media.source_app.to_uppercase()
                };
                let sw: Vec<u16> = src.encode_utf16().collect();
                let sr = D2D_RECT_F {
                    left: tx,
                    top: 18.0,
                    right: tr_right,
                    bottom: 34.0,
                };
                self.rt.DrawText(
                    &sw,
                    &d2d.popover_sub_format,
                    &sr,
                    ab,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            if let Some(ref tb) = text_b {
                let title = if media.title.is_empty() {
                    "Nothing playing".to_string()
                } else {
                    media.title.clone()
                };
                let tw: Vec<u16> = title.encode_utf16().collect();
                let tr = D2D_RECT_F {
                    left: tx,
                    top: 36.0,
                    right: tr_right,
                    bottom: 58.0,
                };
                self.rt.DrawText(
                    &tw,
                    &d2d.popover_header_format,
                    &tr,
                    tb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            if let Some(ref mb) = muted_b {
                let sub = match (media.artist.is_empty(), media.album.is_empty()) {
                    (false, false) => format!("{} · {}", media.artist, media.album),
                    (false, true) => media.artist.clone(),
                    (true, false) => media.album.clone(),
                    (true, true) => {
                        if media.is_playing {
                            "Playing".into()
                        } else {
                            "Paused".into()
                        }
                    }
                };
                let sw: Vec<u16> = sub.encode_utf16().collect();
                let sr = D2D_RECT_F {
                    left: tx,
                    top: 59.0,
                    right: tr_right,
                    bottom: 88.0,
                };
                self.rt.DrawText(
                    &sw,
                    &d2d.popover_sub_format,
                    &sr,
                    mb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let tl = Self::timeline_rect();
            let cy = tl.top + 6.0;
            let bar_w = tl.right - tl.left;
            let frac = media.progress_fraction();
            let fill_x = tl.left + bar_w * frac;

            if let Some(ref sb) = surf_b {
                let bg_bar = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: tl.left,
                        top: cy - 2.5,
                        right: tl.right,
                        bottom: cy + 2.5,
                    },
                    radiusX: 2.5,
                    radiusY: 2.5,
                };
                self.rt.FillRoundedRectangle(&bg_bar, sb);
            }
            if frac > 0.005 {
                if let Some(ref ab) = accent_b {
                    let fg_bar = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: tl.left,
                            top: cy - 2.5,
                            right: fill_x.max(tl.left + 5.0),
                            bottom: cy + 2.5,
                        },
                        radiusX: 2.5,
                        radiusY: 2.5,
                    };
                    self.rt.FillRoundedRectangle(&fg_bar, ab);
                }
            }
            if media.can_seek {
                if let Some(ref ab) = accent_b {
                    self.rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: fill_x, y: cy },
                            radiusX: 4.2,
                            radiusY: 4.2,
                        },
                        ab,
                    );
                }
            }

            if let Some(ref mb) = muted_b {
                let left_s = format_mm_ss(media.estimated_position_secs());
                let right_s = if media.duration_secs > 0.5 {
                    format_mm_ss(media.duration_secs)
                } else {
                    "--:--".into()
                };
                let lw: Vec<u16> = left_s.encode_utf16().collect();
                let rw: Vec<u16> = right_s.encode_utf16().collect();
                let lr = D2D_RECT_F {
                    left: tl.left,
                    top: cy + 6.0,
                    right: tl.left + 56.0,
                    bottom: cy + 20.0,
                };
                let rr_t = D2D_RECT_F {
                    left: tl.right - 56.0,
                    top: cy + 6.0,
                    right: tl.right,
                    bottom: cy + 20.0,
                };
                self.rt.DrawText(
                    &lw,
                    &d2d.popover_sub_format,
                    &lr,
                    mb,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                self.rt.DrawText(
                    &rw,
                    &d2d.popover_value_format,
                    &rr_t,
                    mb,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let (prev_r, play_r, next_r) = Self::transport_rects();

            if hover == MediaCardHover::Prev {
                if let Some(ref hb) = hover_b {
                    let hrr = D2D1_ROUNDED_RECT {
                        rect: prev_r,
                        radiusX: 8.0,
                        radiusY: 8.0,
                    };
                    self.rt.FillRoundedRectangle(&hrr, hb);
                }
            }
            if hover == MediaCardHover::Next {
                if let Some(ref hb) = hover_b {
                    let hrr = D2D1_ROUNDED_RECT {
                        rect: next_r,
                        radiusX: 8.0,
                        radiusY: 8.0,
                    };
                    self.rt.FillRoundedRectangle(&hrr, hb);
                }
            }

            let play_cx = (play_r.left + play_r.right) * 0.5;
            let play_cy = (play_r.top + play_r.bottom) * 0.5;
            if let Some(ref ab) = accent_b {
                self.rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: play_cx,
                            y: play_cy,
                        },
                        radiusX: 16.5,
                        radiusY: 16.5,
                    },
                    ab,
                );
            }

            if let Some(ref tb) = text_b {
                draw_prev_icon(
                    &self.rt,
                    &d2d.factory,
                    (prev_r.left + prev_r.right) * 0.5,
                    (prev_r.top + prev_r.bottom) * 0.5,
                    tb,
                );
                let play_fg = bg_b.as_ref().unwrap_or(tb);
                if media.is_playing {
                    draw_pause_icon(&self.rt, play_cx, play_cy, play_fg);
                } else {
                    draw_play_icon(&self.rt, &d2d.factory, play_cx + 1.0, play_cy, play_fg);
                }
                draw_next_icon(
                    &self.rt,
                    &d2d.factory,
                    (next_r.left + next_r.right) * 0.5,
                    (next_r.top + next_r.bottom) * 0.5,
                    tb,
                );
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

pub struct TooltipSurface {
    rt: ID2D1HwndRenderTarget,
}

impl TooltipSurface {
    pub const H_DIP: f32 = 26.0;

    pub fn new(
        d2d: &D2DContext,
        hwnd: HWND,
        w_px: u32,
        h_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        let rt = create_software_rt(d2d, hwnd, w_px, h_px, dpi)?;
        Ok(Self { rt })
    }

    pub fn compute_width_dip(text: &str) -> f32 {
        let chars = text.chars().count().min(34) as f32;
        (chars * 6.8 + 20.0).clamp(54.0, 250.0)
    }

    pub fn resize(&mut self, w_px: u32, h_px: u32, dpi: u32) {
        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
            let _ = self.rt.Resize(&D2D_SIZE_U {
                width: w_px.max(1),
                height: h_px.max(1),
            });
        }
    }

    pub fn render(&mut self, d2d: &D2DContext, config: &Config, text: &str, w_dip: f32) {
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg_col = ColorRgba::from_hex(&config.appearance.background_color);
            let border_col = ColorRgba::from_hex(&config.appearance.border_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: w_dip - 0.5,
                    bottom: Self::H_DIP - 0.5,
                },
                radiusX: 7.0,
                radiusY: 7.0,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&rr, &b, 1.0, None);
            }
            if let Ok(tb) = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None) {
                let lbl = if text.chars().count() > 34 {
                    format!("{}…", text.chars().take(33).collect::<String>())
                } else {
                    text.to_string()
                };
                let tw: Vec<u16> = lbl.encode_utf16().collect();
                let tr = D2D_RECT_F {
                    left: 8.0,
                    top: 0.0,
                    right: w_dip - 8.0,
                    bottom: Self::H_DIP,
                };
                self.rt.DrawText(
                    &tw,
                    &d2d.tray_footer_format,
                    &tr,
                    &tb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}
