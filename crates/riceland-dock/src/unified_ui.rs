use std::collections::HashMap;

use chrono::{Datelike, Local, NaiveDate};
use riceland_core::{ColorRgba, Config, PanelBlock, PanelLayoutMode};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;

use crate::control_center::{
    built_in_tile_label, tile_is_active, AudioOutputDevice, AudioState, SystemControlStatus,
};
use crate::notifications::NotificationState;
use crate::renderer::{create_software_rt, D2DContext};

fn to_d2d(c: ColorRgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

#[derive(Debug, Clone)]
pub struct QuickTileEntry {
    pub id: String,
    pub label: String,
    pub is_custom: bool,
    pub rect: D2D_RECT_F,
}

#[derive(Debug, Clone)]
pub struct UnifiedLayout {
    pub width_dip: f32,
    pub height_dip: f32,
    pub controls_rect: Option<D2D_RECT_F>,
    pub notifications_rect: Option<D2D_RECT_F>,
    pub calendar_rect: Option<D2D_RECT_F>,
    pub mute_rect: Option<D2D_RECT_F>,
    pub volume_track_rect: Option<D2D_RECT_F>,
    pub volume_row_rect: Option<D2D_RECT_F>,
    pub audio_picker_btn_rect: Option<D2D_RECT_F>,
    pub audio_list_area: Option<D2D_RECT_F>,
    pub visible_audio_devices: usize,
    pub audio_device_rects: Vec<(String, String, bool, D2D_RECT_F)>,
    pub tiles: Vec<QuickTileEntry>,
    pub clear_all_rect: Option<D2D_RECT_F>,
    pub silent_btn_rect: Option<D2D_RECT_F>,
    pub grant_access_rect: Option<D2D_RECT_F>,
    pub visible_notif_cards: usize,
    pub dismiss_rects: Vec<D2D_RECT_F>,
    pub cal_header_rect: Option<D2D_RECT_F>,
    pub cal_prev_rect: Option<D2D_RECT_F>,
    pub cal_next_rect: Option<D2D_RECT_F>,
}

fn collect_configured_tiles(config: &Config) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for id in &config.control_center.enabled_tiles {
        out.push((id.clone(), built_in_tile_label(id).to_string(), false));
    }
    for custom in &config.control_center.custom_toggles {
        if !custom.label.trim().is_empty() && !custom.command.trim().is_empty() {
            out.push((custom.id.clone(), custom.label.clone(), true));
        }
    }
    if out.is_empty() {
        out.push(("wifi".into(), "Wi-Fi".into(), false));
        out.push(("bluetooth".into(), "Bluetooth".into(), false));
    }
    out
}

fn preferred_block_height(block: PanelBlock, tile_count: usize, audio_picker_open: bool) -> f32 {
    match block {
        PanelBlock::Controls => {
            if audio_picker_open {
                232.0
            } else {
                let cols = if tile_count > 6 { 3 } else { 2 };
                let rows = tile_count.div_ceil(cols).clamp(1, 4);
                let tile_h = if cols == 3 { 36.0 } else { 40.0 };
                let tiles_h = rows as f32 * tile_h + (rows.saturating_sub(1)) as f32 * 7.0;
                (82.0 + tiles_h + 12.0).clamp(166.0, 276.0)
            }
        }
        PanelBlock::Notifications => 176.0,
        PanelBlock::Calendar => 196.0,
    }
}

