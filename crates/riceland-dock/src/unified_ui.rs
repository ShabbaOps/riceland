use std::collections::HashMap;
use std::ffi::c_void;

use chrono::{Datelike, Local, NaiveDate};
use riceland_core::{ColorRgba, Config, MenuGrid, WidgetId, GRID_CELL, GRID_GAP, GRID_PAD};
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
    AudioOutputDevice, AudioState, BluetoothListState, SystemControlStatus, WifiListState,
};
use crate::glyphs::draw_glyph;
use crate::icons::{IconBitmap, IconCache};
use crate::media::{MediaAction, MediaState};
use crate::notifications::NotificationState;
use crate::renderer::{create_software_rt, D2DContext};
use crate::start_menu::{PowerAction, StartAppEntry, StartEntryKind};
use crate::tiles_ui::{draw_tiles, media_tile_parts, tray_has_header, usage_has_room};
use crate::tray_apps::TrayAppItem;
use crate::usage::ToolUsage;

pub const MENU_RADIUS: f32 = 11.0;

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
    pub rect: D2D_RECT_F,
    pub chevron_rect: Option<D2D_RECT_F>,
}

#[derive(Debug, Clone, Copy)]
pub struct SliderRects {
    pub row: D2D_RECT_F,
    pub track: D2D_RECT_F,
    pub icon: Option<D2D_RECT_F>,
    pub more: Option<D2D_RECT_F>,
}

const PANEL_PAD: f32 = 8.0;
const PANEL_GAP: f32 = 6.0;
const PANEL_TITLE: f32 = 24.0;

pub fn panel_cells(r: D2D_RECT_F, items: &[WidgetId]) -> Vec<(WidgetId, D2D_RECT_F)> {
    let (sliders, toggles): (Vec<WidgetId>, Vec<WidgetId>) =
        items.iter().partition(|w| w.toggle_id().is_none());
    let w = r.right - r.left - PANEL_PAD * 2.0;
    let whole = r.bottom - r.top - PANEL_PAD * 2.0;
    let arrange = |h: f32| {
        let shape = |cols: usize| {
            let rows = toggles.len().div_ceil(cols);
            let lines = sliders.len() + rows;
            let each = (h - PANEL_GAP * (lines as f32 - 1.0)) / lines.max(1) as f32;
            let slider_h = if rows == 0 { each } else { each.min(40.0) };
            let left = h - sliders.len() as f32 * (slider_h + PANEL_GAP);
            let tile_h = (left + PANEL_GAP) / rows.max(1) as f32 - PANEL_GAP;
            let tile_w = (w + PANEL_GAP) / cols as f32 - PANEL_GAP;
            (cols, slider_h, tile_h, tile_w)
        };
        let all = || (1..=toggles.len().max(1)).map(shape);
        all().rfind(|s| s.3 > 100.0 && s.2 >= 36.0).or_else(|| {
            all().max_by(|a, b| {
                let size = |s: &(usize, f32, f32, f32)| s.2.min(s.3);
                size(a).total_cmp(&size(b))
            })
        })
    };
    let Some(full) = arrange(whole) else {
        return Vec::new();
    };
    let titled = arrange(whole - PANEL_TITLE).filter(|s| {
        let least = if s.3 > 100.0 { 40.0 } else { 46.0 };
        s.0 == full.0 && (sliders.is_empty() || s.1 >= 32.0) && (toggles.is_empty() || s.2 >= least)
    });
    let title = if titled.is_some() { PANEL_TITLE } else { 0.0 };
    let (cols, slider_h, tile_h, _) = titled.unwrap_or(full);
    let (left, mut top) = (r.left + PANEL_PAD, r.top + PANEL_PAD + title);
    let mut cells = Vec::with_capacity(items.len());
    for widget in sliders {
        cells.push((
            widget,
            D2D_RECT_F {
                left,
                top,
                right: left + w,
                bottom: top + slider_h,
            },
        ));
        top += slider_h + PANEL_GAP;
    }
    for row in toggles.chunks(cols) {
        let step = (w + PANEL_GAP) / row.len() as f32;
        for (i, &widget) in row.iter().enumerate() {
            let x = left + i as f32 * step;
            cells.push((
                widget,
                D2D_RECT_F {
                    left: x,
                    top,
                    right: x + step - PANEL_GAP,
                    bottom: top + tile_h,
                },
            ));
        }
        top += tile_h + PANEL_GAP;
    }
    cells
}

