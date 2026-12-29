use std::collections::HashMap;
use std::ffi::c_void;

use chrono::{Local, Timelike};
use riceland_core::{fit_icon, ColorRgba, Config, StudioItem};
use windows::core::{w, Interface};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Bitmap1, ID2D1DCRenderTarget, ID2D1Device,
    ID2D1DeviceContext, ID2D1Factory, ID2D1Factory1, ID2D1Geometry, ID2D1HwndRenderTarget,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn, HRGN};
use windows::Win32::UI::Controls::MARGINS;

use crate::dock_icons::draw_dock_icon;
use crate::glyphs::draw_glyph;
use crate::icons::{IconBitmap, IconCache};
use crate::media::MediaState;
use crate::visualizer::CachedLayeredDib;
use crate::windows_tracker::DockItem;

pub fn apply_window_backdrop(hwnd: HWND, width_px: i32, height_px: i32, corner_radius_px: i32) {
    unsafe {
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        let pref = if corner_radius_px <= 0 {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const c_void,
            std::mem::size_of_val(&pref) as u32,
        );

        if corner_radius_px > 10 {
            let diam = (corner_radius_px * 2).min(height_px);
            let rgn = CreateRoundRectRgn(0, 0, width_px + 1, height_px + 1, diam, diam);
            let _ = SetWindowRgn(hwnd, rgn, true);
        } else {
            let _ = SetWindowRgn(hwnd, HRGN::default(), true);
        }
    }
}

pub struct GpuDcompContext {
    _d3d_device: ID3D11Device,
    dxgi_device: IDXGIDevice,
    dxgi_factory: IDXGIFactory2,
    d2d_device: ID2D1Device,
    dcomp_device: IDCompositionDevice,
}

impl GpuDcompContext {
    fn try_new(d2d_factory1: &ID2D1Factory1) -> Option<Self> {
        unsafe {
            let feature_levels = [
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_10_0,
            ];
            let mut d3d_device: Option<ID3D11Device> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                None,
            )
            .ok()?;
            let d3d_device = d3d_device?;
            let dxgi_device: IDXGIDevice = d3d_device.cast().ok()?;
            let adapter = dxgi_device.GetAdapter().ok()?;
            let dxgi_factory: IDXGIFactory2 = adapter.GetParent().ok()?;
            let d2d_device = d2d_factory1.CreateDevice(&dxgi_device).ok()?;
            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device).ok()?;
            Some(Self {
                _d3d_device: d3d_device,
                dxgi_device,
                dxgi_factory,
                d2d_device,
                dcomp_device,
            })
        }
    }
}

pub struct D2DContext {
    pub factory: ID2D1Factory,
    pub gpu: Option<GpuDcompContext>,
    #[allow(dead_code)]
    pub dwrite: IDWriteFactory,
    pub round_stroke: ID2D1StrokeStyle,
    pub clock_format: IDWriteTextFormat,
    pub popover_header_format: IDWriteTextFormat,
    pub popover_label_format: IDWriteTextFormat,
    pub popover_value_format: IDWriteTextFormat,
    pub popover_sub_format: IDWriteTextFormat,
    pub tray_footer_format: IDWriteTextFormat,
    pub tile_text_format: IDWriteTextFormat,
    pub tile_time_format: IDWriteTextFormat,
    pub tile_label_format: IDWriteTextFormat,
    pub app_label_format: IDWriteTextFormat,
}

impl D2DContext {
    pub fn line_width(&self, text: &[u16], format: &IDWriteTextFormat) -> f32 {
        unsafe {
            let Ok(line) = self.dwrite.CreateTextLayout(text, format, 4000.0, 100.0) else {
                return 0.0;
            };
            let mut size = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            let _ = line.GetMetrics(&mut size);
            size.widthIncludingTrailingWhitespace
        }
    }

    pub fn has_gpu_dcomp(&self) -> bool {
        self.gpu.is_some()
    }

    pub fn new() -> Result<Self, String> {
        unsafe {
            let factory1: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;
            let gpu = GpuDcompContext::try_new(&factory1);
            let factory: ID2D1Factory = factory1
                .cast()
                .map_err(|e| format!("ID2D1Factory cast failed: {e}"))?;

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let round_stroke = factory
                .CreateStrokeStyle(&stroke_props, None)
                .map_err(|e| format!("CreateStrokeStyle failed: {e}"))?;

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;

            let make_fmt = |size: f32, weight, align| -> Result<IDWriteTextFormat, String> {
                let fmt = dwrite
                    .CreateTextFormat(
                        w!("Segoe UI Variable"),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!("en-US"),
                    )
                    .or_else(|_| {
                        dwrite.CreateTextFormat(
                            w!("Segoe UI"),
                            None,
                            weight,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            size,
                            w!("en-US"),
                        )
                    })
                    .map_err(|e| format!("CreateTextFormat failed: {e}"))?;
                let _ = fmt.SetTextAlignment(align);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                Ok(fmt)
            };

            let clock_format = make_fmt(
                12.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            )?;
            let popover_header_format = make_fmt(
                12.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            )?;
            let popover_label_format = make_fmt(
                11.0,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            )?;
            let popover_value_format = make_fmt(
                11.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
            )?;
            let popover_sub_format = make_fmt(
                10.0,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            )?;
            let tray_footer_format = make_fmt(
                11.0,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            )?;

            let tile_text_format = make_fmt(
                10.0,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            )?;
            let tile_time_format = make_fmt(
                26.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            )?;

            let tile_label_format = make_fmt(
                11.0,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            )?;
            let app_label_format = make_fmt(
                11.0,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            )?;
            for format in [&tile_text_format, &tile_label_format, &app_label_format] {
                let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(sign) = dwrite.CreateEllipsisTrimmingSign(format) {
                    let trimming = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = format.SetTrimming(&trimming, &sign);
                }
            }

            Ok(Self {
                factory,
                gpu,
                dwrite,
                round_stroke,
                clock_format,
                popover_header_format,
                popover_label_format,
                popover_value_format,
                popover_sub_format,
                tray_footer_format,
                tile_text_format,
                tile_time_format,
                tile_label_format,
                app_label_format,
            })
        }
    }
}

#[derive(Debug, Clone)]
pub struct ItemSlot {
    pub index: usize,
    pub rect: D2D_RECT_F,
}

