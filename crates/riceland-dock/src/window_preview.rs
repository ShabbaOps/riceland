use std::ffi::c_void;

use riceland_core::{ColorRgba, Config};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::Win32::Graphics::Dwm::{
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY,
    DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};

use crate::renderer::{create_software_rt, D2DContext};
use crate::windows_tracker::TrackedWindow;

fn to_d2d(c: ColorRgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewHit {
    None,
    Card(usize),
    Close(usize),
}

pub struct WindowPreviewSurface {
    rt: ID2D1HwndRenderTarget,
    thumbs: Vec<isize>,
}

impl WindowPreviewSurface {
    pub const MAX_CARDS: usize = 4;
    pub const CARD_W: f32 = 204.0;
    pub const CARD_H: f32 = 148.0;
    pub const HEADER_H: f32 = 28.0;
    pub const PAD: f32 = 10.0;
    pub const GAP: f32 = 8.0;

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
            thumbs: Vec::new(),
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

    pub fn compute_size_dip(count: usize) -> (f32, f32) {
        let c = count.clamp(1, Self::MAX_CARDS);
        let w =
            Self::PAD * 2.0 + c as f32 * Self::CARD_W + (c.saturating_sub(1)) as f32 * Self::GAP;
        let h = Self::PAD * 2.0 + Self::CARD_H;
        (w, h)
    }

    pub fn card_rect(index: usize) -> D2D_RECT_F {
        let x = Self::PAD + index as f32 * (Self::CARD_W + Self::GAP);
        D2D_RECT_F {
            left: x,
            top: Self::PAD,
            right: x + Self::CARD_W,
            bottom: Self::PAD + Self::CARD_H,
        }
    }

    pub fn close_rect(index: usize) -> D2D_RECT_F {
        let cr = Self::card_rect(index);
        D2D_RECT_F {
            left: cr.right - 22.0,
            top: cr.top + 4.0,
            right: cr.right - 4.0,
            bottom: cr.top + 22.0,
        }
    }

    pub fn thumb_box_dip(index: usize) -> D2D_RECT_F {
        let cr = Self::card_rect(index);
        D2D_RECT_F {
            left: cr.left + 6.0,
            top: cr.top + Self::HEADER_H,
            right: cr.right - 6.0,
            bottom: cr.bottom - 6.0,
        }
    }

    pub fn hit_test(count: usize, x_dip: f32, y_dip: f32) -> PreviewHit {
        let c = count.min(Self::MAX_CARDS);
        for i in 0..c {
            let xr = Self::close_rect(i);
            if x_dip >= xr.left && x_dip <= xr.right && y_dip >= xr.top && y_dip <= xr.bottom {
                return PreviewHit::Close(i);
            }
            let cr = Self::card_rect(i);
            if x_dip >= cr.left && x_dip <= cr.right && y_dip >= cr.top && y_dip <= cr.bottom {
                return PreviewHit::Card(i);
            }
        }
        PreviewHit::None
    }

    pub fn clear_thumbnails(&mut self) {
        unsafe {
            for handle in self.thumbs.drain(..) {
                let _ = DwmUnregisterThumbnail(handle);
            }
        }
    }

    pub fn sync_thumbnails(&mut self, dest_hwnd: HWND, windows: &[TrackedWindow], scale: f32) {
        self.clear_thumbnails();
        let shown = windows.iter().take(Self::MAX_CARDS);
        unsafe {
            for (i, w) in shown.enumerate() {
                let src_hwnd = HWND(w.hwnd as *mut c_void);
                let Ok(thumb) = DwmRegisterThumbnail(dest_hwnd, src_hwnd) else {
                    continue;
                };
                let box_dip = Self::thumb_box_dip(i);
                let bx0 = (box_dip.left * scale).round() as i32;
                let by0 = (box_dip.top * scale).round() as i32;
                let bx1 = (box_dip.right * scale).round() as i32;
                let by1 = (box_dip.bottom * scale).round() as i32;
                let bw = (bx1 - bx0).max(1);
                let bh = (by1 - by0).max(1);

                let dest = if let Ok(sz) = DwmQueryThumbnailSourceSize(thumb) {
                    if sz.cx > 0 && sz.cy > 0 {
                        let s = (bw as f32 / sz.cx as f32).min(bh as f32 / sz.cy as f32);
                        let dw = ((sz.cx as f32 * s).round() as i32).clamp(1, bw);
                        let dh = ((sz.cy as f32 * s).round() as i32).clamp(1, bh);
                        let dx = bx0 + (bw - dw) / 2;
                        let dy = by0 + (bh - dh) / 2;
                        RECT {
                            left: dx,
                            top: dy,
                            right: dx + dw,
                            bottom: dy + dh,
                        }
                    } else {
                        RECT {
                            left: bx0,
                            top: by0,
                            right: bx1,
                            bottom: by1,
                        }
                    }
                } else {
                    RECT {
                        left: bx0,
                        top: by0,
                        right: bx1,
                        bottom: by1,
                    }
                };

                let props = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION
                        | DWM_TNP_VISIBLE
                        | DWM_TNP_OPACITY
                        | DWM_TNP_SOURCECLIENTAREAONLY,
                    rcDestination: dest,
                    rcSource: RECT::default(),
                    opacity: 255,
                    fVisible: true.into(),
                    fSourceClientAreaOnly: false.into(),
                };
                if DwmUpdateThumbnailProperties(thumb, &props).is_ok() {
                    self.thumbs.push(thumb);
                } else {
                    let _ = DwmUnregisterThumbnail(thumb);
                }
            }
        }
    }

    pub fn render(
        &mut self,
        d2d: &D2DContext,
        config: &Config,
        windows: &[TrackedWindow],
        hover: PreviewHit,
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
            let hover_col = ColorRgba::from_hex(&config.appearance.hover_pill_color);
            let text_col = ColorRgba::from_hex(&config.appearance.text_color);
            let muted_col = ColorRgba::from_hex(&config.appearance.muted_text_color);

            let outer = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: w_dip - 0.5,
                    bottom: h_dip - 0.5,
                },
                radiusX: 10.0,
                radiusY: 10.0,
            };
            if let Ok(bg_b) = self.rt.CreateSolidColorBrush(&to_d2d(bg_col), None) {
                self.rt.FillRoundedRectangle(&outer, &bg_b);
            }
            if let Ok(bd_b) = self.rt.CreateSolidColorBrush(&to_d2d(border_col), None) {
                self.rt.DrawRoundedRectangle(&outer, &bd_b, 1.0, None);
            }

            let surf_b = self.rt.CreateSolidColorBrush(&to_d2d(surf_col), None).ok();
            let hover_b = self.rt.CreateSolidColorBrush(&to_d2d(hover_col), None).ok();
            let border_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(border_col), None)
                .ok();
            let accent_b = self
                .rt
                .CreateSolidColorBrush(&to_d2d(accent_col), None)
                .ok();
            let text_b = self.rt.CreateSolidColorBrush(&to_d2d(text_col), None).ok();
            let muted_b = self.rt.CreateSolidColorBrush(&to_d2d(muted_col), None).ok();
            let close_hover_b = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.95,
                        g: 0.42,
                        b: 0.49,
                        a: 0.95,
                    },
                    None,
                )
                .ok();

            for (i, w) in windows.iter().take(Self::MAX_CARDS).enumerate() {
                let cr = Self::card_rect(i);
                let card_rr = D2D1_ROUNDED_RECT {
                    rect: cr,
                    radiusX: 7.0,
                    radiusY: 7.0,
                };
                let is_hovered =
                    matches!(hover, PreviewHit::Card(idx) | PreviewHit::Close(idx) if idx == i);
                if is_hovered {
                    if let Some(ref hb) = hover_b {
                        self.rt.FillRoundedRectangle(&card_rr, hb);
                    }
                    if let Some(ref ab) = accent_b {
                        self.rt.DrawRoundedRectangle(&card_rr, ab, 1.0, None);
                    }
                } else {
                    if let Some(ref sb) = surf_b {
                        self.rt.FillRoundedRectangle(&card_rr, sb);
                    }
                    if let Some(ref bb) = border_b {
                        self.rt.DrawRoundedRectangle(&card_rr, bb, 0.8, None);
                    }
                }

                let tbox = Self::thumb_box_dip(i);
                let tb_rr = D2D1_ROUNDED_RECT {
                    rect: tbox,
                    radiusX: 5.0,
                    radiusY: 5.0,
                };
                if let Ok(slot_b) = self.rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.05,
                        g: 0.06,
                        b: 0.09,
                        a: 0.65,
                    },
                    None,
                ) {
                    self.rt.FillRoundedRectangle(&tb_rr, &slot_b);
                }

                if let Some(ref tb) = text_b {
                    let tw: Vec<u16> = w.title.encode_utf16().collect();
                    let tr = D2D_RECT_F {
                        left: cr.left + 8.0,
                        top: cr.top + 5.0,
                        right: cr.right - 26.0,
                        bottom: cr.top + 23.0,
                    };
                    self.rt.DrawText(
                        &tw,
                        &d2d.popover_sub_format,
                        &tr,
                        tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }

                let xr = Self::close_rect(i);
                let close_hot = hover == PreviewHit::Close(i);
                if close_hot {
                    if let Some(ref cb) = close_hover_b {
                        let xrr = D2D1_ROUNDED_RECT {
                            rect: xr,
                            radiusX: 4.0,
                            radiusY: 4.0,
                        };
                        self.rt.FillRoundedRectangle(&xrr, cb);
                    }
                }
                let x_brush = if close_hot {
                    text_b.as_ref()
                } else {
                    muted_b.as_ref()
                };
                if let Some(xb) = x_brush {
                    let cx = (xr.left + xr.right) * 0.5;
                    let cy = (xr.top + xr.bottom) * 0.5;
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx - 3.2,
                            y: cy - 3.2,
                        },
                        D2D_POINT_2F {
                            x: cx + 3.2,
                            y: cy + 3.2,
                        },
                        xb,
                        1.4,
                        &d2d.round_stroke,
                    );
                    self.rt.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 3.2,
                            y: cy - 3.2,
                        },
                        D2D_POINT_2F {
                            x: cx - 3.2,
                            y: cy + 3.2,
                        },
                        xb,
                        1.4,
                        &d2d.round_stroke,
                    );
                }
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

impl Drop for WindowPreviewSurface {
    fn drop(&mut self) {
        self.clear_thumbnails();
    }
}