#[derive(Debug, Clone)]
pub struct UnifiedLayout {
    pub width_dip: f32,
    pub height_dip: f32,
    pub cells: Vec<(WidgetId, D2D_RECT_F)>,
    pub takes_typing: bool,
    pub controls_rect: Option<D2D_RECT_F>,
    pub notifications_rect: Option<D2D_RECT_F>,
    pub calendar_rect: Option<D2D_RECT_F>,
    pub apps_rect: Option<D2D_RECT_F>,
    pub usage_rect: Option<D2D_RECT_F>,
    pub tray_rect: Option<D2D_RECT_F>,
    pub media_rect: Option<D2D_RECT_F>,
    pub volumes: Vec<SliderRects>,
    pub brights: Vec<SliderRects>,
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
    pub notif_card_h: f32,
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

const TRAY_GAP: f32 = 6.0;
const TRAY_LEAST: f32 = 26.0;

struct TrayShape {
    cols: usize,
    rows: usize,
    cell_w: f32,
    cell_h: f32,
}

fn tray_shape(count: usize, width: f32, height: f32) -> TrayShape {
    let each = |room: f32, n: usize| (room + TRAY_GAP) / n as f32 - TRAY_GAP;
    let best = (1..=count.max(1))
        .map(|cols| {
            let rows = count.max(1).div_ceil(cols);
            TrayShape {
                cols,
                rows,
                cell_w: each(width, cols),
                cell_h: each(height, rows),
            }
        })
        .max_by(|a, b| {
            let size = |s: &TrayShape| s.cell_w.min(s.cell_h);
            size(a).total_cmp(&size(b))
        });
    if let Some(shape) = best.filter(|s| s.cell_w.min(s.cell_h) >= TRAY_LEAST) {
        return shape;
    }
    let most = |room: f32| (((room + TRAY_GAP) / (TRAY_LEAST + 4.0 + TRAY_GAP)) as usize).max(1);
    let (cols, rows) = (most(width - 8.0), most(height));
    TrayShape {
        cols,
        rows,
        cell_w: each(width - 8.0, cols),
        cell_h: each(height, rows),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_unified_layout(
    grid: &MenuGrid,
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
    let (pad, gap) = (GRID_PAD, GRID_GAP);
    let (cols, rows) = (grid.cols.max(1) as f32, grid.rows.max(1) as f32);
    let has_apps = grid.has(WidgetId::Apps);
    let in_subview = subview != ControlsSubView::Main;
    let cell = GRID_CELL
        .min((max_w_dip - pad * 2.0 - gap * (cols - 1.0)) / cols)
        .min((max_h_dip - pad * 2.0 - gap * (rows - 1.0)) / rows)
        .max(12.0);
    let mut width_dip = pad * 2.0 + cell * cols + gap * (cols - 1.0);
    let mut height_dip = pad * 2.0 + cell * rows + gap * (rows - 1.0);
    if in_subview {
        width_dip = width_dip.max(300.0);
        height_dip = height_dip.max(320.0f32.min(max_h_dip));
    }
    let whole = D2D_RECT_F {
        left: pad,
        top: pad,
        right: width_dip - pad,
        bottom: height_dip - pad,
    };

    let mut cells: Vec<(WidgetId, D2D_RECT_F)> = Vec::with_capacity(grid.tiles.len());
    if !in_subview {
        for t in &grid.tiles {
            let left = pad + t.x as f32 * (cell + gap);
            let top = pad + t.y as f32 * (cell + gap);
            let rect = D2D_RECT_F {
                left,
                top,
                right: left + cell * t.w as f32 + gap * (t.w as f32 - 1.0),
                bottom: top + cell * t.h as f32 + gap * (t.h as f32 - 1.0),
            };
            cells.push((t.widget, rect));
            if t.widget == WidgetId::Controls {
                cells.extend(panel_cells(rect, &t.panel_items()));
            }
        }
    }
    let cell_of = |w: WidgetId| cells.iter().find(|(id, _)| *id == w).map(|(_, r)| *r);
    let controls_rect = in_subview.then_some(whole);
    let notifications_rect = cell_of(WidgetId::Notifications);
    let calendar_rect = cell_of(WidgetId::Calendar);
    let apps_rect = cell_of(WidgetId::Apps);
    let usage_rect = cell_of(WidgetId::Usage);
    let tray_rect = cell_of(WidgetId::Tray);
    let media_rect = cell_of(WidgetId::Media);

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
            let max_rows = (((avail_h + row_gap) / (row_h + row_gap)).floor() as usize).max(1);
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
                        (((avail_h + b_gap) / (b_row_h + b_gap)).floor() as usize).max(1);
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
        }
    }

    let slider = |row: D2D_RECT_F| {
        let w = row.right - row.left;
        if w <= 100.0 {
            return SliderRects {
                row,
                track: D2D_RECT_F {
                    left: row.left + 10.0,
                    right: row.right - 10.0,
                    ..row
                },
                icon: None,
                more: None,
            };
        }
        SliderRects {
            row,
            track: D2D_RECT_F {
                left: row.left + 46.0,
                right: row.right - if w > 180.0 { 78.0 } else { 48.0 },
                ..row
            },
            icon: Some(D2D_RECT_F {
                right: row.left + 42.0,
                ..row
            }),
            more: Some(D2D_RECT_F {
                left: row.right - 44.0,
                ..row
            }),
        }
    };
    let sliders = |widget: WidgetId| -> Vec<SliderRects> {
        cells
            .iter()
            .filter(|(id, _)| *id == widget)
            .map(|(_, r)| slider(*r))
            .collect()
    };
    let volumes = sliders(WidgetId::Volume);
    let brights = sliders(WidgetId::Brightness);
    for &(widget, rect) in &cells {
        let Some(id) = widget.toggle_id() else {
            continue;
        };
        let wide = rect.right - rect.left > 100.0;
        let chevron_rect =
            matches!(widget, WidgetId::Wifi | WidgetId::Bluetooth).then(|| D2D_RECT_F {
                left: rect.right - if wide { 34.0 } else { 22.0 },
                bottom: if wide { rect.bottom } else { rect.top + 22.0 },
                ..rect
            });
        tiles.push(QuickTileEntry {
            id: id.to_string(),
            rect,
            chevron_rect,
        });
    }

    let mut clear_all_rect = None;
    let mut silent_btn_rect = None;
    let mut grant_access_rect = None;
    let mut visible_notif_cards = 0usize;
    let mut notif_card_h = 52.0f32;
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
        visible_notif_cards = ((notif_list_h + 6.0) / 58.0).floor().max(1.0) as usize;
        let card_step = (notif_list_h + 6.0) / visible_notif_cards as f32;
        notif_card_h = card_step - 6.0;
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
        let footer = D2D_RECT_F {
            left: al,
            top: ar.bottom - 38.0,
            right: ar_r,
            bottom: ar.bottom - 10.0,
        };
        apps_power_rects.push((
            PowerAction::Settings,
            D2D_RECT_F {
                right: (al + 92.0).min(ar_r - 40.0),
                ..footer
            },
        ));
        apps_power_rects.push((
            PowerAction::PowerMenu,
            D2D_RECT_F {
                left: ar_r - 32.0,
                ..footer
            },
        ));
        let list_top = search_r.bottom + 8.0;
        let list_bottom = footer.top - 8.0;
        apps_list_area = Some(D2D_RECT_F {
            left: ar.left,
            top: list_top,
            right: ar.right,
            bottom: list_bottom,
        });

        if !apps_is_search {
            apps_is_grid = true;
            let avail_w = (ar_r - al - 6.0).max(120.0);
            let gap_x = 6.0f32;
            let gap_y = 6.0f32;
            let cols = (((avail_w + gap_x) / (76.0 + gap_x)).floor() as usize).clamp(2, 10);
            apps_grid_cols = cols;
            let cell_w = (avail_w - gap_x * (cols as f32 - 1.0)) / cols as f32;

            let pinned_count = apps_pinned_count.min(apps_filtered.len());
            let unpinned_count = apps_filtered.len().saturating_sub(pinned_count);
            let pinned_rows = pinned_count.div_ceil(cols);
            let unpinned_rows = unpinned_count.div_ceil(cols);
            let total_rows = pinned_rows + unpinned_rows;
            apps_total_rows = total_rows;

            let show_divider = pinned_count > 0 && unpinned_count > 0;
            let avail_h = list_bottom - list_top - if show_divider { 10.0 } else { 0.0 };
            let fitted = |rows: usize| (avail_h + gap_y) / rows as f32 - gap_y;
            let mut vis_rows = (((avail_h + gap_y) / (74.0 + gap_y)).floor() as usize).max(1);
            if fitted(vis_rows) > 104.0 && fitted(vis_rows + 1) >= 60.0 {
                vis_rows += 1;
            }
            let cell_h = fitted(vis_rows).clamp(8.0, 104.0);
            apps_visible_rows = vis_rows;
            let max_scroll = total_rows.saturating_sub(vis_rows);
            let eff_scroll = apps_scroll.min(max_scroll);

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
            let avail_h = (list_bottom - list_top).max(34.0);
            let max_rows = (avail_h / 34.0).floor().max(1.0) as usize;
            let row_h = avail_h / max_rows as f32;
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
        let top = tr.top + if tray_has_header(&tr) { 34.0 } else { 12.0 };
        let bot = tr.bottom - 10.0;
        tray_list_area = Some(D2D_RECT_F {
            left: tr.left,
            top: top - 2.0,
            right: tr.right,
            bottom: bot + 2.0,
        });
        let shape = tray_shape(tray_items.len(), tr_r - tl, bot - top);
        let total_rows = tray_items.len().div_ceil(shape.cols);
        tray_total_rows = total_rows;
        tray_visible_rows = shape.rows;
        let start = tray_scroll.min(total_rows.saturating_sub(shape.rows)) * shape.cols;
        let shown = shape.cols * shape.rows;
        for (i, abs) in (start..tray_items.len()).take(shown).enumerate() {
            let left = tl + (i % shape.cols) as f32 * (shape.cell_w + TRAY_GAP);
            let y = top + (i / shape.cols) as f32 * (shape.cell_h + TRAY_GAP);
            tray_item_rects.push((
                abs,
                D2D_RECT_F {
                    left,
                    top: y,
                    right: left + shape.cell_w,
                    bottom: y + shape.cell_h,
                },
            ));
        }
    }

    let mut media_prev_rect = None;
    let mut media_play_rect = None;
    let mut media_next_rect = None;
    let mut media_seek_rect = None;
    if let Some(mr) = media_rect {
        let parts = media_tile_parts(mr);
        let button = |i: f32| D2D_RECT_F {
            left: parts.buttons.left + i * 38.0,
            right: parts.buttons.left + i * 38.0 + 32.0,
            ..parts.buttons
        };
        media_prev_rect = Some(button(0.0));
        media_play_rect = Some(button(1.0));
        media_next_rect = Some(button(2.0));
        media_seek_rect = parts.seek;
    }

    UnifiedLayout {
        width_dip,
        height_dip,
        cells,
        takes_typing: has_apps,
        controls_rect,
        notifications_rect,
        calendar_rect,
        apps_rect,
        usage_rect,
        tray_rect,
        media_rect,
        volumes,
        brights,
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
        notif_card_h,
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
    pub apps_caret: Option<bool>,
    pub apps_hover_power: Option<PowerAction>,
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
                radiusX: MENU_RADIUS,
                radiusY: MENU_RADIUS,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&outer_rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&outer_rr, &b, 1.0, None);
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

            draw_tiles(
                &self.rt,
                d2d,
                config,
                layout,
                input,
                media_cover_bmp.as_ref(),
            );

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
                        &d2d.tile_label_format,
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
                        let y = list_top + i as f32 * (layout.notif_card_h + 6.0);
                        let card = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: n_l,
                                top: y,
                                right: n_r,
                                bottom: y + layout.notif_card_h,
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
                                &d2d.tile_label_format,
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
                                bottom: y + layout.notif_card_h - 4.0,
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
                        &d2d.tile_label_format,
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
                let row_step = (avail_grid_h / 6.0).clamp(14.0, 60.0);
                let cell_h = (row_step - 2.0).clamp(12.0, 32.0);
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
                    let empty = input.apps_query.is_empty();
                    let txt = if empty {
                        "Type to search apps…"
                    } else {
                        input.apps_query
                    };
                    let tw: Vec<u16> = txt.encode_utf16().collect();
                    let tr = D2D_RECT_F {
                        left: sr.left + 10.0,
                        top: sr.top,
                        right: sr.right - 10.0,
                        bottom: sr.bottom,
                    };
                    let typed = if empty {
                        0.0
                    } else {
                        d2d.line_width(&tw, &d2d.tile_label_format)
                    };
                    let shift = (typed + 2.0 - (tr.right - tr.left)).max(0.0);
                    let brush = if empty { &muted_b } else { &text_b };
                    self.rt.PushAxisAlignedClip(
                        &tr,
                        windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                    if let Some(b) = brush {
                        self.rt.DrawText(
                            &tw,
                            &d2d.tile_label_format,
                            &D2D_RECT_F {
                                left: tr.left - shift,
                                right: tr.right.max(tr.left - shift + typed + 4.0),
                                ..tr
                            },
                            b,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                    if let (Some(true), Some(b)) = (input.apps_caret, &text_b) {
                        let x = tr.left - shift + typed;
                        let cy = (tr.top + tr.bottom) * 0.5;
                        self.rt.FillRectangle(
                            &D2D_RECT_F {
                                left: x,
                                top: cy - 7.5,
                                right: x + 1.2,
                                bottom: cy + 7.5,
                            },
                            b,
                        );
                    }
                    self.rt.PopAxisAlignedClip();
                }

                for &(action, r) in &layout.apps_power_rects {
                    let back = if input.apps_hover_power == Some(action) {
                        hover_b.as_ref()
                    } else {
                        surf_b.as_ref()
                    };
                    if let Some(b) = back {
                        self.rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: r,
                                radiusX: 7.0,
                                radiusY: 7.0,
                            },
                            b,
                        );
                    }
                    let Some(ref tb) = text_b else {
                        continue;
                    };
                    let settings = action == PowerAction::Settings;
                    let labelled = settings && r.right - r.left > 80.0;
                    let cx = if labelled {
                        r.left + 15.0
                    } else {
                        (r.left + r.right) * 0.5
                    };
                    draw_glyph(
                        &self.rt,
                        &d2d.factory,
                        &d2d.round_stroke,
                        if settings { "settings" } else { "power" },
                        cx,
                        (r.top + r.bottom) * 0.5,
                        15.0,
                        tb,
                    );
                    if labelled {
                        let word: Vec<u16> = "Settings".encode_utf16().collect();
                        self.rt.DrawText(
                            &word,
                            &d2d.tile_label_format,
                            &D2D_RECT_F {
                                left: r.left + 28.0,
                                ..r
                            },
                            tb,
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
                        let top = (row_r.top + row_r.bottom - 74.0) * 0.5;
                        let ir = D2D_RECT_F {
                            left: cx - ic_sz * 0.5,
                            top: top + 8.0,
                            right: cx + ic_sz * 0.5,
                            bottom: top + 8.0 + ic_sz,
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
                            let nw: Vec<u16> = entry.name.encode_utf16().collect();
                            let nr = D2D_RECT_F {
                                left: row_r.left + 3.0,
                                top: top + 42.0,
                                right: row_r.right - 3.0,
                                bottom: top + 70.0,
                            };
                            self.rt.DrawText(
                                &nw,
                                &d2d.app_label_format,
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
                                draw_glyph(
                                    &self.rt,
                                    &d2d.factory,
                                    &d2d.round_stroke,
                                    "settings",
                                    gcx,
                                    gcy,
                                    16.0,
                                    ab,
                                );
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
                                &d2d.tile_label_format,
                                &nr,
                                tb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                }
            }

            if let Some(ur) = layout.usage_rect.filter(usage_has_room) {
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
                    let row_step = (avail_rows_h * 0.5).clamp(23.0, 56.0);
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
                if tray_has_header(&tr) {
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
                            &d2d.tile_label_format,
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
                }

                if layout.tray_item_rects.is_empty() {
                    if let Some(ref mb) = muted_b {
                        let mw: Vec<u16> = "No tray apps".encode_utf16().collect();
                        let mr = D2D_RECT_F {
                            left: tl,
                            top: tr.top + if tray_has_header(&tr) { 34.0 } else { 0.0 },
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
                            let room = (cell.right - cell.left).min(cell.bottom - cell.top);
                            let isz = (room * 0.56).clamp(14.0, 36.0);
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
                        let area = layout.tray_list_area.unwrap_or(tr);
                        let sb_top = area.top + 2.0;
                        let sb_bot = area.bottom - 2.0;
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

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riceland_core::MenuTile;

    fn grid(cols: u32, rows: u32, tiles: &[(WidgetId, u32, u32, u32, u32)]) -> MenuGrid {
        MenuGrid {
            cols,
            rows,
            tiles: tiles
                .iter()
                .map(|&(widget, x, y, w, h)| MenuTile::new(widget, x, y, w, h))
                .collect(),
        }
    }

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

    fn lay_out(
        grid: &MenuGrid,
        subview: ControlsSubView,
        searching: bool,
        tray: &[TrayAppItem],
        tray_scroll: usize,
        max: (f32, f32),
    ) -> UnifiedLayout {
        compute_unified_layout(
            grid,
            &[],
            &BrightnessState::default(),
            &BluetoothListState::default(),
            &WifiListState::default(),
            subview,
            0,
            &[],
            0,
            searching,
            0,
            tray,
            tray_scroll,
            max.0,
            max.1,
        )
    }

    #[test]
    fn tray_fills_its_tile_and_only_scrolls_when_icons_cannot_fit() {
        let main = ControlsSubView::Main;
        for (w, h) in [(8, 6), (8, 10), (4, 4), (12, 3), (3, 8), (2, 2), (20, 2)] {
            let menu = grid(w, h, &[(WidgetId::Tray, 0, 0, w, h)]);
            for count in 0..40 {
                let items = sample_tray_items(count);
                let top = lay_out(&menu, main, false, &items, 0, (1900.0, 1200.0));
                let area = top.tray_list_area.expect("tray area");
                let scrolls = top.tray_total_rows > top.tray_visible_rows;
                assert_eq!(scrolls, top.tray_item_rects.len() < count);
                for (i, (_, r)) in top.tray_item_rects.iter().enumerate() {
                    assert!(r.right - r.left >= 20.0 && r.bottom - r.top >= 20.0);
                    assert!(r.right <= area.right && r.bottom <= area.bottom + 0.5);
                    for (_, other) in &top.tray_item_rects[i + 1..] {
                        assert!(
                            r.right <= other.left
                                || other.right <= r.left
                                || r.bottom <= other.top
                                || other.bottom <= r.top
                        );
                    }
                }
                if count > 0 && !scrolls {
                    let low = top.tray_item_rects.iter().map(|(_, r)| r.bottom);
                    assert!((low.fold(0.0, f32::max) - (area.bottom - 2.0)).abs() < 0.6);
                }
                let last = top.tray_total_rows.saturating_sub(top.tray_visible_rows);
                let end = lay_out(&menu, main, false, &items, last, (1900.0, 1200.0));
                assert_eq!(
                    end.tray_item_rects.last().map(|(i, _)| i + 1),
                    count.checked_sub(1).map(|n| n + 1)
                );
            }
        }
    }

    #[test]
    fn eighteen_icons_in_a_four_row_tray_do_not_scroll() {
        let menu = grid(8, 6, &[(WidgetId::Tray, 0, 0, 8, 6)]);
        let items = sample_tray_items(18);
        let l = lay_out(
            &menu,
            ControlsSubView::Main,
            false,
            &items,
            0,
            (1500.0, 800.0),
        );
        assert_eq!(l.tray_item_rects.len(), 18);
    }

    #[test]
    fn large_menu_shrinks_to_small_displays_and_keeps_media_padding() {
        let menu = grid(
            20,
            16,
            &[
                (WidgetId::Apps, 0, 0, 12, 16),
                (WidgetId::Media, 12, 0, 8, 4),
                (WidgetId::Volume, 12, 4, 8, 2),
            ],
        );
        let main = ControlsSubView::Main;
        let layout = lay_out(&menu, main, false, &[], 0, (820.0, 520.0));
        assert!(layout.width_dip <= 820.5);
        assert!(layout.height_dip <= 520.5);
        let mr = layout.media_rect.expect("media rect");
        let sr = layout.media_seek_rect.expect("media seek rect");
        assert!(sr.top >= mr.top + 36.0);
        assert!(sr.bottom < layout.media_play_rect.expect("play rect").top);
        for (_, r) in &layout.cells {
            assert!(r.right <= layout.width_dip && r.bottom <= layout.height_dip);
        }
    }

    #[test]
    fn network_list_takes_over_the_whole_menu() {
        let menu = grid(4, 2, &[(WidgetId::Wifi, 0, 0, 2, 2)]);
        let layout = lay_out(&menu, ControlsSubView::Wifi, false, &[], 0, (1280.0, 720.0));
        assert!(layout.cells.is_empty() && layout.tiles.is_empty());
        assert!(layout.controls_rect.is_some() && layout.subview_back_rect.is_some());
        assert!(layout.width_dip >= 300.0);
    }

    #[test]
    fn apps_tile_holds_search_list_and_power_at_every_size() {
        for (w, h) in [(5, 6), (8, 10), (14, 7), (30, 20)] {
            let menu = grid(w, h, &[(WidgetId::Apps, 0, 0, w, h)]);
            for searching in [false, true] {
                let main = ControlsSubView::Main;
                let l = lay_out(&menu, main, searching, &[], 0, (1900.0, 1200.0));
                let whole = l.apps_rect.expect("apps");
                let search = l.apps_search_rect.expect("search");
                let list = l.apps_list_area.expect("list");
                assert!(l.takes_typing && l.apps_power_rects.len() == 2);
                assert!(whole.top < search.top && search.bottom < list.top);
                assert!(list.bottom - list.top >= 60.0);
                for (_, r) in &l.apps_power_rects {
                    assert!(list.bottom < r.top && r.bottom < whole.bottom);
                    assert!(r.left > whole.left && r.right < whole.right);
                }
            }
        }
    }

    #[test]
    fn control_panel_spreads_out_whatever_is_left() {
        let touching = |a: &D2D_RECT_F, b: &D2D_RECT_F| {
            a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
        };
        for (w, h) in [(6, 6), (8, 8), (8, 12), (16, 6), (24, 16)] {
            for crossed in 0u32..255 {
                let mut menu = grid(w, h, &[(WidgetId::Controls, 0, 0, w, h)]);
                menu.tiles[0].off = WidgetId::PANEL
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| crossed & (1 << i) != 0)
                    .map(|(_, w)| w)
                    .collect();
                let left = menu.tiles[0].panel_items();
                let main = ControlsSubView::Main;
                let l = lay_out(&menu, main, false, &[], 0, (1900.0, 1200.0));
                assert_eq!(l.cells.len(), left.len() + 1);
                let whole = l.cells[0].1;
                let parts = &l.cells[1..];
                for (i, (widget, r)) in parts.iter().enumerate() {
                    assert!(left.contains(widget));
                    assert!(r.left >= whole.left + 7.9 && r.right <= whole.right - 7.9);
                    assert!(r.top >= whole.top + 7.9 && r.bottom <= whole.bottom - 7.9);
                    assert!(r.right - r.left >= 44.0 && r.bottom - r.top >= 30.0);
                    assert!(parts[i + 1..].iter().all(|(_, o)| !touching(r, o)));
                }
                let low = parts.iter().map(|(_, r)| r.bottom).fold(0.0, f32::max);
                assert!((whole.bottom - 8.0 - low).abs() < 0.1);
            }
        }
        let title_room = |w: u32, h: u32, off: &[WidgetId]| {
            let mut menu = grid(w, h, &[(WidgetId::Controls, 0, 0, w, h)]);
            menu.tiles[0].off = off.to_vec();
            let main = ControlsSubView::Main;
            let l = lay_out(&menu, main, false, &[], 0, (1900.0, 1200.0));
            l.cells[1].1.top - l.cells[0].1.top > 30.0
        };
        assert!(title_room(8, 8, &[]) && title_room(24, 16, &[]));
        assert!(!title_room(6, 6, &[]) && !title_room(8, 2, &WidgetId::PANEL[1..]));
        assert!(title_room(6, 6, &WidgetId::PANEL[3..]));
        let both = grid(
            8,
            10,
            &[
                (WidgetId::Volume, 0, 0, 8, 2),
                (WidgetId::Controls, 0, 2, 8, 8),
            ],
        );
        let l = lay_out(
            &both,
            ControlsSubView::Main,
            false,
            &[],
            0,
            (1900.0, 1200.0),
        );
        assert_eq!((l.volumes.len(), l.brights.len(), l.tiles.len()), (2, 1, 6));
    }
}
