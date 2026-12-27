use std::collections::HashMap;
use std::ffi::c_void;

use chrono::Local;
use riceland_core::{ColorRgba, Config, DockModule, MenuButtonIcon};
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
    D2D1_CAP_STYLE_ROUND, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS,
    D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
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

use crate::icons::{IconBitmap, IconCache};
use crate::media::MediaState;
use crate::tray_apps::TrayAppItem;
use crate::usage::ToolUsage;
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
}

impl D2DContext {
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
    Start,
    CustomMenu(usize),
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaPill,
    Usage,
    Tray,
    Clock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePanel {
    None,
    Start,
    CustomMenu(usize),
    Media,
    Usage,
    Tray,
    UnifiedCenter,
}

#[derive(Debug, Clone)]
pub struct DockLayoutMetrics {
    pub width_dip: f32,
    pub height_dip: f32,
    pub start_rect: Option<D2D_RECT_F>,
    pub custom_menu_rects: Vec<(String, MenuButtonIcon, D2D_RECT_F)>,
    pub media: Option<InlineMediaRects>,
    pub dividers_x: Vec<f32>,
    pub slots: Vec<ItemSlot>,
    pub usage_rect: Option<D2D_RECT_F>,
    pub tray_rect: Option<D2D_RECT_F>,
    pub clock_rect: Option<D2D_RECT_F>,
}

pub fn compute_dock_layout(
    config: &Config,
    items: &[DockItem],
    media: &MediaState,
    usage: &[ToolUsage],
    max_width_dip: f32,
) -> DockLayoutMetrics {
    let h = (config.layout.height.max(36)) as f32;
    let icon_sz = config.layout.icon_size.clamp(18.0, h - 10.0);
    let scale_ratio = (icon_sz / 26.0).clamp(0.7, 1.4);

    let slot_pad = (icon_sz * 0.28).clamp(5.0, 9.0);
    let slot_w = icon_sz + slot_pad;
    let spacing = (config.layout.icon_spacing * 0.65 * scale_ratio).clamp(2.0, 8.0);
    let pad_x = (config.layout.padding_x.max(8.0) - 2.0).max(8.0);

    let start_w = (26.0 * scale_ratio).clamp(22.0, 32.0);
    let media_btn_w = (24.0 * scale_ratio).clamp(20.0, 28.0);
    let media_w = media_btn_w * 3.0 + 12.0;
    let usage_w = (25.0 * scale_ratio).clamp(22.0, 30.0);
    let tray_w = (24.0 * scale_ratio).clamp(20.0, 28.0);
    let clock_w = 60.0f32;
    let div_gap = (9.0 * scale_ratio).clamp(7.0, 12.0);
    let tight_gap = 4.0f32;

    let pinned_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| it.is_pinned.then_some(i))
        .collect();
    let open_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| (!it.is_pinned).then_some(i))
        .collect();

    let order = config.layout.normalized_module_order();
    let mut active_modules: Vec<DockModule> = Vec::with_capacity(order.len());
    for m in order {
        let visible = match m {
            DockModule::Start => config.layout.show_start,
            DockModule::Media => config.layout.show_media && media.active && max_width_dip >= 380.0,
            DockModule::PinnedApps => config.layout.show_pinned_apps && !pinned_indices.is_empty(),
            DockModule::OpenApps => config.layout.show_open_apps && !open_indices.is_empty(),
            DockModule::Usage => config.layout.show_usage && !usage.is_empty(),
            DockModule::Tray => config.layout.show_tray_button,
            DockModule::Clock => config.layout.show_clock,
        };
        if visible {
            active_modules.push(m);
        }
    }

    let needs_divider = |a: DockModule, b: DockModule| -> bool {
        let grp = |m: DockModule| -> u8 {
            match m {
                DockModule::Start | DockModule::Media => 0,
                DockModule::PinnedApps => 1,
                DockModule::OpenApps => {
                    if config.layout.show_pinned_divider {
                        2
                    } else {
                        1
                    }
                }
                DockModule::Usage | DockModule::Tray | DockModule::Clock => 3,
            }
        };
        grp(a) != grp(b)
    };
    let is_seamless_app_join = |a: DockModule, b: DockModule| -> bool {
        !config.layout.show_pinned_divider
            && matches!(
                (a, b),
                (DockModule::PinnedApps, DockModule::OpenApps)
                    | (DockModule::OpenApps, DockModule::PinnedApps)
            )
    };

    let mut fixed_w = pad_x * 2.0;
    let custom_count = config.dock_menus.len();
    let has_start_mod = active_modules.contains(&DockModule::Start);
    if custom_count > 0 {
        fixed_w +=
            custom_count as f32 * start_w + custom_count.saturating_sub(1) as f32 * tight_gap;
        if has_start_mod {
            fixed_w += tight_gap;
        } else if !active_modules.is_empty() {
            fixed_w += div_gap;
        }
    }
    let mut natural_apps_w = 0.0f32;
    for (pos, &m) in active_modules.iter().enumerate() {
        if pos > 0 {
            let prev = active_modules[pos - 1];
            if is_seamless_app_join(prev, m) {
                natural_apps_w += spacing;
            } else {
                fixed_w += if needs_divider(prev, m) {
                    div_gap
                } else {
                    tight_gap
                };
            }
        }
        match m {
            DockModule::Start => fixed_w += start_w,
            DockModule::Media => fixed_w += media_w,
            DockModule::Usage => fixed_w += usage_w,
            DockModule::Tray => fixed_w += tray_w,
            DockModule::Clock => fixed_w += clock_w,
            DockModule::PinnedApps => {
                let c = pinned_indices.len();
                natural_apps_w += c as f32 * slot_w + c.saturating_sub(1) as f32 * spacing;
            }
            DockModule::OpenApps => {
                let c = open_indices.len();
                natural_apps_w += c as f32 * slot_w + c.saturating_sub(1) as f32 * spacing;
            }
        }
    }

    let available_for_apps = (max_width_dip - fixed_w).max(80.0);
    let shrink = if natural_apps_w > available_for_apps && natural_apps_w > 0.0 {
        (available_for_apps / natural_apps_w).clamp(0.58, 1.0)
    } else {
        1.0
    };
    let eff_slot_w = slot_w * shrink;
    let eff_spacing = spacing * shrink;

    let mut x = pad_x;
    let mut start_rect = None;
    let mut custom_menu_rects: Vec<(String, MenuButtonIcon, D2D_RECT_F)> =
        Vec::with_capacity(config.dock_menus.len());
    let mut media_rects = None;
    let mut usage_rect = None;
    let mut tray_rect = None;
    let mut clock_rect = None;
    let mut dividers_x: Vec<f32> = Vec::new();
    let mut slots: Vec<ItemSlot> = Vec::with_capacity(items.len());

    if !has_start_mod && !config.dock_menus.is_empty() {
        for (idx, btn) in config.dock_menus.iter().enumerate() {
            if idx > 0 {
                x += tight_gap;
            }
            custom_menu_rects.push((
                btn.id.clone(),
                btn.icon,
                D2D_RECT_F {
                    left: x,
                    top: 7.0,
                    right: x + start_w,
                    bottom: h - 7.0,
                },
            ));
            x += start_w;
        }
        if !active_modules.is_empty() {
            dividers_x.push(x + div_gap * 0.5);
            x += div_gap;
        }
    }

    for (pos, &m) in active_modules.iter().enumerate() {
        if pos > 0 {
            let prev = active_modules[pos - 1];
            if is_seamless_app_join(prev, m) {
                x += eff_spacing;
            } else if needs_divider(prev, m) {
                dividers_x.push(x + div_gap * 0.5);
                x += div_gap;
            } else {
                x += tight_gap;
            }
        }
        match m {
            DockModule::Start => {
                start_rect = Some(D2D_RECT_F {
                    left: x,
                    top: 7.0,
                    right: x + start_w,
                    bottom: h - 7.0,
                });
                x += start_w;
                for btn in &config.dock_menus {
                    x += tight_gap;
                    custom_menu_rects.push((
                        btn.id.clone(),
                        btn.icon,
                        D2D_RECT_F {
                            left: x,
                            top: 7.0,
                            right: x + start_w,
                            bottom: h - 7.0,
                        },
                    ));
                    x += start_w;
                }
            }
            DockModule::Media => {
                let top = 7.0;
                let bottom = h - 7.0;
                let container = D2D_RECT_F {
                    left: x,
                    top,
                    right: x + media_w,
                    bottom,
                };
                let bx = x + 6.0;
                let prev = D2D_RECT_F {
                    left: bx,
                    top,
                    right: bx + media_btn_w,
                    bottom,
                };
                let play_pause = D2D_RECT_F {
                    left: prev.right,
                    top,
                    right: prev.right + media_btn_w,
                    bottom,
                };
                let next = D2D_RECT_F {
                    left: play_pause.right,
                    top,
                    right: play_pause.right + media_btn_w,
                    bottom,
                };
                x = container.right;
                media_rects = Some(InlineMediaRects {
                    container,
                    prev,
                    play_pause,
                    next,
                });
            }
            DockModule::PinnedApps => {
                for (i, &orig_idx) in pinned_indices.iter().enumerate() {
                    if i > 0 {
                        x += eff_spacing;
                    }
                    let rect = D2D_RECT_F {
                        left: x,
                        top: 4.0,
                        right: x + eff_slot_w,
                        bottom: h - 4.0,
                    };
                    slots.push(ItemSlot {
                        index: orig_idx,
                        rect,
                    });
                    x += eff_slot_w;
                }
            }
            DockModule::OpenApps => {
                for (i, &orig_idx) in open_indices.iter().enumerate() {
                    if i > 0 {
                        x += eff_spacing;
                    }
                    let rect = D2D_RECT_F {
                        left: x,
                        top: 4.0,
                        right: x + eff_slot_w,
                        bottom: h - 4.0,
                    };
                    slots.push(ItemSlot {
                        index: orig_idx,
                        rect,
                    });
                    x += eff_slot_w;
                }
            }
            DockModule::Usage => {
                usage_rect = Some(D2D_RECT_F {
                    left: x,
                    top: 7.0,
                    right: x + usage_w,
                    bottom: h - 7.0,
                });
                x += usage_w;
            }
            DockModule::Tray => {
                tray_rect = Some(D2D_RECT_F {
                    left: x,
                    top: 7.0,
                    right: x + tray_w,
                    bottom: h - 7.0,
                });
                x += tray_w;
            }
            DockModule::Clock => {
                clock_rect = Some(D2D_RECT_F {
                    left: x,
                    top: 6.0,
                    right: x + clock_w,
                    bottom: h - 6.0,
                });
                x += clock_w;
            }
        }
    }

    let width_dip = (x + pad_x).min(max_width_dip).max(120.0);

    DockLayoutMetrics {
        width_dip,
        height_dip: h,
        start_rect,
        custom_menu_rects,
        media: media_rects,
        dividers_x,
        slots,
        usage_rect,
        tray_rect,
        clock_rect,
    }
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
            let a = rt
                .CreateSolidColorBrush(&white, None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;
            let b = rt
                .CreateSolidColorBrush(&white, None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;
            (a, b)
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

                if let Some(sr) = layout.start_rect {
                    let is_on = active_panel == ActivePanel::Start;
                    if hover_widget == HoverWidget::Start || is_on {
                        self.brush_a.SetColor(&to_d2d(hover_col));
                        let bg = D2D1_ROUNDED_RECT {
                            rect: sr,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        rt.FillRoundedRectangle(&bg, &self.brush_a);
                    }
                    let cx = (sr.left + sr.right) * 0.5;
                    let cy = (sr.top + sr.bottom) * 0.5;
                    self.brush_a
                        .SetColor(&to_d2d(if is_on { accent_col } else { text_col }));
                    draw_start_icon(rt, cx, cy, &self.brush_a);
                }

                for (cidx, (_, icon, cr)) in layout.custom_menu_rects.iter().enumerate() {
                    let is_on = active_panel == ActivePanel::CustomMenu(cidx);
                    if hover_widget == HoverWidget::CustomMenu(cidx) || is_on {
                        self.brush_a.SetColor(&to_d2d(hover_col));
                        let bg = D2D1_ROUNDED_RECT {
                            rect: *cr,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        rt.FillRoundedRectangle(&bg, &self.brush_a);
                    }
                    let cx = (cr.left + cr.right) * 0.5;
                    let cy = (cr.top + cr.bottom) * 0.5;
                    self.brush_a
                        .SetColor(&to_d2d(if is_on { accent_col } else { text_col }));
                    self.brush_b.SetColor(&to_d2d(accent_col));
                    draw_menu_button_icon(
                        rt,
                        *icon,
                        cx,
                        cy,
                        &d2d.round_stroke,
                        &self.brush_a,
                        &self.brush_b,
                    );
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
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };

                    if let Some(ref cover_bmp) = media_cover_bmp {
                        draw_rounded_bitmap_cover(rt, &d2d.factory, cover_bmp, m.container, 7.0);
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
                    draw_prev_icon(
                        rt,
                        &d2d.factory,
                        (m.prev.left + m.prev.right) * 0.5,
                        (m.prev.top + m.prev.bottom) * 0.5,
                        &self.brush_a,
                    );
                    let p_cx = (m.play_pause.left + m.play_pause.right) * 0.5;
                    let p_cy = (m.play_pause.top + m.play_pause.bottom) * 0.5;
                    if media.is_playing {
                        draw_pause_icon(rt, p_cx, p_cy, &self.brush_a);
                    } else {
                        draw_play_icon(rt, &d2d.factory, p_cx, p_cy, &self.brush_a);
                    }
                    draw_next_icon(
                        rt,
                        &d2d.factory,
                        (m.next.left + m.next.right) * 0.5,
                        (m.next.top + m.next.bottom) * 0.5,
                        &self.brush_a,
                    );
                }

                let base_icon_sz = config.layout.icon_size.clamp(18.0, h - 10.0);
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
                    let cy = (slot.rect.top + slot.rect.bottom) * 0.5 - 1.5 - 1.8 * hover_t;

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
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        rt.DrawRoundedRectangle(&placeholder, &self.brush_a, 1.2, None);
                        if let Some((_, drag_x)) = drag_visual {
                            let max_slot_icon =
                                (slot.rect.right - slot.rect.left - 4.0).min(h - 10.0);
                            let sz = base_icon_sz.min(max_slot_icon);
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
                                left: slot.rect.left + 1.0,
                                top: slot.rect.top + 1.0,
                                right: slot.rect.right - 1.0,
                                bottom: slot.rect.bottom - 1.0,
                            },
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        rt.FillRoundedRectangle(&tile, &self.brush_a);
                    }

                    let max_slot_icon = (slot.rect.right - slot.rect.left - 4.0).min(h - 10.0);
                    let sz = base_icon_sz.min(max_slot_icon);
                    let scale = 1.0 + (config.appearance.hover_scale - 1.0).max(0.0) * hover_t;
                    let draw_sz = (sz * scale).min(h - 8.0);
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
                        let dot_y = h - 4.5;
                        let pill_w = if item.is_focused {
                            14.0
                        } else if item.windows.len() > 1 {
                            9.0
                        } else {
                            5.0
                        };
                        let pill_h = 2.5;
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
                    let cy = h * 0.5 - 2.0;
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

                if let Some(ur) = layout.usage_rect {
                    let is_on = active_panel == ActivePanel::Usage;
                    if hover_widget == HoverWidget::Usage || is_on {
                        self.brush_a.SetColor(&to_d2d(hover_col));
                        let bg = D2D1_ROUNDED_RECT {
                            rect: ur,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        rt.FillRoundedRectangle(&bg, &self.brush_a);
                    }
                    let cx = (ur.left + ur.right) * 0.5;
                    let cy = (ur.top + ur.bottom) * 0.5;
                    self.brush_a
                        .SetColor(&to_d2d(if is_on { accent_col } else { text_col }));
                    self.brush_b.SetColor(&to_d2d(accent_col));
                    draw_usage_icon(rt, cx, cy, &self.brush_a, &self.brush_b);
                }

                if let Some(tr) = layout.tray_rect {
                    let is_on = active_panel == ActivePanel::Tray;
                    if hover_widget == HoverWidget::Tray || is_on {
                        self.brush_a.SetColor(&to_d2d(hover_col));
                        let bg = D2D1_ROUNDED_RECT {
                            rect: tr,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        rt.FillRoundedRectangle(&bg, &self.brush_a);
                    }
                    let cx = (tr.left + tr.right) * 0.5;
                    let cy = (tr.top + tr.bottom) * 0.5;
                    self.brush_a
                        .SetColor(&to_d2d(if is_on { accent_col } else { text_col }));
                    draw_chevron_up_icon(rt, cx, cy, &d2d.round_stroke, &self.brush_a, is_on);
                }

                if let Some(clock_rect) = layout.clock_rect {
                    let is_on = active_panel == ActivePanel::UnifiedCenter;
                    if hover_widget == HoverWidget::Clock || is_on {
                        self.brush_a.SetColor(&to_d2d(hover_col));
                        let bg = D2D1_ROUNDED_RECT {
                            rect: clock_rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        };
                        rt.FillRoundedRectangle(&bg, &self.brush_a);
                    }
                    self.brush_a
                        .SetColor(&to_d2d(if is_on { accent_col } else { text_col }));
                    rt.DrawText(
                        &self.cached_clock_wide,
                        &d2d.clock_format,
                        &clock_rect,
                        &self.brush_a,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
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

pub struct UsagePopoverSurface {
    rt: ID2D1HwndRenderTarget,
}

impl UsagePopoverSurface {
    pub fn new(
        d2d: &D2DContext,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        let rt = create_software_rt(d2d, hwnd, width_px, height_px, dpi)?;
        Ok(Self { rt })
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: u32) {
        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
            let _ = self.rt.Resize(&D2D_SIZE_U {
                width: width_px.max(1),
                height: height_px.max(1),
            });
        }
    }

    pub fn compute_size_dip(tool_count: usize) -> (f32, f32) {
        let cols = tool_count.max(1) as f32;
        (cols * 190.0, 146.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        usage: &[ToolUsage],
        w_dip: f32,
        h_dip: f32,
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
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: w_dip - 0.5,
                    bottom: h_dip - 0.5,
                },
                radiusX: 9.0,
                radiusY: 9.0,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&rr, &b, 1.0, None);
            }

            let text_b = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None).ok();
            let muted_b = self.rt.CreateSolidColorBrush(&to_d2d(muted_col), None).ok();
            let surf_b = self.rt.CreateSolidColorBrush(&to_d2d(surf_col), None).ok();
            let accent_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(accent_col), None)
                .ok();
            let border_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(border_col), None)
                .ok();

            let col_w = 190.0f32;
            let pad = 14.0f32;

            for (col_idx, item) in usage.iter().enumerate() {
                let col_x = col_idx as f32 * col_w;

                if col_idx > 0 {
                    if let Some(ref bb) = border_b {
                        self.rt.DrawLine(
                            D2D_POINT_2F { x: col_x, y: 12.0 },
                            D2D_POINT_2F {
                                x: col_x,
                                y: h_dip - 12.0,
                            },
                            bb,
                            1.0,
                            None,
                        );
                    }
                }

                let inner_l = col_x + pad;
                let inner_r = col_x + col_w - pad;
                let bar_w = inner_r - inner_l;

                if let Some(ref tb) = text_b {
                    let hw: Vec<u16> = item.label.encode_utf16().collect();
                    let hr = D2D_RECT_F {
                        left: inner_l,
                        top: 10.0,
                        right: inner_r,
                        bottom: 28.0,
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

                let rows = [
                    ("Current session", item.pct_5h, &item.reset_5h, 36.0f32),
                    ("Weekly limit", item.pct_7d, &item.reset_7d, 88.0f32),
                ];

                for (title, pct, reset_txt, y) in rows {
                    if let Some(ref tb) = text_b {
                        let tw: Vec<u16> = title.encode_utf16().collect();
                        let tr = D2D_RECT_F {
                            left: inner_l,
                            top: y,
                            right: inner_r - 36.0,
                            bottom: y + 15.0,
                        };
                        self.rt.DrawText(
                            &tw,
                            &d2d.popover_label_format,
                            &tr,
                            tb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );

                        let ps = format!("{}%", pct);
                        let pw: Vec<u16> = ps.encode_utf16().collect();
                        let pr = D2D_RECT_F {
                            left: inner_r - 40.0,
                            top: y,
                            right: inner_r,
                            bottom: y + 15.0,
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

                    let bar_y = y + 19.0;
                    let bar_h = 6.0;
                    if let Some(ref sb) = surf_b {
                        let track = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: inner_l,
                                top: bar_y,
                                right: inner_r,
                                bottom: bar_y + bar_h,
                            },
                            radiusX: 3.0,
                            radiusY: 3.0,
                        };
                        self.rt.FillRoundedRectangle(&track, sb);
                    }
                    let fill_w = (bar_w * (pct as f32 / 100.0))
                        .max(if pct > 0 { 6.0 } else { 0.0 })
                        .min(bar_w);
                    if fill_w > 0.0 {
                        if let Some(ref ab) = accent_b {
                            let fill = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: inner_l,
                                    top: bar_y,
                                    right: inner_l + fill_w,
                                    bottom: bar_y + bar_h,
                                },
                                radiusX: 3.0,
                                radiusY: 3.0,
                            };
                            self.rt.FillRoundedRectangle(&fill, ab);
                        }
                    }

                    if let Some(ref mb) = muted_b {
                        let rw: Vec<u16> = reset_txt.encode_utf16().collect();
                        let sub_r = D2D_RECT_F {
                            left: inner_l,
                            top: bar_y + bar_h + 3.0,
                            right: inner_r,
                            bottom: bar_y + bar_h + 17.0,
                        };
                        self.rt.DrawText(
                            &rw,
                            &d2d.popover_sub_format,
                            &sub_r,
                            mb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

pub struct TrayPopoverSurface {
    rt: ID2D1HwndRenderTarget,
    bitmaps: HashMap<String, ID2D1Bitmap>,
}

impl TrayPopoverSurface {
    pub const COLS: usize = 4;
    pub const CELL_SIZE: f32 = 38.0;
    pub const CELL_GAP: f32 = 6.0;
    pub const PAD: f32 = 10.0;
    pub const FOOTER_H: f32 = 24.0;

    pub fn new(
        d2d: &D2DContext,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: u32,
    ) -> Result<Self, String> {
        let rt = create_software_rt(d2d, hwnd, width_px, height_px, dpi)?;
        Ok(Self {
            rt,
            bitmaps: HashMap::new(),
        })
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: u32) {
        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
            let _ = self.rt.Resize(&D2D_SIZE_U {
                width: width_px.max(1),
                height: height_px.max(1),
            });
        }
    }

    pub fn compute_size_dip(count: usize) -> (f32, f32) {
        let c = count.max(1);
        let cols = c.min(Self::COLS);
        let rows = c.div_ceil(Self::COLS);
        let w = (Self::PAD * 2.0
            + cols as f32 * Self::CELL_SIZE
            + cols.saturating_sub(1) as f32 * Self::CELL_GAP)
            .max(148.0);
        let h = Self::PAD * 2.0
            + rows as f32 * Self::CELL_SIZE
            + rows.saturating_sub(1) as f32 * Self::CELL_GAP
            + Self::FOOTER_H;
        (w, h)
    }

    pub fn cell_rect(index: usize) -> D2D_RECT_F {
        let col = index % Self::COLS;
        let row = index / Self::COLS;
        let x = Self::PAD + col as f32 * (Self::CELL_SIZE + Self::CELL_GAP);
        let y = Self::PAD + row as f32 * (Self::CELL_SIZE + Self::CELL_GAP);
        D2D_RECT_F {
            left: x,
            top: y,
            right: x + Self::CELL_SIZE,
            bottom: y + Self::CELL_SIZE,
        }
    }

    fn get_or_upload_bitmap(&mut self, key: &str, bmp: &IconBitmap) -> Option<ID2D1Bitmap> {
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

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        items: &[TrayAppItem],
        hover_index: Option<usize>,
        icon_cache: &mut IconCache,
        w_dip: f32,
        h_dip: f32,
    ) {
        let mut bitmaps = Vec::with_capacity(items.len());
        for item in items {
            let bmp = if item.is_riceland {
                icon_cache.get_riceland_logo()
            } else {
                icon_cache.get_for_tray_app(
                    &item.exe_path,
                    item.aumid.as_deref(),
                    item.icon_snapshot.as_deref(),
                )
            };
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
            bitmaps.push(self.get_or_upload_bitmap(&key, &bmp));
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
            let hover_col = ColorRgba::from_hex(&config.appearance.hover_pill_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: w_dip - 0.5,
                    bottom: h_dip - 0.5,
                },
                radiusX: 9.0,
                radiusY: 9.0,
            };
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&rr, &b);
            }
            if let Ok(b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&rr, &b, 1.0, None);
            }

            let surf_b = self.rt.CreateSolidColorBrush(&to_d2d(surf_col), None).ok();
            let hover_b = self.rt.CreateSolidColorBrush(&to_d2d(hover_col), None).ok();
            let border_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(border_col), None)
                .ok();
            let text_b = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None).ok();
            let muted_b = self.rt.CreateSolidColorBrush(&to_d2d(muted_col), None).ok();

            for (i, _item) in items.iter().enumerate() {
                let cell = Self::cell_rect(i);
                let is_hov = hover_index == Some(i);
                let tile_b = if is_hov {
                    hover_b.as_ref().or(surf_b.as_ref())
                } else {
                    surf_b.as_ref()
                };
                if let Some(tb) = tile_b {
                    let trr = D2D1_ROUNDED_RECT {
                        rect: cell,
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    self.rt.FillRoundedRectangle(&trr, tb);
                }
                if let Some(Some(bmp)) = bitmaps.get(i) {
                    let cx = (cell.left + cell.right) * 0.5;
                    let cy = (cell.top + cell.bottom) * 0.5;
                    let sz = if is_hov { 22.0 } else { 20.0 };
                    let ir = D2D_RECT_F {
                        left: cx - sz * 0.5,
                        top: cy - sz * 0.5,
                        right: cx + sz * 0.5,
                        bottom: cy + sz * 0.5,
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

            let footer_y = h_dip - Self::FOOTER_H;
            if let Some(ref bb) = border_b {
                self.rt.DrawLine(
                    D2D_POINT_2F {
                        x: 10.0,
                        y: footer_y,
                    },
                    D2D_POINT_2F {
                        x: w_dip - 10.0,
                        y: footer_y,
                    },
                    bb,
                    1.0,
                    None,
                );
            }
            let footer_label = hover_index
                .and_then(|i| items.get(i))
                .map(|it| it.name.as_str())
                .unwrap_or("System Tray");
            let wide: Vec<u16> = footer_label.encode_utf16().collect();
            let fbrush = if hover_index.is_some() {
                text_b.as_ref()
            } else {
                muted_b.as_ref()
            };
            if let Some(fb) = fbrush {
                let fr = D2D_RECT_F {
                    left: 8.0,
                    top: footer_y + 1.0,
                    right: w_dip - 8.0,
                    bottom: h_dip - 2.0,
                };
                self.rt.DrawText(
                    &wide,
                    &d2d.tray_footer_format,
                    &fr,
                    fb,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let _ = self.rt.EndDraw(None, None);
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

unsafe fn draw_chevron_up_icon(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    stroke: &ID2D1StrokeStyle,
    brush: &ID2D1SolidColorBrush,
    inverted_down: bool,
) {
    let (dy_edge, dy_tip) = if inverted_down {
        (-2.0, 2.2)
    } else {
        (2.0, -2.2)
    };
    let left = D2D_POINT_2F {
        x: cx - 4.2,
        y: cy + dy_edge,
    };
    let tip = D2D_POINT_2F {
        x: cx,
        y: cy + dy_tip,
    };
    let right = D2D_POINT_2F {
        x: cx + 4.2,
        y: cy + dy_edge,
    };
    rt.DrawLine(left, tip, brush, 1.7, stroke);
    rt.DrawLine(tip, right, brush, 1.7, stroke);
}

unsafe fn draw_start_icon(rt: &ID2D1RenderTarget, cx: f32, cy: f32, brush: &ID2D1SolidColorBrush) {
    let sz = 4.6;
    let gap = 1.8;
    let coords = [
        (cx - sz - gap * 0.5, cy - sz - gap * 0.5),
        (cx + gap * 0.5, cy - sz - gap * 0.5),
        (cx - sz - gap * 0.5, cy + gap * 0.5),
        (cx + gap * 0.5, cy + gap * 0.5),
    ];
    for (x, y) in coords {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + sz,
                bottom: y + sz,
            },
            radiusX: 1.2,
            radiusY: 1.2,
        };
        rt.FillRoundedRectangle(&rr, brush);
    }
}

#[allow(dead_code)]
unsafe fn draw_control_sliders_icon(
    rt: &ID2D1HwndRenderTarget,
    cx: f32,
    cy: f32,
    stroke: &ID2D1StrokeStyle,
    brush: &ID2D1SolidColorBrush,
    accent: &ID2D1SolidColorBrush,
) {
    let y1 = cy - 2.8;
    let y2 = cy + 2.8;
    rt.DrawLine(
        D2D_POINT_2F { x: cx - 5.5, y: y1 },
        D2D_POINT_2F { x: cx + 5.5, y: y1 },
        brush,
        1.4,
        stroke,
    );
    rt.DrawLine(
        D2D_POINT_2F { x: cx - 5.5, y: y2 },
        D2D_POINT_2F { x: cx + 5.5, y: y2 },
        brush,
        1.4,
        stroke,
    );
    let k1 = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - 3.2,
            top: y1 - 2.0,
            right: cx + 0.4,
            bottom: y1 + 2.0,
        },
        radiusX: 1.8,
        radiusY: 1.8,
    };
    let k2 = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx + 0.2,
            top: y2 - 2.0,
            right: cx + 3.8,
            bottom: y2 + 2.0,
        },
        radiusX: 1.8,
        radiusY: 1.8,
    };
    rt.FillRoundedRectangle(&k1, accent);
    rt.FillRoundedRectangle(&k2, accent);
}

unsafe fn draw_usage_icon(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    brush: &ID2D1SolidColorBrush,
    accent: &ID2D1SolidColorBrush,
) {
    let base_y = cy + 5.0;
    let bars = [
        (cx - 5.2, 5.5, brush),
        (cx - 1.2, 10.0, accent),
        (cx + 2.8, 7.5, brush),
    ];
    for (x, bh, b) in bars {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: base_y - bh,
                right: x + 2.4,
                bottom: base_y,
            },
            radiusX: 1.0,
            radiusY: 1.0,
        };
        rt.FillRoundedRectangle(&rr, b);
    }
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

unsafe fn draw_menu_button_icon(
    rt: &ID2D1RenderTarget,
    icon: MenuButtonIcon,
    cx: f32,
    cy: f32,
    stroke: &ID2D1StrokeStyle,
    brush: &ID2D1SolidColorBrush,
    accent: &ID2D1SolidColorBrush,
) {
    match icon {
        MenuButtonIcon::Grid => draw_start_icon(rt, cx, cy, brush),
        MenuButtonIcon::Activity => draw_usage_icon(rt, cx, cy, brush, accent),
        MenuButtonIcon::Tray => draw_chevron_up_icon(rt, cx, cy, stroke, brush, false),
        MenuButtonIcon::Music => draw_music_icon(rt, cx, cy, stroke, brush),
        MenuButtonIcon::Sparkles => {
            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy - 5.8 },
                D2D_POINT_2F { x: cx, y: cy + 5.8 },
                brush,
                1.5,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F { x: cx - 5.8, y: cy },
                D2D_POINT_2F { x: cx + 5.8, y: cy },
                brush,
                1.5,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 3.6,
                    y: cy - 3.6,
                },
                D2D_POINT_2F {
                    x: cx + 3.6,
                    y: cy + 3.6,
                },
                accent,
                1.3,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 3.6,
                    y: cy - 3.6,
                },
                D2D_POINT_2F {
                    x: cx - 3.6,
                    y: cy + 3.6,
                },
                accent,
                1.3,
                stroke,
            );
        }
        MenuButtonIcon::Sliders => {
            for (dy, kx) in [(-3.6, cx - 2.2), (0.0, cx + 2.4), (3.6, cx - 0.8)] {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx - 5.5,
                        y: cy + dy,
                    },
                    D2D_POINT_2F {
                        x: cx + 5.5,
                        y: cy + dy,
                    },
                    brush,
                    1.3,
                    stroke,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: kx, y: cy + dy },
                        radiusX: 1.8,
                        radiusY: 1.8,
                    },
                    accent,
                );
            }
        }
        MenuButtonIcon::Bell => {
            let body = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 4.0,
                    top: cy - 4.5,
                    right: cx + 4.0,
                    bottom: cy + 2.5,
                },
                radiusX: 3.5,
                radiusY: 3.5,
            };
            rt.DrawRoundedRectangle(&body, brush, 1.4, None);
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 5.2,
                    y: cy + 2.5,
                },
                D2D_POINT_2F {
                    x: cx + 5.2,
                    y: cy + 2.5,
                },
                brush,
                1.5,
                stroke,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy + 4.7 },
                    radiusX: 1.4,
                    radiusY: 1.4,
                },
                brush,
            );
        }
        MenuButtonIcon::Calendar => {
            let box_r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 5.2,
                    top: cy - 4.2,
                    right: cx + 5.2,
                    bottom: cy + 5.2,
                },
                radiusX: 2.0,
                radiusY: 2.0,
            };
            rt.DrawRoundedRectangle(&box_r, brush, 1.35, None);
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 5.0,
                    y: cy - 1.2,
                },
                D2D_POINT_2F {
                    x: cx + 5.0,
                    y: cy - 1.2,
                },
                brush,
                1.2,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx - 2.4,
                    y: cy - 5.8,
                },
                D2D_POINT_2F {
                    x: cx - 2.4,
                    y: cy - 3.4,
                },
                brush,
                1.35,
                stroke,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: cx + 2.4,
                    y: cy - 5.8,
                },
                D2D_POINT_2F {
                    x: cx + 2.4,
                    y: cy - 3.4,
                },
                brush,
                1.35,
                stroke,
            );
        }
        MenuButtonIcon::Layers => {
            for dy in [-3.4f32, 0.2, 3.8] {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx - 5.4,
                        y: cy + dy,
                    },
                    D2D_POINT_2F {
                        x: cx,
                        y: cy + dy + 1.8,
                    },
                    brush,
                    1.35,
                    stroke,
                );
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: cx,
                        y: cy + dy + 1.8,
                    },
                    D2D_POINT_2F {
                        x: cx + 5.4,
                        y: cy + dy,
                    },
                    brush,
                    1.35,
                    stroke,
                );
            }
        }
    }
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
