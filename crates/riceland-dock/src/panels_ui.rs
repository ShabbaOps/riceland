use std::collections::HashMap;
use std::ffi::c_void;

use riceland_core::{ColorRgba, Config};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1HwndRenderTarget, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::icons::{IconBitmap, IconCache};
use crate::media::{format_mm_ss, MediaState};
use crate::renderer::{
    create_software_rt, draw_music_icon, draw_next_icon, draw_pause_icon, draw_play_icon,
    draw_prev_icon, draw_rounded_bitmap, D2DContext,
};
use crate::start_menu::{PowerAction, StartAppEntry, StartEntryKind};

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

pub struct StartMenuCellLayout {
    pub app_index: usize,
    pub rect: D2D_RECT_F,
}

pub struct StartMenuVisibleLayout {
    pub cells: Vec<StartMenuCellLayout>,
    pub divider_y: Option<f32>,
    pub total_rows: usize,
    pub visible_rows: usize,
}

pub struct StartMenuSurface {
    rt: ID2D1HwndRenderTarget,
    bitmaps: HashMap<String, ID2D1Bitmap>,
}

#[allow(dead_code)]
impl StartMenuSurface {
    pub const W_DIP: f32 = 440.0;
    pub const H_DIP: f32 = 416.0;
    pub const GRID_COLS: usize = 4;
    pub const GRID_ROWS: usize = 3;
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