#[derive(Debug, Clone)]
pub struct InlineMediaRects {
    pub container: D2D_RECT_F,
    pub prev: D2D_RECT_F,
    pub play_pause: D2D_RECT_F,
    pub next: D2D_RECT_F,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverWidget {
    None,
    Icon(usize),
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaPill,
    Clock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePanel {
    None,
    Icon(usize),
    Media,
    UnifiedCenter,
}

#[derive(Debug, Clone)]
pub struct IconSlot {
    pub id: String,
    pub glyph: String,
    pub rect: D2D_RECT_F,
}

#[derive(Debug, Clone)]
pub struct DockLayoutMetrics {
    pub width_dip: f32,
    pub height_dip: f32,
    pub icons: Vec<IconSlot>,
    pub media: Option<InlineMediaRects>,
    pub dividers_x: Vec<f32>,
    pub slots: Vec<ItemSlot>,
    pub clock_rect: Option<D2D_RECT_F>,
    pub sizes: DockSizes,
}

#[derive(Debug, Clone, Copy)]
pub struct DockSizes {
    pub icon: f32,
    pub margin: f32,
    pub cell: f32,
    pub pad: f32,
    pub gap: f32,
    pub radius: f32,
    pub text_scale: f32,
}

const GLYPH_INK: f32 = 0.68;

pub fn dock_sizes(config: &Config) -> DockSizes {
    let h = config.layout.height.max(36) as f32;
    let icon = config.layout.icon_size.clamp(18.0, h - 10.0);
    let margin = (icon * 0.12)
        .round()
        .clamp(3.0, 5.0)
        .min((h - icon) * 0.5 - 3.0);
    let cell = icon + margin * 2.0;
    let pad = (h - cell) * 0.5;
    DockSizes {
        icon,
        margin,
        cell,
        pad,
        gap: (pad.min(config.layout.icon_spacing).clamp(2.0, 8.0) + config.layout.spread)
            .clamp(2.0, 56.0),
        radius: (config.layout.corner_radius.min(h * 0.5) - pad).clamp(5.0, cell * 0.5),
        text_scale: (icon / 26.0).clamp(0.8, 1.25),
    }
}

pub fn compute_dock_layout(
    config: &Config,
    items: &[DockItem],
    media: &MediaState,
    max_width_dip: f32,
) -> DockLayoutMetrics {
    let sizes = dock_sizes(config);
    let wide = lay_out_dock(config, items, media, max_width_dip, sizes);
    let snug = pull_in(sizes, config);
    if wide.0 <= max_width_dip || sizes.gap <= snug.gap {
        return wide.1;
    }
    let least = lay_out_dock(config, items, media, max_width_dip, snug);
    let room = ((max_width_dip - least.0) / (wide.0 - least.0).max(1.0)).clamp(0.0, 1.0);
    let gap = snug.gap + (sizes.gap - snug.gap) * room;
    lay_out_dock(
        config,
        items,
        media,
        max_width_dip,
        DockSizes { gap, ..sizes },
    )
    .1
}

fn pull_in(sizes: DockSizes, config: &Config) -> DockSizes {
    DockSizes {
        gap: sizes.pad.min(config.layout.icon_spacing).clamp(2.0, 8.0),
        ..sizes
    }
}

fn lay_out_dock(
    config: &Config,
    items: &[DockItem],
    media: &MediaState,
    max_width_dip: f32,
    sizes: DockSizes,
) -> (f32, DockLayoutMetrics) {
    let h = (config.layout.height.max(36)) as f32;
    let DockSizes { cell, pad, gap, .. } = sizes;
    let media_btn_w = 24.0 * sizes.text_scale;
    let media_inset = 6.0 * sizes.text_scale;
    let media_w = media_btn_w * 3.0 + media_inset * 2.0;
    let clock_ink = if Local::now().hour12().1 >= 10 {
        52.0
    } else {
        45.0
    };
    let clock_w = clock_ink * sizes.text_scale + (sizes.margin + 3.0) * 2.0;
    let div_gap = gap * 2.0 + 1.0;
    let (cell_top, cell_bottom) = (pad, h - pad);

    let indices = |pinned: bool| -> Vec<usize> {
        items
            .iter()
            .enumerate()
            .filter_map(|(i, it)| (it.is_pinned == pinned).then_some(i))
            .collect()
    };
    let pinned = indices(true);
    let open = indices(false);

    let studio = config.studio();
    let mut entries: Vec<&StudioItem> = Vec::with_capacity(studio.items.len());
    for entry in &studio.items {
        let visible = match entry {
            StudioItem::Icon { .. } | StudioItem::Clock { .. } => true,
            StudioItem::Media { .. } => media.active && max_width_dip >= 380.0,
            StudioItem::Pins { .. } => !pinned.is_empty(),
            StudioItem::Windows { .. } => !open.is_empty(),
            StudioItem::Divider { .. } => entries
                .last()
                .is_some_and(|e| !matches!(e, StudioItem::Divider { .. })),
        };
        if visible {
            entries.push(entry);
        }
    }
    while matches!(entries.last(), Some(StudioItem::Divider { .. })) {
        entries.pop();
    }

    let is_divider = |e: &StudioItem| matches!(e, StudioItem::Divider { .. });
    let gap_before = |pos: usize| -> f32 {
        if pos == 0 || is_divider(entries[pos]) || is_divider(entries[pos - 1]) {
            0.0
        } else {
            gap
        }
    };
    let ends = pad + (gap - pull_in(sizes, config).gap).max(0.0);
    let mut fixed_w = ends * 2.0;
    let mut apps_w = 0.0f32;
    for (pos, entry) in entries.iter().enumerate() {
        fixed_w += gap_before(pos);
        let run = |count: usize| count as f32 * cell + count.saturating_sub(1) as f32 * gap;
        match entry {
            StudioItem::Icon { .. } => fixed_w += cell,
            StudioItem::Media { .. } => fixed_w += media_w,
            StudioItem::Clock { .. } => fixed_w += clock_w,
            StudioItem::Divider { .. } => fixed_w += div_gap,
            StudioItem::Pins { .. } => apps_w += run(pinned.len()),
            StudioItem::Windows { .. } => apps_w += run(open.len()),
        }
    }
    let available = (max_width_dip - fixed_w).max(80.0);
    let shrink = if apps_w > available && apps_w > 0.0 {
        (available / apps_w).clamp(0.58, 1.0)
    } else {
        1.0
    };
    let eff_slot_w = cell * shrink;
    let eff_spacing = gap * shrink;

    let natural = fixed_w + apps_w * shrink;
    let mut x = ends + ((h - natural) * 0.5).max(0.0);
    let mut icons: Vec<IconSlot> = Vec::new();
    let mut media_rects = None;
    let mut clock_rect = None;
    let mut dividers_x: Vec<f32> = Vec::new();
    let mut slots: Vec<ItemSlot> = Vec::with_capacity(items.len());

    for (pos, entry) in entries.iter().enumerate() {
        x += gap_before(pos);
        match entry {
            StudioItem::Icon { id, glyph } => {
                icons.push(IconSlot {
                    id: id.clone(),
                    glyph: glyph.clone(),
                    rect: D2D_RECT_F {
                        left: x,
                        top: cell_top,
                        right: x + cell,
                        bottom: cell_bottom,
                    },
                });
                x += cell;
            }
            StudioItem::Media { .. } => {
                let button = |i: usize| D2D_RECT_F {
                    left: x + media_inset + media_btn_w * i as f32,
                    top: cell_top,
                    right: x + media_inset + media_btn_w * (i + 1) as f32,
                    bottom: cell_bottom,
                };
                media_rects = Some(InlineMediaRects {
                    container: D2D_RECT_F {
                        left: x,
                        top: cell_top,
                        right: x + media_w,
                        bottom: cell_bottom,
                    },
                    prev: button(0),
                    play_pause: button(1),
                    next: button(2),
                });
                x += media_w;
            }
            StudioItem::Pins { .. } | StudioItem::Windows { .. } => {
                let group = if matches!(entry, StudioItem::Pins { .. }) {
                    &pinned
                } else {
                    &open
                };
                for (i, &index) in group.iter().enumerate() {
                    if i > 0 {
                        x += eff_spacing;
                    }
                    slots.push(ItemSlot {
                        index,
                        rect: D2D_RECT_F {
                            left: x,
                            top: (h - eff_slot_w) * 0.5,
                            right: x + eff_slot_w,
                            bottom: (h + eff_slot_w) * 0.5,
                        },
                    });
                    x += eff_slot_w;
                }
            }
            StudioItem::Clock { .. } => {
                clock_rect = Some(D2D_RECT_F {
                    left: x,
                    top: cell_top,
                    right: x + clock_w,
                    bottom: cell_bottom,
                });
                x += clock_w;
            }
            StudioItem::Divider { .. } => {
                dividers_x.push(x + div_gap * 0.5);
                x += div_gap;
            }
        }
    }

    let metrics = DockLayoutMetrics {
        width_dip: natural.min(max_width_dip).max(h),
        height_dip: h,
        icons,
        media: media_rects,
        dividers_x,
        slots,
        clock_rect,
        sizes,
    };
    (fixed_w + apps_w, metrics)
}

pub(crate) fn create_software_rt(
    d2d: &D2DContext,
    hwnd: HWND,
    width_px: u32,
    height_px: u32,
    dpi: u32,
) -> Result<ID2D1HwndRenderTarget, String> {
    unsafe {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi as f32,
            dpiY: dpi as f32,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: width_px.max(1),
                height: height_px.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let rt = d2d
            .factory
            .CreateHwndRenderTarget(&rt_props, &hwnd_props)
            .map_err(|e| format!("CreateHwndRenderTarget failed: {e}"))?;
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        Ok(rt)
    }
}

struct GpuDockBackend {
    dc: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    target_bmp: Option<ID2D1Bitmap1>,
    w_px: u32,
    h_px: u32,
}

impl GpuDockBackend {
    fn new(
        gpu: &GpuDcompContext,
        hwnd: HWND,
        w_px: u32,
        h_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        unsafe {
            let w = w_px.max(2);
            let h = h_px.max(2);
            let dc = gpu
                .d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext failed: {e}"))?;
            dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            dc.SetDpi(dpi as f32, dpi as f32);

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let swap_chain = gpu
                .dxgi_factory
                .CreateSwapChainForComposition(&gpu.dxgi_device, &desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition failed: {e}"))?;

            let target = gpu
                .dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
            let visual = gpu
                .dcomp_device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual failed: {e}"))?;
            visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("SetContent failed: {e}"))?;
            target
                .SetRoot(&visual)
                .map_err(|e| format!("SetRoot failed: {e}"))?;
            gpu.dcomp_device
                .Commit()
                .map_err(|e| format!("DComp Commit failed: {e}"))?;

            let mut me = Self {
                dc,
                swap_chain,
                _dcomp_target: target,
                _dcomp_visual: visual,
                target_bmp: None,
                w_px: w,
                h_px: h,
            };
            me.bind_backbuffer(dpi)?;
            Ok(me)
        }
    }

    unsafe fn bind_backbuffer(&mut self, dpi: u32) -> Result<(), String> {
        let surf: IDXGISurface = self
            .swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("SwapChain GetBuffer failed: {e}"))?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi as f32,
            dpiY: dpi as f32,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let bmp = self
            .dc
            .CreateBitmapFromDxgiSurface(&surf, Some(&props))
            .map_err(|e| format!("CreateBitmapFromDxgiSurface failed: {e}"))?;
        self.dc.SetTarget(&bmp);
        self.target_bmp = Some(bmp);
        Ok(())
    }

    fn ensure_size(&mut self, w_px: u32, h_px: u32, dpi: u32) -> bool {
        let w = w_px.max(2);
        let h = h_px.max(2);
        unsafe {
            self.dc.SetDpi(dpi as f32, dpi as f32);
            if self.w_px == w && self.h_px == h && self.target_bmp.is_some() {
                return true;
            }
            self.dc.SetTarget(None);
            self.target_bmp = None;
            if self
                .swap_chain
                .ResizeBuffers(2, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))
                .is_err()
            {
                return false;
            }
            self.w_px = w;
            self.h_px = h;
            self.bind_backbuffer(dpi).is_ok()
        }
    }
}