pub fn compute_unified_layout(
    config: &Config,
    audio_devices: &[AudioOutputDevice],
    audio_picker_open: bool,
    audio_scroll_offset: usize,
) -> UnifiedLayout {
    let raw_tiles = collect_configured_tiles(config);
    let pad = 12.0f32;
    let gap = 10.0f32;

    let mut controls_rect: Option<D2D_RECT_F> = None;
    let mut notifications_rect: Option<D2D_RECT_F> = None;
    let mut calendar_rect: Option<D2D_RECT_F> = None;

    let enabled_stack = config.control_center.layout.normalized_stack();
    let use_stack =
        config.control_center.layout.mode == PanelLayoutMode::Stack || enabled_stack.len() <= 1;

    let (width_dip, height_dip) = if use_stack {
        let w = 360.0f32;
        let mut y = pad;
        for (idx, block) in enabled_stack.iter().enumerate() {
            let h = preferred_block_height(*block, raw_tiles.len(), audio_picker_open);
            let r = D2D_RECT_F {
                left: pad,
                top: y,
                right: w - pad,
                bottom: y + h,
            };
            match block {
                PanelBlock::Controls => controls_rect = Some(r),
                PanelBlock::Notifications => notifications_rect = Some(r),
                PanelBlock::Calendar => calendar_rect = Some(r),
            }
            y += h;
            if idx + 1 < enabled_stack.len() {
                y += gap;
            }
        }
        (w, (y + pad).max(160.0))
    } else {
        let w = 648.0f32;
        let col_w = (w - pad * 2.0 - gap) * 0.5;
        let (left_blocks, right_blocks) = config.control_center.layout.normalized_grid();

        let col_need = |blocks: &[PanelBlock]| -> f32 {
            let sum: f32 = blocks
                .iter()
                .map(|b| preferred_block_height(*b, raw_tiles.len(), audio_picker_open))
                .sum();
            sum + (blocks.len().saturating_sub(1) as f32) * gap
        };
        let min_h = if enabled_stack.len() == 2 {
            240.0
        } else {
            404.0
        };
        let total_col_h = col_need(&left_blocks).max(col_need(&right_blocks)).max(min_h);

        let mut place_col = |blocks: &[PanelBlock], x0: f32, x1: f32| {
            if blocks.len() == 1 {
                let r = D2D_RECT_F {
                    left: x0,
                    top: pad,
                    right: x1,
                    bottom: pad + total_col_h,
                };
                match blocks[0] {
                    PanelBlock::Controls => controls_rect = Some(r),
                    PanelBlock::Notifications => notifications_rect = Some(r),
                    PanelBlock::Calendar => calendar_rect = Some(r),
                }
            } else if blocks.len() >= 2 {
                let p0 = preferred_block_height(blocks[0], raw_tiles.len(), audio_picker_open);
                let p1 = preferred_block_height(blocks[1], raw_tiles.len(), audio_picker_open);
                let avail = total_col_h - gap;
                let h0 = (avail * (p0 / (p0 + p1)))
                    .round()
                    .clamp(148.0, avail - 148.0);
                let r0 = D2D_RECT_F {
                    left: x0,
                    top: pad,
                    right: x1,
                    bottom: pad + h0,
                };
                let r1 = D2D_RECT_F {
                    left: x0,
                    top: pad + h0 + gap,
                    right: x1,
                    bottom: pad + total_col_h,
                };
                for (blk, rect) in [(blocks[0], r0), (blocks[1], r1)] {
                    match blk {
                        PanelBlock::Controls => controls_rect = Some(rect),
                        PanelBlock::Notifications => notifications_rect = Some(rect),
                        PanelBlock::Calendar => calendar_rect = Some(rect),
                    }
                }
            }
        };

        place_col(&left_blocks, pad, pad + col_w);
        place_col(&right_blocks, pad + col_w + gap, w - pad);
        (w, total_col_h + pad * 2.0)
    };

    let mut mute_rect = None;
    let mut volume_track_rect = None;
    let mut volume_row_rect = None;
    let mut audio_picker_btn_rect = None;
    let mut audio_list_area = None;
    let mut visible_audio_devices = 0usize;
    let mut audio_device_rects = Vec::new();
    let mut tiles = Vec::new();

    if let Some(cr) = controls_rect {
        let c_in_l = cr.left + 12.0;
        let c_in_r = cr.right - 12.0;
        let vol_y0 = cr.top + 34.0;
        let vol_y1 = vol_y0 + 26.0;

        let mr = D2D_RECT_F {
            left: c_in_l,
            top: vol_y0,
            right: c_in_l + 26.0,
            bottom: vol_y1,
        };
        let ap = D2D_RECT_F {
            left: c_in_r - 28.0,
            top: vol_y0,
            right: c_in_r,
            bottom: vol_y1,
        };
        let vr = D2D_RECT_F {
            left: mr.right + 8.0,
            top: vol_y0 + 2.0,
            right: ap.left - 38.0,
            bottom: vol_y1 - 2.0,
        };
        volume_row_rect = Some(D2D_RECT_F {
            left: cr.left,
            top: cr.top,
            right: cr.right,
            bottom: vol_y1 + 6.0,
        });
        mute_rect = Some(mr);
        audio_picker_btn_rect = Some(ap);
        volume_track_rect = Some(vr);

        let content_top = vol_y1 + 10.0;
        let content_bottom = cr.bottom - 10.0;
        let content_w = (c_in_r - c_in_l).max(120.0);
        let content_h = (content_bottom - content_top).max(40.0);

        if audio_picker_open {
            audio_list_area = Some(D2D_RECT_F {
                left: cr.left,
                top: content_top - 4.0,
                right: cr.right,
                bottom: cr.bottom,
            });
            let row_h = 26.0f32;
            let row_gap = 4.0f32;
            let max_rows =
                (((content_h + row_gap) / (row_h + row_gap)).floor() as usize).clamp(1, 10);
            visible_audio_devices = max_rows;
            let max_scroll = audio_devices.len().saturating_sub(max_rows);
            let eff_scroll = audio_scroll_offset.min(max_scroll);
            let right_pad = if audio_devices.len() > max_rows {
                c_in_r - 8.0
            } else {
                c_in_r
            };
            for (i, dev) in audio_devices
                .iter()
                .skip(eff_scroll)
                .take(max_rows)
                .enumerate()
            {
                let y0 = content_top + i as f32 * (row_h + row_gap);
                audio_device_rects.push((
                    dev.id.clone(),
                    dev.name.clone(),
                    dev.is_default,
                    D2D_RECT_F {
                        left: c_in_l,
                        top: y0,
                        right: right_pad,
                        bottom: y0 + row_h,
                    },
                ));
            }
        } else {
            let cols = if raw_tiles.len() > 6 { 3 } else { 2 };
            let rows = raw_tiles.len().div_ceil(cols).max(1);
            let tile_gap = 7.0f32;
            let tile_w = (content_w - tile_gap * (cols as f32 - 1.0)) / cols as f32;
            let max_tile_h = if cols == 3 { 38.0 } else { 42.0 };
            let tile_h = ((content_h - tile_gap * (rows as f32 - 1.0)) / rows as f32)
                .clamp(28.0, max_tile_h);

            for (idx, (id, label, is_custom)) in raw_tiles.into_iter().enumerate() {
                let col = idx % cols;
                let row = idx / cols;
                let x0 = c_in_l + col as f32 * (tile_w + tile_gap);
                let y0 = content_top + row as f32 * (tile_h + tile_gap);
                if y0 + tile_h <= cr.bottom - 6.0 {
                    tiles.push(QuickTileEntry {
                        id,
                        label,
                        is_custom,
                        rect: D2D_RECT_F {
                            left: x0,
                            top: y0,
                            right: x0 + tile_w,
                            bottom: y0 + tile_h,
                        },
                    });
                }
            }
        }
    }

    let mut clear_all_rect = None;
    let mut silent_btn_rect = None;
    let mut grant_access_rect = None;
    let mut visible_notif_cards = 0usize;
    let mut dismiss_rects = Vec::new();

    if let Some(nr) = notifications_rect {
        let n_in_l = nr.left + 12.0;
        let n_in_r = nr.right - 12.0;
        let bell_r = D2D_RECT_F {
            left: n_in_r - 24.0,
            top: nr.top + 9.0,
            right: n_in_r,
            bottom: nr.top + 31.0,
        };
        silent_btn_rect = Some(bell_r);
        clear_all_rect = Some(D2D_RECT_F {
            left: bell_r.left - 66.0,
            top: nr.top + 9.0,
            right: bell_r.left - 6.0,
            bottom: nr.top + 31.0,
        });
        let notif_list_top = nr.top + 38.0;
        let notif_list_h = (nr.bottom - 10.0 - notif_list_top).max(60.0);
        let card_step = 62.0f32;
        visible_notif_cards = ((notif_list_h + 6.0) / card_step).floor().max(1.0) as usize;
        for i in 0..visible_notif_cards {
            let cy0 = notif_list_top + i as f32 * card_step;
            dismiss_rects.push(D2D_RECT_F {
                left: n_in_r - 24.0,
                top: cy0 + 5.0,
                right: n_in_r - 4.0,
                bottom: cy0 + 25.0,
            });
        }
        let grant_w = 156.0f32.min(n_in_r - n_in_l);
        let grant_cx = (n_in_l + n_in_r) * 0.5;
        let grant_y = notif_list_top + notif_list_h * 0.5 + 8.0;
        grant_access_rect = Some(D2D_RECT_F {
            left: grant_cx - grant_w * 0.5,
            top: grant_y,
            right: grant_cx + grant_w * 0.5,
            bottom: grant_y + 28.0,
        });
    }

    let mut cal_header_rect = None;
    let mut cal_prev_rect = None;
    let mut cal_next_rect = None;

    if let Some(calr) = calendar_rect {
        let cal_in_l = calr.left + 12.0;
        let cal_in_r = calr.right - 12.0;
        let cal_hdr_y0 = calr.top + 10.0;
        let cal_hdr_y1 = cal_hdr_y0 + 20.0;
        let next_r = D2D_RECT_F {
            left: cal_in_r - 22.0,
            top: cal_hdr_y0,
            right: cal_in_r,
            bottom: cal_hdr_y1,
        };
        let prev_r = D2D_RECT_F {
            left: next_r.left - 26.0,
            top: cal_hdr_y0,
            right: next_r.left - 4.0,
            bottom: cal_hdr_y1,
        };
        cal_header_rect = Some(D2D_RECT_F {
            left: cal_in_l,
            top: cal_hdr_y0,
            right: prev_r.left - 6.0,
            bottom: cal_hdr_y1,
        });
        cal_prev_rect = Some(prev_r);
        cal_next_rect = Some(next_r);
    }

    UnifiedLayout {
        width_dip,
        height_dip,
        controls_rect,
        notifications_rect,
        calendar_rect,
        mute_rect,
        volume_track_rect,
        volume_row_rect,
        audio_picker_btn_rect,
        audio_list_area,
        visible_audio_devices,
        audio_device_rects,
        tiles,
        clear_all_rect,
        silent_btn_rect,
        grant_access_rect,
        visible_notif_cards,
        dismiss_rects,
        cal_header_rect,
        cal_prev_rect,
        cal_next_rect,
    }
}

