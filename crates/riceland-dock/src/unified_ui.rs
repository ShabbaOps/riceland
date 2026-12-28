use std::collections::HashMap;
use std::ffi::c_void;

use chrono::{Datelike, Local, NaiveDate};
use riceland_core::{ColorRgba, Config, ControlCenterLayoutConfig, PanelBlock, PanelLayoutMode};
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

use crate::brightness::BrightnessState;
use crate::control_center::{
    built_in_tile_label, tile_is_active, AudioOutputDevice, AudioState, BluetoothListState,
    SystemControlStatus, WifiListState,
};
use crate::icons::{IconBitmap, IconCache};
use crate::media::{MediaAction, MediaState};
use crate::notifications::NotificationState;
use crate::panels_ui::{draw_gear_glyph, draw_power_glyph, draw_sun_glyph};
use crate::renderer::{
    create_software_rt, draw_next_icon, draw_pause_icon, draw_play_icon, draw_prev_icon,
    draw_rounded_bitmap, D2DContext,
};
use crate::start_menu::{PowerAction, StartAppEntry, StartEntryKind};
use crate::tray_apps::TrayAppItem;
use crate::usage::ToolUsage;

fn to_d2d(c: ColorRgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlsSubView {
    Main,
    AudioOutputs,
    Brightness,
    Wifi,
    Bluetooth,
}

#[derive(Debug, Clone)]
pub struct QuickTileEntry {
    pub id: String,
    pub label: String,
    pub is_custom: bool,
    pub rect: D2D_RECT_F,
    pub chevron_rect: Option<D2D_RECT_F>,
}

#[derive(Debug, Clone)]
pub struct UnifiedLayout {
    pub width_dip: f32,
    pub height_dip: f32,
    pub controls_rect: Option<D2D_RECT_F>,
    pub notifications_rect: Option<D2D_RECT_F>,
    pub calendar_rect: Option<D2D_RECT_F>,
    pub apps_rect: Option<D2D_RECT_F>,
    pub usage_rect: Option<D2D_RECT_F>,
    pub tray_rect: Option<D2D_RECT_F>,
    pub media_rect: Option<D2D_RECT_F>,
    pub mute_rect: Option<D2D_RECT_F>,
    pub volume_track_rect: Option<D2D_RECT_F>,
    pub volume_row_rect: Option<D2D_RECT_F>,
    pub audio_picker_btn_rect: Option<D2D_RECT_F>,
    pub brightness_row_rect: Option<D2D_RECT_F>,
    pub brightness_track_rect: Option<D2D_RECT_F>,
    pub brightness_picker_btn_rect: Option<D2D_RECT_F>,
    pub brightness_monitor_sliders: Vec<(String, String, u32, D2D_RECT_F, D2D_RECT_F)>,
    pub subview_back_rect: Option<D2D_RECT_F>,
    pub subview_scan_rect: Option<D2D_RECT_F>,
    pub subview_list_area: Option<D2D_RECT_F>,
    pub visible_subview_rows: usize,
    pub audio_device_rects: Vec<(String, String, bool, D2D_RECT_F)>,
    pub bt_device_rects: Vec<(u64, D2D_RECT_F)>,
    pub wifi_net_rects: Vec<(String, D2D_RECT_F)>,
    pub tiles: Vec<QuickTileEntry>,
    pub clear_all_rect: Option<D2D_RECT_F>,
    pub silent_btn_rect: Option<D2D_RECT_F>,
    pub grant_access_rect: Option<D2D_RECT_F>,
    pub visible_notif_cards: usize,
    pub dismiss_rects: Vec<D2D_RECT_F>,
    pub cal_header_rect: Option<D2D_RECT_F>,
    pub cal_prev_rect: Option<D2D_RECT_F>,
    pub cal_next_rect: Option<D2D_RECT_F>,
    pub apps_search_rect: Option<D2D_RECT_F>,
    pub apps_list_area: Option<D2D_RECT_F>,
    pub apps_is_grid: bool,
    pub apps_grid_cols: usize,
    pub apps_total_rows: usize,
    pub apps_visible_rows: usize,
    pub apps_row_rects: Vec<(usize, D2D_RECT_F)>,
    pub apps_divider_y: Option<f32>,
    pub apps_power_rects: Vec<(PowerAction, D2D_RECT_F)>,
    pub tray_list_area: Option<D2D_RECT_F>,
    pub tray_total_rows: usize,
    pub tray_visible_rows: usize,
    pub tray_item_rects: Vec<(usize, D2D_RECT_F)>,
    pub media_prev_rect: Option<D2D_RECT_F>,
    pub media_play_rect: Option<D2D_RECT_F>,
    pub media_next_rect: Option<D2D_RECT_F>,
    pub media_seek_rect: Option<D2D_RECT_F>,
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

fn preferred_block_height(block: PanelBlock, tile_count: usize, subview: ControlsSubView) -> f32 {
    match block {
        PanelBlock::Apps => 404.0,
        PanelBlock::Controls => {
            if subview == ControlsSubView::Brightness {
                296.0
            } else if subview != ControlsSubView::Main {
                268.0
            } else {
                let cols = if tile_count > 6 { 3 } else { 2 };
                let rows = tile_count.div_ceil(cols).clamp(1, 4);
                let tile_h = if cols == 3 { 36.0 } else { 40.0 };
                let tiles_h = rows as f32 * tile_h + (rows.saturating_sub(1)) as f32 * 7.0;
                (114.0 + tiles_h + 12.0).clamp(198.0, 310.0)
            }
        }
        PanelBlock::Notifications => 176.0,
        PanelBlock::Calendar => 196.0,
        PanelBlock::Usage => 136.0,
        PanelBlock::Tray => 138.0,
        PanelBlock::Media => 136.0,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_unified_layout(
    config: &Config,
    layout_cfg: &ControlCenterLayoutConfig,
    audio_devices: &[AudioOutputDevice],
    brightness_state: &BrightnessState,
    bt_state: &BluetoothListState,
    wifi_state: &WifiListState,
    subview: ControlsSubView,
    subview_scroll: usize,
    apps_filtered: &[&StartAppEntry],
    apps_pinned_count: usize,
    apps_is_search: bool,
    apps_scroll: usize,
    tray_items: &[TrayAppItem],
    tray_scroll: usize,
    max_w_dip: f32,
    max_h_dip: f32,
) -> UnifiedLayout {
    let raw_tiles = collect_configured_tiles(config);
    let pad = 12.0f32;
    let gap = 10.0f32;

    let mut controls_rect: Option<D2D_RECT_F> = None;
    let mut notifications_rect: Option<D2D_RECT_F> = None;
    let mut calendar_rect: Option<D2D_RECT_F> = None;
    let mut apps_rect: Option<D2D_RECT_F> = None;
    let mut usage_rect: Option<D2D_RECT_F> = None;
    let mut tray_rect: Option<D2D_RECT_F> = None;
    let mut media_rect: Option<D2D_RECT_F> = None;

    let mut assign_block = |blk: PanelBlock, r: D2D_RECT_F| match blk {
        PanelBlock::Controls => controls_rect = Some(r),
        PanelBlock::Notifications => notifications_rect = Some(r),
        PanelBlock::Calendar => calendar_rect = Some(r),
        PanelBlock::Apps => apps_rect = Some(r),
        PanelBlock::Usage => usage_rect = Some(r),
        PanelBlock::Tray => tray_rect = Some(r),
        PanelBlock::Media => media_rect = Some(r),
    };

    let enabled_stack = layout_cfg.normalized_stack();
    let use_stack = layout_cfg.mode == PanelLayoutMode::Stack || enabled_stack.len() <= 1;

    let eff_max_w = max_w_dip.max(320.0);
    let eff_max_h = max_h_dip.clamp(280.0, 660.0);

    let (width_dip, height_dip) = if use_stack {
        let w = 376.0f32.min(eff_max_w);
        let raw_sum: f32 = enabled_stack
            .iter()
            .map(|b| preferred_block_height(*b, raw_tiles.len(), subview))
            .sum();
        let gaps_h = (enabled_stack.len().saturating_sub(1) as f32) * gap;
        let max_inner_h = (eff_max_h - pad * 2.0).max(160.0);
        let total_inner = (raw_sum + gaps_h).min(max_inner_h);
        let scale_h = if raw_sum > 0.0 && raw_sum + gaps_h > max_inner_h {
            ((max_inner_h - gaps_h) / raw_sum).clamp(0.55, 1.0)
        } else {
            1.0
        };
        let mut y = pad;
        for (idx, block) in enabled_stack.iter().enumerate() {
            let h = if idx + 1 == enabled_stack.len() && scale_h < 1.0 {
                (pad + total_inner - y).max(88.0)
            } else {
                (preferred_block_height(*block, raw_tiles.len(), subview) * scale_h)
                    .round()
                    .max(88.0)
            };
            assign_block(
                *block,
                D2D_RECT_F {
                    left: pad,
                    top: y,
                    right: w - pad,
                    bottom: (y + h).min(pad + total_inner),
                },
            );
            y += h;
            if idx + 1 < enabled_stack.len() {
                y += gap;
            }
        }
        (w, (y + pad).clamp(160.0, eff_max_h))
    } else {
        let columns = layout_cfg.normalized_columns();
        let col_count = columns.len().clamp(1, 3);
        let w = match col_count {
            1 => 376.0f32,
            2 => 684.0f32,
            _ => 984.0f32,
        }
        .min(eff_max_w);
        let col_w = (w - pad * 2.0 - gap * (col_count as f32 - 1.0)) / col_count as f32;

        let col_need = |blocks: &[PanelBlock]| -> f32 {
            let sum: f32 = blocks
                .iter()
                .map(|b| preferred_block_height(*b, raw_tiles.len(), subview))
                .sum();
            sum + (blocks.len().saturating_sub(1) as f32) * gap
        };
        let min_h: f32 = if enabled_stack.len() <= 2 {
            256.0
        } else {
            420.0
        };
        let max_col_h = (eff_max_h - pad * 2.0).clamp(240.0, 596.0);
        let total_col_h = columns
            .iter()
            .map(|c| col_need(c))
            .fold(0.0f32, f32::max)
            .clamp(min_h.min(max_col_h), max_col_h);

        let mut place_col = |blocks: &[PanelBlock], x0: f32, x1: f32| {
            if blocks.is_empty() {
                return;
            }
            if blocks.len() == 1 {
                assign_block(
                    blocks[0],
                    D2D_RECT_F {
                        left: x0,
                        top: pad,
                        right: x1,
                        bottom: pad + total_col_h,
                    },
                );
                return;
            }
            let prefs: Vec<f32> = blocks
                .iter()
                .map(|b| preferred_block_height(*b, raw_tiles.len(), subview))
                .collect();
            let pref_sum: f32 = prefs.iter().sum::<f32>().max(1.0);
            let avail = (total_col_h - gap * (blocks.len() - 1) as f32).max(100.0);
            let mut y = pad;
            for (i, &blk) in blocks.iter().enumerate() {
                let h = if i + 1 == blocks.len() {
                    (pad + total_col_h - y).max(80.0)
                } else {
                    (avail * (prefs[i] / pref_sum)).round().max(96.0)
                };
                assign_block(
                    blk,
                    D2D_RECT_F {
                        left: x0,
                        top: y,
                        right: x1,
                        bottom: (y + h).min(pad + total_col_h),
                    },
                );
                y += h + gap;
            }
        };

        for (ci, col_blocks) in columns.iter().enumerate() {
            let x0 = pad + ci as f32 * (col_w + gap);
            let x1 = if ci + 1 == col_count {
                w - pad
            } else {
                x0 + col_w
            };
            place_col(col_blocks, x0, x1);
        }
        (w, total_col_h + pad * 2.0)
    };

    let mut mute_rect = None;
    let mut volume_track_rect = None;
    let mut volume_row_rect = None;
    let mut audio_picker_btn_rect = None;
    let mut brightness_row_rect = None;
    let mut brightness_track_rect = None;
    let mut brightness_picker_btn_rect = None;
    let mut brightness_monitor_sliders = Vec::new();
    let mut subview_back_rect = None;
    let mut subview_scan_rect = None;
    let mut subview_list_area = None;
    let mut visible_subview_rows = 0usize;
    let mut audio_device_rects = Vec::new();
    let mut bt_device_rects = Vec::new();
    let mut wifi_net_rects = Vec::new();
    let mut tiles = Vec::new();

    if let Some(cr) = controls_rect {
        let c_in_l = cr.left + 12.0;
        let c_in_r = cr.right - 12.0;

        if subview != ControlsSubView::Main {
            subview_back_rect = Some(D2D_RECT_F {
                left: c_in_l,
                top: cr.top + 8.0,
                right: c_in_l + 148.0,
                bottom: cr.top + 30.0,
            });
            let has_scan = matches!(
                subview,
                ControlsSubView::Wifi | ControlsSubView::Bluetooth | ControlsSubView::Brightness
            );
            let list_top = cr.top + 36.0;
            let list_bottom = if has_scan {
                let scan_r = D2D_RECT_F {
                    left: c_in_l,
                    top: cr.bottom - 34.0,
                    right: c_in_r,
                    bottom: cr.bottom - 10.0,
                };
                subview_scan_rect = Some(scan_r);
                scan_r.top - 8.0
            } else {
                cr.bottom - 10.0
            };
            subview_list_area = Some(D2D_RECT_F {
                left: cr.left,
                top: list_top - 2.0,
                right: cr.right,
                bottom: list_bottom + 2.0,
            });
            let row_h = 28.0f32;
            let row_gap = 4.0f32;
            let avail_h = (list_bottom - list_top).max(28.0);
            let max_rows =
                (((avail_h + row_gap) / (row_h + row_gap)).floor() as usize).clamp(1, 12);
            visible_subview_rows = max_rows;

            match subview {
                ControlsSubView::AudioOutputs => {
                    let max_scroll = audio_devices.len().saturating_sub(max_rows);
                    let eff = subview_scroll.min(max_scroll);
                    let right_pad = if audio_devices.len() > max_rows {
                        c_in_r - 8.0
                    } else {
                        c_in_r
                    };
                    for (i, dev) in audio_devices.iter().skip(eff).take(max_rows).enumerate() {
                        let y0 = list_top + i as f32 * (row_h + row_gap);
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
                }
                ControlsSubView::Bluetooth => {
                    let max_scroll = bt_state.devices.len().saturating_sub(max_rows);
                    let eff = subview_scroll.min(max_scroll);
                    let right_pad = if bt_state.devices.len() > max_rows {
                        c_in_r - 8.0
                    } else {
                        c_in_r
                    };
                    for (i, dev) in bt_state.devices.iter().skip(eff).take(max_rows).enumerate() {
                        let y0 = list_top + i as f32 * (row_h + row_gap);
                        bt_device_rects.push((
                            dev.address,
                            D2D_RECT_F {
                                left: c_in_l,
                                top: y0,
                                right: right_pad,
                                bottom: y0 + row_h,
                            },
                        ));
                    }
                }
                ControlsSubView::Wifi => {
                    let max_scroll = wifi_state.networks.len().saturating_sub(max_rows);
                    let eff = subview_scroll.min(max_scroll);
                    let right_pad = if wifi_state.networks.len() > max_rows {
                        c_in_r - 8.0
                    } else {
                        c_in_r
                    };
                    for (i, net) in wifi_state
                        .networks
                        .iter()
                        .skip(eff)
                        .take(max_rows)
                        .enumerate()
                    {
                        let y0 = list_top + i as f32 * (row_h + row_gap);
                        wifi_net_rects.push((
                            net.ssid.clone(),
                            D2D_RECT_F {
                                left: c_in_l,
                                top: y0,
                                right: right_pad,
                                bottom: y0 + row_h,
                            },
                        ));
                    }
                }
                ControlsSubView::Brightness => {
                    let mut rows_data: Vec<(String, String, u32)> = Vec::new();
                    if brightness_state.monitors.len() >= 2 {
                        rows_data.push((
                            "__all__".into(),
                            "All Displays".into(),
                            brightness_state.average_percent(),
                        ));
                    }
                    for mon in &brightness_state.monitors {
                        rows_data.push((mon.id.clone(), mon.name.clone(), mon.percent()));
                    }
                    let b_row_h = 36.0f32;
                    let b_gap = 4.0f32;
                    let b_max_rows =
                        (((avail_h + b_gap) / (b_row_h + b_gap)).floor() as usize).clamp(1, 8);
                    visible_subview_rows = b_max_rows;
                    let max_scroll = rows_data.len().saturating_sub(b_max_rows);
                    let eff = subview_scroll.min(max_scroll);
                    let right_pad = if rows_data.len() > b_max_rows {
                        c_in_r - 8.0
                    } else {
                        c_in_r
                    };
                    for (i, (id, name, pct)) in
                        rows_data.into_iter().skip(eff).take(b_max_rows).enumerate()
                    {
                        let y0 = list_top + i as f32 * (b_row_h + b_gap);
                        let row_r = D2D_RECT_F {
                            left: c_in_l,
                            top: y0,
                            right: right_pad,
                            bottom: y0 + b_row_h,
                        };
                        let track_r = D2D_RECT_F {
                            left: row_r.left + 10.0,
                            top: row_r.top + 19.0,
                            right: row_r.right - 10.0,
                            bottom: row_r.bottom - 3.0,
                        };
                        brightness_monitor_sliders.push((id, name, pct, row_r, track_r));
                    }
                }
                ControlsSubView::Main => {}
            }
        } else {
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

            let br_y0 = vol_y1 + 6.0;
            let br_y1 = br_y0 + 26.0;
            let br_pick = D2D_RECT_F {
                left: c_in_r - 28.0,
                top: br_y0,
                right: c_in_r,
                bottom: br_y1,
            };
            let br_track = D2D_RECT_F {
                left: c_in_l + 34.0,
                top: br_y0 + 2.0,
                right: br_pick.left - 38.0,
                bottom: br_y1 - 2.0,
            };
            brightness_row_rect = Some(D2D_RECT_F {
                left: cr.left,
                top: br_y0 - 2.0,
                right: cr.right,
                bottom: br_y1 + 4.0,
            });
            brightness_track_rect = Some(br_track);
            brightness_picker_btn_rect = Some(br_pick);

            let content_top = br_y1 + 10.0;
            let content_bottom = cr.bottom - 10.0;
            let content_w = (c_in_r - c_in_l).max(120.0);
            let content_h = (content_bottom - content_top).max(40.0);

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
                    let rect = D2D_RECT_F {
                        left: x0,
                        top: y0,
                        right: x0 + tile_w,
                        bottom: y0 + tile_h,
                    };
                    let chevron_rect = if matches!(id.as_str(), "wifi" | "bluetooth") {
                        let cw = if cols == 3 { 22.0 } else { 26.0 };
                        Some(D2D_RECT_F {
                            left: rect.right - cw,
                            top: rect.top,
                            right: rect.right,
                            bottom: rect.bottom,
                        })
                    } else {
                        None
                    };
                    tiles.push(QuickTileEntry {
                        id,
                        label,
                        is_custom,
                        rect,
                        chevron_rect,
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
        let notif_list_h = (nr.bottom - 10.0 - notif_list_top).max(52.0);
        let card_step = 58.0f32;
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
        let grant_y = notif_list_top + notif_list_h * 0.5 + 4.0;
        grant_access_rect = Some(D2D_RECT_F {
            left: grant_cx - grant_w * 0.5,
            top: grant_y,
            right: grant_cx + grant_w * 0.5,
            bottom: grant_y + 26.0,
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

    let mut apps_search_rect = None;
    let mut apps_list_area = None;
    let mut apps_is_grid = false;
    let mut apps_grid_cols = 1usize;
    let mut apps_total_rows = 0usize;
    let mut apps_visible_rows = 0usize;
    let mut apps_row_rects = Vec::new();
    let mut apps_divider_y = None;
    let mut apps_power_rects = Vec::new();

    if let Some(ar) = apps_rect {
        let al = ar.left + 12.0;
        let ar_r = ar.right - 12.0;
        let search_r = D2D_RECT_F {
            left: al,
            top: ar.top + 10.0,
            right: ar_r,
            bottom: ar.top + 42.0,
        };
        apps_search_rect = Some(search_r);

        let pwr_y0 = ar.bottom - 38.0;
        let pwr_y1 = ar.bottom - 10.0;
        apps_power_rects.push((
            PowerAction::Settings,
            D2D_RECT_F {
                left: al,
                top: pwr_y0,
                right: (al + 92.0).min(ar_r - 40.0),
                bottom: pwr_y1,
            },
        ));
        apps_power_rects.push((
            PowerAction::PowerMenu,
            D2D_RECT_F {
                left: ar_r - 32.0,
                top: pwr_y0,
                right: ar_r,
                bottom: pwr_y1,
            },
        ));

        let list_top = search_r.bottom + 8.0;
        let list_bottom = pwr_y0 - 8.0;
        apps_list_area = Some(D2D_RECT_F {
            left: ar.left,
            top: list_top,
            right: ar.right,
            bottom: list_bottom,
        });

        if !apps_is_search {
            apps_is_grid = true;
            let avail_w = (ar_r - al - 6.0).max(160.0);
            let gap_x = 6.0f32;
            let gap_y = 6.0f32;
            let cols = (((avail_w + gap_x) / (76.0 + gap_x)).floor() as usize).clamp(3, 5);
            apps_grid_cols = cols;
            let cell_w = (avail_w - gap_x * (cols as f32 - 1.0)) / cols as f32;
            let cell_h = 74.0f32;

            let pinned_count = apps_pinned_count.min(apps_filtered.len());
            let unpinned_count = apps_filtered.len().saturating_sub(pinned_count);
            let pinned_rows = pinned_count.div_ceil(cols);
            let unpinned_rows = unpinned_count.div_ceil(cols);
            let total_rows = pinned_rows + unpinned_rows;
            apps_total_rows = total_rows;

            let avail_h = (list_bottom - list_top).max(cell_h);
            let vis_rows = (((avail_h + gap_y) / (cell_h + gap_y)).floor() as usize).max(1);
            apps_visible_rows = vis_rows;
            let max_scroll = total_rows.saturating_sub(vis_rows);
            let eff_scroll = apps_scroll.min(max_scroll);
            let show_divider = pinned_count > 0 && unpinned_count > 0;

            let mut cur_y = list_top;
            for row in eff_scroll..total_rows {
                if show_divider && row == pinned_rows && row > eff_scroll {
                    apps_divider_y = Some(cur_y + 3.0);
                    cur_y += 10.0;
                }
                if cur_y + cell_h > list_bottom + 4.0 {
                    break;
                }
                if row < pinned_rows {
                    let row_start = row * cols;
                    let row_end = (row_start + cols).min(pinned_count);
                    for (col, abs) in (row_start..row_end).enumerate() {
                        let x0 = al + col as f32 * (cell_w + gap_x);
                        apps_row_rects.push((
                            abs,
                            D2D_RECT_F {
                                left: x0,
                                top: cur_y,
                                right: x0 + cell_w,
                                bottom: cur_y + cell_h,
                            },
                        ));
                    }
                } else {
                    let u_row = row - pinned_rows;
                    let row_start = pinned_count + u_row * cols;
                    let row_end = (row_start + cols).min(apps_filtered.len());
                    for (col, abs) in (row_start..row_end).enumerate() {
                        let x0 = al + col as f32 * (cell_w + gap_x);
                        apps_row_rects.push((
                            abs,
                            D2D_RECT_F {
                                left: x0,
                                top: cur_y,
                                right: x0 + cell_w,
                                bottom: cur_y + cell_h,
                            },
                        ));
                    }
                }
                cur_y += cell_h + gap_y;
            }
        } else {
            let row_h = 34.0f32;
            let avail_h = (list_bottom - list_top).max(row_h);
            let max_rows = (avail_h / row_h).floor().max(1.0) as usize;
            apps_total_rows = apps_filtered.len();
            apps_visible_rows = max_rows;
            let max_scroll = apps_filtered.len().saturating_sub(max_rows);
            let eff_scroll = apps_scroll.min(max_scroll);

            let mut y = list_top;
            for rel in 0..max_rows {
                let abs = eff_scroll + rel;
                if abs >= apps_filtered.len() {
                    break;
                }
                if y + row_h > list_bottom + 2.0 {
                    break;
                }
                apps_row_rects.push((
                    abs,
                    D2D_RECT_F {
                        left: al,
                        top: y,
                        right: ar_r - 4.0,
                        bottom: y + row_h - 2.0,
                    },
                ));
                y += row_h;
            }
        }
    }

    let mut tray_list_area = None;
    let mut tray_total_rows = 0usize;
    let mut tray_visible_rows = 0usize;
    let mut tray_item_rects = Vec::new();
    if let Some(tr) = tray_rect {
        let tl = tr.left + 12.0;
        let tr_r = tr.right - 12.0;
        let top = tr.top + 34.0;
        let bot = tr.bottom - 10.0;
        tray_list_area = Some(D2D_RECT_F {
            left: tr.left,
            top: top - 2.0,
            right: tr.right,
            bottom: bot + 2.0,
        });
        let tgap = 6.0f32;
        let full_w = (tr_r - tl).max(120.0);
        let cols = (((full_w + tgap) / (38.0 + tgap)).floor() as usize).clamp(4, 8);
        let total_rows = tray_items.len().div_ceil(cols);
        tray_total_rows = total_rows;

        let est_cw = (full_w - tgap * (cols as f32 - 1.0)) / cols as f32;
        let ch = est_cw.clamp(30.0, 40.0);
        let vis_rows = (((bot - top + tgap) / (ch + tgap)).floor() as usize).clamp(1, 10);
        tray_visible_rows = vis_rows;

        let scrollable = total_rows > vis_rows;
        let grid_r = if scrollable { tr_r - 8.0 } else { tr_r };
        let cw = ((grid_r - tl) - tgap * (cols as f32 - 1.0)) / cols as f32;
        let cell_h = cw.clamp(30.0, 40.0);
        let max_scroll = total_rows.saturating_sub(vis_rows);
        let eff_scroll = tray_scroll.min(max_scroll);

        let start_idx = eff_scroll * cols;
        for (vis_i, (abs_idx, _)) in tray_items
            .iter()
            .enumerate()
            .skip(start_idx)
            .take(cols * vis_rows)
            .enumerate()
        {
            let c = vis_i % cols;
            let r = vis_i / cols;
            let x0 = tl + c as f32 * (cw + tgap);
            let y0 = top + r as f32 * (cell_h + tgap);
            if y0 + cell_h <= bot + 3.0 {
                tray_item_rects.push((
                    abs_idx,
                    D2D_RECT_F {
                        left: x0,
                        top: y0,
                        right: x0 + cw,
                        bottom: y0 + cell_h,
                    },
                ));
            }
        }
    }

    let mut media_prev_rect = None;
    let mut media_play_rect = None;
    let mut media_next_rect = None;
    let mut media_seek_rect = None;
    if let Some(mr) = media_rect {
        let ml = mr.left + 12.0;
        let mr_r = mr.right - 12.0;
        let btn_y1 = mr.bottom - 10.0;
        let btn_y0 = btn_y1 - 26.0;
        let cx = (ml + mr_r) * 0.5;
        media_prev_rect = Some(D2D_RECT_F {
            left: cx - 54.0,
            top: btn_y0,
            right: cx - 22.0,
            bottom: btn_y1,
        });
        media_play_rect = Some(D2D_RECT_F {
            left: cx - 16.0,
            top: btn_y0,
            right: cx + 16.0,
            bottom: btn_y1,
        });
        media_next_rect = Some(D2D_RECT_F {
            left: cx + 22.0,
            top: btn_y0,
            right: cx + 54.0,
            bottom: btn_y1,
        });
        media_seek_rect = Some(D2D_RECT_F {
            left: ml,
            top: btn_y0 - 14.0,
            right: mr_r,
            bottom: btn_y0 - 4.0,
        });
    }

    UnifiedLayout {
        width_dip,
        height_dip,
        controls_rect,
        notifications_rect,
        calendar_rect,
        apps_rect,
        usage_rect,
        tray_rect,
        media_rect,
        mute_rect,
        volume_track_rect,
        volume_row_rect,
        audio_picker_btn_rect,
        brightness_row_rect,
        brightness_track_rect,
        brightness_picker_btn_rect,
        brightness_monitor_sliders,
        subview_back_rect,
        subview_scan_rect,
        subview_list_area,
        visible_subview_rows,
        audio_device_rects,
        bt_device_rects,
        wifi_net_rects,
        tiles,
        clear_all_rect,
        silent_btn_rect,
        grant_access_rect,
        visible_notif_cards,
        dismiss_rects,
        cal_header_rect,
        cal_prev_rect,
        cal_next_rect,
        apps_search_rect,
        apps_list_area,
        apps_is_grid,
        apps_grid_cols,
        apps_total_rows,
        apps_visible_rows,
        apps_row_rects,
        apps_divider_y,
        apps_power_rects,
        tray_list_area,
        tray_total_rows,
        tray_visible_rows,
        tray_item_rects,
        media_prev_rect,
        media_play_rect,
        media_next_rect,
        media_seek_rect,
    }
}

pub struct UnifiedRenderInput<'a> {
    pub audio: &'a AudioState,
    pub audio_total_count: usize,
    pub brightness: &'a BrightnessState,
    pub bt: &'a BluetoothListState,
    pub wifi: &'a WifiListState,
    pub subview: ControlsSubView,
    pub subview_scroll: usize,
    pub status: &'a SystemControlStatus,
    pub hover_tile: Option<&'a str>,
    pub hover_subview_key: Option<&'a str>,
    pub pending_tiles: &'a HashMap<String, f32>,
    pub pressed_tile: Option<(&'a str, f32)>,
    pub notifs: &'a NotificationState,
    pub notif_scroll: usize,
    pub month_offset: i32,
    pub apps_query: &'a str,
    pub apps_filtered: &'a [&'a StartAppEntry],
    pub apps_selected: Option<usize>,
    pub apps_hover_power: Option<PowerAction>,
    pub apps_confirm_power: Option<PowerAction>,
    pub usage: &'a [ToolUsage],
    pub tray_items: &'a [TrayAppItem],
    pub tray_hover: Option<usize>,
    pub tray_scroll: usize,
    pub media: &'a MediaState,
    pub hover_media_btn: Option<MediaAction>,
}

pub struct UnifiedCenterSurface {
    rt: ID2D1HwndRenderTarget,
    bitmaps: HashMap<String, ID2D1Bitmap>,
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

    fn upload_bitmap(&mut self, key: &str, bmp: &IconBitmap) -> Option<ID2D1Bitmap> {
        if let Some(existing) = self.bitmaps.get(key) {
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
            let created = self
                .rt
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
            self.bitmaps.insert(key.to_string(), created.clone());
            Some(created)
        }
    }

    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        layout: &UnifiedLayout,
        input: &UnifiedRenderInput<'_>,
        icon_cache: &mut IconCache,
    ) {
        let mut app_icons: Vec<Option<ID2D1Bitmap>> = Vec::new();
        if layout.apps_rect.is_some() {
            app_icons.reserve(layout.apps_row_rects.len());
            for &(abs_idx, _) in &layout.apps_row_rects {
                if let Some(entry) = input.apps_filtered.get(abs_idx) {
                    if entry.kind == StartEntryKind::WindowsSetting {
                        app_icons.push(None);
                    } else {
                        let icon_src = entry.icon_path.as_deref().unwrap_or(&entry.lnk_path);
                        if let Some(existing) = self.bitmaps.get(icon_src) {
                            app_icons.push(Some(existing.clone()));
                        } else {
                            let bmp = icon_cache.get_for_path(icon_src);
                            app_icons.push(self.upload_bitmap(icon_src, &bmp));
                        }
                    }
                } else {
                    app_icons.push(None);
                }
            }
        }

        let mut tray_icons: Vec<Option<ID2D1Bitmap>> = Vec::new();
        if layout.tray_rect.is_some() {
            tray_icons.reserve(layout.tray_item_rects.len());
            for &(idx, _) in &layout.tray_item_rects {
                if let Some(item) = input.tray_items.get(idx) {
                    let key = if item.is_riceland {
                        "__riceland_logo__".to_string()
                    } else {
                        format!(
                            "tray:{}",
                            item.aumid
                                .as_deref()
                                .unwrap_or(&item.exe_path)
                                .to_lowercase()
                        )
                    };
                    if let Some(existing) = self.bitmaps.get(&key) {
                        tray_icons.push(Some(existing.clone()));
                    } else {
                        let bmp = if item.is_riceland {
                            icon_cache.get_riceland_logo()
                        } else {
                            icon_cache.get_for_tray_app(
                                &item.exe_path,
                                item.aumid.as_deref(),
                                item.icon_snapshot.as_deref(),
                            )
                        };
                        tray_icons.push(self.upload_bitmap(&key, &bmp));
                    }
                } else {
                    tray_icons.push(None);
                }
            }
        }

        let media_cover_bmp = if layout.media_rect.is_some() {
            input.media.cover_art.as_ref().and_then(|bmp| {
                let key = format!("cover:{}", input.media.cover_key);
                self.upload_bitmap(&key, bmp)
            })
        } else {
            None
        };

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
                layout.apps_rect,
                layout.usage_rect,
                layout.tray_rect,
                layout.media_rect,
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

            if let Some(cr) = layout.controls_rect {
                let c_l = cr.left + 12.0;
                let c_r = cr.right - 12.0;

                if input.subview != ControlsSubView::Main {
                    if let Some(back_r) = layout.subview_back_rect {
                        if let Some(ref tb) = text_b {
                            let cx = back_r.left + 7.0;
                            let cy = (back_r.top + back_r.bottom) * 0.5;
                            self.rt.DrawLine(
                                D2D_POINT_2F {
                                    x: cx + 2.5,
                                    y: cy - 3.6,
                                },
                                D2D_POINT_2F { x: cx - 1.5, y: cy },
                                tb,
                                1.6,
                                &d2d.round_stroke,
                            );
                            self.rt.DrawLine(
                                D2D_POINT_2F { x: cx - 1.5, y: cy },
                                D2D_POINT_2F {
                                    x: cx + 2.5,
                                    y: cy + 3.6,
                                },
                                tb,
                                1.6,
                                &d2d.round_stroke,
                            );
                            let title = match input.subview {
                                ControlsSubView::AudioOutputs => "Sound Output",
                                ControlsSubView::Brightness => "Display Brightness",
                                ControlsSubView::Bluetooth => "Bluetooth",
                                ControlsSubView::Wifi => "Wi-Fi",
                                ControlsSubView::Main => "Quick Controls",
                            };
                            let tw: Vec<u16> = title.encode_utf16().collect();
                            let tr = D2D_RECT_F {
                                left: back_r.left + 18.0,
                                top: back_r.top,
                                right: c_r,
                                bottom: back_r.bottom,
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
                    }

                    let total_rows = match input.subview {
                        ControlsSubView::AudioOutputs => input.audio_total_count,
                        ControlsSubView::Brightness => {
                            let n = input.brightness.monitors.len();
                            if n >= 2 {
                                n + 1
                            } else {
                                n
                            }
                        }
                        ControlsSubView::Bluetooth => input.bt.devices.len(),
                        ControlsSubView::Wifi => input.wifi.networks.len(),
                        ControlsSubView::Main => 0,
                    };

                    match input.subview {
                        ControlsSubView::AudioOutputs => {
                            for (dev_id, dev_name, is_default, rect) in &layout.audio_device_rects {
                                let is_hover = input.hover_subview_key == Some(dev_id.as_str());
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
                        }
                        ControlsSubView::Bluetooth => {
                            if layout.bt_device_rects.is_empty() {
                                if let Some(ref mb) = muted_b {
                                    let msg = if input.bt.scanning {
                                        "Scanning for Bluetooth devices…"
                                    } else {
                                        "No Bluetooth devices found"
                                    };
                                    let mw: Vec<u16> = msg.encode_utf16().collect();
                                    let mr = D2D_RECT_F {
                                        left: c_l,
                                        top: cr.top + 80.0,
                                        right: c_r,
                                        bottom: cr.top + 110.0,
                                    };
                                    self.rt.DrawText(
                                        &mw,
                                        &d2d.tray_footer_format,
                                        &mr,
                                        mb,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                            } else {
                                for &(addr, rect) in &layout.bt_device_rects {
                                    let Some(dev) =
                                        input.bt.devices.iter().find(|d| d.address == addr)
                                    else {
                                        continue;
                                    };
                                    let key_str = format!("bt:{addr}");
                                    let is_hover =
                                        input.hover_subview_key == Some(key_str.as_str());
                                    let is_busy = input.bt.busy_address == Some(addr);
                                    let drr = D2D1_ROUNDED_RECT {
                                        rect,
                                        radiusX: 6.0,
                                        radiusY: 6.0,
                                    };
                                    let fill = if dev.connected || is_busy {
                                        accent_soft_b.as_ref().or(surf_b.as_ref())
                                    } else if is_hover {
                                        hover_b.as_ref().or(surf_b.as_ref())
                                    } else {
                                        surf_b.as_ref()
                                    };
                                    if let Some(f) = fill {
                                        self.rt.FillRoundedRectangle(&drr, f);
                                    }
                                    if dev.connected || is_busy {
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
                                        let nw: Vec<u16> = dev.name.encode_utf16().collect();
                                        let nr = D2D_RECT_F {
                                            left: rect.left + 20.0,
                                            top: rect.top,
                                            right: rect.right - 72.0,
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
                                    let state_txt = if is_busy {
                                        if dev.connected {
                                            "Disconnecting"
                                        } else {
                                            "Connecting"
                                        }
                                    } else if dev.connected {
                                        "Connected"
                                    } else if dev.paired {
                                        "Paired"
                                    } else {
                                        "Pair"
                                    };
                                    if let Some(ref mb) = muted_b {
                                        let sw: Vec<u16> = state_txt.encode_utf16().collect();
                                        let sr = D2D_RECT_F {
                                            left: rect.right - 74.0,
                                            top: rect.top,
                                            right: rect.right - 8.0,
                                            bottom: rect.bottom,
                                        };
                                        self.rt.DrawText(
                                            &sw,
                                            &d2d.popover_value_format,
                                            &sr,
                                            if dev.connected || is_busy {
                                                accent_b.as_ref().unwrap_or(mb)
                                            } else {
                                                mb
                                            },
                                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                            DWRITE_MEASURING_MODE_NATURAL,
                                        );
                                    }
                                }
                            }
                        }
                        ControlsSubView::Wifi => {
                            if layout.wifi_net_rects.is_empty() {
                                if let Some(ref mb) = muted_b {
                                    let msg = if input.wifi.scanning {
                                        "Scanning for Wi-Fi networks…"
                                    } else {
                                        "No Wi-Fi networks found"
                                    };
                                    let mw: Vec<u16> = msg.encode_utf16().collect();
                                    let mr = D2D_RECT_F {
                                        left: c_l,
                                        top: cr.top + 80.0,
                                        right: c_r,
                                        bottom: cr.top + 110.0,
                                    };
                                    self.rt.DrawText(
                                        &mw,
                                        &d2d.tray_footer_format,
                                        &mr,
                                        mb,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                            } else {
                                for (ssid, rect) in &layout.wifi_net_rects {
                                    let Some(net) =
                                        input.wifi.networks.iter().find(|n| &n.ssid == ssid)
                                    else {
                                        continue;
                                    };
                                    let key_str = format!("wifi:{ssid}");
                                    let is_hover =
                                        input.hover_subview_key == Some(key_str.as_str());
                                    let is_busy =
                                        input.wifi.busy_ssid.as_deref() == Some(ssid.as_str());
                                    let drr = D2D1_ROUNDED_RECT {
                                        rect: *rect,
                                        radiusX: 6.0,
                                        radiusY: 6.0,
                                    };
                                    let fill = if net.connected || is_busy {
                                        accent_soft_b.as_ref().or(surf_b.as_ref())
                                    } else if is_hover {
                                        hover_b.as_ref().or(surf_b.as_ref())
                                    } else {
                                        surf_b.as_ref()
                                    };
                                    if let Some(f) = fill {
                                        self.rt.FillRoundedRectangle(&drr, f);
                                    }
                                    if net.connected || is_busy {
                                        if let Some(ref ab) = accent_b {
                                            self.rt.DrawRoundedRectangle(&drr, ab, 1.0, None);
                                        }
                                    }
                                    if let Some(ref tb) = text_b {
                                        let bars = net.signal.div_ceil(25).clamp(1, 4);
                                        let bx = rect.left + 8.0;
                                        let by = rect.bottom - 7.0;
                                        for k in 0..4u32 {
                                            let bh = 3.0 + k as f32 * 2.5;
                                            let col = if k < bars {
                                                if net.connected {
                                                    accent_b.as_ref().unwrap_or(tb)
                                                } else {
                                                    tb
                                                }
                                            } else {
                                                muted_b.as_ref().unwrap_or(tb)
                                            };
                                            self.rt.DrawLine(
                                                D2D_POINT_2F {
                                                    x: bx + k as f32 * 3.0,
                                                    y: by,
                                                },
                                                D2D_POINT_2F {
                                                    x: bx + k as f32 * 3.0,
                                                    y: by - bh,
                                                },
                                                col,
                                                1.6,
                                                &d2d.round_stroke,
                                            );
                                        }
                                        let nw: Vec<u16> = net.ssid.encode_utf16().collect();
                                        let nr = D2D_RECT_F {
                                            left: rect.left + 25.0,
                                            top: rect.top,
                                            right: rect.right - 74.0,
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
                                    let right_lbl = if is_busy {
                                        if net.connected {
                                            "Disconnecting".to_string()
                                        } else {
                                            "Connecting".to_string()
                                        }
                                    } else if net.connected {
                                        "Connected".to_string()
                                    } else if net.secured {
                                        format!("{}%", net.signal)
                                    } else {
                                        format!("Open · {}%", net.signal)
                                    };
                                    if let Some(ref mb) = muted_b {
                                        let sw: Vec<u16> = right_lbl.encode_utf16().collect();
                                        let sr = D2D_RECT_F {
                                            left: rect.right - 76.0,
                                            top: rect.top,
                                            right: rect.right - 8.0,
                                            bottom: rect.bottom,
                                        };
                                        self.rt.DrawText(
                                            &sw,
                                            &d2d.popover_value_format,
                                            &sr,
                                            if net.connected || is_busy {
                                                accent_b.as_ref().unwrap_or(mb)
                                            } else {
                                                mb
                                            },
                                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                            DWRITE_MEASURING_MODE_NATURAL,
                                        );
                                    }
                                }
                            }
                        }
                        ControlsSubView::Brightness => {
                            if layout.brightness_monitor_sliders.is_empty() {
                                if let Some(ref mb) = muted_b {
                                    let msg = if input.brightness.loading {
                                        "Detecting DDC/CI displays…"
                                    } else {
                                        "No DDC/CI displays found (enable DDC/CI in monitor OSD)"
                                    };
                                    let mw: Vec<u16> = msg.encode_utf16().collect();
                                    let mr = D2D_RECT_F {
                                        left: c_l,
                                        top: cr.top + 74.0,
                                        right: c_r,
                                        bottom: cr.top + 114.0,
                                    };
                                    self.rt.DrawText(
                                        &mw,
                                        &d2d.tray_footer_format,
                                        &mr,
                                        mb,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                            } else {
                                for (mon_id, mon_name, pct, row_r, track_r) in
                                    &layout.brightness_monitor_sliders
                                {
                                    let is_all = mon_id == "__all__";
                                    let rrr = D2D1_ROUNDED_RECT {
                                        rect: *row_r,
                                        radiusX: 7.0,
                                        radiusY: 7.0,
                                    };
                                    let fill = if is_all {
                                        accent_soft_b.as_ref().or(surf_b.as_ref())
                                    } else {
                                        surf_b.as_ref()
                                    };
                                    if let Some(f) = fill {
                                        self.rt.FillRoundedRectangle(&rrr, f);
                                    }
                                    if is_all {
                                        if let Some(ref ab) = accent_b {
                                            self.rt.DrawRoundedRectangle(&rrr, ab, 0.9, None);
                                        }
                                    }
                                    if let Some(ref tb) = text_b {
                                        let nw: Vec<u16> = mon_name.encode_utf16().collect();
                                        let nr = D2D_RECT_F {
                                            left: row_r.left + 10.0,
                                            top: row_r.top + 2.0,
                                            right: row_r.right - 46.0,
                                            bottom: row_r.top + 18.0,
                                        };
                                        self.rt.DrawText(
                                            &nw,
                                            &d2d.popover_label_format,
                                            &nr,
                                            tb,
                                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                            DWRITE_MEASURING_MODE_NATURAL,
                                        );
                                        let pw: Vec<u16> =
                                            format!("{pct}%").encode_utf16().collect();
                                        let pr = D2D_RECT_F {
                                            left: row_r.right - 44.0,
                                            top: row_r.top + 2.0,
                                            right: row_r.right - 10.0,
                                            bottom: row_r.top + 18.0,
                                        };
                                        self.rt.DrawText(
                                            &pw,
                                            &d2d.popover_value_format,
                                            &pr,
                                            tb,
                                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                            DWRITE_MEASURING_MODE_NATURAL,
                                        );
                                    }
                                    let cy = (track_r.top + track_r.bottom) * 0.5;
                                    let tw = (track_r.right - track_r.left).max(1.0);
                                    let frac = (*pct as f32 / 100.0).clamp(0.0, 1.0);
                                    let fx = track_r.left + tw * frac;
                                    if let Some(ref bb) = bg_b {
                                        let bg_bar = D2D1_ROUNDED_RECT {
                                            rect: D2D_RECT_F {
                                                left: track_r.left,
                                                top: cy - 2.4,
                                                right: track_r.right,
                                                bottom: cy + 2.4,
                                            },
                                            radiusX: 2.4,
                                            radiusY: 2.4,
                                        };
                                        self.rt.FillRoundedRectangle(&bg_bar, bb);
                                    }
                                    if frac > 0.01 {
                                        if let Some(ref ab) = accent_b {
                                            let fg_bar = D2D1_ROUNDED_RECT {
                                                rect: D2D_RECT_F {
                                                    left: track_r.left,
                                                    top: cy - 2.4,
                                                    right: fx.max(track_r.left + 4.8),
                                                    bottom: cy + 2.4,
                                                },
                                                radiusX: 2.4,
                                                radiusY: 2.4,
                                            };
                                            self.rt.FillRoundedRectangle(&fg_bar, ab);
                                        }
                                    }
                                    if let Some(ref ab) = accent_b {
                                        self.rt.FillEllipse(
                                            &D2D1_ELLIPSE {
                                                point: D2D_POINT_2F { x: fx, y: cy },
                                                radiusX: 4.8,
                                                radiusY: 4.8,
                                            },
                                            ab,
                                        );
                                    }
                                }
                            }
                        }
                        ControlsSubView::Main => {}
                    }

                    if total_rows > layout.visible_subview_rows && layout.visible_subview_rows > 0 {
                        if let Some(area) = layout.subview_list_area {
                            let list_top = area.top + 2.0;
                            let list_h = (area.bottom - list_top - 2.0).max(20.0);
                            let max_scroll = total_rows.saturating_sub(layout.visible_subview_rows);
                            let eff = input.subview_scroll.min(max_scroll);
                            let thumb_h =
                                ((layout.visible_subview_rows as f32 / total_rows as f32) * list_h)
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
                    }

                    if let Some(scan_r) = layout.subview_scan_rect {
                        let scanning = match input.subview {
                            ControlsSubView::Bluetooth => input.bt.scanning,
                            ControlsSubView::Wifi => input.wifi.scanning,
                            ControlsSubView::Brightness => input.brightness.loading,
                            _ => false,
                        };
                        let srr = D2D1_ROUNDED_RECT {
                            rect: scan_r,
                            radiusX: 6.0,
                            radiusY: 6.0,
                        };
                        if scanning {
                            if let Some(ref asb) = accent_soft_b {
                                self.rt.FillRoundedRectangle(&srr, asb);
                            }
                            if let Some(ref ab) = accent_b {
                                self.rt.DrawRoundedRectangle(&srr, ab, 1.0, None);
                            }
                        } else if let Some(ref sb) = surf_b {
                            self.rt.FillRoundedRectangle(&srr, sb);
                        }
                        if let Some(ref tb) = text_b {
                            let lbl = match (input.subview, scanning) {
                                (ControlsSubView::Bluetooth, true) => "Scanning for devices…",
                                (ControlsSubView::Bluetooth, false) => "Scan for devices",
                                (ControlsSubView::Wifi, true) => "Scanning networks…",
                                (ControlsSubView::Wifi, false) => "Scan for networks",
                                (ControlsSubView::Brightness, true) => "Detecting displays…",
                                (ControlsSubView::Brightness, false) => "Refresh displays",
                                _ => "Scan",
                            };
                            let lw: Vec<u16> = lbl.encode_utf16().collect();
                            self.rt.DrawText(
                                &lw,
                                &d2d.tray_footer_format,
                                &scan_r,
                                if scanning {
                                    accent_b.as_ref().unwrap_or(tb)
                                } else {
                                    tb
                                },
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                } else if let (Some(mr), Some(tr), Some(ap)) = (
                    layout.mute_rect,
                    layout.volume_track_rect,
                    layout.audio_picker_btn_rect,
                ) {
                    if let Some(ref tb) = text_b {
                        let hw: Vec<u16> = "Quick Controls".encode_utf16().collect();
                        let hr = D2D_RECT_F {
                            left: c_l,
                            top: cr.top + 9.0,
                            right: c_l + 110.0,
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
                        let dw: Vec<u16> = input.audio.device_name.encode_utf16().collect();
                        let dr = D2D_RECT_F {
                            left: c_l + 106.0,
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
                        let b = if input.audio.muted {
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
                        if input.audio.muted {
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
                    let fill_frac = if input.audio.muted {
                        0.0
                    } else {
                        input.audio.volume.clamp(0.0, 1.0)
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
                        let pct = if input.audio.muted {
                            "Mute".to_string()
                        } else {
                            format!("{}%", (input.audio.volume * 100.0).round() as u32)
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
                    if let Some(ref sb) = surf_b {
                        self.rt.FillRoundedRectangle(&ap_rr, sb);
                    }
                    if let Some(ref tb) = text_b {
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
                                tb,
                                1.4,
                                &d2d.round_stroke,
                            );
                        }
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx + 2.8,
                                y: cy - 3.0,
                            },
                            D2D_POINT_2F { x: cx + 5.8, y: cy },
                            tb,
                            1.5,
                            &d2d.round_stroke,
                        );
                        self.rt.DrawLine(
                            D2D_POINT_2F { x: cx + 5.8, y: cy },
                            D2D_POINT_2F {
                                x: cx + 2.8,
                                y: cy + 3.0,
                            },
                            tb,
                            1.5,
                            &d2d.round_stroke,
                        );
                    }

                    if let (Some(bt), Some(bp)) = (
                        layout.brightness_track_rect,
                        layout.brightness_picker_btn_rect,
                    ) {
                        let sun_r = D2D_RECT_F {
                            left: c_l,
                            top: bp.top,
                            right: c_l + 26.0,
                            bottom: bp.bottom,
                        };
                        if let Some(ref sb) = surf_b {
                            let srr = D2D1_ROUNDED_RECT {
                                rect: sun_r,
                                radiusX: 6.0,
                                radiusY: 6.0,
                            };
                            self.rt.FillRoundedRectangle(&srr, sb);
                        }
                        if let Some(ref tb) = text_b {
                            let scx = (sun_r.left + sun_r.right) * 0.5;
                            let scy = (sun_r.top + sun_r.bottom) * 0.5;
                            draw_sun_glyph(&self.rt, scx, scy, tb, &d2d.round_stroke);
                        }

                        let has_mons = !input.brightness.monitors.is_empty();
                        let avg_pct = input.brightness.average_percent();
                        let b_frac = if has_mons {
                            (avg_pct as f32 / 100.0).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let bcy = (bt.top + bt.bottom) * 0.5;
                        let btw = (bt.right - bt.left).max(1.0);
                        let bfx = bt.left + btw * b_frac;
                        if let Some(ref sb) = surf_b {
                            let bg_bar = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: bt.left,
                                    top: bcy - 2.6,
                                    right: bt.right,
                                    bottom: bcy + 2.6,
                                },
                                radiusX: 2.6,
                                radiusY: 2.6,
                            };
                            self.rt.FillRoundedRectangle(&bg_bar, sb);
                        }
                        if has_mons && b_frac > 0.01 {
                            if let Some(ref ab) = accent_b {
                                let fg_bar = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: bt.left,
                                        top: bcy - 2.6,
                                        right: bfx.max(bt.left + 5.2),
                                        bottom: bcy + 2.6,
                                    },
                                    radiusX: 2.6,
                                    radiusY: 2.6,
                                };
                                self.rt.FillRoundedRectangle(&fg_bar, ab);
                            }
                        }
                        if has_mons {
                            if let Some(ref ab) = accent_b {
                                self.rt.FillEllipse(
                                    &D2D1_ELLIPSE {
                                        point: D2D_POINT_2F { x: bfx, y: bcy },
                                        radiusX: 5.0,
                                        radiusY: 5.0,
                                    },
                                    ab,
                                );
                            }
                        }
                        if let Some(ref tb) = text_b {
                            let pct_str = if has_mons {
                                format!("{avg_pct}%")
                            } else if input.brightness.loading {
                                "…".to_string()
                            } else {
                                "—".to_string()
                            };
                            let pw: Vec<u16> = pct_str.encode_utf16().collect();
                            let pr = D2D_RECT_F {
                                left: bt.right + 4.0,
                                top: bt.top,
                                right: bp.left - 4.0,
                                bottom: bt.bottom,
                            };
                            self.rt.DrawText(
                                &pw,
                                &d2d.popover_value_format,
                                &pr,
                                if has_mons {
                                    tb
                                } else {
                                    muted_b.as_ref().unwrap_or(tb)
                                },
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }

                        let bp_rr = D2D1_ROUNDED_RECT {
                            rect: bp,
                            radiusX: 6.0,
                            radiusY: 6.0,
                        };
                        if let Some(ref sb) = surf_b {
                            self.rt.FillRoundedRectangle(&bp_rr, sb);
                        }
                        if let Some(ref tb) = text_b {
                            let bcx = (bp.left + bp.right) * 0.5;
                            let bcy2 = (bp.top + bp.bottom) * 0.5;
                            self.rt.DrawLine(
                                D2D_POINT_2F {
                                    x: bcx - 2.0,
                                    y: bcy2 - 3.6,
                                },
                                D2D_POINT_2F {
                                    x: bcx + 2.2,
                                    y: bcy2,
                                },
                                tb,
                                1.5,
                                &d2d.round_stroke,
                            );
                            self.rt.DrawLine(
                                D2D_POINT_2F {
                                    x: bcx + 2.2,
                                    y: bcy2,
                                },
                                D2D_POINT_2F {
                                    x: bcx - 2.0,
                                    y: bcy2 + 3.6,
                                },
                                tb,
                                1.5,
                                &d2d.round_stroke,
                            );
                        }
                    }

                    for tile in &layout.tiles {
                        let is_active = tile_is_active(&tile.id, input.status);
                        let is_hover = input.hover_tile == Some(tile.id.as_str());
                        let pending_elapsed = input.pending_tiles.get(&tile.id).copied();
                        let pressed_elapsed = input
                            .pressed_tile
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

                        let right_text_limit = tile
                            .chevron_rect
                            .map(|c| c.left - 3.0)
                            .unwrap_or(rect.right - 20.0);

                        let sub = if pending_elapsed.is_some() {
                            "Switching…".to_string()
                        } else if tile.is_custom {
                            "Custom".to_string()
                        } else {
                            match tile.id.as_str() {
                                "wifi" => {
                                    if input.status.wifi_on == Some(false) {
                                        "Off".into()
                                    } else if let Some(conn) =
                                        input.wifi.networks.iter().find(|n| n.connected)
                                    {
                                        conn.ssid.clone()
                                    } else {
                                        "Network".into()
                                    }
                                }
                                "bluetooth" => {
                                    if input.status.bluetooth_on == Some(false) {
                                        "Off".into()
                                    } else if let Some(conn) =
                                        input.bt.devices.iter().find(|d| d.connected)
                                    {
                                        conn.name.clone()
                                    } else {
                                        "On".into()
                                    }
                                }
                                "night_light" => {
                                    if input.status.night_light_on {
                                        "On".into()
                                    } else {
                                        "Off".into()
                                    }
                                }
                                "focus" => {
                                    if input.status.focus_on {
                                        "Do Not Disturb".into()
                                    } else {
                                        "Off".into()
                                    }
                                }
                                "airplane" => {
                                    if input.status.airplane_on {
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
                                    right: right_text_limit,
                                    bottom: rect.bottom - 2.0,
                                }
                            } else {
                                D2D_RECT_F {
                                    left: rect.left + 9.0,
                                    top: rect.top + 3.0,
                                    right: right_text_limit,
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
                                    right: right_text_limit,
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

                        if let Some(chev_r) = tile.chevron_rect {
                            if let Some(ref bb) = border_b {
                                self.rt.DrawLine(
                                    D2D_POINT_2F {
                                        x: chev_r.left,
                                        y: rect.top + 7.0,
                                    },
                                    D2D_POINT_2F {
                                        x: chev_r.left,
                                        y: rect.bottom - 7.0,
                                    },
                                    bb,
                                    0.9,
                                    None,
                                );
                            }
                            if let Some(ref tb) = text_b {
                                let cx = (chev_r.left + chev_r.right) * 0.5;
                                let cy = (chev_r.top + chev_r.bottom) * 0.5;
                                let cb = if is_active {
                                    accent_b.as_ref().unwrap_or(tb)
                                } else {
                                    tb
                                };
                                self.rt.DrawLine(
                                    D2D_POINT_2F {
                                        x: cx - 2.0,
                                        y: cy - 3.6,
                                    },
                                    D2D_POINT_2F { x: cx + 2.0, y: cy },
                                    cb,
                                    1.6,
                                    &d2d.round_stroke,
                                );
                                self.rt.DrawLine(
                                    D2D_POINT_2F { x: cx + 2.0, y: cy },
                                    D2D_POINT_2F {
                                        x: cx - 2.0,
                                        y: cy + 3.6,
                                    },
                                    cb,
                                    1.6,
                                    &d2d.round_stroke,
                                );
                            }
                        } else if let Some(elapsed) = pending_elapsed {
                            if let Some(ref ab) = accent_b {
                                let scx = rect.right - 13.0;
                                let scy = (rect.top + rect.bottom) * 0.5;
                                let angle = elapsed * 7.5;
                                let r = 4.4f32;
                                for k in 0..3 {
                                    let a = angle + k as f32 * 0.75;
                                    self.rt.FillEllipse(
                                        &D2D1_ELLIPSE {
                                            point: D2D_POINT_2F {
                                                x: scx + a.cos() * r,
                                                y: scy + a.sin() * r,
                                            },
                                            radiusX: 1.35 - k as f32 * 0.25,
                                            radiusY: 1.35 - k as f32 * 0.25,
                                        },
                                        ab,
                                    );
                                }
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
                let has_notifs = input.notifs.access_allowed && !input.notifs.items.is_empty();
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
                    let nh = if input.notifs.items.is_empty() {
                        "Notifications".to_string()
                    } else {
                        format!("Notifications ({})", input.notifs.items.len())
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
                    if input.status.focus_on {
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
                        let b = if input.status.focus_on {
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
                                point: D2D_POINT_2F { x: cx, y: cy + 4.4 },
                                radiusX: 1.25,
                                radiusY: 1.25,
                            },
                            b,
                        );
                        if input.status.focus_on {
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
                if !input.notifs.access_allowed {
                    if let Some(gr) = layout.grant_access_rect {
                        if let Some(ref mb) = muted_b {
                            let msg: Vec<u16> = "Enable Notification access to view alerts here"
                                .encode_utf16()
                                .collect();
                            let mr = D2D_RECT_F {
                                left: n_l + 6.0,
                                top: list_top + 10.0,
                                right: n_r - 6.0,
                                bottom: gr.top - 4.0,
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
                } else if input.notifs.items.is_empty() {
                    if let Some(ref mb) = muted_b {
                        let msg_str = if input.status.focus_on {
                            "Silent mode is on"
                        } else {
                            "No new notifications"
                        };
                        let msg: Vec<u16> = msg_str.encode_utf16().collect();
                        let mid = (list_top + list_bottom) * 0.5;
                        let mr = D2D_RECT_F {
                            left: n_l,
                            top: mid - 12.0,
                            right: n_r,
                            bottom: mid + 12.0,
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
                    let max_scroll = input.notifs.items.len().saturating_sub(vis);
                    let eff_scroll = input.notif_scroll.min(max_scroll);
                    for (i, item) in input
                        .notifs
                        .items
                        .iter()
                        .skip(eff_scroll)
                        .take(vis)
                        .enumerate()
                    {
                        let y = list_top + i as f32 * 58.0;
                        let card = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: n_l,
                                top: y,
                                right: n_r,
                                bottom: y + 52.0,
                            },
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        if let Some(ref sb) = surf_b {
                            self.rt.FillRoundedRectangle(&card, sb);
                        }
                        if let Some(ref tb) = text_b {
                            let raw_top = format!("{} · {}", item.app_name, item.title);
                            let tw: Vec<u16> = raw_top.encode_utf16().collect();
                            let tr = D2D_RECT_F {
                                left: n_l + 8.0,
                                top: y + 4.0,
                                right: n_r - 28.0,
                                bottom: y + 20.0,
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
                            let bw: Vec<u16> = clean_body.encode_utf16().collect();
                            let br = D2D_RECT_F {
                                left: n_l + 8.0,
                                top: y + 21.0,
                                right: n_r - 8.0,
                                bottom: y + 48.0,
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
                }
            }

            if let (Some(calr), Some(cal_hdr), Some(cal_prev), Some(cal_next)) = (
                layout.calendar_rect,
                layout.cal_header_rect,
                layout.cal_prev_rect,
                layout.cal_next_rect,
            ) {
                let now = Local::now();
                let cur_total_months =
                    now.year() * 12 + (now.month() as i32 - 1) + input.month_offset;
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
                let avail_grid_h = (calr.bottom - 10.0 - grid_top).max(72.0);
                let row_step = (avail_grid_h / 6.0).clamp(14.0, 34.0);
                let cell_h = (row_step - 2.0).clamp(13.0, 26.0);
                let extra_v = ((avail_grid_h - row_step * 6.0) * 0.5).max(0.0);

                for day in 1..=days_in_month {
                    let slot = start_wd + (day as usize - 1);
                    let col = slot % 7;
                    let row = slot / 7;
                    if row >= 6 {
                        break;
                    }
                    let x = cal_l + col as f32 * col_w;
                    let y = grid_top + extra_v + row as f32 * row_step;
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

            if let Some(ar) = layout.apps_rect {
                if let Some(sr) = layout.apps_search_rect {
                    let srr = D2D1_ROUNDED_RECT {
                        rect: sr,
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    if let Some(ref sb) = surf_b {
                        self.rt.FillRoundedRectangle(&srr, sb);
                    }
                    if let Some(ref bb) = border_b {
                        self.rt.DrawRoundedRectangle(&srr, bb, 0.9, None);
                    }
                    let txt = if input.apps_query.is_empty() {
                        "Type to search apps…".to_string()
                    } else {
                        format!("{}|", input.apps_query)
                    };
                    let tw: Vec<u16> = txt.encode_utf16().collect();
                    let tr = D2D_RECT_F {
                        left: sr.left + 10.0,
                        top: sr.top,
                        right: sr.right - 10.0,
                        bottom: sr.bottom,
                    };
                    let brush = if input.apps_query.is_empty() {
                        muted_b.as_ref()
                    } else {
                        text_b.as_ref()
                    };
                    if let Some(b) = brush {
                        self.rt.DrawText(
                            &tw,
                            &d2d.popover_label_format,
                            &tr,
                            b,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }

                if let Some(div_y) = layout.apps_divider_y {
                    if let Some(ref bb) = border_b {
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: ar.left + 16.0,
                                y: div_y,
                            },
                            D2D_POINT_2F {
                                x: ar.right - 16.0,
                                y: div_y,
                            },
                            bb,
                            0.9,
                            None,
                        );
                    }
                }

                for (vis_idx, &(abs_idx, row_r)) in layout.apps_row_rects.iter().enumerate() {
                    let Some(entry) = input.apps_filtered.get(abs_idx) else {
                        continue;
                    };
                    let selected = input.apps_selected == Some(abs_idx);
                    if selected {
                        let rrr = D2D1_ROUNDED_RECT {
                            rect: row_r,
                            radiusX: if layout.apps_is_grid { 8.0 } else { 6.5 },
                            radiusY: if layout.apps_is_grid { 8.0 } else { 6.5 },
                        };
                        if let Some(ref hb) = hover_b {
                            self.rt.FillRoundedRectangle(&rrr, hb);
                        }
                    }
                    if layout.apps_is_grid {
                        let cx = (row_r.left + row_r.right) * 0.5;
                        let ic_sz = 28.0f32;
                        let ir = D2D_RECT_F {
                            left: cx - ic_sz * 0.5,
                            top: row_r.top + 8.0,
                            right: cx + ic_sz * 0.5,
                            bottom: row_r.top + 8.0 + ic_sz,
                        };
                        if let Some(Some(bmp)) = app_icons.get(vis_idx) {
                            self.rt.DrawBitmap(
                                bmp,
                                Some(&ir),
                                1.0,
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                        }
                        if let Some(ref tb) = text_b {
                            let lbl = if entry.name.chars().count() > 11 {
                                format!("{}…", entry.name.chars().take(10).collect::<String>())
                            } else {
                                entry.name.clone()
                            };
                            let nw: Vec<u16> = lbl.encode_utf16().collect();
                            let nr = D2D_RECT_F {
                                left: row_r.left + 3.0,
                                top: row_r.top + 42.0,
                                right: row_r.right - 3.0,
                                bottom: row_r.bottom - 4.0,
                            };
                            self.rt.DrawText(
                                &nw,
                                &d2d.tray_footer_format,
                                &nr,
                                tb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    } else {
                        let ic_sz = 20.0f32;
                        let iy = (row_r.top + row_r.bottom - ic_sz) * 0.5;
                        let ir = D2D_RECT_F {
                            left: row_r.left + 8.0,
                            top: iy,
                            right: row_r.left + 8.0 + ic_sz,
                            bottom: iy + ic_sz,
                        };
                        if let Some(Some(bmp)) = app_icons.get(vis_idx) {
                            self.rt.DrawBitmap(
                                bmp,
                                Some(&ir),
                                1.0,
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                        } else if entry.kind == StartEntryKind::WindowsSetting {
                            let gcx = (ir.left + ir.right) * 0.5;
                            let gcy = (ir.top + ir.bottom) * 0.5;
                            if let Some(ref ab) = accent_b {
                                draw_gear_glyph(&self.rt, gcx, gcy, 5.8, ab, &d2d.round_stroke);
                            }
                        }
                        let right_lim = if let Some(ref sub) = entry.subtitle {
                            if let Some(ref mb) = muted_b {
                                let sw: Vec<u16> = sub.encode_utf16().collect();
                                let sr = D2D_RECT_F {
                                    left: row_r.right - 110.0,
                                    top: row_r.top,
                                    right: row_r.right - 8.0,
                                    bottom: row_r.bottom,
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
                            row_r.right - 114.0
                        } else {
                            row_r.right - 8.0
                        };
                        if let Some(ref tb) = text_b {
                            let nw: Vec<u16> = entry.name.encode_utf16().collect();
                            let nr = D2D_RECT_F {
                                left: ir.right + 10.0,
                                top: row_r.top,
                                right: right_lim,
                                bottom: row_r.bottom,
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
                }

                for &(act, pr) in &layout.apps_power_rects {
                    let is_hover = input.apps_hover_power == Some(act)
                        || input.apps_confirm_power == Some(act);
                    let prr = D2D1_ROUNDED_RECT {
                        rect: pr,
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    let fill = if is_hover {
                        hover_b.as_ref().or(surf_b.as_ref())
                    } else {
                        surf_b.as_ref()
                    };
                    if let Some(f) = fill {
                        self.rt.FillRoundedRectangle(&prr, f);
                    }
                    if let Some(ref tb) = text_b {
                        match act {
                            PowerAction::Settings => {
                                let cy = (pr.top + pr.bottom) * 0.5;
                                draw_gear_glyph(
                                    &self.rt,
                                    pr.left + 15.0,
                                    cy,
                                    4.4,
                                    tb,
                                    &d2d.round_stroke,
                                );
                                let lw: Vec<u16> = "Settings".encode_utf16().collect();
                                let lr = D2D_RECT_F {
                                    left: pr.left + 25.0,
                                    top: pr.top,
                                    right: pr.right - 6.0,
                                    bottom: pr.bottom,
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
                                let cx = (pr.left + pr.right) * 0.5;
                                let cy = (pr.top + pr.bottom) * 0.5;
                                draw_power_glyph(
                                    &self.rt,
                                    &d2d.factory,
                                    cx,
                                    cy,
                                    tb,
                                    &d2d.round_stroke,
                                );
                            }
                            _ => {}
                        }
                    }
                }
            }

            if let Some(ur) = layout.usage_rect {
                let ul = ur.left + 12.0;
                let ur_r = ur.right - 12.0;
                if let Some(ref tb) = text_b {
                    let hw: Vec<u16> = "AI Usage".encode_utf16().collect();
                    let hr = D2D_RECT_F {
                        left: ul,
                        top: ur.top + 8.0,
                        right: ur_r,
                        bottom: ur.top + 26.0,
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

                if input.usage.is_empty() {
                    if let Some(ref mb) = muted_b {
                        let mw: Vec<u16> = "No usage data".encode_utf16().collect();
                        let mr = D2D_RECT_F {
                            left: ul,
                            top: ur.top + 48.0,
                            right: ur_r,
                            bottom: ur.bottom - 10.0,
                        };
                        self.rt.DrawText(
                            &mw,
                            &d2d.tray_footer_format,
                            &mr,
                            mb,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                } else {
                    let count = input.usage.len().min(3);
                    let col_gap = 10.0f32;
                    let col_w = ((ur_r - ul) - col_gap * (count as f32 - 1.0)) / count as f32;
                    let top_y = ur.top + 30.0;
                    let rows_top = top_y + 18.0;
                    let avail_rows_h = (ur.bottom - 10.0 - rows_top).max(46.0);
                    let row_step = (avail_rows_h * 0.5).clamp(23.0, 34.0);
                    let bar_off = (row_step - 8.0).clamp(14.0, 17.0);
                    for (idx, item) in input.usage.iter().take(count).enumerate() {
                        let x0 = ul + idx as f32 * (col_w + col_gap);
                        let x1 = x0 + col_w;
                        if let Some(ref tb) = text_b {
                            let nw: Vec<u16> = item.label.encode_utf16().collect();
                            let nr = D2D_RECT_F {
                                left: x0,
                                top: top_y,
                                right: x1,
                                bottom: top_y + 16.0,
                            };
                            self.rt.DrawText(
                                &nw,
                                &d2d.popover_sub_format,
                                &nr,
                                tb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                        for (row_i, (lbl, pct)) in [
                            ("5h", (item.pct_5h as f32).clamp(0.0, 100.0)),
                            ("7d", (item.pct_7d as f32).clamp(0.0, 100.0)),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let ry = rows_top + row_i as f32 * row_step;
                            if let Some(ref mb) = muted_b {
                                let lw: Vec<u16> = lbl.encode_utf16().collect();
                                let lr = D2D_RECT_F {
                                    left: x0,
                                    top: ry,
                                    right: x0 + 26.0,
                                    bottom: ry + 13.0,
                                };
                                self.rt.DrawText(
                                    &lw,
                                    &d2d.popover_sub_format,
                                    &lr,
                                    mb,
                                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    DWRITE_MEASURING_MODE_NATURAL,
                                );
                            }
                            if let Some(ref tb) = text_b {
                                let pw: Vec<u16> =
                                    format!("{}%", pct.round() as u32).encode_utf16().collect();
                                let pr = D2D_RECT_F {
                                    left: x0 + 24.0,
                                    top: ry,
                                    right: x1,
                                    bottom: ry + 13.0,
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
                            let by0 = ry + bar_off;
                            let by1 = by0 + 5.0;
                            if let Some(ref sb) = surf_b {
                                let bg_bar = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: x0,
                                        top: by0,
                                        right: x1,
                                        bottom: by1,
                                    },
                                    radiusX: 2.5,
                                    radiusY: 2.5,
                                };
                                self.rt.FillRoundedRectangle(&bg_bar, sb);
                            }
                            if pct > 0.5 {
                                if let Some(ref ab) = accent_b {
                                    let fw = ((x1 - x0) * (pct / 100.0)).max(5.0);
                                    let fg_bar = D2D1_ROUNDED_RECT {
                                        rect: D2D_RECT_F {
                                            left: x0,
                                            top: by0,
                                            right: x0 + fw,
                                            bottom: by1,
                                        },
                                        radiusX: 2.5,
                                        radiusY: 2.5,
                                    };
                                    self.rt.FillRoundedRectangle(&fg_bar, ab);
                                }
                            }
                        }
                    }
                }
            }

            if let Some(tr) = layout.tray_rect {
                let tl = tr.left + 12.0;
                let tr_r = tr.right - 12.0;
                if let Some(ref tb) = text_b {
                    let hdr = if let Some(hi) = input.tray_hover {
                        input
                            .tray_items
                            .get(hi)
                            .map(|it| it.name.clone())
                            .unwrap_or_else(|| "System Tray".into())
                    } else {
                        "System Tray".into()
                    };
                    let hw: Vec<u16> = hdr.encode_utf16().collect();
                    let hr = D2D_RECT_F {
                        left: tl,
                        top: tr.top + 8.0,
                        right: tr_r - 32.0,
                        bottom: tr.top + 28.0,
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
                if !input.tray_items.is_empty() {
                    if let Some(ref mb) = muted_b {
                        let cw: Vec<u16> = format!("{}", input.tray_items.len())
                            .encode_utf16()
                            .collect();
                        let cr_cnt = D2D_RECT_F {
                            left: tr_r - 30.0,
                            top: tr.top + 8.0,
                            right: tr_r,
                            bottom: tr.top + 28.0,
                        };
                        self.rt.DrawText(
                            &cw,
                            &d2d.popover_value_format,
                            &cr_cnt,
                            mb,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }

                if layout.tray_item_rects.is_empty() {
                    if let Some(ref mb) = muted_b {
                        let mw: Vec<u16> = "No tray apps".encode_utf16().collect();
                        let mr = D2D_RECT_F {
                            left: tl,
                            top: tr.top + 52.0,
                            right: tr_r,
                            bottom: tr.bottom - 10.0,
                        };
                        self.rt.DrawText(
                            &mw,
                            &d2d.tray_footer_format,
                            &mr,
                            mb,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                } else {
                    for (vis_idx, &(item_idx, cell)) in layout.tray_item_rects.iter().enumerate() {
                        let is_hover = input.tray_hover == Some(item_idx);
                        let crr = D2D1_ROUNDED_RECT {
                            rect: cell,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        let fill = if is_hover {
                            hover_b.as_ref().or(surf_b.as_ref())
                        } else {
                            surf_b.as_ref()
                        };
                        if let Some(f) = fill {
                            self.rt.FillRoundedRectangle(&crr, f);
                        }
                        if let Some(Some(bmp)) = tray_icons.get(vis_idx) {
                            let isz = ((cell.right - cell.left) * 0.56).clamp(16.0, 22.0);
                            let cx = (cell.left + cell.right) * 0.5;
                            let cy = (cell.top + cell.bottom) * 0.5;
                            let ir = D2D_RECT_F {
                                left: cx - isz * 0.5,
                                top: cy - isz * 0.5,
                                right: cx + isz * 0.5,
                                bottom: cy + isz * 0.5,
                            };
                            self.rt.DrawBitmap(
                                bmp,
                                Some(&ir),
                                1.0,
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                        }
                    }
                    if layout.tray_total_rows > layout.tray_visible_rows
                        && layout.tray_visible_rows > 0
                    {
                        let sb_top = tr.top + 34.0;
                        let sb_bot = tr.bottom - 10.0;
                        let sb_h = (sb_bot - sb_top).max(20.0);
                        let sb_x0 = tr_r - 4.0;
                        let sb_x1 = tr_r;
                        if let Some(ref sb) = surf_b {
                            let track = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: sb_x0,
                                    top: sb_top,
                                    right: sb_x1,
                                    bottom: sb_bot,
                                },
                                radiusX: 2.0,
                                radiusY: 2.0,
                            };
                            self.rt.FillRoundedRectangle(&track, sb);
                        }
                        let max_sc = layout
                            .tray_total_rows
                            .saturating_sub(layout.tray_visible_rows)
                            .max(1);
                        let eff_sc = input.tray_scroll.min(max_sc);
                        let thumb_h = (sb_h
                            * (layout.tray_visible_rows as f32 / layout.tray_total_rows as f32))
                            .clamp(18.0, sb_h);
                        let thumb_y = sb_top + (sb_h - thumb_h) * (eff_sc as f32 / max_sc as f32);
                        if let Some(ref mb) = muted_b {
                            let thumb = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: sb_x0,
                                    top: thumb_y,
                                    right: sb_x1,
                                    bottom: thumb_y + thumb_h,
                                },
                                radiusX: 2.0,
                                radiusY: 2.0,
                            };
                            self.rt.FillRoundedRectangle(&thumb, mb);
                        }
                    }
                }
            }

            if let Some(mr) = layout.media_rect {
                let ml = mr.left + 12.0;
                let mr_r = mr.right - 12.0;
                let art_top = mr.top + 10.0;
                let seek_top = layout
                    .media_seek_rect
                    .map(|s| s.top)
                    .unwrap_or(mr.bottom - 50.0);
                let art_sz = (seek_top - art_top - 10.0).clamp(26.0, 44.0);
                let art_r = D2D_RECT_F {
                    left: ml,
                    top: art_top,
                    right: ml + art_sz,
                    bottom: art_top + art_sz,
                };
                if let Some(ref bmp) = media_cover_bmp {
                    draw_rounded_bitmap(&self.rt, &d2d.factory, bmp, art_r, 6.0);
                } else if let Some(ref sb) = surf_b {
                    let arr = D2D1_ROUNDED_RECT {
                        rect: art_r,
                        radiusX: 6.0,
                        radiusY: 6.0,
                    };
                    self.rt.FillRoundedRectangle(&arr, sb);
                }
                if let Some(ref tb) = text_b {
                    let title = if input.media.title.is_empty() {
                        "Not Playing"
                    } else {
                        input.media.title.as_str()
                    };
                    let tw: Vec<u16> = title.encode_utf16().collect();
                    let mid_y = art_r.top + art_sz * 0.52;
                    let tr = D2D_RECT_F {
                        left: art_r.right + 10.0,
                        top: art_r.top + 1.0,
                        right: mr_r,
                        bottom: mid_y,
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
                    let artist = if input.media.artist.is_empty() {
                        input.media.source_app.as_str()
                    } else {
                        input.media.artist.as_str()
                    };
                    let aw: Vec<u16> = artist.encode_utf16().collect();
                    let mid_y = art_r.top + art_sz * 0.52;
                    let ar = D2D_RECT_F {
                        left: art_r.right + 10.0,
                        top: mid_y,
                        right: mr_r,
                        bottom: art_r.bottom,
                    };
                    self.rt.DrawText(
                        &aw,
                        &d2d.popover_sub_format,
                        &ar,
                        mb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }

                if let Some(sr) = layout.media_seek_rect {
                    let cy = (sr.top + sr.bottom) * 0.5;
                    if let Some(ref sb) = surf_b {
                        let bg_bar = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: sr.left,
                                top: cy - 2.0,
                                right: sr.right,
                                bottom: cy + 2.0,
                            },
                            radiusX: 2.0,
                            radiusY: 2.0,
                        };
                        self.rt.FillRoundedRectangle(&bg_bar, sb);
                    }
                    let frac = input.media.progress_fraction().clamp(0.0, 1.0);
                    if frac > 0.01 {
                        if let Some(ref ab) = accent_b {
                            let fw = ((sr.right - sr.left) * frac).max(4.0);
                            let fg_bar = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: sr.left,
                                    top: cy - 2.0,
                                    right: sr.left + fw,
                                    bottom: cy + 2.0,
                                },
                                radiusX: 2.0,
                                radiusY: 2.0,
                            };
                            self.rt.FillRoundedRectangle(&fg_bar, ab);
                        }
                    }
                }

                for (r_opt, act) in [
                    (layout.media_prev_rect, MediaAction::Prev),
                    (layout.media_play_rect, MediaAction::PlayPause),
                    (layout.media_next_rect, MediaAction::Next),
                ] {
                    if let Some(br) = r_opt {
                        let is_hover = input.hover_media_btn == Some(act);
                        let is_play = act == MediaAction::PlayPause;
                        let brr = D2D1_ROUNDED_RECT {
                            rect: br,
                            radiusX: 6.0,
                            radiusY: 6.0,
                        };
                        let fill = if is_play && input.media.is_playing {
                            accent_soft_b.as_ref().or(surf_b.as_ref())
                        } else if is_hover {
                            hover_b.as_ref().or(surf_b.as_ref())
                        } else {
                            surf_b.as_ref()
                        };
                        if let Some(f) = fill {
                            self.rt.FillRoundedRectangle(&brr, f);
                        }
                        if is_play && input.media.is_playing {
                            if let Some(ref ab) = accent_b {
                                self.rt.DrawRoundedRectangle(&brr, ab, 1.0, None);
                            }
                        }
                        if let Some(ref tb) = text_b {
                            let icon_b = if is_play && input.media.is_playing {
                                accent_b.as_ref().unwrap_or(tb)
                            } else {
                                tb
                            };
                            let cx = (br.left + br.right) * 0.5;
                            let cy = (br.top + br.bottom) * 0.5;
                            match act {
                                MediaAction::Prev => {
                                    draw_prev_icon(&self.rt, &d2d.factory, cx, cy, icon_b);
                                }
                                MediaAction::PlayPause => {
                                    if input.media.is_playing {
                                        draw_pause_icon(&self.rt, cx, cy, icon_b);
                                    } else {
                                        draw_play_icon(&self.rt, &d2d.factory, cx, cy, icon_b);
                                    }
                                }
                                MediaAction::Next => {
                                    draw_next_icon(&self.rt, &d2d.factory, cx, cy, icon_b);
                                }
                            }
                        }
                    }
                }
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tray_items(count: usize) -> Vec<TrayAppItem> {
        (0..count)
            .map(|i| TrayAppItem {
                name: format!("App {i}"),
                exe_path: format!("C:\\App{i}.exe"),
                aumid: None,
                icon_snapshot: None,
                pids: vec![1000 + i as u32],
                is_riceland: i == 0,
            })
            .collect()
    }

    #[test]
    fn tray_scrolls_and_reaches_all_items() {
        let cfg = Config::default();
        let layout_cfg = ControlCenterLayoutConfig {
            mode: PanelLayoutMode::Grid2x2,
            enabled_blocks: vec![
                PanelBlock::Apps,
                PanelBlock::Usage,
                PanelBlock::Tray,
                PanelBlock::Notifications,
            ],
            stack_order: vec![
                PanelBlock::Apps,
                PanelBlock::Usage,
                PanelBlock::Tray,
                PanelBlock::Notifications,
            ],
            grid_left: vec![PanelBlock::Apps],
            grid_right: vec![
                PanelBlock::Usage,
                PanelBlock::Tray,
                PanelBlock::Notifications,
            ],
            grid_third: vec![],
        };
        let items = sample_tray_items(24);
        let br = BrightnessState::default();
        let bt = BluetoothListState::default();
        let wifi = WifiListState::default();

        let top = compute_unified_layout(
            &cfg,
            &layout_cfg,
            &[],
            &br,
            &bt,
            &wifi,
            ControlsSubView::Main,
            0,
            &[],
            0,
            false,
            0,
            &items,
            0,
            1280.0,
            720.0,
        );
        assert!(top.tray_total_rows > top.tray_visible_rows);
        assert_eq!(top.tray_item_rects.first().map(|(i, _)| *i), Some(0));

        let max_scroll = top.tray_total_rows.saturating_sub(top.tray_visible_rows);
        let bottom = compute_unified_layout(
            &cfg,
            &layout_cfg,
            &[],
            &br,
            &bt,
            &wifi,
            ControlsSubView::Main,
            0,
            &[],
            0,
            false,
            0,
            &items,
            max_scroll,
            1280.0,
            720.0,
        );
        assert!(bottom.tray_item_rects.iter().any(|(i, _)| *i == 23));
    }

    #[test]
    fn three_column_layout_clamps_to_small_displays_and_keeps_media_padding() {
        let cfg = Config::default();
        let layout_cfg = ControlCenterLayoutConfig {
            mode: PanelLayoutMode::Grid2x2,
            enabled_blocks: vec![
                PanelBlock::Apps,
                PanelBlock::Controls,
                PanelBlock::Media,
                PanelBlock::Tray,
                PanelBlock::Notifications,
                PanelBlock::Calendar,
                PanelBlock::Usage,
            ],
            stack_order: vec![],
            grid_left: vec![PanelBlock::Apps],
            grid_right: vec![PanelBlock::Controls, PanelBlock::Media],
            grid_third: vec![
                PanelBlock::Usage,
                PanelBlock::Tray,
                PanelBlock::Notifications,
                PanelBlock::Calendar,
            ],
        };
        let br = BrightnessState::default();
        let bt = BluetoothListState::default();
        let wifi = WifiListState::default();

        let layout = compute_unified_layout(
            &cfg,
            &layout_cfg,
            &[],
            &br,
            &bt,
            &wifi,
            ControlsSubView::Main,
            0,
            &[],
            0,
            false,
            0,
            &[],
            0,
            820.0,
            520.0,
        );
        assert!(layout.width_dip <= 820.0);
        assert!(layout.height_dip <= 520.0);
        let mr = layout.media_rect.expect("media rect");
        let sr = layout.media_seek_rect.expect("media seek rect");
        assert!(sr.top >= mr.top + 36.0);
        assert!(sr.bottom < layout.media_play_rect.expect("play rect").top);
    }
}