struct SoftwareDockBackend {
    rt: ID2D1DCRenderTarget,
    dib: CachedLayeredDib,
}

enum DockBackend {
    Gpu(GpuDockBackend),
    Software(SoftwareDockBackend),
}

pub struct DockSurface {
    backend: DockBackend,
    brush_a: ID2D1SolidColorBrush,
    brush_b: ID2D1SolidColorBrush,
    bitmaps: HashMap<String, ID2D1Bitmap>,
    last_cover_key: String,
    last_cover_bmp: Option<ID2D1Bitmap>,
    cached_clock_min: i64,
    cached_clock_wide: Vec<u16>,
}

impl DockSurface {
    pub fn new_for_hwnd(
        d2d: &D2DContext,
        hwnd: HWND,
        w_px: u32,
        h_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        let backend = if let Some(ref gpu) = d2d.gpu {
            match GpuDockBackend::new(gpu, hwnd, w_px, h_px, dpi) {
                Ok(g) => DockBackend::Gpu(g),
                Err(_) => Self::make_software_backend(d2d, dpi)?,
            }
        } else {
            Self::make_software_backend(d2d, dpi)?
        };
        let white = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let (brush_a, brush_b) = unsafe {
            let rt: &ID2D1RenderTarget = match &backend {
                DockBackend::Gpu(g) => &g.dc,
                DockBackend::Software(s) => &s.rt,
            };
            let brush = || {
                rt.CreateSolidColorBrush(&white, None)
                    .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))
            };
            (brush()?, brush()?)
        };
        Ok(Self {
            backend,
            brush_a,
            brush_b,
            bitmaps: HashMap::new(),
            last_cover_key: String::new(),
            last_cover_bmp: None,
            cached_clock_min: i64::MIN,
            cached_clock_wide: Vec::new(),
        })
    }

    pub fn is_gpu(&self) -> bool {
        matches!(self.backend, DockBackend::Gpu(_))
    }

    fn make_software_backend(d2d: &D2DContext, dpi: u32) -> Result<DockBackend, String> {
        unsafe {
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                ..Default::default()
            };
            let rt = d2d
                .factory
                .CreateDCRenderTarget(&rt_props)
                .map_err(|e| format!("CreateDCRenderTarget failed: {e}"))?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            Ok(DockBackend::Software(SoftwareDockBackend {
                rt,
                dib: CachedLayeredDib::default(),
            }))
        }
    }

    fn get_or_upload_bitmap(&mut self, key: &str, bmp: &IconBitmap) -> Option<ID2D1Bitmap> {
        if let Some(existing) = self.bitmaps.get(key) {
            return Some(existing.clone());
        }
        let trimmed = if key.starts_with("cover:") {
            None
        } else {
            fit_icon(&bmp.bgra, bmp.width, bmp.height)
        };
        let (width, height, pixels) = match &trimmed {
            Some((side, pixels)) => (*side, *side, pixels),
            None => (bmp.width, bmp.height, &bmp.bgra),
        };
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let rt: &ID2D1RenderTarget = match &self.backend {
                DockBackend::Gpu(g) => &g.dc,
                DockBackend::Software(s) => &s.rt,
            };
            let created = rt
                .CreateBitmap(
                    D2D_SIZE_U { width, height },
                    Some(pixels.as_ptr() as *const c_void),
                    width * 4,
                    &props,
                )
                .ok()?;
            self.bitmaps.insert(key.to_string(), created.clone());
            Some(created)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_morph_layered(
        &mut self,
        hwnd: HWND,
        canvas_x_px: i32,
        canvas_y_px: i32,
        canvas_w_px: i32,
        canvas_h_px: i32,
        dpi: u32,
        morph_t: f32,
        cur_rect_dip: D2D_RECT_F,
        d2d: &D2DContext,
        config: &Config,
        layout: &DockLayoutMetrics,
        items: &[DockItem],
        media: &MediaState,
        hover_amounts: &[f32],
        hover_widget: HoverWidget,
        active_panel: ActivePanel,
        drag_visual: Option<(&str, f32)>,
        icon_cache: &mut IconCache,
    ) -> bool {
        match &mut self.backend {
            DockBackend::Gpu(g) => {
                if !g.ensure_size(canvas_w_px.max(2) as u32, canvas_h_px.max(2) as u32, dpi) {
                    return false;
                }
            }
            DockBackend::Software(s) => {
                if !s.dib.ensure(canvas_w_px, canvas_h_px) {
                    return false;
                }
            }
        }

        let t = morph_t.clamp(0.0, 1.0);
        let cur_w = (cur_rect_dip.right - cur_rect_dip.left).max(1.0);
        let cur_h = (cur_rect_dip.bottom - cur_rect_dip.top).max(1.0);
        let fw = layout.width_dip;
        let fh = layout.height_dip;
        let h = fh;

        let content_t = ((t - 0.25) / 0.75).clamp(0.0, 1.0);

        let mut resolved_icons: Vec<Option<ID2D1Bitmap>> = Vec::new();
        let mut media_cover_bmp: Option<ID2D1Bitmap> = None;
        if content_t > 0.01 {
            resolved_icons.reserve(items.len());
            for item in items {
                let lookup_key = if !item.exe_path.is_empty() {
                    item.exe_path.as_str()
                } else {
                    item.key.as_str()
                };
                if let Some(existing) = self.bitmaps.get(lookup_key) {
                    resolved_icons.push(Some(existing.clone()));
                } else {
                    let bmp = if let Some(wh) = item.primary_hwnd() {
                        icon_cache.get_for_window(wh, &item.exe_path)
                    } else {
                        icon_cache.get_for_path(&item.exe_path)
                    };
                    resolved_icons.push(self.get_or_upload_bitmap(lookup_key, &bmp));
                }
            }
            if layout.media.is_some() {
                if media.cover_key != self.last_cover_key {
                    if !self.last_cover_key.is_empty() {
                        self.bitmaps
                            .remove(&format!("cover:{}", self.last_cover_key));
                    }
                    self.last_cover_key = media.cover_key.clone();
                    self.last_cover_bmp = media.cover_art.as_ref().and_then(|bmp| {
                        self.get_or_upload_bitmap(&format!("cover:{}", media.cover_key), bmp)
                    });
                } else if self.last_cover_bmp.is_none() {
                    if let Some(ref bmp) = media.cover_art {
                        self.last_cover_bmp =
                            self.get_or_upload_bitmap(&format!("cover:{}", media.cover_key), bmp);
                    }
                }
                media_cover_bmp = self.last_cover_bmp.clone();
            }
        }

        if layout.clock_rect.is_some() && content_t > 0.01 {
            let now = Local::now();
            let cur_min = now.timestamp().div_euclid(60);
            if cur_min != self.cached_clock_min {
                self.cached_clock_min = cur_min;
                let formatted = now.format("%I:%M %p").to_string();
                let trimmed = formatted.trim_start_matches('0');
                self.cached_clock_wide.clear();
                self.cached_clock_wide.extend(trimmed.encode_utf16());
            }
        }

        unsafe {
            if let DockBackend::Software(s) = &mut self.backend {
                s.rt.SetDpi(dpi as f32, dpi as f32);
                let bind_rect = RECT {
                    left: 0,
                    top: 0,
                    right: canvas_w_px,
                    bottom: canvas_h_px,
                };
                if s.rt.BindDC(s.dib.dc(), &bind_rect).is_err() {
                    return false;
                }
            }

            let rt: &ID2D1RenderTarget = match &self.backend {
                DockBackend::Gpu(g) => &g.dc,
                DockBackend::Software(s) => &s.rt,
            };

            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg_col = ColorRgba::from_hex(&config.appearance.background_color);
            let surface_col = ColorRgba::from_hex(&config.appearance.surface_color);
            let border_col = ColorRgba::from_hex(&config.appearance.border_color);
            let accent_col = ColorRgba::from_hex(&config.appearance.accent_color);
            let hover_col = ColorRgba::from_hex(&config.appearance.hover_pill_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);

            let k_bg = (t / 0.50).clamp(0.0, 1.0);
            let (pill_r, pill_g, pill_b) = if let Some(ref custom_bar) = config.appearance.bar_color
            {
                let bc = ColorRgba::from_hex(custom_bar);
                (bc.r, bc.g, bc.b)
            } else {
                (
                    surface_col.r * 0.65 + accent_col.r * 0.35,
                    surface_col.g * 0.65 + accent_col.g * 0.35,
                    surface_col.b * 0.65 + accent_col.b * 0.35,
                )
            };
            let pill_a = config.appearance.bar_opacity.clamp(0.0, 1.0);

            let dock_opacity = config.appearance.dock_opacity.clamp(0.0, 1.0);
            let target_alpha = (bg_col.a * dock_opacity).clamp(0.0, 1.0);
            let fill_col = D2D1_COLOR_F {
                r: pill_r + (bg_col.r - pill_r) * k_bg,
                g: pill_g + (bg_col.g - pill_g) * k_bg,
                b: pill_b + (bg_col.b - pill_b) * k_bg,
                a: pill_a + (target_alpha - pill_a) * k_bg,
            };

            let target_rad = config.layout.corner_radius.min(cur_h * 0.5);
            let cur_rad = (cur_h * 0.5) + (target_rad - cur_h * 0.5) * k_bg;

            let bg_rect = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cur_rect_dip.left + 0.5,
                    top: cur_rect_dip.top + 0.5,
                    right: cur_rect_dip.right - 0.5,
                    bottom: cur_rect_dip.bottom - 0.5,
                },
                radiusX: cur_rad,
                radiusY: cur_rad,
            };

            self.brush_a.SetColor(&fill_col);
            rt.FillRoundedRectangle(&bg_rect, &self.brush_a);

            if k_bg < 0.85 && pill_a > 0.08 {
                let rim_a = 0.22 * pill_a * (1.0 - k_bg).clamp(0.0, 1.0);
                self.brush_a.SetColor(&D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: rim_a,
                });
                rt.DrawRoundedRectangle(&bg_rect, &self.brush_a, 0.75, None);
            }

            if content_t > 0.01 {
                let cur_cx = (cur_rect_dip.left + cur_rect_dip.right) * 0.5;
                let cur_cy = (cur_rect_dip.top + cur_rect_dip.bottom) * 0.5;
                let u_scale = 0.88 + 0.12 * content_t;

                let mut pushed_layer = false;
                let mut layer_params_drop: Option<D2D1_LAYER_PARAMETERS> = None;
                if content_t < 0.995 || (cur_w - fw).abs() > 0.5 || (cur_h - fh).abs() > 0.5 {
                    if let Ok(rgeom) = d2d.factory.CreateRoundedRectangleGeometry(&bg_rect) {
                        if let Ok(mask) = rgeom.cast::<ID2D1Geometry>() {
                            let params = D2D1_LAYER_PARAMETERS {
                                contentBounds: cur_rect_dip,
                                geometricMask: std::mem::ManuallyDrop::new(Some(mask)),
                                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                                maskTransform: Matrix3x2::identity(),
                                opacity: content_t,
                                opacityBrush: std::mem::ManuallyDrop::new(None),
                                layerOptions: D2D1_LAYER_OPTIONS_NONE,
                            };
                            rt.PushLayer(&params, None);
                            pushed_layer = true;
                            layer_params_drop = Some(params);
                        }
                    }
                }

                let tx = cur_cx - (fw * 0.5) * u_scale;
                let ty = cur_cy - (fh * 0.5) * u_scale;
                rt.SetTransform(&Matrix3x2 {
                    M11: u_scale,
                    M12: 0.0,
                    M21: 0.0,
                    M22: u_scale,
                    M31: tx,
                    M32: ty,
                });

                self.brush_a.SetColor(&D2D1_COLOR_F {
                    r: border_col.r,
                    g: border_col.g,
                    b: border_col.b,
                    a: border_col.a * (0.35 + 0.65 * dock_opacity),
                });
                for &dx in &layout.dividers_x {
                    rt.DrawLine(
                        D2D_POINT_2F { x: dx, y: h * 0.27 },
                        D2D_POINT_2F { x: dx, y: h * 0.73 },
                        &self.brush_a,
                        1.0,
                        None,
                    );
                }

                let sizes = layout.sizes;
                let mut plain = Matrix3x2::default();
                rt.GetTransform(&mut plain);
                let grown = |cx: f32, cy: f32, by: f32| {
                    Matrix3x2 {
                        M11: by,
                        M12: 0.0,
                        M21: 0.0,
                        M22: by,
                        M31: cx * (1.0 - by),
                        M32: cy * (1.0 - by),
                    } * plain
                };
                let glyph_ink = sizes.icon * GLYPH_INK;
                for (idx, icon) in layout.icons.iter().enumerate() {
                    let is_on = active_panel == ActivePanel::Icon(idx);
                    if hover_widget == HoverWidget::Icon(idx) || is_on {
                        self.brush_a.SetColor(&to_d2d(hover_col));
                        let bg = D2D1_ROUNDED_RECT {
                            rect: icon.rect,
                            radiusX: sizes.radius,
                            radiusY: sizes.radius,
                        };
                        rt.FillRoundedRectangle(&bg, &self.brush_a);
                    }
                    let cx = (icon.rect.left + icon.rect.right) * 0.5;
                    let cy = (icon.rect.top + icon.rect.bottom) * 0.5;
                    self.brush_a
                        .SetColor(&to_d2d(if is_on { accent_col } else { text_col }));
                    self.brush_b.SetColor(&to_d2d(accent_col));
                    rt.SetTransform(&grown(cx, cy, glyph_ink / 11.0));
                    let drawn = draw_dock_icon(
                        rt,
                        &icon.glyph,
                        cx,
                        cy,
                        &d2d.round_stroke,
                        &self.brush_a,
                        &self.brush_b,
                    );
                    rt.SetTransform(&plain);
                    if !drawn {
                        draw_glyph(
                            rt,
                            &d2d.factory,
                            &d2d.round_stroke,
                            &icon.glyph,
                            cx,
                            cy,
                            glyph_ink * 1.2,
                            &self.brush_a,
                        );
                    }
                }

                if let Some(ref m) = layout.media {
                    let is_card_open = active_panel == ActivePanel::Media;
                    let any_media_hover = matches!(
                        hover_widget,
                        HoverWidget::MediaPrev
                            | HoverWidget::MediaPlayPause
                            | HoverWidget::MediaNext
                            | HoverWidget::MediaPill
                    );
                    let pill_rr = D2D1_ROUNDED_RECT {
                        rect: m.container,
                        radiusX: sizes.radius,
                        radiusY: sizes.radius,
                    };

                    if let Some(ref cover_bmp) = media_cover_bmp {
                        draw_rounded_bitmap_cover(
                            rt,
                            &d2d.factory,
                            cover_bmp,
                            m.container,
                            sizes.radius,
                        );
                        let scrim_alpha = if any_media_hover || is_card_open {
                            0.62
                        } else {
                            0.50
                        };
                        self.brush_a.SetColor(&D2D1_COLOR_F {
                            r: bg_col.r * 0.55,
                            g: bg_col.g * 0.55,
                            b: bg_col.b * 0.55,
                            a: scrim_alpha,
                        });
                        rt.FillRoundedRectangle(&pill_rr, &self.brush_a);
                    } else {
                        self.brush_a.SetColor(&to_d2d(surface_col));
                        rt.FillRoundedRectangle(&pill_rr, &self.brush_a);
                    }

                    self.brush_a.SetColor(&to_d2d(if is_card_open {
                        accent_col
                    } else {
                        border_col
                    }));
                    rt.DrawRoundedRectangle(&pill_rr, &self.brush_a, 1.0, None);

                    let hovered_r = match hover_widget {
                        HoverWidget::MediaPrev => Some(m.prev),
                        HoverWidget::MediaPlayPause => Some(m.play_pause),
                        HoverWidget::MediaNext => Some(m.next),
                        _ => None,
                    };
                    if let Some(hr) = hovered_r {
                        self.brush_a.SetColor(&D2D1_COLOR_F {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 0.16,
                        });
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: hr.left,
                                top: hr.top + 3.0,
                                right: hr.right,
                                bottom: hr.bottom - 3.0,
                            },
                            radiusX: 5.0,
                            radiusY: 5.0,
                        };
                        rt.FillRoundedRectangle(&rr, &self.brush_a);
                    }

                    let icon_col = if media_cover_bmp.is_some() {
                        D2D1_COLOR_F {
                            r: 0.96,
                            g: 0.97,
                            b: 1.0,
                            a: 0.96,
                        }
                    } else {
                        to_d2d(text_col)
                    };
                    self.brush_a.SetColor(&icon_col);
                    let p_cx = (m.play_pause.left + m.play_pause.right) * 0.5;
                    let p_cy = (m.play_pause.top + m.play_pause.bottom) * 0.5;
                    rt.SetTransform(&grown(p_cx, p_cy, sizes.text_scale));
                    draw_prev_icon(rt, &d2d.factory, p_cx - 24.0, p_cy, &self.brush_a);
                    if media.is_playing {
                        draw_pause_icon(rt, p_cx, p_cy, &self.brush_a);
                    } else {
                        draw_play_icon(rt, &d2d.factory, p_cx, p_cy, &self.brush_a);
                    }
                    draw_next_icon(rt, &d2d.factory, p_cx + 24.0, p_cy, &self.brush_a);
                    rt.SetTransform(&plain);
                }

                let mut dragged_overlay: Option<(Option<ID2D1Bitmap>, f32, f32)> = None;
                for slot in &layout.slots {
                    let idx = slot.index;
                    let Some(item) = items.get(idx) else {
                        continue;
                    };
                    let is_dragged = drag_visual.is_some_and(|(dk, _)| dk == item.key);
                    let hover_t = hover_amounts
                        .get(idx)
                        .copied()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0);
                    let cx = (slot.rect.left + slot.rect.right) * 0.5;
                    let cy = (slot.rect.top + slot.rect.bottom) * 0.5 - 1.8 * hover_t;

                    if is_dragged {
                        self.brush_a.SetColor(&D2D1_COLOR_F {
                            r: accent_col.r,
                            g: accent_col.g,
                            b: accent_col.b,
                            a: 0.22,
                        });
                        let placeholder = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: slot.rect.left + 2.0,
                                top: slot.rect.top + 2.0,
                                right: slot.rect.right - 2.0,
                                bottom: slot.rect.bottom - 2.0,
                            },
                            radiusX: sizes.radius,
                            radiusY: sizes.radius,
                        };
                        rt.DrawRoundedRectangle(&placeholder, &self.brush_a, 1.2, None);
                        if let Some((_, drag_x)) = drag_visual {
                            let sz = sizes.icon * (slot.rect.right - slot.rect.left) / sizes.cell;
                            let bmp = resolved_icons.get(idx).and_then(|b| b.clone());
                            dragged_overlay = Some((bmp, drag_x, (sz * 1.1).min(h - 6.0)));
                        }
                        continue;
                    }

                    let tile_alpha = if item.is_focused {
                        0.95
                    } else {
                        hover_t * 0.85
                    };
                    if tile_alpha > 0.02 {
                        self.brush_a.SetColor(&D2D1_COLOR_F {
                            r: hover_col.r,
                            g: hover_col.g,
                            b: hover_col.b,
                            a: hover_col.a * tile_alpha,
                        });
                        let tile = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: slot.rect.left,
                                top: slot.rect.top,
                                right: slot.rect.right,
                                bottom: slot.rect.bottom,
                            },
                            radiusX: sizes.radius,
                            radiusY: sizes.radius,
                        };
                        rt.FillRoundedRectangle(&tile, &self.brush_a);
                    }

                    let slot_w = slot.rect.right - slot.rect.left;
                    let sz = sizes.icon * slot_w / sizes.cell;
                    let scale = 1.0 + (config.appearance.hover_scale - 1.0).max(0.0) * hover_t;
                    let draw_sz = (sz * scale).min(slot_w);
                    let icon_rect = D2D_RECT_F {
                        left: cx - draw_sz * 0.5,
                        top: cy - draw_sz * 0.5,
                        right: cx + draw_sz * 0.5,
                        bottom: cy + draw_sz * 0.5,
                    };
                    if let Some(Some(bitmap)) = resolved_icons.get(idx) {
                        rt.DrawBitmap(
                            bitmap,
                            Some(&icon_rect),
                            1.0,
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }

                    if item.is_running() {
                        let dot_y = slot.rect.bottom - sizes.margin * 0.5;
                        let pill_w = if item.is_focused {
                            14.0
                        } else if item.windows.len() > 1 {
                            9.0
                        } else {
                            5.0
                        };
                        let pill_h = (sizes.margin * 0.6).min(2.5);
                        let a = if item.is_focused {
                            accent_col.a
                        } else {
                            accent_col.a * 0.65
                        };
                        self.brush_a.SetColor(&D2D1_COLOR_F {
                            r: accent_col.r,
                            g: accent_col.g,
                            b: accent_col.b,
                            a,
                        });
                        let dot = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: cx - pill_w * 0.5,
                                top: dot_y - pill_h * 0.5,
                                right: cx + pill_w * 0.5,
                                bottom: dot_y + pill_h * 0.5,
                            },
                            radiusX: 1.25,
                            radiusY: 1.25,
                        };
                        rt.FillRoundedRectangle(&dot, &self.brush_a);
                    }
                }

                if let Some((bmp_opt, dx, draw_sz)) = dragged_overlay {
                    let clamped_x = dx.clamp(16.0, (fw - 16.0).max(16.0));
                    let cy = h * 0.5;
                    let half = draw_sz * 0.5 + 4.0;
                    let pill = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: clamped_x - half,
                            top: (cy - half).max(2.0),
                            right: clamped_x + half,
                            bottom: (cy + half).min(h - 2.0),
                        },
                        radiusX: 8.0,
                        radiusY: 8.0,
                    };
                    self.brush_a.SetColor(&D2D1_COLOR_F {
                        r: hover_col.r,
                        g: hover_col.g,
                        b: hover_col.b,
                        a: 0.94,
                    });
                    rt.FillRoundedRectangle(&pill, &self.brush_a);
                    self.brush_a.SetColor(&D2D1_COLOR_F {
                        r: accent_col.r,
                        g: accent_col.g,
                        b: accent_col.b,
                        a: 0.85,
                    });
                    rt.DrawRoundedRectangle(&pill, &self.brush_a, 1.2, None);
                    if let Some(bitmap) = bmp_opt {
                        let icon_rect = D2D_RECT_F {
                            left: clamped_x - draw_sz * 0.5,
                            top: cy - draw_sz * 0.5,
                            right: clamped_x + draw_sz * 0.5,
                            bottom: cy + draw_sz * 0.5,
                        };
                        rt.DrawBitmap(
                            &bitmap,
                            Some(&icon_rect),
                            1.0,
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }
                }

                if let Some(clock_rect) = layout.clock_rect {
                    let is_on = active_panel == ActivePanel::UnifiedCenter;
                    if hover_widget == HoverWidget::Clock || is_on {
                        self.brush_a.SetColor(&to_d2d(hover_col));
                        let bg = D2D1_ROUNDED_RECT {
                            rect: clock_rect,
                            radiusX: sizes.radius,
                            radiusY: sizes.radius,
                        };
                        rt.FillRoundedRectangle(&bg, &self.brush_a);
                    }
                    self.brush_a
                        .SetColor(&to_d2d(if is_on { accent_col } else { text_col }));
                    rt.SetTransform(&grown(
                        (clock_rect.left + clock_rect.right) * 0.5,
                        (clock_rect.top + clock_rect.bottom) * 0.5,
                        sizes.text_scale,
                    ));
                    rt.DrawText(
                        &self.cached_clock_wide,
                        &d2d.clock_format,
                        &clock_rect,
                        &self.brush_a,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                    rt.SetTransform(&plain);
                }

                if pushed_layer {
                    rt.PopLayer();
                    if let Some(mut p) = layer_params_drop {
                        std::mem::ManuallyDrop::drop(&mut p.geometricMask);
                        std::mem::ManuallyDrop::drop(&mut p.opacityBrush);
                    }
                }
            }

            rt.SetTransform(&Matrix3x2::identity());

            if t > 0.12
                && config.appearance.border_width > 0.0
                && border_col.a > 0.0
                && dock_opacity > 0.03
            {
                let ba = border_col.a
                    * ((t - 0.12) / 0.55).clamp(0.0, 1.0)
                    * (dock_opacity / 0.35).clamp(0.0, 1.0);
                self.brush_a.SetColor(&D2D1_COLOR_F {
                    r: border_col.r,
                    g: border_col.g,
                    b: border_col.b,
                    a: ba,
                });
                let inset = config.appearance.border_width * 0.5 + 0.5;
                let border_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cur_rect_dip.left + inset,
                        top: cur_rect_dip.top + inset,
                        right: cur_rect_dip.right - inset,
                        bottom: cur_rect_dip.bottom - inset,
                    },
                    radiusX: (cur_rad - inset).max(0.0),
                    radiusY: (cur_rad - inset).max(0.0),
                };
                rt.DrawRoundedRectangle(
                    &border_rr,
                    &self.brush_a,
                    config.appearance.border_width,
                    None,
                );

                let sheen_a = 0.11 * ((t - 0.25) / 0.65).clamp(0.0, 1.0) * dock_opacity;
                if sheen_a > 0.008 && cur_w > cur_rad * 2.0 + 12.0 {
                    self.brush_a.SetColor(&D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: sheen_a,
                    });
                    let top_y = cur_rect_dip.top + inset + 0.75;
                    let pad_x = (cur_rad * 0.75).max(8.0);
                    rt.DrawLine(
                        D2D_POINT_2F {
                            x: cur_rect_dip.left + pad_x,
                            y: top_y,
                        },
                        D2D_POINT_2F {
                            x: cur_rect_dip.right - pad_x,
                            y: top_y,
                        },
                        &self.brush_a,
                        0.75,
                        None,
                    );
                }
            }

            let ok = rt.EndDraw(None, None).is_ok();
            if ok {
                match &self.backend {
                    DockBackend::Gpu(g) => {
                        let _ = g.swap_chain.Present(0, DXGI_PRESENT(0));
                    }
                    DockBackend::Software(s) => {
                        s.dib.present(hwnd, canvas_x_px, canvas_y_px);
                    }
                }
            }
            ok
        }
    }
}