pub struct UnifiedCenterSurface {
    rt: ID2D1HwndRenderTarget,
}

impl UnifiedCenterSurface {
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

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        layout: &UnifiedLayout,
        audio: &AudioState,
        audio_total_count: usize,
        audio_scroll_offset: usize,
        status: &SystemControlStatus,
        hover_tile: Option<&str>,
        hover_audio_device: Option<&str>,
        audio_picker_open: bool,
        pending_tiles: &HashMap<String, f32>,
        pressed_tile: Option<(&str, f32)>,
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

            let outer_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: layout.width_dip - 0.5,
                    bottom: layout.height_dip - 0.5,
                },
                radiusX: 11.0,
                radiusY: 11.0,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&outer_rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&outer_rr, &b, 1.0, None);
            }

            let card_bg = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: surf_col.r,
                        g: surf_col.g,
                        b: surf_col.b,
                        a: 0.34,
                    },
                    None,
                )
                .ok();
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
            let press_b = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: accent_col.r,
                        g: accent_col.g,
                        b: accent_col.b,
                        a: 0.36,
                    },
                    None,
                )
                .ok();
            let text_b = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None).ok();
            let muted_b = self.rt.CreateSolidColorBrush(&to_d2d(muted_col), None).ok();
            let bg_b = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None).ok();

            for block_r in [
                layout.controls_rect,
                layout.notifications_rect,
                layout.calendar_rect,
            ]
            .into_iter()
            .flatten()
            {
                let brr = D2D1_ROUNDED_RECT {
                    rect: block_r,
                    radiusX: 8.5,
                    radiusY: 8.5,
                };
                if let Some(ref cb) = card_bg {
                    self.rt.FillRoundedRectangle(&brr, cb);
                }
                if let Some(ref bb) = border_b {
                    self.rt.DrawRoundedRectangle(&brr, bb, 0.8, None);
                }
            }

            if let (Some(cr), Some(mr), Some(tr), Some(ap)) = (
                layout.controls_rect,
                layout.mute_rect,
                layout.volume_track_rect,
                layout.audio_picker_btn_rect,
            ) {
                let c_l = cr.left + 12.0;
                let c_r = cr.right - 12.0;
                if let Some(ref tb) = text_b {
                    let hdr = if audio_picker_open {
                        "Sound Output"
                    } else {
                        "Quick Controls"
                    };
                    let hw: Vec<u16> = hdr.encode_utf16().collect();
                    let hr = D2D_RECT_F {
                        left: c_l,
                        top: cr.top + 9.0,
                        right: c_l + 130.0,
                        bottom: cr.top + 29.0,
                    };
                    self.rt.DrawText(
                        &hw,
                        &d2d.popover_label_format,
                        &hr,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                if let Some(ref mb) = muted_b {
                    let dw: Vec<u16> = audio.device_name.encode_utf16().collect();
                    let dr = D2D_RECT_F {
                        left: c_l + 115.0,
                        top: cr.top + 9.0,
                        right: c_r,
                        bottom: cr.top + 29.0,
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
                            top: cy - 2.6,
                            right: cx - 1.4,
                            bottom: cy + 2.6,
                        },
                        radiusX: 1.0,
                        radiusY: 1.0,
                    };
                    self.rt.FillRoundedRectangle(&body, b);
                    let cone = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx - 1.8,
                            top: cy - 4.8,
                            right: cx + 1.2,
                            bottom: cy + 4.8,
                        },
                        radiusX: 1.2,
                        radiusY: 1.2,
                    };
                    self.rt.FillRoundedRectangle(&cone, b);
                    if audio.muted {
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx + 3.0,
                                y: cy - 2.6,
                            },
                            D2D_POINT_2F {
                                x: cx + 6.8,
                                y: cy + 2.6,
                            },
                            b,
                            1.4,
                            &d2d.round_stroke,
                        );
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx + 6.8,
                                y: cy - 2.6,
                            },
                            D2D_POINT_2F {
                                x: cx + 3.0,
                                y: cy + 2.6,
                            },
                            b,
                            1.4,
                            &d2d.round_stroke,
                        );
                    } else {
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx + 3.8,
                                y: cy - 2.2,
                            },
                            D2D_POINT_2F {
                                x: cx + 3.8,
                                y: cy + 2.2,
                            },
                            b,
                            1.4,
                            &d2d.round_stroke,
                        );
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx + 6.2,
                                y: cy - 4.0,
                            },
                            D2D_POINT_2F {
                                x: cx + 6.2,
                                y: cy + 4.0,
                            },
                            b,
                            1.4,
                            &d2d.round_stroke,
                        );
                    }
                }

                let cy = (tr.top + tr.bottom) * 0.5;
                let track_w = (tr.right - tr.left).max(1.0);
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
                            top: cy - 2.6,
                            right: tr.right,
                            bottom: cy + 2.6,
                        },
                        radiusX: 2.6,
                        radiusY: 2.6,
                    };
                    self.rt.FillRoundedRectangle(&bg_bar, sb);
                }
                if fill_frac > 0.01 {
                    if let Some(ref ab) = accent_b {
                        let fg_bar = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: tr.left,
                                top: cy - 2.6,
                                right: fill_x.max(tr.left + 5.2),
                                bottom: cy + 2.6,
                            },
                            radiusX: 2.6,
                            radiusY: 2.6,
                        };
                        self.rt.FillRoundedRectangle(&fg_bar, ab);
                    }
                }
                if let Some(ref ab) = accent_b {
                    self.rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: fill_x, y: cy },
                            radiusX: 5.0,
                            radiusY: 5.0,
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
                        right: ap.left - 4.0,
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

                let ap_rr = D2D1_ROUNDED_RECT {
                    rect: ap,
                    radiusX: 6.0,
                    radiusY: 6.0,
                };
                if audio_picker_open {
                    if let Some(ref asb) = accent_soft_b {
                        self.rt.FillRoundedRectangle(&ap_rr, asb);
                    }
                    if let Some(ref ab) = accent_b {
                        self.rt.DrawRoundedRectangle(&ap_rr, ab, 1.0, None);
                    }
                } else if let Some(ref sb) = surf_b {
                    self.rt.FillRoundedRectangle(&ap_rr, sb);
                }
                if let Some(ref tb) = text_b {
                    let b = if audio_picker_open {
                        accent_b.as_ref().unwrap_or(tb)
                    } else {
                        tb
                    };
                    let cx = (ap.left + ap.right) * 0.5;
                    let cy = (ap.top + ap.bottom) * 0.5;
                    for (i, len) in [(-3.0f32, 4.5f32), (0.0, 6.0), (3.0, 4.0)] {
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx - 5.5,
                                y: cy + i,
                            },
                            D2D_POINT_2F {
                                x: cx - 5.5 + len,
                                y: cy + i,
                            },
                            b,
                            1.4,
                            &d2d.round_stroke,
                        );
                    }
                    let dy = if audio_picker_open { -1.8 } else { 1.8 };
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 2.2,
                            y: cy - dy,
                        },
                        D2D_POINT_2F {
                            x: cx + 4.8,
                            y: cy + dy,
                        },
                        b,
                        1.5,
                        &d2d.round_stroke,
                    );
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 4.8,
                            y: cy + dy,
                        },
                        D2D_POINT_2F {
                            x: cx + 7.4,
                            y: cy - dy,
                        },
                        b,
                        1.5,
                        &d2d.round_stroke,
                    );
                }

                if audio_picker_open {
                    for (dev_id, dev_name, is_default, rect) in &layout.audio_device_rects {
                        let is_hover = hover_audio_device == Some(dev_id.as_str());
                        let drr = D2D1_ROUNDED_RECT {
                            rect: *rect,
                            radiusX: 6.0,
                            radiusY: 6.0,
                        };
                        let fill = if *is_default {
                            accent_soft_b.as_ref().or(surf_b.as_ref())
                        } else if is_hover {
                            hover_b.as_ref().or(surf_b.as_ref())
                        } else {
                            surf_b.as_ref()
                        };
                        if let Some(f) = fill {
                            self.rt.FillRoundedRectangle(&drr, f);
                        }
                        if *is_default {
                            if let Some(ref ab) = accent_b {
                                self.rt.DrawRoundedRectangle(&drr, ab, 1.0, None);
                                self.rt.FillEllipse(
                                    &D2D1_ELLIPSE {
                                        point: D2D_POINT_2F {
                                            x: rect.left + 10.0,
                                            y: (rect.top + rect.bottom) * 0.5,
                                        },
                                        radiusX: 3.0,
                                        radiusY: 3.0,
                                    },
                                    ab,
                                );
                            }
                        }
                        if let Some(ref tb) = text_b {
                            let nw: Vec<u16> = dev_name.encode_utf16().collect();
                            let nr = D2D_RECT_F {
                                left: rect.left + 20.0,
                                top: rect.top,
                                right: rect.right - 8.0,
                                bottom: rect.bottom,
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
                    }

                    if audio_total_count > layout.visible_audio_devices
                        && layout.visible_audio_devices > 0
                    {
                        let list_top = mr.bottom + 10.0;
                        let list_h = (cr.bottom - 10.0 - list_top).max(24.0);
                        let max_scroll =
                            audio_total_count.saturating_sub(layout.visible_audio_devices);
                        let eff = audio_scroll_offset.min(max_scroll);
                        let thumb_h = ((layout.visible_audio_devices as f32
                            / audio_total_count as f32)
                            * list_h)
                            .clamp(18.0, list_h);
                        let frac = (eff as f32 / max_scroll.max(1) as f32).clamp(0.0, 1.0);
                        let ty = list_top + (list_h - thumb_h) * frac;
                        if let Some(ref bb) = border_b {
                            let sb = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: cr.right - 7.0,
                                    top: ty,
                                    right: cr.right - 4.0,
                                    bottom: ty + thumb_h,
                                },
                                radiusX: 1.5,
                                radiusY: 1.5,
                            };
                            self.rt.FillRoundedRectangle(&sb, bb);
                        }
                    }
                } else {
                    for tile in &layout.tiles {
                        let is_active = tile_is_active(&tile.id, status);
                        let is_hover = hover_tile == Some(tile.id.as_str());
                        let pending_elapsed = pending_tiles.get(&tile.id).copied();
                        let pressed_elapsed = pressed_tile
                            .filter(|(pid, _)| *pid == tile.id.as_str())
                            .map(|(_, t)| t);

                        let inset = if let Some(pt) = pressed_elapsed {
                            (1.0 - (pt / 0.16).clamp(0.0, 1.0)) * 1.4
                        } else {
                            0.0
                        };
                        let rect = D2D_RECT_F {
                            left: tile.rect.left + inset,
                            top: tile.rect.top + inset,
                            right: tile.rect.right - inset,
                            bottom: tile.rect.bottom - inset,
                        };
                        let trr = D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };

                        let fill_b = if pressed_elapsed.is_some() {
                            press_b.as_ref().or(accent_soft_b.as_ref())
                        } else if is_active || pending_elapsed.is_some() {
                            accent_soft_b.as_ref().or(surf_b.as_ref())
                        } else if is_hover {
                            hover_b.as_ref().or(surf_b.as_ref())
                        } else {
                            surf_b.as_ref()
                        };
                        if let Some(b) = fill_b {
                            self.rt.FillRoundedRectangle(&trr, b);
                        }
                        if is_active || pending_elapsed.is_some() {
                            if let Some(ref ab) = accent_b {
                                self.rt.DrawRoundedRectangle(&trr, ab, 1.0, None);
                            }
                        }

                        let sub = if pending_elapsed.is_some() {
                            "Switching…".to_string()
                        } else if tile.is_custom {
                            "Custom".to_string()
                        } else {
                            match tile.id.as_str() {
                                "wifi" => match status.wifi_on {
                                    Some(true) => "Connected".into(),
                                    Some(false) => "Off".into(),
                                    None => "Network".into(),
                                },
                                "bluetooth" => match status.bluetooth_on {
                                    Some(true) => "On".into(),
                                    Some(false) => "Off".into(),
                                    None => "Devices".into(),
                                },
                                "night_light" => {
                                    if status.night_light_on {
                                        "On".into()
                                    } else {
                                        "Off".into()
                                    }
                                }
                                "focus" => {
                                    if status.focus_on {
                                        "Do Not Disturb".into()
                                    } else {
                                        "Off".into()
                                    }
                                }
                                "airplane" => {
                                    if status.airplane_on {
                                        "On".into()
                                    } else {
                                        "Off".into()
                                    }
                                }
                                "power_saver" => "Power".into(),
                                "snip" => "Capture".into(),
                                "project" => "Displays".into(),
                                "nearby_share" => "Share".into(),
                                "accessibility" => "Settings".into(),
                                _ => String::new(),
                            }
                        };

                        let compact = (rect.bottom - rect.top) < 35.0;
                        if let Some(ref tb) = text_b {
                            let tw: Vec<u16> = tile.label.encode_utf16().collect();
                            let lr = if compact {
                                D2D_RECT_F {
                                    left: rect.left + 8.0,
                                    top: rect.top + 2.0,
                                    right: rect.right - 22.0,
                                    bottom: rect.bottom - 2.0,
                                }
                            } else {
                                D2D_RECT_F {
                                    left: rect.left + 9.0,
                                    top: rect.top + 3.0,
                                    right: rect.right - 22.0,
                                    bottom: rect.top + 20.0,
                                }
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
                        if !compact && !sub.is_empty() {
                            if let Some(ref mb) = muted_b {
                                let sw: Vec<u16> = sub.encode_utf16().collect();
                                let sr = D2D_RECT_F {
                                    left: rect.left + 9.0,
                                    top: rect.top + 19.0,
                                    right: rect.right - 22.0,
                                    bottom: rect.bottom - 3.0,
                                };
                                self.rt.DrawText(
                                    &sw,
                                    &d2d.popover_sub_format,
                                    &sr,
                                    if is_active || pending_elapsed.is_some() {
                                        accent_b.as_ref().unwrap_or(mb)
                                    } else {
                                        mb
                                    },
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                    DWRITE_MEASURING_MODE_NATURAL,
                                );
                            }
                        }

                        if let Some(elapsed) = pending_elapsed {
                            if let Some(ref ab) = accent_b {
                                let scx = rect.right - 13.0;
                                let scy = (rect.top + rect.bottom) * 0.5;
                                let angle = elapsed * 7.5;
                                let r = 4.4f32;
                                for k in 0..3 {
                                    let a = angle + k as f32 * 0.75;
                                    let px = scx + a.cos() * r;
                                    let py = scy + a.sin() * r;
                                    self.rt.FillEllipse(
                                        &D2D1_ELLIPSE {
                                            point: D2D_POINT_2F { x: px, y: py },
                                            radiusX: 1.35 - k as f32 * 0.25,
                                            radiusY: 1.35 - k as f32 * 0.25,
                                        },
                                        ab,
                                    );
                                }
                                let bar_w = (rect.right - rect.left - 16.0).max(10.0);
                                let phase = (elapsed * 1.6) % 1.0;
                                let seg_w = bar_w * 0.32;
                                let bx0 = rect.left + 8.0 + (bar_w - seg_w) * phase;
                                let bar_rr = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: bx0,
                                        top: rect.bottom - 3.0,
                                        right: bx0 + seg_w,
                                        bottom: rect.bottom - 1.2,
                                    },
                                    radiusX: 0.9,
                                    radiusY: 0.9,
                                };
                                self.rt.FillRoundedRectangle(&bar_rr, ab);
                            }
                        } else if is_active {
                            if let Some(ref ab) = accent_b {
                                self.rt.FillEllipse(
                                    &D2D1_ELLIPSE {
                                        point: D2D_POINT_2F {
                                            x: rect.right - 11.0,
                                            y: (rect.top + rect.bottom) * 0.5,
                                        },
                                        radiusX: 3.0,
                                        radiusY: 3.0,
                                    },
                                    ab,
                                );
                            }
                        }
                    }
                }
            }

            if let Some(nr) = layout.notifications_rect {
                let n_l = nr.left + 12.0;
                let n_r = nr.right - 12.0;
                let has_notifs = notifs.access_allowed && !notifs.items.is_empty();
                let header_right = if has_notifs {
                    layout
                        .clear_all_rect
                        .map(|r| r.left - 6.0)
                        .unwrap_or(n_r - 32.0)
                } else {
                    layout
                        .silent_btn_rect
                        .map(|r| r.left - 6.0)
                        .unwrap_or(n_r - 32.0)
                };

                if let Some(ref tb) = text_b {
                    let nh = if notifs.items.is_empty() {
                        "Notifications".to_string()
                    } else {
                        format!("Notifications ({})", notifs.items.len())
                    };
                    let nw: Vec<u16> = nh.encode_utf16().collect();
                    let hdr_r = D2D_RECT_F {
                        left: n_l,
                        top: nr.top + 9.0,
                        right: header_right,
                        bottom: nr.top + 31.0,
                    };
                    self.rt.DrawText(
                        &nw,
                        &d2d.popover_label_format,
                        &hdr_r,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }

                if has_notifs {
                    if let Some(act_r) = layout.clear_all_rect {
                        if let Some(ref sb) = surf_b {
                            let arr = D2D1_ROUNDED_RECT {
                                rect: act_r,
                                radiusX: 6.0,
                                radiusY: 6.0,
                            };
                            self.rt.FillRoundedRectangle(&arr, sb);
                        }
                        if let Some(ref tb) = text_b {
                            let lw: Vec<u16> = "Clear all".encode_utf16().collect();
                            self.rt.DrawText(
                                &lw,
                                &d2d.tray_footer_format,
                                &act_r,
                                tb,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                }

                if let Some(bell_r) = layout.silent_btn_rect {
                    let brr = D2D1_ROUNDED_RECT {
                        rect: bell_r,
                        radiusX: 6.0,
                        radiusY: 6.0,
                    };
                    if status.focus_on {
                        if let Some(ref asb) = accent_soft_b {
                            self.rt.FillRoundedRectangle(&brr, asb);
                        }
                        if let Some(ref ab) = accent_b {
                            self.rt.DrawRoundedRectangle(&brr, ab, 1.0, None);
                        }
                    } else if let Some(ref sb) = surf_b {
                        self.rt.FillRoundedRectangle(&brr, sb);
                    }
                    if let Some(ref tb) = text_b {
                        let b = if status.focus_on {
                            accent_b.as_ref().unwrap_or(tb)
                        } else {
                            tb
                        };
                        let cx = (bell_r.left + bell_r.right) * 0.5;
                        let cy = (bell_r.top + bell_r.bottom) * 0.5;
                        let dome = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: cx - 3.6,
                                top: cy - 4.4,
                                right: cx + 3.6,
                                bottom: cy + 2.2,
                            },
                            radiusX: 3.4,
                            radiusY: 3.4,
                        };
                        self.rt.DrawRoundedRectangle(&dome, b, 1.35, None);
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx - 5.0,
                                y: cy + 2.3,
                            },
                            D2D_POINT_2F {
                                x: cx + 5.0,
                                y: cy + 2.3,
                            },
                            b,
                            1.4,
                            &d2d.round_stroke,
                        );
                        self.rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: cx,
                                    y: cy + 4.4,
                                },
                                radiusX: 1.25,
                                radiusY: 1.25,
                            },
                            b,
                        );
                        if status.focus_on {
                            self.rt.DrawLine(
                                D2D_POINT_2F {
                                    x: cx - 5.4,
                                    y: cy - 5.0,
                                },
                                D2D_POINT_2F {
                                    x: cx + 5.4,
                                    y: cy + 5.0,
                                },
                                b,
                                1.5,
                                &d2d.round_stroke,
                            );
                        }
                    }
                }

                let list_top = nr.top + 38.0;
                let list_bottom = nr.bottom - 10.0;
                if !notifs.access_allowed {
                    if let Some(gr) = layout.grant_access_rect {
                        if let Some(ref mb) = muted_b {
                            let msg: Vec<u16> = "Enable Notification access to view alerts here"
                                .encode_utf16()
                                .collect();
                            let mr = D2D_RECT_F {
                                left: n_l + 6.0,
                                top: list_top + 16.0,
                                right: n_r - 6.0,
                                bottom: gr.top - 6.0,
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
                    }
                } else if notifs.items.is_empty() {
                    if let Some(ref mb) = muted_b {
                        let msg_str = if status.focus_on {
                            "Silent mode is on"
                        } else {
                            "No new notifications"
                        };
                        let msg: Vec<u16> = msg_str.encode_utf16().collect();
                        let mid = (list_top + list_bottom) * 0.5;
                        let mr = D2D_RECT_F {
                            left: n_l,
                            top: mid - 14.0,
                            right: n_r,
                            bottom: mid + 14.0,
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
                    let vis = layout.visible_notif_cards;
                    let max_scroll = notifs.items.len().saturating_sub(vis);
                    let eff_scroll = scroll_offset.min(max_scroll);
                    for (i, item) in notifs.items.iter().skip(eff_scroll).take(vis).enumerate() {
                        let y = list_top + i as f32 * 62.0;
                        let card = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: n_l,
                                top: y,
                                right: n_r,
                                bottom: y + 56.0,
                            },
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        if let Some(ref sb) = surf_b {
                            self.rt.FillRoundedRectangle(&card, sb);
                        }
                        if let Some(ref tb) = text_b {
                            let raw_top = format!("{} · {}", item.app_name, item.title);
                            let top_line = if raw_top.chars().count() > 34 {
                                format!("{}…", raw_top.chars().take(33).collect::<String>())
                            } else {
                                raw_top
                            };
                            let tw: Vec<u16> = top_line.encode_utf16().collect();
                            let tr = D2D_RECT_F {
                                left: n_l + 8.0,
                                top: y + 5.0,
                                right: n_r - 28.0,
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
                            let clean_body = item.body.replace(['\r', '\n'], " ");
                            let short_body = if clean_body.chars().count() > 68 {
                                format!("{}…", clean_body.chars().take(67).collect::<String>())
                            } else {
                                clean_body
                            };
                            let bw: Vec<u16> = short_body.encode_utf16().collect();
                            let br = D2D_RECT_F {
                                left: n_l + 8.0,
                                top: y + 23.0,
                                right: n_r - 8.0,
                                bottom: y + 52.0,
                            };
                            self.rt.DrawText(
                                &bw,
                                &d2d.popover_sub_format,
                                &br,
                                mb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                            if let Some(xr) = layout.dismiss_rects.get(i) {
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
                    }
                    if notifs.items.len() > vis {
                        let track_top = list_top + 2.0;
                        let track_h = (list_bottom - track_top).max(32.0);
                        let thumb_h = ((vis as f32 / notifs.items.len() as f32) * track_h)
                            .clamp(20.0, track_h);
                        let frac = (eff_scroll as f32 / max_scroll.max(1) as f32).clamp(0.0, 1.0);
                        let thumb_y = track_top + (track_h - thumb_h) * frac;
                        if let Some(ref bb) = border_b {
                            let sb = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: nr.right - 6.0,
                                    top: thumb_y,
                                    right: nr.right - 3.0,
                                    bottom: thumb_y + thumb_h,
                                },
                                radiusX: 1.5,
                                radiusY: 1.5,
                            };
                            self.rt.FillRoundedRectangle(&sb, bb);
                        }
                    }
                }
            }

            if let (Some(calr), Some(cal_hdr), Some(cal_prev), Some(cal_next)) = (
                layout.calendar_rect,
                layout.cal_header_rect,
                layout.cal_prev_rect,
                layout.cal_next_rect,
            ) {
                let now = Local::now();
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
                        &cal_hdr,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }

                for (rect, is_next) in [(cal_prev, false), (cal_next, true)] {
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

                let cal_l = calr.left + 12.0;
                let cal_w = (calr.right - calr.left - 24.0).max(140.0);
                let col_w = cal_w / 7.0;
                let days_hdr = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
                let dow_top = cal_hdr.bottom + 8.0;
                for (c, lbl) in days_hdr.iter().enumerate() {
                    if let Some(ref mb) = muted_b {
                        let lw: Vec<u16> = lbl.encode_utf16().collect();
                        let r = D2D_RECT_F {
                            left: cal_l + c as f32 * col_w,
                            top: dow_top,
                            right: cal_l + (c + 1) as f32 * col_w,
                            bottom: dow_top + 16.0,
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

                let grid_top = dow_top + 18.0;
                let avail_grid_h = (calr.bottom - 10.0 - grid_top).max(108.0);
                let row_step = (avail_grid_h / 6.0).clamp(18.5, 34.0);
                let cell_h = (row_step - 2.0).clamp(16.0, 26.0);

                for day in 1..=days_in_month {
                    let slot = start_wd + (day as usize - 1);
                    let col = slot % 7;
                    let row = slot / 7;
                    if row >= 6 {
                        break;
                    }
                    let x = cal_l + col as f32 * col_w;
                    let y = grid_top + row as f32 * row_step;
                    let pad_c = ((col_w - 26.0) * 0.5).clamp(3.0, 10.0);
                    let r = D2D_RECT_F {
                        left: x + pad_c,
                        top: y,
                        right: x + col_w - pad_c,
                        bottom: y + cell_h,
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
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}