    pub fn is_app_pinned(app: &StartAppEntry, pinned_apps: &[String]) -> bool {
        pinned_apps
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&app.lnk_path) || p.eq_ignore_ascii_case(&app.name))
    }

    pub fn compute_visible_layout(
        all_filtered: &[&StartAppEntry],
        pinned_apps: &[String],
        is_search: bool,
        scroll_offset: usize,
    ) -> StartMenuVisibleLayout {
        if is_search {
            let total_rows = all_filtered.len();
            let visible_rows = Self::LIST_MAX;
            let max_scroll = total_rows.saturating_sub(visible_rows);
            let eff_scroll = scroll_offset.min(max_scroll);
            let has_scroll = total_rows > visible_rows;
            let right_edge = if has_scroll {
                Self::W_DIP - 18.0
            } else {
                Self::W_DIP - 14.0
            };
            let mut cells = Vec::new();
            for (vis_i, abs_idx) in (eff_scroll..total_rows).take(visible_rows).enumerate() {
                let row_h = 38.0;
                let y = 62.0 + vis_i as f32 * (row_h + 2.0);
                cells.push(StartMenuCellLayout {
                    app_index: abs_idx,
                    rect: D2D_RECT_F {
                        left: 14.0,
                        top: y,
                        right: right_edge,
                        bottom: y + row_h,
                    },
                });
            }
            return StartMenuVisibleLayout {
                cells,
                divider_y: None,
                total_rows,
                visible_rows,
            };
        }

        let pinned_count = all_filtered
            .iter()
            .take_while(|a| Self::is_app_pinned(a, pinned_apps))
            .count();
        let unpinned_count = all_filtered.len().saturating_sub(pinned_count);
        let pinned_rows = pinned_count.div_ceil(Self::GRID_COLS);
        let unpinned_rows = unpinned_count.div_ceil(Self::GRID_COLS);
        let total_rows = pinned_rows + unpinned_rows;
        let visible_rows = Self::GRID_ROWS;
        let max_scroll = total_rows.saturating_sub(visible_rows);
        let eff_scroll = scroll_offset.min(max_scroll);

        let cell_w = 96.0;
        let cell_h = 84.0;
        let gap_x = 8.0;
        let gap_y = 6.0;
        let divider_extra = 14.0;
        let show_divider = pinned_count > 0 && unpinned_count > 0;
        let has_scroll = total_rows > visible_rows;
        let grid_w = Self::GRID_COLS as f32 * cell_w + (Self::GRID_COLS - 1) as f32 * gap_x;
        let left_margin = if has_scroll {
            14.0
        } else {
            ((Self::W_DIP - grid_w) * 0.5).max(14.0)
        };

        let mut cells = Vec::new();
        let mut divider_y = None;
        let mut cur_y = 62.0f32;
        let viewport_bottom = Self::H_DIP - 64.0;

        for row in eff_scroll..total_rows {
            if show_divider && row == pinned_rows && row > eff_scroll {
                divider_y = Some(cur_y + 4.0);
                cur_y += divider_extra;
            }
            if cur_y + cell_h > viewport_bottom + 4.0 {
                break;
            }
            if row < pinned_rows {
                let row_start = row * Self::GRID_COLS;
                let row_end = (row_start + Self::GRID_COLS).min(pinned_count);
                for (col, abs_idx) in (row_start..row_end).enumerate() {
                    let x = left_margin + col as f32 * (cell_w + gap_x);
                    cells.push(StartMenuCellLayout {
                        app_index: abs_idx,
                        rect: D2D_RECT_F {
                            left: x,
                            top: cur_y,
                            right: x + cell_w,
                            bottom: cur_y + cell_h,
                        },
                    });
                }
            } else {
                let u_row = row - pinned_rows;
                let row_start = pinned_count + u_row * Self::GRID_COLS;
                let row_end = (row_start + Self::GRID_COLS).min(all_filtered.len());
                for (col, abs_idx) in (row_start..row_end).enumerate() {
                    let x = left_margin + col as f32 * (cell_w + gap_x);
                    cells.push(StartMenuCellLayout {
                        app_index: abs_idx,
                        rect: D2D_RECT_F {
                            left: x,
                            top: cur_y,
                            right: x + cell_w,
                            bottom: cur_y + cell_h,
                        },
                    });
                }
            }
            cur_y += cell_h + gap_y;
        }

        StartMenuVisibleLayout {
            cells,
            divider_y,
            total_rows,
            visible_rows,
        }
    }

    pub fn power_button_rects() -> [(PowerAction, D2D_RECT_F); 2] {
        let y0 = Self::H_DIP - 46.0;
        let y1 = Self::H_DIP - 14.0;
        [
            (
                PowerAction::Settings,
                D2D_RECT_F {
                    left: 14.0,
                    top: y0,
                    right: 102.0,
                    bottom: y1,
                },
            ),
            (
                PowerAction::PowerMenu,
                D2D_RECT_F {
                    left: Self::W_DIP - 48.0,
                    top: y0,
                    right: Self::W_DIP - 14.0,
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
        let vis_layout = Self::compute_visible_layout(
            all_filtered,
            &config.start_menu.pinned_apps,
            is_search,
            scroll_offset,
        );

        let mut icons: Vec<Option<ID2D1Bitmap>> = Vec::with_capacity(vis_layout.cells.len());
        for cell in &vis_layout.cells {
            if let Some(app) = all_filtered.get(cell.app_index) {
                if app.kind == StartEntryKind::WindowsSetting {
                    icons.push(None);
                } else {
                    let bmp = icon_cache.get_for_path(&app.lnk_path);
                    let key = app.lnk_path.to_lowercase();
                    icons.push(upload_bitmap(&self.rt, &mut self.bitmaps, &key, &bmp));
                }
            } else {
                icons.push(None);
            }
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

            if vis_layout.cells.is_empty() {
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
                if let Some(div_y) = vis_layout.divider_y {
                    if let Some(ref bb) = border_b {
                        self.rt.DrawLine(
                            D2D_POINT_2F { x: 24.0, y: div_y },
                            D2D_POINT_2F {
                                x: Self::W_DIP - 24.0,
                                y: div_y,
                            },
                            bb,
                            1.0,
                            None,
                        );
                    }
                }
                for (i, cell) in vis_layout.cells.iter().enumerate() {
                    let Some(app) = all_filtered.get(cell.app_index) else {
                        continue;
                    };
                    let cr = cell.rect;
                    if cell.app_index == selected_index {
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
                for (i, cell) in vis_layout.cells.iter().enumerate() {
                    let Some(app) = all_filtered.get(cell.app_index) else {
                        continue;
                    };
                    let rr_box = cell.rect;
                    if cell.app_index == selected_index {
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
                    } else if app.kind == StartEntryKind::WindowsSetting {
                        let gcx = (icon_r.left + icon_r.right) * 0.5;
                        let gcy = (icon_r.top + icon_r.bottom) * 0.5;
                        if let Some(ref ab) = accent_b {
                            draw_gear_glyph(&self.rt, gcx, gcy, 6.2, ab, &d2d.round_stroke);
                        }
                    }
                    let right_edge = if let Some(ref sub) = app.subtitle {
                        if let Some(ref mb) = muted_b {
                            let sw: Vec<u16> = sub.encode_utf16().collect();
                            let sr = D2D_RECT_F {
                                left: rr_box.right - 122.0,
                                top: rr_box.top,
                                right: rr_box.right - 10.0,
                                bottom: rr_box.bottom,
                            };
                            self.rt.DrawText(
                                &sw,
                                &d2d.popover_value_format,
                                &sr,
                                mb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                        rr_box.right - 126.0
                    } else {
                        rr_box.right - 12.0
                    };
                    if let Some(ref tb) = text_b {
                        let lw: Vec<u16> = app.name.encode_utf16().collect();
                        let lr = D2D_RECT_F {
                            left: rr_box.left + 44.0,
                            top: rr_box.top,
                            right: right_edge,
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

            let total_rows = vis_layout.total_rows;
            let visible_rows = vis_layout.visible_rows;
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

            for (act, rect) in Self::power_button_rects() {
                let is_hover = hover_power == Some(act) || confirm_power == Some(act);
                let bg_b = if is_hover {
                    hover_b.as_ref().or(surf_b.as_ref())
                } else {
                    surf_b.as_ref()
                };
                if let Some(b) = bg_b {
                    let brr = D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    self.rt.FillRoundedRectangle(&brr, b);
                }
                if let Some(ref tb) = text_b {
                    match act {
                        PowerAction::Settings => {
                            let cy = (rect.top + rect.bottom) * 0.5;
                            draw_gear_glyph(
                                &self.rt,
                                rect.left + 16.0,
                                cy,
                                4.6,
                                tb,
                                &d2d.round_stroke,
                            );
                            let lw: Vec<u16> = "Settings".encode_utf16().collect();
                            let lr = D2D_RECT_F {
                                left: rect.left + 26.0,
                                top: rect.top,
                                right: rect.right - 6.0,
                                bottom: rect.bottom,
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
                        PowerAction::PowerMenu => {
                            let cx = (rect.left + rect.right) * 0.5;
                            let cy = (rect.top + rect.bottom) * 0.5;
                            draw_power_glyph(&self.rt, &d2d.factory, cx, cy, tb, &d2d.round_stroke);
                        }
                        _ => {}
                    }
                }
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

pub(crate) unsafe fn draw_power_glyph(
    rt: &ID2D1HwndRenderTarget,
    factory: &windows::Win32::Graphics::Direct2D::ID2D1Factory,
    cx: f32,
    cy: f32,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    stroke: &windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle,
) {
    if let Ok(geom) = factory.CreatePathGeometry() {
        if let Ok(sink) = geom.Open() {
            let r = 5.2f32;
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: cx + 3.1,
                    y: cy - 4.1,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F {
                    x: cx - 3.1,
                    y: cy - 4.1,
                },
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_LARGE,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            rt.DrawGeometry(&geom, brush, 1.55, stroke);
        }
    }
    rt.DrawLine(
        D2D_POINT_2F { x: cx, y: cy - 6.2 },
        D2D_POINT_2F { x: cx, y: cy - 0.8 },
        brush,
        1.65,
        stroke,
    );
}

pub(crate) unsafe fn draw_gear_glyph(
    rt: &ID2D1HwndRenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    stroke: &windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle,
) {
    rt.DrawEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: radius * 0.52,
            radiusY: radius * 0.52,
        },
        brush,
        1.35,
        None,
    );
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let (s, c) = ang.sin_cos();
        rt.DrawLine(
            D2D_POINT_2F {
                x: cx + c * (radius * 0.72),
                y: cy + s * (radius * 0.72),
            },
            D2D_POINT_2F {
                x: cx + c * (radius * 1.12),
                y: cy + s * (radius * 1.12),
            },
            brush,
            1.45,
            stroke,
        );
    }
}

pub(crate) unsafe fn draw_sun_glyph(
    rt: &ID2D1HwndRenderTarget,
    cx: f32,
    cy: f32,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    stroke: &windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle,
) {
    rt.DrawEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: 3.1,
            radiusY: 3.1,
        },
        brush,
        1.4,
        None,
    );
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let (s, c) = ang.sin_cos();
        rt.DrawLine(
            D2D_POINT_2F {
                x: cx + c * 4.8,
                y: cy + s * 4.8,
            },
            D2D_POINT_2F {
                x: cx + c * 6.5,
                y: cy + s * 6.5,
            },
            brush,
            1.35,
            stroke,
        );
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
                    (false, false) => format!("{} Â· {}", media.artist, media.album),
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