unsafe fn draw_triangle(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    p0: D2D_POINT_2F,
    p1: D2D_POINT_2F,
    p2: D2D_POINT_2F,
    brush: &ID2D1SolidColorBrush,
) {
    if let Ok(geom) = factory.CreatePathGeometry() {
        if let Ok(sink) = geom.Open() {
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(p1);
            sink.AddLine(p2);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                rt.FillGeometry(&geom, brush, None);
            }
        }
    }
}

pub(crate) unsafe fn draw_prev_icon(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    cx: f32,
    cy: f32,
    brush: &ID2D1SolidColorBrush,
) {
    let bar = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - 5.0,
            top: cy - 4.2,
            right: cx - 3.4,
            bottom: cy + 4.2,
        },
        radiusX: 0.8,
        radiusY: 0.8,
    };
    rt.FillRoundedRectangle(&bar, brush);
    draw_triangle(
        rt,
        factory,
        D2D_POINT_2F { x: cx - 2.6, y: cy },
        D2D_POINT_2F {
            x: cx + 4.5,
            y: cy - 4.5,
        },
        D2D_POINT_2F {
            x: cx + 4.5,
            y: cy + 4.5,
        },
        brush,
    );
}

pub(crate) unsafe fn draw_play_icon(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    cx: f32,
    cy: f32,
    brush: &ID2D1SolidColorBrush,
) {
    draw_triangle(
        rt,
        factory,
        D2D_POINT_2F {
            x: cx - 3.6,
            y: cy - 5.2,
        },
        D2D_POINT_2F { x: cx + 5.2, y: cy },
        D2D_POINT_2F {
            x: cx - 3.6,
            y: cy + 5.2,
        },
        brush,
    );
}

pub(crate) unsafe fn draw_pause_icon(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    brush: &ID2D1SolidColorBrush,
) {
    let left_bar = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - 4.0,
            top: cy - 4.8,
            right: cx - 1.4,
            bottom: cy + 4.8,
        },
        radiusX: 1.0,
        radiusY: 1.0,
    };
    let right_bar = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx + 1.4,
            top: cy - 4.8,
            right: cx + 4.0,
            bottom: cy + 4.8,
        },
        radiusX: 1.0,
        radiusY: 1.0,
    };
    rt.FillRoundedRectangle(&left_bar, brush);
    rt.FillRoundedRectangle(&right_bar, brush);
}

pub(crate) unsafe fn draw_next_icon(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    cx: f32,
    cy: f32,
    brush: &ID2D1SolidColorBrush,
) {
    draw_triangle(
        rt,
        factory,
        D2D_POINT_2F {
            x: cx - 4.5,
            y: cy - 4.5,
        },
        D2D_POINT_2F { x: cx + 2.6, y: cy },
        D2D_POINT_2F {
            x: cx - 4.5,
            y: cy + 4.5,
        },
        brush,
    );
    let bar = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx + 3.4,
            top: cy - 4.2,
            right: cx + 5.0,
            bottom: cy + 4.2,
        },
        radiusX: 0.8,
        radiusY: 0.8,
    };
    rt.FillRoundedRectangle(&bar, brush);
}

pub(crate) unsafe fn draw_rounded_bitmap_cover(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    bitmap: &ID2D1Bitmap,
    rect: D2D_RECT_F,
    radius: f32,
) {
    let sz = bitmap.GetSize();
    let bw = sz.width.max(1.0);
    let bh = sz.height.max(1.0);
    let dw = (rect.right - rect.left).max(1.0);
    let dh = (rect.bottom - rect.top).max(1.0);
    let src_aspect = bw / bh;
    let dst_aspect = dw / dh;

    let src = if src_aspect > dst_aspect {
        let crop_w = bh * dst_aspect;
        let x0 = (bw - crop_w) * 0.5;
        D2D_RECT_F {
            left: x0,
            top: 0.0,
            right: x0 + crop_w,
            bottom: bh,
        }
    } else {
        let crop_h = bw / dst_aspect;
        let y0 = (bh - crop_h) * 0.5;
        D2D_RECT_F {
            left: 0.0,
            top: y0,
            right: bw,
            bottom: y0 + crop_h,
        }
    };

    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    if let Ok(rgeom) = factory.CreateRoundedRectangleGeometry(&rr) {
        if let Ok(mask) = rgeom.cast::<ID2D1Geometry>() {
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: rect,
                geometricMask: std::mem::ManuallyDrop::new(Some(mask)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            rt.PushLayer(&params, None);
            rt.DrawBitmap(
                bitmap,
                Some(&rect),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&src),
            );
            rt.PopLayer();
            let mut p = params;
            std::mem::ManuallyDrop::drop(&mut p.geometricMask);
            std::mem::ManuallyDrop::drop(&mut p.opacityBrush);
            return;
        }
    }
    rt.DrawBitmap(
        bitmap,
        Some(&rect),
        1.0,
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        Some(&src),
    );
}

pub(crate) unsafe fn draw_rounded_bitmap(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    bitmap: &ID2D1Bitmap,
    rect: D2D_RECT_F,
    radius: f32,
) {
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    if let Ok(rgeom) = factory.CreateRoundedRectangleGeometry(&rr) {
        if let Ok(mask) = rgeom.cast::<ID2D1Geometry>() {
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: rect,
                geometricMask: std::mem::ManuallyDrop::new(Some(mask)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            rt.PushLayer(&params, None);
            rt.DrawBitmap(
                bitmap,
                Some(&rect),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            rt.PopLayer();
            let mut p = params;
            std::mem::ManuallyDrop::drop(&mut p.geometricMask);
            std::mem::ManuallyDrop::drop(&mut p.opacityBrush);
            return;
        }
    }
    rt.DrawBitmap(
        bitmap,
        Some(&rect),
        1.0,
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        None,
    );
}

pub(crate) unsafe fn draw_music_icon(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    stroke: &ID2D1StrokeStyle,
    brush: &ID2D1SolidColorBrush,
) {
    rt.DrawLine(
        D2D_POINT_2F {
            x: cx - 2.2,
            y: cy + 3.2,
        },
        D2D_POINT_2F {
            x: cx - 2.2,
            y: cy - 4.2,
        },
        brush,
        1.6,
        stroke,
    );
    rt.DrawLine(
        D2D_POINT_2F {
            x: cx + 4.4,
            y: cy + 2.0,
        },
        D2D_POINT_2F {
            x: cx + 4.4,
            y: cy - 5.4,
        },
        brush,
        1.6,
        stroke,
    );
    rt.DrawLine(
        D2D_POINT_2F {
            x: cx - 2.2,
            y: cy - 4.2,
        },
        D2D_POINT_2F {
            x: cx + 4.4,
            y: cy - 5.4,
        },
        brush,
        2.0,
        stroke,
    );
    rt.FillEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: cx - 4.0,
                y: cy + 3.6,
            },
            radiusX: 2.4,
            radiusY: 1.9,
        },
        brush,
    );
    rt.FillEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: cx + 2.6,
                y: cy + 2.4,
            },
            radiusX: 2.4,
            radiusY: 1.9,
        },
        brush,
    );
}

fn to_d2d(c: ColorRgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub fn rect_contains(rect: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn every_item_shares_one_size_and_spacing() {
        let icon = |glyph: &str| StudioItem::Icon {
            id: glyph.into(),
            glyph: glyph.into(),
        };
        let windows = || StudioItem::Windows {
            id: "windows".into(),
        };
        let app = |key: &str| DockItem {
            key: key.into(),
            name: key.into(),
            exe_path: String::new(),
            args: String::new(),
            is_pinned: false,
            pinned_id: None,
            windows: Vec::new(),
            is_focused: false,
        };
        let open = [app("a"), app("b")];
        let clock = || StudioItem::Clock { id: "clock".into() };
        let rows = [
            vec![icon("grid"), windows()],
            vec![windows(), icon("star"), icon("bot")],
            vec![icon("grid")],
            vec![icon("grid"), clock(), windows()],
        ];
        for (height, size) in [
            (36, 18.0),
            (46, 26.0),
            (48, 34.0),
            (51, 36.0),
            (64, 40.0),
            (64, 18.0),
        ] {
            for (row, spread) in rows.iter().flat_map(|r| [0.0, -20.0, 12.0].map(|s| (r, s))) {
                for items in [&open[..], &[]] {
                    let mut config = Config::default();
                    config.layout.icon_size = size;
                    config.layout.height = height;
                    config.layout.spread = spread;
                    let mut studio = config.studio();
                    studio.items = row.clone();
                    config.studio = Some(studio);
                    let l = compute_dock_layout(&config, items, &MediaState::default(), 1900.0);
                    let mut cells: Vec<D2D_RECT_F> = l.icons.iter().map(|i| i.rect).collect();
                    cells.extend(l.slots.iter().map(|s| s.rect));
                    for c in &cells {
                        assert!((c.right - c.left - l.sizes.cell).abs() < 0.01);
                        assert!((c.bottom - c.top - l.sizes.cell).abs() < 0.01);
                        assert!((c.top - l.sizes.pad).abs() < 0.01);
                    }
                    cells.extend(l.clock_rect);
                    if cells.is_empty() {
                        continue;
                    }
                    cells.sort_by(|a, b| a.left.total_cmp(&b.left));
                    let right = l.width_dip - cells[cells.len() - 1].right;
                    let ends = spread.max(0.0);
                    assert!((cells[0].left - l.sizes.pad - ends).abs() < 0.01);
                    assert!((right - l.sizes.pad - ends).abs() < 0.01);
                    for pair in cells.windows(2) {
                        assert!((pair[1].left - pair[0].right - l.sizes.gap).abs() < 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn a_wide_dock_closes_its_gaps_before_shrinking_icons() {
        let mut config = Config::default();
        config.layout.icon_size = 28.0;
        config.layout.height = 49;
        config.layout.spread = 48.0;
        let mut studio = config.studio();
        studio.items = vec![StudioItem::Windows {
            id: "windows".into(),
        }];
        config.studio = Some(studio);
        let items: Vec<DockItem> = (0..20)
            .map(|i| DockItem {
                key: i.to_string(),
                name: i.to_string(),
                exe_path: String::new(),
                args: String::new(),
                is_pinned: false,
                pinned_id: None,
                windows: Vec::new(),
                is_focused: false,
            })
            .collect();
        let l = compute_dock_layout(&config, &items, &MediaState::default(), 1200.0);
        assert!((l.width_dip - 1200.0).abs() < 1.0);
        for s in &l.slots {
            assert!((s.rect.right - s.rect.left - l.sizes.cell).abs() < 0.1);
            assert!(s.rect.right <= l.width_dip);
        }
    }
}
